//! Moteur de pinceau et gomme.
//!
//! Un trait ([`PaintStroke`]) est une suite de touches (« dabs ») réparties le
//! long du chemin lissé du pointeur selon un espacement fixe. Chaque touche
//! dépose une couverture dans une grille d'accumulation interne au trait
//! (source-over : `a_new = a + inc·(1 − a)`) ; la grille de sortie est ensuite
//! recalculée à partir du calque de base immuable et de la couverture totale
//! plafonnée par l'opacité du trait. Les pixels de base ne sont jamais
//! modifiés et les tuiles ne sont matérialisées que dans la sortie, une fois
//! par tuile touchée et par touche.
//!
//! Toutes les opérations sont déterministes : aucune horloge, aucun aléa.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::blend::{composite, BlendMode};
use crate::color::{linear_to_srgb_u8, srgb_u8_to_linear, LinRgba, Rgba8};
use crate::geom::Rect;
use crate::math::{clamp_coord, clamp_unit, COORD_LIMIT};
use crate::tile::{read_rgba, write_rgba, TileGrid, TileId, TILE_PIXELS, TILE_SIZE};

/// Distance minimale entre deux touches, en pixels.
const MIN_SPACING: f32 = 0.5;

/// Écart minimal pour tamponner une dernière touche à la fin du trait.
const FINISH_EPSILON: f32 = 0.01;

/// Réglages d'un pinceau ou d'une gomme.
#[derive(Clone, Debug, PartialEq)]
pub struct BrushSettings {
    /// Diamètre de la touche en pixels du document (borné à `>= 1` par le moteur).
    pub size: f32,
    /// Dureté `[0, 1]` : `1` = bord plein, `0` = dégradé doux jusqu'au bord.
    pub hardness: f32,
    /// Opacité maximale du trait `[0, 1]` (plafonne l'accumulation du trait).
    pub opacity: f32,
    /// Dépôt par touche `[0, 1]` (s'accumule entre touches d'un même trait).
    pub flow: f32,
    /// Fraction du diamètre entre deux touches, bornée `[0.01, 2]`.
    pub spacing: f32,
    /// Influence de la pression `[0, 1]` sur la taille et l'intensité.
    pub pressure_sensitivity: f32,
    /// Stabilisation `[0, 1]` (lissage exponentiel de la position).
    pub smoothing: f32,
    /// Influence de l'inclinaison `[0, 1]` sur la forme de la touche.
    pub tilt_sensitivity: f32,
    /// Mode de fusion du pinceau.
    pub blend: BlendMode,
    /// Vrai pour une gomme (réduit l'alpha du calque).
    pub erase: bool,
}

impl Default for BrushSettings {
    fn default() -> Self {
        Self {
            size: 40.0,
            hardness: 0.7,
            opacity: 1.0,
            flow: 0.8,
            spacing: 0.08,
            pressure_sensitivity: 0.6,
            smoothing: 0.2,
            tilt_sensitivity: 0.5,
            blend: BlendMode::Normal,
            erase: false,
        }
    }
}

/// Échantillon de pointeur en coordonnées du document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerSample {
    /// Abscisse du document, en pixels flottants.
    pub x: f32,
    /// Ordonnée du document, en pixels flottants.
    pub y: f32,
    /// Pression `[0, 1]` ; `<= 0` ou non finie vaut `1` (souris).
    pub pressure: f32,
    /// Inclinaison normalisée sur l'axe x (`[-1, 1]`, `0` = stylet droit).
    pub tilt_x: f32,
    /// Inclinaison normalisée sur l'axe y (`[-1, 1]`, `0` = stylet droit).
    pub tilt_y: f32,
}

/// Géométrie et paramètres résolus d'une touche à une position donnée.
struct DabGeometry {
    hardness: f32,
    opacity: f32,
    flow: f32,
    erase: bool,
    blend: BlendMode,
    color: Rgba8,
    pressure_scale: f32,
    axis_x: f32,
    axis_y: f32,
    radius_x: f32,
    radius_y: f32,
    area: Rect,
}

/// État d'un trait de pinceau ou de gomme (une instance par geste).
#[derive(Clone, Debug)]
pub struct PaintStroke {
    width: u32,
    height: u32,
    unbounded: bool,
    settings: BrushSettings,
    color: Rgba8,
    selection: Option<Arc<TileGrid>>,
    accum: BTreeMap<TileId, Vec<f32>>,
    writes: Vec<(u32, u32, Rgba8)>,
    started: bool,
    smoothed: (f32, f32),
    last_dab: (f32, f32),
    last_pressure: f32,
    last_tilt: (f32, f32),
    dabs: u32,
    live_preview: bool,
    preview_dirty: Rect,
}

impl PaintStroke {
    /// Prépare un trait.
    ///
    /// `selection` est un masque optionnel dont le canal `r` (`0..255`) limite
    /// la peinture (`0` = interdit). Les réglages sont bornés aux domaines
    /// documentés ; l'accumulation du trait reste interne à l'instance.
    pub fn new(
        width: u32,
        height: u32,
        settings: BrushSettings,
        color: Rgba8,
        selection: Option<Arc<TileGrid>>,
    ) -> Self {
        let settings = sanitize_settings(settings);
        Self {
            width,
            height,
            unbounded: false,
            settings,
            color,
            selection,
            accum: BTreeMap::new(),
            writes: Vec::new(),
            started: false,
            smoothed: (0.0, 0.0),
            last_dab: (0.0, 0.0),
            last_pressure: 1.0,
            last_tilt: (0.0, 0.0),
            dabs: 0,
            live_preview: false,
            preview_dirty: Rect::empty(),
        }
    }

    /// Prépare un trait sur un calque non borné : aucune limite de document.
    pub fn new_unbounded(
        settings: BrushSettings,
        color: Rgba8,
        selection: Option<Arc<TileGrid>>,
    ) -> Self {
        let mut stroke = Self::new(u32::MAX, u32::MAX, settings, color, selection);
        stroke.unbounded = true;
        stroke
    }

    /// Active l'aperçu vivant de la touche courante pendant le trait.
    ///
    /// À fort zoom, les échantillons du pointeur avancent de moins que
    /// l'espacement entre touches : sans aperçu, la frame ne changerait
    /// qu'à chaque nouvelle touche (25 Hz ou moins). L'aperçu dessine la
    /// touche provisoire à la position lissée courante sans modifier
    /// l'accumulation ni le résultat final du trait ; la touche suivante
    /// restaure puis redessine exactement la zone d'aperçu.
    pub fn with_live_preview(mut self, enabled: bool) -> Self {
        self.live_preview = enabled;
        self
    }

    /// Démarre le trait : tamponne la touche initiale et renvoie le rectangle
    /// document sale de cet appel (`Rect::empty()` si rien n'a changé).
    pub fn begin(&mut self, sample: PointerSample, base: &TileGrid, target: &mut TileGrid) -> Rect {
        if self.started {
            return Rect::empty();
        }
        let Some(position) = finite_position(&sample) else {
            return Rect::empty();
        };
        self.started = true;
        self.preview_dirty = Rect::empty();
        self.smoothed = position;
        self.last_dab = position;
        self.last_pressure = normalize_pressure(sample.pressure);
        self.last_tilt = (sample.tilt_x, sample.tilt_y);
        self.stamp_dab(position, self.last_pressure, self.last_tilt, base, target)
    }

    /// Poursuit le trait : lissage, puis touches interpolées à l'espacement
    /// entre la dernière touche et la nouvelle position lissée. Met à jour
    /// `target` à partir de `base` et renvoie l'union des rectangles sales de
    /// cet appel.
    pub fn update(
        &mut self,
        sample: PointerSample,
        base: &TileGrid,
        target: &mut TileGrid,
    ) -> Rect {
        if !self.started {
            return self.begin(sample, base, target);
        }
        let Some(position) = finite_position(&sample) else {
            return Rect::empty();
        };
        let pressure = normalize_pressure(sample.pressure);
        let tilt = (sample.tilt_x, sample.tilt_y);
        self.last_pressure = pressure;
        self.last_tilt = tilt;

        let smoothing = self.settings.smoothing;
        let factor = if smoothing <= 0.0 {
            1.0
        } else {
            (1.0 - smoothing * 0.95).clamp(0.05, 1.0)
        };
        self.smoothed.0 += (position.0 - self.smoothed.0) * factor;
        self.smoothed.1 += (position.1 - self.smoothed.1) * factor;

        let spacing = sanitize_spacing(self.settings.spacing);
        let step = (spacing * self.settings.size).max(MIN_SPACING);
        let mut dirty = Rect::empty();
        if self.live_preview && !self.preview_dirty.is_empty() {
            let restored = self.restore_preview(base, target);
            self.preview_dirty = Rect::empty();
            dirty = dirty.union(&restored);
        }
        loop {
            let delta_x = self.smoothed.0 - self.last_dab.0;
            let delta_y = self.smoothed.1 - self.last_dab.1;
            let distance = (delta_x * delta_x + delta_y * delta_y).sqrt();
            if !distance.is_finite() || distance < step || distance <= 0.0 {
                break;
            }
            let advance = step.min(distance);
            self.last_dab.0 += delta_x / distance * advance;
            self.last_dab.1 += delta_y / distance * advance;
            let dab_position = self.last_dab;
            let dab_dirty = self.stamp_dab(dab_position, pressure, tilt, base, target);
            dirty = dirty.union(&dab_dirty);
        }
        if self.live_preview {
            let delta_x = self.smoothed.0 - self.last_dab.0;
            let delta_y = self.smoothed.1 - self.last_dab.1;
            let distance = (delta_x * delta_x + delta_y * delta_y).sqrt();
            if distance.is_finite() && distance > FINISH_EPSILON {
                let preview = self.stamp_preview(
                    self.smoothed,
                    self.last_pressure,
                    self.last_tilt,
                    base,
                    target,
                );
                if !preview.is_empty() {
                    self.preview_dirty = preview;
                    dirty = dirty.union(&preview);
                }
            }
        }
        dirty
    }

    /// Termine le trait : si la position finale diffère de la dernière touche
    /// de plus de `0.01` px, tamponne une dernière touche à cette position.
    pub fn finish(&mut self, base: &TileGrid, target: &mut TileGrid) -> Rect {
        if !self.started {
            return Rect::empty();
        }
        let mut dirty = Rect::empty();
        if self.live_preview && !self.preview_dirty.is_empty() {
            dirty = dirty.union(&self.restore_preview(base, target));
            self.preview_dirty = Rect::empty();
        }
        let delta_x = self.smoothed.0 - self.last_dab.0;
        let delta_y = self.smoothed.1 - self.last_dab.1;
        let distance = (delta_x * delta_x + delta_y * delta_y).sqrt();
        if distance.is_finite() && distance > FINISH_EPSILON {
            let position = self.smoothed;
            self.last_dab = position;
            let pressure = self.last_pressure;
            let tilt = self.last_tilt;
            let dab_dirty = self.stamp_dab(position, pressure, tilt, base, target);
            dirty = dirty.union(&dab_dirty);
        } else {
            self.last_dab = self.smoothed;
        }
        dirty
    }

    /// Nombre de touches tamponnées (diagnostic et tests).
    pub fn dabs(&self) -> u32 {
        self.dabs
    }

    /// Restaure la zone d'aperçu à l'état committé (base + accumulation).
    fn restore_preview(&self, base: &TileGrid, target: &mut TileGrid) -> Rect {
        let dirty = self.preview_dirty;
        if dirty.is_empty() {
            return Rect::empty();
        }
        let area = if self.unbounded {
            dirty
        } else {
            dirty.intersection(&Rect::from_size(self.width, self.height))
        };
        if area.is_empty() {
            return Rect::empty();
        }
        let erase = self.settings.erase;
        let opacity = self.settings.opacity;
        let blend = self.settings.blend;
        let paint_source = PaintSource::new(self.color);
        let first_column = area.x.div_euclid(TILE_SIZE as i32);
        let last_column = (area.right() - 1).div_euclid(TILE_SIZE as i32);
        let first_row = area.y.div_euclid(TILE_SIZE as i32);
        let last_row = (area.bottom() - 1).div_euclid(TILE_SIZE as i32);
        let mut bounds = DirtyBounds::default();
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::from_signed(column, row);
                let tile_rect = id.rect();
                let sub = area.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                let base_tile = base.tile(id).map(|tile| tile.as_bytes());
                let accum_tile = self.accum.get(&id).map(|tile| tile.as_slice());
                if base_tile.is_none() && accum_tile.is_none() {
                    // Aucun pixel committé dans cette tuile : l'aperçu a pu la
                    // créer, on la retire pour ne pas laisser de tuile vide.
                    if target.tile(id).is_some() {
                        target.remove_tile(id);
                        bounds.include(sub.x, sub.y);
                        bounds.include(sub.right() - 1, sub.bottom() - 1);
                    }
                    continue;
                }
                let Some(tile) = target.tile_mut(id) else {
                    continue;
                };
                let bytes = tile.as_bytes_mut();
                for y in sub.y..sub.bottom() {
                    let local_y = (y - tile_rect.y) as u32;
                    let row_index = (local_y * TILE_SIZE) as usize;
                    let row_offset = row_index * 4;
                    for x in sub.x..sub.right() {
                        let local_x = (x - tile_rect.x) as u32;
                        let index = row_index + local_x as usize;
                        let offset = row_offset + local_x as usize * 4;
                        let accumulated = accum_tile.map_or(0.0, |values| values[index]);
                        let base_pixel = match base_tile {
                            Some(base_bytes) => read_rgba(base_bytes, offset),
                            None => Rgba8::TRANSPARENT,
                        };
                        let alpha_trait = accumulated * opacity;
                        let next_pixel =
                            apply_paint(base_pixel, &paint_source, alpha_trait, erase, blend);
                        let current_pixel = read_rgba(bytes, offset);
                        if next_pixel != current_pixel {
                            bounds.include(x, y);
                            write_rgba(bytes, offset, next_pixel);
                        }
                    }
                }
            }
        }
        let rect = bounds.to_rect();
        if erase {
            target.refresh_content_bounds_in_rect(rect);
        } else {
            target.include_content_bounds(rect);
        }
        rect
    }

    /// Géométrie et paramètres communs d'une touche à une position donnée.
    fn dab_geometry(
        &self,
        position: (f32, f32),
        pressure: f32,
        tilt: (f32, f32),
    ) -> Option<DabGeometry> {
        if !self.unbounded && (self.width == 0 || self.height == 0) {
            return None;
        }
        if !position.0.is_finite() || !position.1.is_finite() {
            return None;
        }
        let hardness = self.settings.hardness;
        let opacity = self.settings.opacity;
        let flow = self.settings.flow;
        let erase = self.settings.erase;
        let blend = self.settings.blend;
        let tilt_sensitivity = self.settings.tilt_sensitivity;
        let color = self.color;
        if opacity <= 0.0 || flow <= 0.0 || (!erase && color.a == 0) {
            return None;
        }
        let pressure_scale = 1.0 - self.settings.pressure_sensitivity
            + self.settings.pressure_sensitivity * pressure;
        let radius = self.settings.size * 0.5 * pressure_scale;
        if !radius.is_finite() || radius <= 0.0 {
            return None;
        }
        let (magnitude, axis) = tilt_axis(tilt.0, tilt.1);
        let stretch = if tilt_sensitivity > 0.0 && magnitude > 0.0 {
            1.0 + magnitude * tilt_sensitivity * 1.5
        } else {
            1.0
        };
        let (axis_x, axis_y) = axis;
        let radius_x = radius * stretch;
        let radius_y = radius;
        let half_x = ((radius_x * axis_x) * (radius_x * axis_x)
            + (radius_y * axis_y) * (radius_y * axis_y))
            .sqrt();
        let half_y = ((radius_x * axis_y) * (radius_x * axis_y)
            + (radius_y * axis_x) * (radius_y * axis_x))
            .sqrt();
        let x0 = clamp_coord((position.0 - half_x - 1.0).floor());
        let y0 = clamp_coord((position.1 - half_y - 1.0).floor());
        let x1 = clamp_coord((position.0 + half_x + 1.0).ceil());
        let y1 = clamp_coord((position.1 + half_y + 1.0).ceil());
        let bounding = Rect::new(x0, y0, x1 - x0, y1 - y0);
        let area = if self.unbounded {
            bounding
        } else {
            bounding.intersection(&Rect::from_size(self.width, self.height))
        };
        if area.is_empty() {
            return None;
        }
        Some(DabGeometry {
            hardness,
            opacity,
            flow,
            erase,
            blend,
            color,
            pressure_scale,
            axis_x,
            axis_y,
            radius_x,
            radius_y,
            area,
        })
    }

    /// Dessine une touche provisoire non accumulée à la position courante.
    fn stamp_preview(
        &self,
        position: (f32, f32),
        pressure: f32,
        tilt: (f32, f32),
        base: &TileGrid,
        target: &mut TileGrid,
    ) -> Rect {
        let Some(geometry) = self.dab_geometry(position, pressure, tilt) else {
            return Rect::empty();
        };
        let DabGeometry {
            hardness,
            opacity,
            flow,
            erase,
            blend,
            color,
            pressure_scale,
            axis_x,
            axis_y,
            radius_x,
            radius_y,
            area,
        } = geometry;
        let selection = self.selection.as_deref();
        let paint_source = PaintSource::new(color);
        let first_column = area.x.div_euclid(TILE_SIZE as i32);
        let last_column = (area.right() - 1).div_euclid(TILE_SIZE as i32);
        let first_row = area.y.div_euclid(TILE_SIZE as i32);
        let last_row = (area.bottom() - 1).div_euclid(TILE_SIZE as i32);
        let mut bounds = DirtyBounds::default();
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::from_signed(column, row);
                let tile_rect = id.rect();
                let sub = area.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                let selection_tile = match selection {
                    Some(mask) => match mask.tile(id) {
                        Some(tile) => Some(tile.as_bytes()),
                        None => continue,
                    },
                    None => None,
                };
                let base_tile = base.tile(id).map(|tile| tile.as_bytes());
                let accum_tile = self.accum.get(&id).map(|tile| tile.as_slice());
                let Some(tile) = target.tile_mut(id) else {
                    continue;
                };
                let bytes = tile.as_bytes_mut();
                for y in sub.y..sub.bottom() {
                    let local_y = (y - tile_rect.y) as u32;
                    let py = y as f32 + 0.5 - position.1;
                    let row_index = (local_y * TILE_SIZE) as usize;
                    let row_offset = row_index * 4;
                    for x in sub.x..sub.right() {
                        let local_x = (x - tile_rect.x) as u32;
                        let index = row_index + local_x as usize;
                        let offset = row_offset + local_x as usize * 4;
                        let selection_coverage = match selection_tile {
                            Some(mask) => {
                                let value = mask[offset];
                                if value == 0 {
                                    continue;
                                }
                                value as f32 * (1.0 / 255.0)
                            }
                            None => 1.0,
                        };
                        let px = x as f32 + 0.5 - position.0;
                        let along = px * axis_x + py * axis_y;
                        let across = -px * axis_y + py * axis_x;
                        let nx = along / radius_x;
                        let ny = across / radius_y;
                        let distance = (nx * nx + ny * ny).sqrt();
                        let coverage = falloff(distance, hardness);
                        if coverage <= 0.0 {
                            continue;
                        }
                        let increment = coverage * selection_coverage * flow * pressure_scale;
                        if increment <= 0.0 {
                            continue;
                        }
                        let previous = accum_tile.map_or(0.0, |values| values[index]);
                        let accumulated = (previous + increment * (1.0 - previous)).clamp(0.0, 1.0);
                        let alpha_trait = accumulated * opacity;
                        if alpha_trait <= 0.0 {
                            continue;
                        }
                        let base_pixel = match base_tile {
                            Some(base_bytes) => read_rgba(base_bytes, offset),
                            None => Rgba8::TRANSPARENT,
                        };
                        let next_pixel =
                            apply_paint(base_pixel, &paint_source, alpha_trait, erase, blend);
                        let current_pixel = read_rgba(bytes, offset);
                        if next_pixel != current_pixel {
                            bounds.include(x, y);
                            write_rgba(bytes, offset, next_pixel);
                        }
                    }
                }
            }
        }
        let rect = bounds.to_rect();
        if erase {
            target.refresh_content_bounds_in_rect(rect);
        } else {
            target.include_content_bounds(rect);
        }
        rect
    }

    fn stamp_dab(
        &mut self,
        position: (f32, f32),
        pressure: f32,
        tilt: (f32, f32),
        base: &TileGrid,
        target: &mut TileGrid,
    ) -> Rect {
        self.dabs = self.dabs.saturating_add(1);
        let Some(geometry) = self.dab_geometry(position, pressure, tilt) else {
            return Rect::empty();
        };
        let DabGeometry {
            hardness,
            opacity,
            flow,
            erase,
            blend,
            color,
            pressure_scale,
            axis_x,
            axis_y,
            radius_x,
            radius_y,
            area,
        } = geometry;
        let selection = self.selection.as_deref();
        let paint_source = PaintSource::new(color);
        let first_column = area.x.div_euclid(TILE_SIZE as i32);
        let last_column = (area.right() - 1).div_euclid(TILE_SIZE as i32);
        let first_row = area.y.div_euclid(TILE_SIZE as i32);
        let last_row = (area.bottom() - 1).div_euclid(TILE_SIZE as i32);
        let mut bounds = DirtyBounds::default();

        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::from_signed(column, row);
                let tile_rect = id.rect();
                let sub = area.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                let selection_tile = match selection {
                    Some(mask) => match mask.tile(id) {
                        Some(tile) => Some(tile.as_bytes()),
                        None => continue,
                    },
                    None => None,
                };
                let base_tile = base.tile(id).map(|tile| tile.as_bytes());
                let in_grid = target.allows_tile(id);
                let unique_tile = in_grid
                    && target
                        .tile(id)
                        .is_some_and(|tile| Arc::strong_count(tile) == 1);
                let old_target = if unique_tile {
                    None
                } else {
                    target.tile(id).cloned()
                };
                let mut direct_bytes = if unique_tile {
                    Some(
                        target
                            .tile_mut(id)
                            .expect("tuile dans la grille")
                            .as_bytes_mut(),
                    )
                } else {
                    None
                };
                let old_bytes = old_target.as_deref().map(|tile| tile.as_bytes());
                let writes = &mut self.writes;
                writes.clear();
                let mut tile_changed = false;
                {
                    let accum_tile = self
                        .accum
                        .entry(id)
                        .or_insert_with(|| vec![0.0f32; TILE_PIXELS]);
                    for y in sub.y..sub.bottom() {
                        let local_y = (y - tile_rect.y) as u32;
                        let py = y as f32 + 0.5 - position.1;
                        let row_index = (local_y * TILE_SIZE) as usize;
                        let row_offset = row_index * 4;
                        for x in sub.x..sub.right() {
                            let local_x = (x - tile_rect.x) as u32;
                            let index = row_index + local_x as usize;
                            let offset = row_offset + local_x as usize * 4;
                            let selection_coverage = match selection_tile {
                                Some(mask) => {
                                    let value = mask[offset];
                                    if value == 0 {
                                        continue;
                                    }
                                    value as f32 * (1.0 / 255.0)
                                }
                                None => 1.0,
                            };
                            let px = x as f32 + 0.5 - position.0;
                            let along = px * axis_x + py * axis_y;
                            let across = -px * axis_y + py * axis_x;
                            let nx = along / radius_x;
                            let ny = across / radius_y;
                            let distance = (nx * nx + ny * ny).sqrt();
                            let coverage = falloff(distance, hardness);
                            if coverage <= 0.0 {
                                continue;
                            }
                            let increment = coverage * selection_coverage * flow * pressure_scale;
                            if increment <= 0.0 {
                                continue;
                            }
                            let previous = accum_tile[index];
                            let accumulated =
                                (previous + increment * (1.0 - previous)).clamp(0.0, 1.0);
                            accum_tile[index] = accumulated;
                            let alpha_trait = accumulated * opacity;
                            if alpha_trait <= 0.0 {
                                continue;
                            }
                            let base_pixel = match base_tile {
                                Some(bytes) => read_rgba(bytes, offset),
                                None => Rgba8::TRANSPARENT,
                            };
                            let next_pixel =
                                apply_paint(base_pixel, &paint_source, alpha_trait, erase, blend);
                            let current_pixel = if let Some(bytes) = direct_bytes.as_deref() {
                                read_rgba(bytes, offset)
                            } else if let Some(bytes) = old_bytes {
                                read_rgba(bytes, offset)
                            } else {
                                Rgba8::TRANSPARENT
                            };
                            if next_pixel != current_pixel {
                                bounds.include(x, y);
                                tile_changed = true;
                                if let Some(bytes) = direct_bytes.as_deref_mut() {
                                    write_rgba(bytes, offset, next_pixel);
                                } else {
                                    writes.push((local_x, local_y, next_pixel));
                                }
                            }
                        }
                    }
                }
                if !unique_tile && tile_changed {
                    drop(old_target);
                    if let Some(tile) = target.tile_mut(id) {
                        let bytes = tile.as_bytes_mut();
                        for &(local_x, local_y, pixel) in writes.iter() {
                            let offset = ((local_y * TILE_SIZE + local_x) as usize) * 4;
                            write_rgba(bytes, offset, pixel);
                        }
                    }
                }
            }
        }
        let rect = bounds.to_rect();
        if erase {
            target.refresh_content_bounds_in_rect(rect);
        } else {
            target.include_content_bounds(rect);
        }
        rect
    }
}

/// Couverture radiale pour une distance normalisée `d` (`1` au bord du rayon).
fn falloff(distance: f32, hardness: f32) -> f32 {
    if !distance.is_finite() {
        return 0.0;
    }
    if distance <= hardness {
        return 1.0;
    }
    if distance >= 1.0 {
        return 0.0;
    }
    let span = 1.0 - hardness;
    if span <= 1.0e-6 {
        return 0.0;
    }
    let t = ((distance - hardness) / span).clamp(0.0, 1.0);
    let smooth = t * t * (3.0 - 2.0 * t);
    1.0 - smooth
}

/// Invariants de couleur précalculés une fois par touche.
#[derive(Clone, Copy)]
struct PaintSource {
    color: Rgba8,
    alpha_unit: f32,
    linear: [f32; 3],
    opaque: LinRgba,
}

impl PaintSource {
    fn new(color: Rgba8) -> Self {
        let linear = [
            srgb_u8_to_linear(color.r),
            srgb_u8_to_linear(color.g),
            srgb_u8_to_linear(color.b),
        ];
        let opaque = Rgba8::new(color.r, color.g, color.b, 255).to_linear_premultiplied();
        Self {
            color,
            alpha_unit: color.a as f32 / 255.0,
            linear,
            opaque,
        }
    }
}

/// Applique l'effet d'une touche (peinture ou gomme) à un pixel de base.
fn apply_paint(
    base: Rgba8,
    source: &PaintSource,
    alpha_trait: f32,
    erase: bool,
    blend: BlendMode,
) -> Rgba8 {
    if alpha_trait <= 0.0 {
        base
    } else if erase {
        erase_pixel(base, alpha_trait)
    } else {
        paint_pixel(base, source, alpha_trait, blend)
    }
}

/// Compose la peinture sur un pixel de base avec le mode demandé.
fn paint_pixel(base: Rgba8, source: &PaintSource, alpha_trait: f32, mode: BlendMode) -> Rgba8 {
    let alpha_trait = alpha_trait.clamp(0.0, 1.0);
    if alpha_trait <= 0.0 || source.color.a == 0 {
        return base;
    }
    let source_alpha = source.alpha_unit * alpha_trait;
    if source_alpha <= 0.0 {
        return base;
    }
    if base.a == 0 {
        let alpha = (source_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        if alpha == 0 {
            return Rgba8::TRANSPARENT;
        }
        return Rgba8::new(source.color.r, source.color.g, source.color.b, alpha);
    }
    if source_alpha >= 1.0 {
        if mode == BlendMode::Normal {
            return Rgba8::new(source.color.r, source.color.g, source.color.b, 255);
        }
        return Rgba8::from_linear_premultiplied(composite(
            base.to_linear_premultiplied(),
            source.opaque,
            mode,
        ));
    }
    if mode == BlendMode::Normal && base.a == 255 {
        let inverse = 1.0 - source_alpha;
        let linear = source.linear;
        let mix = |backdrop: u8, source_linear: f32| -> u8 {
            linear_to_srgb_u8(srgb_u8_to_linear(backdrop) * inverse + source_linear * source_alpha)
        };
        return Rgba8::new(
            mix(base.r, linear[0]),
            mix(base.g, linear[1]),
            mix(base.b, linear[2]),
            255,
        );
    }
    let source = LinRgba {
        r: source.linear[0] * source_alpha,
        g: source.linear[1] * source_alpha,
        b: source.linear[2] * source_alpha,
        a: source_alpha,
    };
    let backdrop = base.to_linear_premultiplied();
    Rgba8::from_linear_premultiplied(composite(backdrop, source, mode))
}

/// Gomme : réduit l'alpha de base sans changer sa teinte.
fn erase_pixel(base: Rgba8, alpha_trait: f32) -> Rgba8 {
    if base.a == 0 {
        return base;
    }
    let keep = (1.0 - alpha_trait.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let alpha = (base.a as f32 * keep).round().clamp(0.0, 255.0) as u8;
    if alpha == 0 {
        Rgba8::TRANSPARENT
    } else {
        Rgba8::new(base.r, base.g, base.b, alpha)
    }
}

/// Normalise la pression : `<= 0` ou non finie → `1`, sinon bornée `[0.05, 1]`.
fn normalize_pressure(raw: f32) -> f32 {
    if !raw.is_finite() || raw <= 0.0 {
        1.0
    } else {
        raw.clamp(0.05, 1.0)
    }
}

/// Axe et magnitude d'inclinaison : magnitude bornée `[0, 1]`, direction unitaire.
fn tilt_axis(tilt_x: f32, tilt_y: f32) -> (f32, (f32, f32)) {
    let tilt_x = if tilt_x.is_finite() { tilt_x } else { 0.0 };
    let tilt_y = if tilt_y.is_finite() { tilt_y } else { 0.0 };
    let scale = tilt_x.abs().max(tilt_y.abs());
    if scale <= 0.0 {
        return (0.0, (1.0, 0.0));
    }
    let nx = tilt_x / scale;
    let ny = tilt_y / scale;
    let length = (nx * nx + ny * ny).sqrt();
    if !length.is_finite() || length <= 0.0 {
        return (0.0, (1.0, 0.0));
    }
    let magnitude = (scale * length).min(1.0);
    (magnitude, (nx / length, ny / length))
}

/// Position d'échantillon finie, bornée en amplitude.
fn finite_position(sample: &PointerSample) -> Option<(f32, f32)> {
    if !sample.x.is_finite() || !sample.y.is_finite() {
        return None;
    }
    Some((
        sample.x.clamp(-COORD_LIMIT, COORD_LIMIT),
        sample.y.clamp(-COORD_LIMIT, COORD_LIMIT),
    ))
}

/// Espacement borné `[0.01, 2]`.
fn sanitize_spacing(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.01, 2.0)
    } else {
        0.08
    }
}

/// Applique les bornes documentées aux réglages du pinceau.
fn sanitize_settings(mut settings: BrushSettings) -> BrushSettings {
    settings.size = if settings.size.is_finite() && settings.size >= 1.0 {
        settings.size
    } else {
        1.0
    };
    settings.hardness = clamp_unit(settings.hardness);
    settings.opacity = clamp_unit(settings.opacity);
    settings.flow = clamp_unit(settings.flow);
    settings.spacing = sanitize_spacing(settings.spacing);
    settings.pressure_sensitivity = clamp_unit(settings.pressure_sensitivity);
    settings.smoothing = clamp_unit(settings.smoothing);
    settings.tilt_sensitivity = clamp_unit(settings.tilt_sensitivity);
    settings
}

/// Accumulateur de boîte englobante des pixels réellement modifiés.
#[derive(Default)]
struct DirtyBounds {
    min_x: i32,
    min_y: i32,
    max_x: i32,
    max_y: i32,
    any: bool,
}

impl DirtyBounds {
    fn include(&mut self, x: i32, y: i32) {
        if self.any {
            self.min_x = self.min_x.min(x);
            self.min_y = self.min_y.min(y);
            self.max_x = self.max_x.max(x);
            self.max_y = self.max_y.max(y);
        } else {
            self.min_x = x;
            self.min_y = y;
            self.max_x = x;
            self.max_y = y;
            self.any = true;
        }
    }

    fn to_rect(&self) -> Rect {
        if !self.any {
            Rect::empty()
        } else {
            Rect::new(
                self.min_x,
                self.min_y,
                self.max_x - self.min_x + 1,
                self.max_y - self.min_y + 1,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::blend_pixel;

    fn sample(x: f32, y: f32) -> PointerSample {
        PointerSample {
            x,
            y,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        }
    }

    fn solid_settings(size: f32, hardness: f32) -> BrushSettings {
        BrushSettings {
            size,
            hardness,
            opacity: 1.0,
            flow: 1.0,
            spacing: 0.08,
            pressure_sensitivity: 0.0,
            smoothing: 0.0,
            tilt_sensitivity: 0.0,
            blend: BlendMode::Normal,
            erase: false,
        }
    }

    fn paint_stroke(
        width: u32,
        height: u32,
        settings: BrushSettings,
        color: Rgba8,
        points: &[PointerSample],
    ) -> (TileGrid, TileGrid, PaintStroke) {
        let base = TileGrid::new(width, height);
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(width, height, settings, color, None);
        if let Some(first) = points.first() {
            stroke.begin(*first, &base, &mut target);
            for point in &points[1..] {
                stroke.update(*point, &base, &mut target);
            }
            stroke.finish(&base, &mut target);
        }
        (base, target, stroke)
    }

    #[test]
    fn reglages_par_defaut() {
        let settings = BrushSettings::default();
        assert_eq!(settings.size, 40.0);
        assert_eq!(settings.hardness, 0.7);
        assert_eq!(settings.opacity, 1.0);
        assert_eq!(settings.flow, 0.8);
        assert_eq!(settings.spacing, 0.08);
        assert_eq!(settings.pressure_sensitivity, 0.6);
        assert_eq!(settings.smoothing, 0.2);
        assert_eq!(settings.tilt_sensitivity, 0.5);
        assert_eq!(settings.blend, BlendMode::Normal);
        assert!(!settings.erase);
    }

    #[test]
    fn touche_unique_et_durete() {
        let base = TileGrid::new(64, 64);
        let color = Rgba8::rgb(255, 0, 0);
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(64, 64, solid_settings(20.0, 0.7), color, None);
        let dirty = stroke.begin(sample(32.0, 32.0), &base, &mut target);
        assert!(!dirty.is_empty());
        assert_eq!(stroke.dabs(), 1);
        assert_eq!(target.get(32, 32), color);
        let edge = target.get(40, 32);
        assert!(edge.a > 0 && edge.a < 255, "bord doux attendu : {edge:?}");
        assert_eq!(target.get(43, 32), Rgba8::TRANSPARENT);
        // Hors du rayon : transparent.
        assert_eq!(target.get(0, 0), Rgba8::TRANSPARENT);

        // Dureté 1 : bord net, aucune couverture partielle.
        let mut sharp = base.clone();
        let mut stroke = PaintStroke::new(64, 64, solid_settings(20.0, 1.0), color, None);
        stroke.begin(sample(32.0, 32.0), &base, &mut sharp);
        assert_eq!(sharp.get(40, 32), color);
        assert_eq!(sharp.get(42, 32), Rgba8::TRANSPARENT);
        for y in 0..64 {
            for x in 0..64 {
                let alpha = sharp.get(x, y).a;
                assert!(
                    alpha == 0 || alpha == 255,
                    "alpha partiel en {x},{y} : {alpha}"
                );
            }
        }

        // Dureté 0 : dégradé doux du centre jusqu'au bord.
        let mut soft = base.clone();
        let mut stroke = PaintStroke::new(64, 64, solid_settings(20.0, 0.0), color, None);
        stroke.begin(sample(32.5, 32.5), &base, &mut soft);
        let center = soft.get(32, 32);
        let middle = soft.get(37, 32);
        let outer = soft.get(40, 32);
        assert_eq!(center.a, 255);
        assert!(middle.a > outer.a);
        assert!(outer.a > 0 && outer.a < middle.a);
        assert_eq!(soft.get(43, 32), Rgba8::TRANSPARENT);
    }

    #[test]
    fn espacement_continu_et_densite() {
        let settings = solid_settings(8.0, 1.0);
        let points = [sample(10.0, 50.0), sample(190.0, 50.0)];
        let (_, target, _) = paint_stroke(256, 64, settings.clone(), Rgba8::rgb(1, 2, 3), &points);
        for x in 10..=190 {
            let pixel = target.get(x, 50);
            assert!(pixel.a > 0, "trou dans le trait en x={x}");
        }
        assert_eq!(target.get(250, 50), Rgba8::TRANSPARENT);

        let mut fine = settings.clone();
        fine.spacing = 0.1;
        let (_, _, stroke_fine) = paint_stroke(
            256,
            64,
            fine,
            Rgba8::rgb(1, 2, 3),
            &[sample(10.0, 50.0), sample(190.0, 50.0)],
        );
        let mut coarse = settings;
        coarse.spacing = 0.5;
        let (_, _, stroke_coarse) = paint_stroke(
            256,
            64,
            coarse,
            Rgba8::rgb(1, 2, 3),
            &[sample(10.0, 50.0), sample(190.0, 50.0)],
        );
        assert!(stroke_fine.dabs() > stroke_coarse.dabs());
        assert!(stroke_coarse.dabs() > 2);
    }

    #[test]
    fn opacite_plafonnee_et_flow_accumule() {
        let base = TileGrid::new(64, 64);
        let color = Rgba8::rgb(10, 20, 30);
        let mut capped = solid_settings(20.0, 0.7);
        capped.opacity = 0.5;
        capped.flow = 1.0;
        capped.spacing = 0.05;
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(64, 64, capped, color, None);
        stroke.begin(sample(32.0, 32.0), &base, &mut target);
        for step in 1..=12 {
            let x = 32.0
                + if step % 2 == 0 {
                    step as f32
                } else {
                    -(step as f32) * 0.25
                };
            stroke.update(sample(x, 32.0), &base, &mut target);
        }
        stroke.finish(&base, &mut target);
        let center = target.get(32, 32);
        assert!(stroke.dabs() > 3);
        assert_eq!(center.a, 128, "opacité plafonnée attendue : {center:?}");
        assert_eq!((center.r, center.g, center.b), (10, 20, 30));

        // Flow < 1 : les touches successives s'accumulent sans dépasser l'opacité.
        let mut flowing = solid_settings(20.0, 0.7);
        flowing.opacity = 1.0;
        flowing.flow = 0.5;
        flowing.spacing = 0.5;
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(64, 64, flowing, color, None);
        stroke.begin(sample(32.0, 32.0), &base, &mut target);
        let first = target.get(32, 32);
        assert_eq!(first.a, 128);
        stroke.update(sample(33.0, 32.0), &base, &mut target);
        assert_eq!(
            target.get(32, 32),
            first,
            "moins d'un pas : pas de nouvelle touche"
        );
        stroke.finish(&base, &mut target);
        let second = target.get(32, 32);
        assert_eq!(stroke.dabs(), 2);
        // a = 0.5 puis 0.5 + 0.5·0.5 = 0.75 → alpha ≈ 191.
        assert!((190..=192).contains(&second.a), "{second:?}");
        assert!(second.a > first.a && second.a < 255);
    }

    #[test]
    fn pression_reduit_taille_et_intensite() {
        let base = TileGrid::new(64, 64);
        let color = Rgba8::rgb(200, 50, 80);
        let mut settings = solid_settings(20.0, 0.5);
        settings.opacity = 1.0;
        settings.flow = 0.5;
        settings.pressure_sensitivity = 1.0;

        let mut high = base.clone();
        let mut high_stroke = PaintStroke::new(64, 64, settings.clone(), color, None);
        high_stroke.begin(sample(32.0, 32.0), &base, &mut high);
        let mut low = base.clone();
        let mut low_sample = sample(32.0, 32.0);
        low_sample.pressure = 0.2;
        let mut low_stroke = PaintStroke::new(64, 64, settings, color, None);
        low_stroke.begin(low_sample, &base, &mut low);

        assert!(low.get(32, 32).a < high.get(32, 32).a);
        assert_eq!(high.get(32, 32).a, 128);
        // À 4,5 px du centre : couvert par la pression forte, hors rayon à faible pression.
        assert_eq!(high.get(36, 32).a, 128);
        assert_eq!(low.get(36, 32).a, 0);

        // Pression absente (<= 0 ou non finie) : traitée comme 1.
        let mut fallback = base.clone();
        let mut fallback_sample = sample(32.0, 32.0);
        fallback_sample.pressure = 0.0;
        let mut stroke = PaintStroke::new(64, 64, solid_settings(20.0, 0.7), color, None);
        stroke.begin(fallback_sample, &base, &mut fallback);
        let mut one = base.clone();
        let mut stroke_one = PaintStroke::new(64, 64, solid_settings(20.0, 0.7), color, None);
        stroke_one.begin(sample(32.0, 32.0), &base, &mut one);
        assert_eq!(fallback, one);
        let mut nan_sample = sample(32.0, 32.0);
        nan_sample.pressure = f32::NAN;
        let mut target = base.clone();
        let mut stroke_nan = PaintStroke::new(64, 64, solid_settings(20.0, 0.7), color, None);
        stroke_nan.begin(nan_sample, &base, &mut target);
        assert_eq!(target, one);
    }

    #[test]
    fn inclinaison_allonge_selon_l_axe() {
        let base = TileGrid::new(64, 64);
        let color = Rgba8::rgb(0, 255, 0);
        let mut settings = solid_settings(10.0, 1.0);
        settings.tilt_sensitivity = 1.0;

        let mut horizontal = base.clone();
        let mut sample_x = sample(32.0, 32.0);
        sample_x.tilt_x = 1.0;
        let mut stroke = PaintStroke::new(64, 64, settings.clone(), color, None);
        stroke.begin(sample_x, &base, &mut horizontal);
        // Allongé sur x : peint loin horizontalement, pas verticalement.
        assert_eq!(horizontal.get(40, 32).a, 255);
        assert_eq!(horizontal.get(32, 40).a, 0);
        assert_eq!(horizontal.get(32, 38).a, 0);

        let mut vertical = base.clone();
        let mut sample_y = sample(32.0, 32.0);
        sample_y.tilt_y = 1.0;
        let mut stroke = PaintStroke::new(64, 64, settings, color, None);
        stroke.begin(sample_y, &base, &mut vertical);
        assert_eq!(vertical.get(32, 40).a, 255);
        assert_eq!(vertical.get(40, 32).a, 0);

        // Sans sensibilité à l'inclinaison : touche ronde symétrique.
        let mut round = base.clone();
        let mut stroke = PaintStroke::new(64, 64, solid_settings(10.0, 1.0), color, None);
        let mut tilted = sample(32.0, 32.0);
        tilted.tilt_x = 1.0;
        stroke.begin(tilted, &base, &mut round);
        assert_eq!(round.get(40, 32).a, 0);
        assert_eq!(round.get(32, 40).a, 0);
    }

    #[test]
    fn selection_limite_la_peinture() {
        let base = TileGrid::new(64, 64);
        let color = Rgba8::rgb(0, 0, 255);
        let selection = Arc::new(TileGrid::from_fn(64, 64, |x, _| {
            if x < 32 {
                Rgba8::new(255, 0, 0, 255)
            } else {
                Rgba8::TRANSPARENT
            }
        }));
        let mut target = base.clone();
        let mut stroke =
            PaintStroke::new(64, 64, solid_settings(20.0, 1.0), color, Some(selection));
        let dirty = stroke.begin(sample(32.0, 32.0), &base, &mut target);
        assert!(!dirty.is_empty());
        assert_eq!(target.get(28, 32), color);
        assert_eq!(target.get(31, 32), color);
        assert_eq!(target.get(32, 32), Rgba8::TRANSPARENT);
        assert_eq!(target.get(36, 32), Rgba8::TRANSPARENT);
        assert!(dirty.right() <= 32);

        // Couverture partielle du masque : multiplie le dépôt.
        let half = Arc::new(TileGrid::from_fn(64, 64, |_, _| Rgba8::new(128, 0, 0, 255)));
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(64, 64, solid_settings(20.0, 1.0), color, Some(half));
        stroke.begin(sample(32.0, 32.0), &base, &mut target);
        let center = target.get(32, 32);
        assert!((127..=129).contains(&center.a), "{center:?}");
    }

    #[test]
    fn fusion_produit_et_normal() {
        let base = TileGrid::from_fn(16, 16, |_, _| Rgba8::rgb(200, 120, 50));
        let brush = Rgba8::rgb(100, 200, 180);
        let mut settings = solid_settings(20.0, 1.0);
        settings.blend = BlendMode::Multiply;
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(16, 16, settings, brush, None);
        stroke.begin(sample(8.0, 8.0), &base, &mut target);
        let expected = Rgba8::from_linear_premultiplied(composite(
            base.get(8, 8).to_linear_premultiplied(),
            brush.to_linear_premultiplied(),
            BlendMode::Multiply,
        ));
        assert_eq!(target.get(8, 8), expected);
        assert_ne!(target.get(8, 8), brush);

        // Normal sur fond transparent : la couleur du pinceau avec son alpha.
        let transparent = TileGrid::new(16, 16);
        let mut normal = solid_settings(20.0, 1.0);
        normal.opacity = 0.5;
        let mut target = transparent.clone();
        let mut stroke = PaintStroke::new(16, 16, normal, brush, None);
        stroke.begin(sample(8.0, 8.0), &transparent, &mut target);
        assert_eq!(target.get(8, 8), Rgba8::new(100, 200, 180, 128));

        // Chemin Normal sur fond opaque : cohérent avec raster::blend_pixel.
        let mut normal = solid_settings(20.0, 1.0);
        let alpha = 128.0f32 * (1.0 / 255.0);
        normal.opacity = alpha;
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(16, 16, normal, brush, None);
        stroke.begin(sample(8.0, 8.0), &base, &mut target);
        let expected = blend_pixel(base.get(8, 8), Rgba8::new(100, 200, 180, 128));
        assert_eq!(target.get(8, 8), expected);
    }

    #[test]
    fn gomme_reduit_alpha_et_preserve_teinte() {
        let color = Rgba8::new(20, 200, 100, 200);
        let base = TileGrid::from_fn(64, 64, |_, _| color);
        let mut settings = solid_settings(20.0, 0.5);
        settings.erase = true;
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(64, 64, settings, Rgba8::WHITE, None);
        stroke.begin(sample(32.0, 32.0), &base, &mut target);
        assert_eq!(target.get(32, 32), Rgba8::TRANSPARENT);
        let partial = target.get(38, 32);
        assert!(partial.a > 0 && partial.a < color.a, "{partial:?}");
        assert_eq!((partial.r, partial.g, partial.b), (20, 200, 100));
        assert_eq!(target.get(0, 0), color);

        // Gomme partielle : alpha réduit proportionnellement, teinte intacte.
        let mut settings = solid_settings(20.0, 1.0);
        settings.erase = true;
        settings.opacity = 0.5;
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(64, 64, settings, Rgba8::WHITE, None);
        stroke.begin(sample(32.0, 32.0), &base, &mut target);
        assert_eq!(target.get(32, 32), Rgba8::new(20, 200, 100, 100));
    }

    #[test]
    fn gomme_non_bornee_reduit_les_bornes_du_calque() {
        let mut base = TileGrid::new_unbounded();
        for y in 20..28 {
            for x in 20..36 {
                base.set(x, y, Rgba8::rgb(80, 160, 240));
            }
        }
        assert_eq!(base.content_rect(), Rect::new(20, 20, 16, 8));

        let mut settings = solid_settings(16.0, 1.0);
        settings.erase = true;
        settings.spacing = 0.1;
        let mut target = base.clone();
        let mut stroke =
            PaintStroke::new_unbounded(settings, Rgba8::TRANSPARENT, None).with_live_preview(true);
        // Gomme le bord gauche sur toute la hauteur : le cadre se réduit.
        stroke.begin(sample(20.5, 24.0), &base, &mut target);
        let live_bounds = target.content_rect();
        assert!(live_bounds.x > 20, "{live_bounds:?}");
        assert_eq!(live_bounds.bottom(), 28);
        stroke.finish(&base, &mut target);
        let final_bounds = target.content_rect();
        assert!(final_bounds.x > 20, "{final_bounds:?}");
        assert!(final_bounds.width < 16);

        // Une gomme plus large que le calque vide entièrement ses bornes.
        let mut settings = solid_settings(64.0, 1.0);
        settings.erase = true;
        let mut empty_target = base.clone();
        let mut eraser = PaintStroke::new_unbounded(settings, Rgba8::TRANSPARENT, None);
        eraser.begin(sample(28.0, 24.0), &base, &mut empty_target);
        eraser.finish(&base, &mut empty_target);
        assert!(empty_target.content_rect().is_empty());
    }

    #[test]
    fn base_immuable_et_copie_sur_ecriture() {
        let base = TileGrid::from_fn(64, 64, |x, y| {
            if (x + y) % 7 == 0 {
                Rgba8::rgb(9, 18, 27)
            } else {
                Rgba8::TRANSPARENT
            }
        });
        let snapshot = base.clone();
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(
            64,
            64,
            solid_settings(16.0, 0.7),
            Rgba8::rgb(250, 10, 10),
            None,
        );
        stroke.begin(sample(32.0, 32.0), &base, &mut target);
        stroke.update(sample(40.0, 32.0), &base, &mut target);
        stroke.finish(&base, &mut target);
        assert_eq!(base, snapshot);
        assert_ne!(target, base);
        // La grille de base ne partage aucune tuile modifiée avec la sortie.
        assert!(base.diff_bytes(&base) == 0);
        assert!(target.diff_bytes(&base) > 0);
    }

    #[test]
    fn finish_tamponne_la_position_finale() {
        let base = TileGrid::new(64, 64);
        let mut target = base.clone();
        let mut settings = solid_settings(4.0, 1.0);
        settings.spacing = 2.0; // pas = 8 px
        let mut stroke = PaintStroke::new(64, 64, settings, Rgba8::rgb(1, 2, 3), None);
        stroke.begin(sample(10.0, 10.0), &base, &mut target);
        stroke.update(sample(40.0, 10.0), &base, &mut target);
        // Dernières touches à 18, 26, 34 : le point final (40) n'est pas encore couvert.
        let before = stroke.dabs();
        assert_eq!(before, 4);
        assert_eq!(target.get(40, 10), Rgba8::TRANSPARENT);
        let rect = stroke.finish(&base, &mut target);
        assert!(!rect.is_empty());
        assert_eq!(stroke.dabs(), before + 1);
        assert!(target.get(40, 10).a > 0);
        assert!(rect.contains(40, 10));
        // Deuxième finition : rien de plus à tamponner.
        assert!(stroke.finish(&base, &mut target).is_empty());
        assert_eq!(stroke.dabs(), before + 1);
        // Finition sans début : aucun effet.
        let mut fresh = PaintStroke::new(64, 64, BrushSettings::default(), Rgba8::WHITE, None);
        assert!(fresh.finish(&base, &mut target).is_empty());
    }

    #[test]
    fn stabilisation_attenue_et_sans_lissage() {
        let base = TileGrid::new(160, 40);
        let color = Rgba8::rgb(255, 0, 0);
        // (base vide : les traits ne touchent que des pixels transparents)
        let mut smooth = solid_settings(4.0, 1.0);
        smooth.spacing = 0.25; // pas = 1 px
        smooth.smoothing = 0.8; // facteur = 0.24
        let mut target_smooth = base.clone();
        let mut stroke_smooth = PaintStroke::new(160, 40, smooth, color, None);
        stroke_smooth.begin(sample(10.0, 20.0), &base, &mut target_smooth);
        stroke_smooth.update(sample(110.0, 20.0), &base, &mut target_smooth);
        // Position lissée = 10 + 100·0.24 = 34, très loin des 110 bruts.
        let mut max_smooth = 0;
        for x in 0..160 {
            if target_smooth.get(x, 20).a > 0 {
                max_smooth = max_smooth.max(x);
            }
        }
        assert!(
            max_smooth > 20 && max_smooth < 45,
            "max lissé = {max_smooth}"
        );

        let mut direct = solid_settings(4.0, 1.0);
        direct.spacing = 0.25;
        direct.smoothing = 0.0;
        let mut target_direct = base.clone();
        let mut stroke_direct = PaintStroke::new(160, 40, direct, color, None);
        stroke_direct.begin(sample(10.0, 20.0), &base, &mut target_direct);
        stroke_direct.update(sample(110.0, 20.0), &base, &mut target_direct);
        let mut max_direct = 0;
        for x in 0..160 {
            if target_direct.get(x, 20).a > 0 {
                max_direct = max_direct.max(x);
            }
        }
        assert!(
            max_direct > 100 && max_direct <= 114,
            "max direct = {max_direct}"
        );
        assert!(max_direct > max_smooth + 50);
    }

    #[test]
    fn bornes_document_vide_et_coordonnees_invalides() {
        let base = TileGrid::new(0, 0);
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(0, 0, BrushSettings::default(), Rgba8::WHITE, None);
        assert!(stroke
            .begin(sample(0.0, 0.0), &base, &mut target)
            .is_empty());
        assert!(stroke
            .update(sample(10.0, 10.0), &base, &mut target)
            .is_empty());
        assert!(stroke.finish(&base, &mut target).is_empty());
        assert_eq!(target, base);

        let base = TileGrid::new(64, 64);
        let mut target = base.clone();
        let mut settings = solid_settings(10.0, 0.7);
        settings.smoothing = 0.3;
        let mut stroke = PaintStroke::new(64, 64, settings.clone(), Rgba8::WHITE, None);
        assert!(stroke
            .begin(sample(-1000.0, -1000.0), &base, &mut target)
            .is_empty());
        assert!(stroke
            .update(sample(-995.0, -1000.0), &base, &mut target)
            .is_empty());
        assert!(stroke.finish(&base, &mut target).is_empty());
        assert_eq!(target, base);

        let mut stroke = PaintStroke::new(64, 64, settings.clone(), Rgba8::WHITE, None);
        assert!(stroke
            .begin(sample(1.0e9, 1.0e9), &base, &mut target)
            .is_empty());
        assert!(stroke
            .update(sample(f32::NAN, 0.0), &base, &mut target)
            .is_empty());
        assert!(stroke.finish(&base, &mut target).is_empty());
        assert_eq!(target, base);

        // Échantillon non fini au départ : aucun démarrage, aucune panique.
        let mut stroke = PaintStroke::new(64, 64, settings, Rgba8::WHITE, None);
        assert!(stroke
            .begin(sample(f32::INFINITY, 0.0), &base, &mut target)
            .is_empty());
        assert_eq!(stroke.dabs(), 0);
        assert_eq!(target, base);
    }

    #[test]
    fn determinisme_deux_traits_identiques() {
        let settings = BrushSettings {
            size: 18.0,
            hardness: 0.35,
            opacity: 0.75,
            flow: 0.45,
            spacing: 0.2,
            pressure_sensitivity: 0.8,
            smoothing: 0.4,
            tilt_sensitivity: 0.7,
            blend: BlendMode::Multiply,
            erase: false,
        };
        let points: Vec<PointerSample> = (0..40)
            .map(|index| {
                let t = index as f32 / 39.0;
                PointerSample {
                    x: 20.0 + t * 180.0,
                    y: 80.0 + (t * 6.0).sin() * 25.0,
                    pressure: 0.2 + 0.8 * t,
                    tilt_x: 0.5 * t,
                    tilt_y: -0.3 * (1.0 - t),
                }
            })
            .collect();
        let base = TileGrid::from_fn(220, 140, |x, y| {
            if (x / 8 + y / 8) % 2 == 0 {
                Rgba8::rgb(180, 180, 180)
            } else {
                Rgba8::TRANSPARENT
            }
        });
        let run = || {
            let mut target = base.clone();
            let mut stroke =
                PaintStroke::new(220, 140, settings.clone(), Rgba8::rgb(20, 90, 200), None);
            let mut dirty = stroke.begin(points[0], &base, &mut target);
            for point in &points[1..] {
                dirty = dirty.union(&stroke.update(*point, &base, &mut target));
            }
            dirty = dirty.union(&stroke.finish(&base, &mut target));
            (target, stroke.dabs(), dirty)
        };
        let (first, dabs_first, dirty_first) = run();
        let (second, dabs_second, dirty_second) = run();
        assert_eq!(first, second);
        assert_eq!(dabs_first, dabs_second);
        assert_eq!(dirty_first, dirty_second);
        assert!(dabs_first > 10);
        assert!(!first.is_empty());
    }

    #[test]
    fn trait_long_sur_2048_reste_borne_aux_touches() {
        let base = TileGrid::new(2048, 2048);
        let mut target = base.clone();
        let settings = BrushSettings {
            size: 30.0,
            spacing: 0.2,
            smoothing: 0.0,
            hardness: 0.5,
            ..BrushSettings::default()
        };
        let mut stroke = PaintStroke::new(2048, 2048, settings, Rgba8::rgb(10, 20, 30), None);
        let mut dirty = stroke.begin(sample(100.0, 100.0), &base, &mut target);
        for index in 1..=200 {
            let t = index as f32 / 200.0;
            let x = 100.0 + t * 1800.0;
            let y = 100.0 + (t * 6.0).sin() * 200.0 + t * 800.0;
            let point = PointerSample {
                x,
                y,
                pressure: 0.4 + 0.6 * t,
                tilt_x: 0.2,
                tilt_y: 0.1,
            };
            dirty = dirty.union(&stroke.update(point, &base, &mut target));
        }
        dirty = dirty.union(&stroke.finish(&base, &mut target));
        assert!(!target.is_empty());
        assert!(stroke.dabs() > 100);
        assert!(dirty.x >= 0 && dirty.y >= 0);
        assert!(dirty.right() <= 2048 && dirty.bottom() <= 2048);
        assert!(target.get(100, 100).a > 0);
        assert_eq!(base.tile_count(), 0);
    }

    #[test]
    fn apercu_vivant_rend_les_micro_deplacements_sans_changer_le_final() {
        let settings = BrushSettings {
            size: 40.0,
            hardness: 0.7,
            opacity: 1.0,
            flow: 0.8,
            spacing: 0.08,
            pressure_sensitivity: 0.0,
            smoothing: 0.2,
            tilt_sensitivity: 0.0,
            blend: BlendMode::Normal,
            erase: false,
        };
        let color = Rgba8::rgb(30, 90, 200);
        let base = TileGrid::from_fn(80, 80, |x, y| {
            if x > 50 && y > 50 {
                Rgba8::rgb(120, 120, 120)
            } else {
                Rgba8::TRANSPARENT
            }
        });

        // Micro-déplacement inférieur à l'espacement : sans aperçu, aucune
        // touche n'est tamponnée et le retour est vide ; avec aperçu, la zone
        // courante est peinte et signalée sale.
        let tiny = [
            sample(20.0, 20.0),
            sample(20.1, 20.1),
            sample(20.2, 20.2),
            sample(20.3, 20.3),
        ];
        let mut target_plain = base.clone();
        let mut plain = PaintStroke::new(80, 80, settings.clone(), color, None);
        plain.begin(tiny[0], &base, &mut target_plain);
        let mut dirty_plain = Rect::empty();
        for point in &tiny[1..] {
            dirty_plain = dirty_plain.union(&plain.update(*point, &base, &mut target_plain));
        }
        assert!(dirty_plain.is_empty());
        assert_eq!(plain.dabs(), 1);

        let mut target_preview = base.clone();
        let mut preview =
            PaintStroke::new(80, 80, settings.clone(), color, None).with_live_preview(true);
        preview.begin(tiny[0], &base, &mut target_preview);
        let mut dirty_preview = Rect::empty();
        for point in &tiny[1..] {
            dirty_preview =
                dirty_preview.union(&preview.update(*point, &base, &mut target_preview));
        }
        assert!(!dirty_preview.is_empty());
        assert_eq!(preview.dabs(), 1);
        // Un pixel sur le trajet lissé courant est bien visible en aperçu.
        assert!(target_preview.get(20, 20).a > 0);

        // Sur un chemin lent complet, l'aperçu ne change ni le résultat final
        // ni le nombre de touches committées.
        let mut points = Vec::new();
        for index in 0..160 {
            let t = index as f32;
            points.push(PointerSample {
                x: 18.0 + t * 0.12,
                y: 22.0 + t * 0.07,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            });
        }
        let run = |live: bool| {
            let mut target = base.clone();
            let mut stroke =
                PaintStroke::new(80, 80, settings.clone(), color, None).with_live_preview(live);
            let mut dirty = stroke.begin(points[0], &base, &mut target);
            for point in &points[1..] {
                dirty = dirty.union(&stroke.update(*point, &base, &mut target));
            }
            dirty = dirty.union(&stroke.finish(&base, &mut target));
            (target, stroke.dabs(), dirty)
        };
        let (final_plain, dabs_plain, _) = run(false);
        let (final_preview, dabs_preview, dirty_preview_final) = run(true);
        assert_eq!(final_plain, final_preview);
        assert_eq!(dabs_plain, dabs_preview);
        assert_eq!(final_plain.tile_count(), final_preview.tile_count());
        assert!(!dirty_preview_final.is_empty());
    }

    #[test]
    fn apercu_vivant_gomme_et_selection_restaurent_la_base() {
        let settings = BrushSettings {
            erase: true,
            size: 30.0,
            hardness: 0.8,
            opacity: 1.0,
            flow: 1.0,
            spacing: 0.2,
            pressure_sensitivity: 0.0,
            smoothing: 0.0,
            tilt_sensitivity: 0.0,
            blend: BlendMode::Normal,
        };
        let base = TileGrid::from_fn(64, 64, |_, _| Rgba8::rgb(200, 40, 20));
        let points = [sample(16.0, 16.0), sample(16.2, 16.0), sample(16.4, 16.0)];
        let mut target = base.clone();
        let mut stroke = PaintStroke::new(64, 64, settings.clone(), Rgba8::TRANSPARENT, None)
            .with_live_preview(true);
        let mut dirty = stroke.begin(points[0], &base, &mut target);
        for point in &points[1..] {
            dirty = dirty.union(&stroke.update(*point, &base, &mut target));
        }
        assert!(!dirty.is_empty());
        assert!(target.get(16, 16).a < base.get(16, 16).a);
        // Annulation de l'aperçu courant avant la fin : le finish committé
        // redonne exactement le résultat sans aperçu.
        let mut target_plain = base.clone();
        let mut plain = PaintStroke::new(64, 64, settings, Rgba8::TRANSPARENT, None);
        let mut dirty_plain = plain.begin(points[0], &base, &mut target_plain);
        for point in &points[1..] {
            dirty_plain = dirty_plain.union(&plain.update(*point, &base, &mut target_plain));
        }
        let finish = stroke.finish(&base, &mut target);
        let finish_plain = plain.finish(&base, &mut target_plain);
        assert_eq!(target, target_plain);
        assert_eq!(stroke.dabs(), plain.dabs());
        assert!(!finish.is_empty() || !finish_plain.is_empty());
    }
}
