//! Outils de retouche classiques M8 (sans ML, sans aléa).
//!
//! Un trait ([`RetouchStroke`]) répartit une suite de touches (« dabs ») le
//! long du chemin lissé du pointeur selon l'espacement demandé, exactement
//! comme le pinceau de [`crate::paint`]. Chaque touche dépose une couverture
//! radiale dans une grille d'accumulation interne au trait ; les opérations
//! photométriques locales (esquive, brûlage, saturation, netteté, flou,
//! clonage, réparation) recalculent ensuite le pixel de sortie à partir de la
//! grille de base immuable et de la couverture accumulée. Les opérations
//! géométriques et de traînée (étalement, déformation) lisent également la
//! base immuable (ou un instantané de la sortie pour l'étalement) et bornent
//! leurs coordonnées au canevas.
//!
//! Sémantique documentée par outil :
//!
//! - **Esquive / brûlage** : exposition linéaire locale (`±2·exposure·C·m(Y)`
//!   EV, soit ±2 EV au maximum) sur les canaux RVB, avec les masques tonaux
//!   linéaires `(1−Y)²`, `4Y(1−Y)`, `Y²` ; couverture de trait par maximum.
//! - **Saturation** : étirement du chroma linéaire `Y + (1 + s)·(x − Y)`
//!   autour de la luminance linéaire, pondéré par la couverture et
//!   `strength` ; la teinte et la luminance sont conservées avant écrêtage.
//! - **Netteté / adoucissement** : flou gaussien local (`σ = clamp(size/12,
//!   0.6, 4)`) calculé dans la base immuable ; la netteté applique un détail
//!   borné par les min/max locaux 3×3, l'adoucissement remplace vers le flou.
//! - **Étalement** : tampon porté prémultiplié persistant entre les touches ;
//!   `finger` initialise/mélange avec la couleur d'avant-plan, sinon prélève
//!   le calque courant par échantillonnage bilinéaire.
//! - **Déformation** : champ de déplacement accumulé en mémoire pendant le
//!   trait (aucune écriture intermédiaire), puis appliqué une seule fois en
//!   fin de geste par mapping inverse à point fixe et échantillonnage
//!   bilinéaire prémultiplié (hors bornes = transparent).
//! - **Clonage** : copie depuis un décalage stable choisi au début du trait
//!   (à droite par défaut, ou à gauche si le bord droit manque, distance
//!   `max(8, round(size))` pixels), en lisant la base immuable ; la couverture
//!   du trait est la couverture maximale par pixel et le mélange prémultiplié
//!   met à jour couleur et alpha.
//! - **Réparation** : recherche déterministe parmi 16 décalages candidats
//!   (`8` directions × `2` distances) celui dont l'anneau entourant la touche
//!   minimise la somme des différences quadratiques RVB ; les pixels source
//!   transparents retombent sur la couleur moyenne de l'anneau opaque. Alpha
//!   de destination préservé.
//!
//! Les brosses sans mémoire (esquive, brûlage, netteté, adoucissement,
//! saturation) et le clonage utilisent une couverture par **maximum** par
//! pixel sur le trait : un trait qui repasse sur lui-même n'accumule pas un
//! effet dépendant de la vitesse. Toutes les opérations sont déterministes :
//! aucune horloge, aucun générateur aléatoire.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::color::{linear_to_srgb_u8, srgb_u8_to_linear, LinRgba, Rgba8};
use crate::geom::Rect;
use crate::paint::PointerSample;
use crate::tile::{TileGrid, TileId, TILE_PIXELS, TILE_SIZE};

/// Nombre d'itérations du mapping inverse de la déformation.
const WARP_ITERATIONS: usize = 2;

/// Borne des coordonnées manipulées (évite tout débordement entier).
const COORD_LIMIT: f32 = 1.0e7;

/// Distance minimale entre deux touches, en pixels.
const MIN_SPACING: f32 = 0.5;

/// Écart minimal pour tamponner une dernière touche à la fin du trait.
const FINISH_EPSILON: f32 = 0.01;

/// Cosinus/sinus de 22,5° (pas angulaire des anneaux à 16 directions).
const COS_22_5: f32 = 0.923_879_5;
/// Sinus de 22,5°.
const SIN_22_5: f32 = 0.382_683_43;
/// Sinus/cosinus de 45°.
const DIAG: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Seize directions unitaires fixes pour l'anneau de réparation.
const RING_DIRS: [(f32, f32); 16] = [
    (1.0, 0.0),
    (COS_22_5, SIN_22_5),
    (DIAG, DIAG),
    (SIN_22_5, COS_22_5),
    (0.0, 1.0),
    (-SIN_22_5, COS_22_5),
    (-DIAG, DIAG),
    (-COS_22_5, SIN_22_5),
    (-1.0, 0.0),
    (-COS_22_5, -SIN_22_5),
    (-DIAG, -DIAG),
    (-SIN_22_5, -COS_22_5),
    (0.0, -1.0),
    (SIN_22_5, -COS_22_5),
    (DIAG, -DIAG),
    (COS_22_5, -SIN_22_5),
];

/// Huit directions unitaires fixes pour les candidats de patch.
const PATCH_DIRS: [(f32, f32); 8] = [
    (1.0, 0.0),
    (DIAG, DIAG),
    (0.0, 1.0),
    (-DIAG, DIAG),
    (-1.0, 0.0),
    (-DIAG, -DIAG),
    (0.0, -1.0),
    (DIAG, -DIAG),
];

/// Outil de retouche classique.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RetouchKind {
    /// Clonage depuis un décalage stable.
    Clone,
    /// Réparation par patch voisin minimisant la différence quadratique.
    Repair,
    /// Étalement / prélèvement de couleur le long du trait.
    Smudge,
    /// Esquive (augmente l'exposition locale).
    Dodge,
    /// Brûlage (diminue l'exposition locale).
    Burn,
    /// Netteté locale par renforcement du voisinage 3×3.
    Sharpen,
    /// Adoucissement local par moyenne 3×3.
    Soften,
    /// Augmentation locale de la saturation (vibrance positive).
    Saturate,
    /// Déformation géométrique locale.
    Warp,
}

/// Réglages d'un outil de retouche.
#[derive(Clone, Debug, PartialEq)]
pub struct RetouchSettings {
    /// Outil appliqué par le trait.
    pub kind: RetouchKind,
    /// Diamètre de la touche en pixels du document (borné à `>= 1`).
    pub size: f32,
    /// Dureté `[0, 1]` : `1` = bord plein, `0` = dégradé doux jusqu'au bord.
    pub hardness: f32,
    /// Intensité générique `[0, 1]` (netteté, adoucissement, saturation,
    /// étalement, déformation). `0` désactive ces outils.
    pub strength: f32,
    /// Exposition locale `[0, 1]` pour l'esquive et le brûlage.
    pub exposure: f32,
    /// Intervalle de luminance ciblé : `"Tons moyens"`, `"Ombres"` ou
    /// `"Hautes lumières"` (libellé inconnu → tons moyens).
    pub range: String,
    /// Stabilisation `[0, 1]` (lissage exponentiel de la position).
    pub smoothing: f32,
    /// Fraction de la taille entre deux touches, bornée `[0.01, 2]`.
    pub spacing: f32,
    /// Influence de la pression `[0, 1]` sur la taille et le dépôt.
    pub pressure_sensitivity: f32,
    /// Option « doigt » de l'étalement : ajoute une légère moyenne locale.
    pub finger: bool,
    /// Clone aligné sur le décalage source entre les traits.
    pub aligned: bool,
    /// Échantillonner tous les calques visibles pour le clone/la réparation.
    pub sample_all: bool,
    /// Mode de réparation : `"Objet"`, `"Réparation"` ou `"Correcteur"`.
    pub repair_mode: String,
    /// Mode de déformation : `"Pousser"`, `"Tirer"`, `"Contracter"`,
    /// `"Expanser"` ou `"Tourner"` (libellé inconnu → pousser).
    pub warp_mode: String,
}

impl Default for RetouchSettings {
    fn default() -> Self {
        Self {
            kind: RetouchKind::Clone,
            size: 40.0,
            hardness: 0.7,
            strength: 0.5,
            exposure: 0.5,
            range: "Tons moyens".to_string(),
            smoothing: 0.2,
            spacing: 0.10,
            pressure_sensitivity: 0.6,
            finger: false,
            aligned: true,
            sample_all: false,
            repair_mode: "Réparation".to_string(),
            warp_mode: "Pousser".to_string(),
        }
    }
}

/// Intervalle de luminance ciblé par l'esquive et le brûlage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToneRange {
    Shadows,
    Midtones,
    Highlights,
}

/// Mode de déformation locale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WarpMode {
    Push,
    Pull,
    Contract,
    Expand,
    Turn,
}

/// Plan de remplissage d'une touche de réparation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RepairPlan {
    offset: Option<(i32, i32)>,
    fallback: Option<[u8; 3]>,
}

/// Paramètres immuables d'une touche (copiés pour éviter les emprunts).
#[derive(Clone, Copy, Debug)]
struct DabParams {
    strength: f32,
    radius: f32,
    pressure_scale: f32,
    delta: (f32, f32),
    warp_mode: WarpMode,
}

/// Champ de déplacement en mémoire pour l'outil de déformation.
///
/// Les cellules sont indexées par tuile 256² comme le calque, mais stockent
/// un vecteur `[dx, dy]` par pixel ; une tuile absente vaut déplacement nul.
#[derive(Clone, Debug, Default)]
struct WarpField {
    tiles: BTreeMap<TileId, Vec<[f32; 2]>>,
}

impl WarpField {
    fn add(&mut self, id: TileId, local_x: u32, local_y: u32, dx: f32, dy: f32) {
        let tile = self
            .tiles
            .entry(id)
            .or_insert_with(|| vec![[0.0f32; 2]; TILE_PIXELS]);
        let index = (local_y * TILE_SIZE + local_x) as usize;
        let cell = &mut tile[index];
        cell[0] = (cell[0] + dx).clamp(-COORD_LIMIT, COORD_LIMIT);
        cell[1] = (cell[1] + dy).clamp(-COORD_LIMIT, COORD_LIMIT);
    }

    fn get(&self, x: i32, y: i32) -> [f32; 2] {
        if x < 0 || y < 0 {
            return [0.0, 0.0];
        }
        let id = TileId::of_pixel(x as u32, y as u32);
        let Some(tile) = self.tiles.get(&id) else {
            return [0.0, 0.0];
        };
        let index = ((y as u32 % TILE_SIZE) * TILE_SIZE + (x as u32 % TILE_SIZE)) as usize;
        tile[index]
    }

    /// Interpolation bilinéaire du champ aux coordonnées continues (centres
    /// de pixels à `x + 0.5`), hors champ → déplacement nul.
    fn sample(&self, coord_x: f32, coord_y: f32) -> [f32; 2] {
        if !coord_x.is_finite() || !coord_y.is_finite() {
            return [0.0, 0.0];
        }
        let sx = coord_x - 0.5;
        let sy = coord_y - 0.5;
        let x0 = sx.floor() as i32;
        let y0 = sy.floor() as i32;
        let x1 = x0.saturating_add(1);
        let y1 = y0.saturating_add(1);
        let fx = (sx - x0 as f32).clamp(0.0, 1.0);
        let fy = (sy - y0 as f32).clamp(0.0, 1.0);
        let p00 = self.get(x0, y0);
        let p10 = self.get(x1, y0);
        let p01 = self.get(x0, y1);
        let p11 = self.get(x1, y1);
        let mix = |a: f32, b: f32, c: f32, d: f32| -> f32 {
            let top = a + (b - a) * fx;
            let bottom = c + (d - c) * fx;
            top + (bottom - top) * fy
        };
        [
            mix(p00[0], p10[0], p01[0], p11[0]),
            mix(p00[1], p10[1], p01[1], p11[1]),
        ]
    }

    fn max_norm(&self) -> f32 {
        let mut max = 0.0f32;
        for tile in self.tiles.values() {
            for cell in tile {
                let norm = (cell[0] * cell[0] + cell[1] * cell[1]).sqrt();
                if norm.is_finite() && norm > max {
                    max = norm;
                }
            }
        }
        max
    }

    fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }
}

/// État d'un trait de retouche (une instance par geste).
#[derive(Clone, Debug)]
pub struct RetouchStroke {
    width: u32,
    height: u32,
    settings: RetouchSettings,
    color: Rgba8,
    selection: Option<Arc<TileGrid>>,
    accum: BTreeMap<TileId, Vec<f32>>,
    smudge_buffer: Option<LinRgba>,
    warp_field: WarpField,
    warp_bounds: Option<Rect>,
    started: bool,
    smoothed: (f32, f32),
    last_dab: (f32, f32),
    last_pressure: f32,
    clone_offset: Option<(i32, i32)>,
    dabs: u32,
}

impl RetouchStroke {
    /// Prépare un trait de retouche.
    ///
    /// `selection` est un masque optionnel dont le canal `r` (`0..255`) limite
    /// les modifications (`0` = interdit, couverture proportionnelle). Les
    /// réglages sont bornés aux domaines documentés ; l'accumulation du trait
    /// reste interne à l'instance. `color` est la couleur d'avant-plan,
    /// utilisée par l'estompe lorsque `finger = true`.
    pub fn new(
        width: u32,
        height: u32,
        settings: RetouchSettings,
        color: Rgba8,
        selection: Option<Arc<TileGrid>>,
    ) -> Self {
        let settings = sanitize_settings(settings);
        Self {
            width,
            height,
            settings,
            color,
            selection,
            accum: BTreeMap::new(),
            smudge_buffer: None,
            warp_field: WarpField::default(),
            warp_bounds: None,
            started: false,
            smoothed: (0.0, 0.0),
            last_dab: (0.0, 0.0),
            last_pressure: 1.0,
            clone_offset: None,
            dabs: 0,
        }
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
        self.smoothed = position;
        self.last_dab = position;
        self.last_pressure = normalize_pressure(sample.pressure);
        if self.settings.kind == RetouchKind::Clone {
            self.clone_offset = Some(compute_clone_offset(
                self.width,
                self.height,
                self.settings.size,
                position,
            ));
        }
        let pressure = self.last_pressure;
        self.stamp_dab(position, (0.0, 0.0), pressure, base, target)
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
        self.last_pressure = pressure;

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
        loop {
            let delta_x = self.smoothed.0 - self.last_dab.0;
            let delta_y = self.smoothed.1 - self.last_dab.1;
            let distance = (delta_x * delta_x + delta_y * delta_y).sqrt();
            if !distance.is_finite() || distance < step || distance <= 0.0 {
                break;
            }
            let advance = step.min(distance);
            let previous = self.last_dab;
            self.last_dab.0 += delta_x / distance * advance;
            self.last_dab.1 += delta_y / distance * advance;
            let dab_position = self.last_dab;
            let dab_delta = (dab_position.0 - previous.0, dab_position.1 - previous.1);
            let dab_dirty = self.stamp_dab(dab_position, dab_delta, pressure, base, target);
            dirty = dirty.union(&dab_dirty);
        }
        dirty
    }

    /// Termine le trait : si la position finale diffère de la dernière touche
    /// de plus de `0.01` px, tamponne une dernière touche à cette position.
    /// Pour la déformation, applique une seule fois le champ accumulé au
    /// calque cible.
    pub fn finish(&mut self, base: &TileGrid, target: &mut TileGrid) -> Rect {
        if !self.started {
            return Rect::empty();
        }
        let delta_x = self.smoothed.0 - self.last_dab.0;
        let delta_y = self.smoothed.1 - self.last_dab.1;
        let distance = (delta_x * delta_x + delta_y * delta_y).sqrt();
        let mut dirty = Rect::empty();
        if distance.is_finite() && distance > FINISH_EPSILON {
            let position = self.smoothed;
            self.last_dab = position;
            let pressure = self.last_pressure;
            let dab_dirty = self.stamp_dab(position, (delta_x, delta_y), pressure, base, target);
            dirty = dirty.union(&dab_dirty);
        } else {
            self.last_dab = self.smoothed;
        }
        if self.settings.kind == RetouchKind::Warp {
            let warp_dirty = self.apply_warp_field(base, target);
            dirty = dirty.union(&warp_dirty);
        }
        dirty
    }

    /// Nombre de touches tamponnées (diagnostic et tests).
    pub fn dabs(&self) -> u32 {
        self.dabs
    }

    fn stamp_dab(
        &mut self,
        position: (f32, f32),
        delta: (f32, f32),
        pressure: f32,
        base: &TileGrid,
        target: &mut TileGrid,
    ) -> Rect {
        self.dabs = self.dabs.saturating_add(1);
        if self.width == 0 || self.height == 0 {
            return Rect::empty();
        }
        if !position.0.is_finite() || !position.1.is_finite() {
            return Rect::empty();
        }

        // Copie des réglages pour libérer l'emprunt mutable de l'accumulateur.
        let kind = self.settings.kind;
        let hardness = self.settings.hardness;
        let strength = self.settings.strength;
        let exposure = self.settings.exposure;
        let pressure_sensitivity = self.settings.pressure_sensitivity;
        let finger = self.settings.finger;
        let range = parse_range(&self.settings.range);
        let warp_mode = parse_warp_mode(&self.settings.warp_mode);
        let width = self.width;
        let height = self.height;
        let selection = self.selection.clone();

        let pressure_scale = 1.0 - pressure_sensitivity + pressure_sensitivity * pressure;
        let radius = self.settings.size * 0.5 * pressure_scale;
        if !radius.is_finite() || radius <= 0.0 {
            return Rect::empty();
        }

        let uses_strength = matches!(
            kind,
            RetouchKind::Saturate
                | RetouchKind::Sharpen
                | RetouchKind::Soften
                | RetouchKind::Smudge
                | RetouchKind::Warp
        );
        if uses_strength && strength <= 0.0 {
            return Rect::empty();
        }
        if matches!(kind, RetouchKind::Dodge | RetouchKind::Burn) && exposure <= 0.0 {
            return Rect::empty();
        }

        let params = DabParams {
            strength,
            radius,
            pressure_scale,
            delta,
            warp_mode,
        };
        if kind == RetouchKind::Warp {
            self.accumulate_warp(position, &params, width, height);
            return Rect::empty();
        }

        let clone_offset = match kind {
            RetouchKind::Clone => self.clone_offset.unwrap_or_else(|| {
                compute_clone_offset(width, height, self.settings.size, position)
            }),
            _ => (0, 0),
        };
        let repair = if kind == RetouchKind::Repair {
            build_repair_plan(width, height, base, position, radius)
        } else {
            RepairPlan {
                offset: None,
                fallback: None,
            }
        };

        let half = radius;
        let x0 = clamp_coord((position.0 - half - 1.0).floor());
        let y0 = clamp_coord((position.1 - half - 1.0).floor());
        let x1 = clamp_coord((position.0 + half + 1.0).ceil());
        let y1 = clamp_coord((position.1 + half + 1.0).ceil());
        let bounding = Rect::new(x0, y0, x1 - x0, y1 - y0);
        let canvas = Rect::from_size(width, height);
        let area = bounding.intersection(&canvas);
        if area.is_empty() {
            return Rect::empty();
        }

        let blur_kernel = if matches!(kind, RetouchKind::Sharpen | RetouchKind::Soften) {
            Some(gaussian_kernel(clamp_blur_sigma(self.settings.size)))
        } else {
            None
        };

        // Pour l'étalement, lire la couleur courante au centre de la touche et
        // faire évoluer le tampon porté avant de déposer la touche.
        let smudge_carried = if kind == RetouchKind::Smudge {
            let sampled = sample_grid_linear(target, position.0, position.1, true);
            let kappa = if finger { 0.25 } else { 0.5 } * strength;
            let initial = match self.smudge_buffer {
                Some(buffer) => buffer,
                None => {
                    if finger {
                        self.color.to_linear_premultiplied()
                    } else {
                        sampled
                    }
                }
            };
            let updated = initial.lerp(sampled, kappa.clamp(0.0, 1.0));
            self.smudge_buffer = Some(updated);
            Some(updated)
        } else {
            None
        };

        let first_column = area.x as u32 / TILE_SIZE;
        let last_column = (area.right() - 1) as u32 / TILE_SIZE;
        let first_row = area.y as u32 / TILE_SIZE;
        let last_row = (area.bottom() - 1) as u32 / TILE_SIZE;
        let mut bounds = DirtyBounds::default();

        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::new(column, row);
                let tile_rect = id.rect();
                let sub = area.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                let selection_tile = match &selection {
                    Some(mask) => match mask.tile(id) {
                        Some(tile) => Some(tile.clone()),
                        None => continue,
                    },
                    None => None,
                };
                let base_tile = base.tile(id);
                let old_target = target.tile(id).cloned();
                let mut writes: Vec<(u32, u32, Rgba8)> = Vec::new();
                {
                    let accum_tile = self
                        .accum
                        .entry(id)
                        .or_insert_with(|| vec![0.0f32; TILE_PIXELS]);
                    for y in sub.y..sub.bottom() {
                        let local_y = (y - tile_rect.y) as u32;
                        let py = y as f32 + 0.5 - position.1;
                        let row_index = (local_y * TILE_SIZE) as usize;
                        for x in sub.x..sub.right() {
                            let local_x = (x - tile_rect.x) as u32;
                            let px = x as f32 + 0.5 - position.0;
                            let nx = px / radius;
                            let ny = py / radius;
                            let distance = (nx * nx + ny * ny).sqrt();
                            let coverage = falloff(distance, hardness);
                            if coverage <= 0.0 {
                                continue;
                            }
                            let selection_coverage = match &selection_tile {
                                Some(mask) => {
                                    let value = mask.get(local_x, local_y).r;
                                    if value == 0 {
                                        continue;
                                    }
                                    value as f32 * (1.0 / 255.0)
                                }
                                None => 1.0,
                            };
                            let candidate = (coverage * pressure_scale).clamp(0.0, 1.0);
                            if candidate <= 0.0 {
                                continue;
                            }
                            let index = row_index + local_x as usize;
                            let previous = accum_tile[index];
                            let accumulated = if candidate > previous {
                                accum_tile[index] = candidate;
                                candidate
                            } else {
                                previous
                            };
                            // Couverture maximale du trait (pas d'accumulation
                            // multiple liée à la vitesse), multipliée par la
                            // sélection active.
                            let effective = (accumulated * selection_coverage).clamp(0.0, 1.0);

                            let base_pixel = match base_tile {
                                Some(tile) => tile.get(local_x, local_y),
                                None => Rgba8::TRANSPARENT,
                            };
                            let current_pixel = match &old_target {
                                Some(tile) => tile.get(local_x, local_y),
                                None => Rgba8::TRANSPARENT,
                            };
                            let next_pixel = match kind {
                                RetouchKind::Dodge | RetouchKind::Burn => {
                                    let gate = range_weight(range, base_pixel);
                                    let ev = (2.0 * exposure * effective * gate).clamp(0.0, 2.0);
                                    exposure_pixel(base_pixel, ev, kind == RetouchKind::Dodge)
                                }
                                RetouchKind::Saturate => {
                                    let t = (effective * strength).clamp(0.0, 1.0);
                                    saturate_pixel(base_pixel, t)
                                }
                                RetouchKind::Sharpen => {
                                    let t = (effective * strength).clamp(0.0, 1.0);
                                    match blur_kernel.as_deref() {
                                        Some(kernel) => {
                                            sharpen_pixel(base, (x, y), base_pixel, t, kernel)
                                        }
                                        None => base_pixel,
                                    }
                                }
                                RetouchKind::Soften => {
                                    let t = (effective * strength).clamp(0.0, 1.0);
                                    match blur_kernel.as_deref() {
                                        Some(kernel) => {
                                            soften_pixel(base, (x, y), base_pixel, t, kernel)
                                        }
                                        None => base_pixel,
                                    }
                                }
                                RetouchKind::Clone => {
                                    clone_pixel(base, base_pixel, (x, y), clone_offset, effective)
                                }
                                RetouchKind::Repair => {
                                    repair_pixel(base, base_pixel, (x, y), repair, effective)
                                }
                                RetouchKind::Smudge => match smudge_carried {
                                    Some(carried) => smudge_pixel(
                                        current_pixel,
                                        carried,
                                        &params,
                                        coverage,
                                        selection_coverage,
                                    ),
                                    None => current_pixel,
                                },
                                RetouchKind::Warp => base_pixel,
                            };
                            if next_pixel != current_pixel {
                                writes.push((local_x, local_y, next_pixel));
                                bounds.include(x, y);
                            }
                        }
                    }
                }
                if !writes.is_empty() {
                    if let Some(tile) = target.tile_mut(id) {
                        for (local_x, local_y, pixel) in writes {
                            tile.set(local_x, local_y, pixel);
                        }
                    }
                }
            }
        }
        bounds.to_rect()
    }

    /// Accumule la contribution d'une touche au champ de déplacement du trait.
    fn accumulate_warp(
        &mut self,
        position: (f32, f32),
        params: &DabParams,
        width: u32,
        height: u32,
    ) {
        if params.strength <= 0.0 || params.radius <= 0.0 {
            return;
        }
        let half = params.radius;
        let x0 = clamp_coord((position.0 - half - 1.0).floor());
        let y0 = clamp_coord((position.1 - half - 1.0).floor());
        let x1 = clamp_coord((position.0 + half + 1.0).ceil());
        let y1 = clamp_coord((position.1 + half + 1.0).ceil());
        let bounding = Rect::new(x0, y0, x1 - x0, y1 - y0);
        let canvas = Rect::from_size(width, height);
        let area = bounding.intersection(&canvas);
        if area.is_empty() {
            return;
        }
        let first_column = area.x as u32 / TILE_SIZE;
        let last_column = (area.right() - 1) as u32 / TILE_SIZE;
        let first_row = area.y as u32 / TILE_SIZE;
        let last_row = (area.bottom() - 1) as u32 / TILE_SIZE;
        let mut changed = false;
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::new(column, row);
                let tile_rect = id.rect();
                let sub = area.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                for y in sub.y..sub.bottom() {
                    let local_y = (y - tile_rect.y) as u32;
                    let py = y as f32 + 0.5 - position.1;
                    for x in sub.x..sub.right() {
                        let local_x = (x - tile_rect.x) as u32;
                        let px = x as f32 + 0.5 - position.0;
                        let distance = (px * px + py * py).sqrt() / params.radius;
                        if !distance.is_finite() || distance >= 1.0 {
                            continue;
                        }
                        let soft = 1.0 - smoothstep(0.0, 1.0, distance);
                        let weight = soft * soft;
                        let wp = (params.strength * weight).clamp(0.0, 1.0);
                        if wp <= 0.0 {
                            continue;
                        }
                        let (dx, dy) = match params.warp_mode {
                            WarpMode::Push => (params.delta.0 * wp, params.delta.1 * wp),
                            WarpMode::Pull => (-params.delta.0 * wp, -params.delta.1 * wp),
                            WarpMode::Contract => (-px * 0.5 * wp, -py * 0.5 * wp),
                            WarpMode::Expand => (px * 0.5 * wp, py * 0.5 * wp),
                            WarpMode::Turn => {
                                let angle = if params.delta.0.abs() > 1.0e-3 {
                                    params.delta.0.signum() * std::f32::consts::FRAC_PI_2 * wp
                                } else {
                                    std::f32::consts::FRAC_PI_2 * wp
                                };
                                let (sin, cos) = angle.sin_cos();
                                let rotated_x = px * cos - py * sin;
                                let rotated_y = px * sin + py * cos;
                                (rotated_x - px, rotated_y - py)
                            }
                        };
                        if !dx.is_finite() || !dy.is_finite() || (dx == 0.0 && dy == 0.0) {
                            continue;
                        }
                        self.warp_field.add(id, local_x, local_y, dx, dy);
                        changed = true;
                        min_x = min_x.min(x);
                        max_x = max_x.max(x);
                        min_y = min_y.min(y);
                        max_y = max_y.max(y);
                    }
                }
            }
        }
        if changed {
            let rect = Rect::new(min_x, min_y, max_x - min_x + 1, max_y - min_y + 1);
            self.warp_bounds = Some(match self.warp_bounds {
                Some(previous) => previous.union(&rect),
                None => rect,
            });
        }
    }

    /// Applique le champ de déplacement accumulé au calque cible à partir de
    /// la base immuable (mapping inverse à point fixe, échantillonnage
    /// bilinéaire prémultiplié).
    fn apply_warp_field(&mut self, base: &TileGrid, target: &mut TileGrid) -> Rect {
        let Some(footprint) = self.warp_bounds else {
            return Rect::empty();
        };
        if self.warp_field.is_empty() {
            return Rect::empty();
        }
        let max_norm = self.warp_field.max_norm();
        if !max_norm.is_finite() || max_norm <= 0.0 {
            self.warp_field = WarpField::default();
            self.warp_bounds = None;
            return Rect::empty();
        }
        let pad = max_norm.ceil().clamp(0.0, COORD_LIMIT) as i32;
        let expanded = Rect::new(
            footprint.x.saturating_sub(pad),
            footprint.y.saturating_sub(pad),
            footprint.width.saturating_add(pad.saturating_mul(2)),
            footprint.height.saturating_add(pad.saturating_mul(2)),
        );
        let canvas = Rect::from_size(self.width, self.height);
        let area = expanded.intersection(&canvas);
        if area.is_empty() {
            self.warp_field = WarpField::default();
            self.warp_bounds = None;
            return Rect::empty();
        }
        let selection = self.selection.clone();
        let first_column = area.x as u32 / TILE_SIZE;
        let last_column = (area.right() - 1) as u32 / TILE_SIZE;
        let first_row = area.y as u32 / TILE_SIZE;
        let last_row = (area.bottom() - 1) as u32 / TILE_SIZE;
        let mut bounds = DirtyBounds::default();
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::new(column, row);
                let tile_rect = id.rect();
                let sub = area.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                let selection_tile = match &selection {
                    Some(mask) => match mask.tile(id) {
                        Some(tile) => Some(tile.clone()),
                        None => continue,
                    },
                    None => None,
                };
                let old_target = target.tile(id).cloned();
                let mut writes: Vec<(u32, u32, Rgba8)> = Vec::new();
                for y in sub.y..sub.bottom() {
                    let local_y = (y - tile_rect.y) as u32;
                    for x in sub.x..sub.right() {
                        let local_x = (x - tile_rect.x) as u32;
                        let selection_coverage = match &selection_tile {
                            Some(mask) => {
                                let value = mask.get(local_x, local_y).r;
                                if value == 0 {
                                    continue;
                                }
                                value as f32 * (1.0 / 255.0)
                            }
                            None => 1.0,
                        };
                        let qx = x as f32 + 0.5;
                        let qy = y as f32 + 0.5;
                        let mut px = qx;
                        let mut py = qy;
                        let mut finite = true;
                        for _ in 0..WARP_ITERATIONS {
                            let displacement = self.warp_field.sample(px, py);
                            px = qx - displacement[0];
                            py = qy - displacement[1];
                            if !px.is_finite() || !py.is_finite() {
                                finite = false;
                                break;
                            }
                        }
                        let base_pixel = base.get(x, y);
                        let sampled_lin = if finite {
                            sample_grid_linear(base, px, py, false)
                        } else {
                            LinRgba::TRANSPARENT
                        };
                        let next_pixel = if selection_coverage >= 1.0 {
                            if finite && (px - qx).abs() <= 1.0e-6 && (py - qy).abs() <= 1.0e-6 {
                                base_pixel
                            } else {
                                Rgba8::from_linear_premultiplied(sampled_lin)
                            }
                        } else {
                            let dst = base_pixel.to_linear_premultiplied();
                            let blended = dst.lerp(sampled_lin, selection_coverage);
                            Rgba8::from_linear_premultiplied(blended)
                        };
                        let current_pixel = match &old_target {
                            Some(tile) => tile.get(local_x, local_y),
                            None => Rgba8::TRANSPARENT,
                        };
                        if next_pixel != current_pixel {
                            writes.push((local_x, local_y, next_pixel));
                            bounds.include(x, y);
                        }
                    }
                }
                if !writes.is_empty() {
                    if let Some(tile) = target.tile_mut(id) {
                        for (local_x, local_y, pixel) in writes {
                            tile.set(local_x, local_y, pixel);
                        }
                    }
                }
            }
        }
        self.warp_field = WarpField::default();
        self.warp_bounds = None;
        bounds.to_rect()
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

/// Rampe cubique douce entre `edge0` et `edge1`.
fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    if edge1 <= edge0 {
        return if value >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Canaux linéaires (sRGB décodé) d'un pixel opaque ou à alpha partiel.
fn linear_rgb(pixel: Rgba8) -> [f32; 3] {
    [
        srgb_u8_to_linear(pixel.r),
        srgb_u8_to_linear(pixel.g),
        srgb_u8_to_linear(pixel.b),
    ]
}

/// Luminance linéaire Rec. 709 d'un pixel.
fn linear_luma(pixel: Rgba8) -> f32 {
    let rgb = linear_rgb(pixel);
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// Poids d'appartenance d'un pixel à l'intervalle de luminance ciblé
/// (masques quadratiques linéaires, évalués sur `Y` avant opération).
fn range_weight(range: ToneRange, pixel: Rgba8) -> f32 {
    if pixel.a == 0 {
        return 0.0;
    }
    let y = linear_luma(pixel).clamp(0.0, 1.0);
    match range {
        ToneRange::Shadows => (1.0 - y) * (1.0 - y),
        ToneRange::Midtones => 4.0 * y * (1.0 - y),
        ToneRange::Highlights => y * y,
    }
    .clamp(0.0, 1.0)
}

/// Esquive ou brûlage : exposition linéaire locale (`±E` EV), alpha préservé.
fn exposure_pixel(pixel: Rgba8, ev: f32, dodge: bool) -> Rgba8 {
    if pixel.a == 0 || !ev.is_finite() || ev <= 0.0 {
        return pixel;
    }
    let ev = ev.clamp(0.0, 2.0);
    let gain = 2.0f32.powf(if dodge { ev } else { -ev });
    let adjust = |value: u8| -> u8 { linear_to_srgb_u8(srgb_u8_to_linear(value) * gain) };
    Rgba8::new(adjust(pixel.r), adjust(pixel.g), adjust(pixel.b), pixel.a)
}

/// Saturation locale : étirement du chroma linéaire autour de `Y`.
fn saturate_pixel(pixel: Rgba8, t: f32) -> Rgba8 {
    if pixel.a == 0 || !t.is_finite() || t <= 0.0 {
        return pixel;
    }
    if pixel.r == pixel.g && pixel.g == pixel.b {
        return pixel;
    }
    let t = t.clamp(0.0, 1.0);
    let rgb = linear_rgb(pixel);
    let y = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    let factor = 1.0 + t;
    let mix = |channel: f32| -> u8 { linear_to_srgb_u8(y + (channel - y) * factor) };
    Rgba8::new(mix(rgb[0]), mix(rgb[1]), mix(rgb[2]), pixel.a)
}

/// Écart-type du flou local pour netteté/adoucissement.
fn clamp_blur_sigma(size: f32) -> f32 {
    (size / 12.0).clamp(0.6, 4.0)
}

/// Noyau gaussien normalisé tronqué à `⌈3σ⌉`.
fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    let sigma = sigma.clamp(0.6, 4.0);
    let radius = (3.0 * sigma).ceil() as i32;
    let mut kernel = Vec::with_capacity((radius * 2 + 1) as usize);
    let mut sum = 0.0f32;
    for offset in -radius..=radius {
        let weight = (-(offset as f32 * offset as f32) / (2.0 * sigma * sigma)).exp();
        kernel.push(weight);
        sum += weight;
    }
    if sum > 0.0 {
        for weight in &mut kernel {
            *weight /= sum;
        }
    }
    kernel
}

/// Flou gaussien séparable linéaire sur la base immuable, bords clampés.
fn gaussian_blur_linear(base: &TileGrid, xy: (i32, i32), kernel: &[f32]) -> [f32; 3] {
    let width = base.width() as i32;
    let height = base.height() as i32;
    if width <= 0 || height <= 0 || kernel.is_empty() {
        return [0.0; 3];
    }
    let radius = (kernel.len() / 2) as i32;
    let mut out = [0.0f32; 3];
    for dy in -radius..=radius {
        let sy = (xy.1 + dy).clamp(0, height - 1);
        let wy = kernel[(dy + radius) as usize];
        if wy <= 0.0 {
            continue;
        }
        for dx in -radius..=radius {
            let sx = (xy.0 + dx).clamp(0, width - 1);
            let weight = wy * kernel[(dx + radius) as usize];
            if weight <= 0.0 {
                continue;
            }
            let pixel = base.get(sx, sy);
            let linear = linear_rgb(pixel);
            out[0] += linear[0] * weight;
            out[1] += linear[1] * weight;
            out[2] += linear[2] * weight;
        }
    }
    out
}

/// Min/max linéaires du voisinage 3×3 (bords clampés) pour borner les halos.
fn local_min_max_linear(base: &TileGrid, xy: (i32, i32), channel: usize) -> (f32, f32) {
    let width = base.width() as i32;
    let height = base.height() as i32;
    let mut min = 1.0f32;
    let mut max = 0.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let sx = (xy.0 + dx).clamp(0, width - 1);
            let sy = (xy.1 + dy).clamp(0, height - 1);
            let value = linear_rgb(base.get(sx, sy))[channel].clamp(0.0, 1.0);
            min = min.min(value);
            max = max.max(value);
        }
    }
    (min, max)
}

/// Netteté : détail gaussien borné par les min/max locaux 3×3.
fn sharpen_pixel(base: &TileGrid, xy: (i32, i32), center: Rgba8, t: f32, kernel: &[f32]) -> Rgba8 {
    if center.a == 0 || !t.is_finite() || t <= 0.0 {
        return center;
    }
    let t = t.clamp(0.0, 1.0);
    let center_lin = linear_rgb(center);
    let blurred = gaussian_blur_linear(base, xy, kernel);
    let mut out = [0u8; 3];
    for channel in 0..3 {
        let (min, max) = local_min_max_linear(base, xy, channel);
        let detail = center_lin[channel] - blurred[channel];
        let value = (center_lin[channel] + t * detail).clamp(min, max);
        out[channel] = linear_to_srgb_u8(value);
    }
    Rgba8::new(out[0], out[1], out[2], center.a)
}

/// Adoucissement : rapproche linéairement le pixel du flou gaussien.
fn soften_pixel(base: &TileGrid, xy: (i32, i32), center: Rgba8, t: f32, kernel: &[f32]) -> Rgba8 {
    if center.a == 0 || !t.is_finite() || t <= 0.0 {
        return center;
    }
    let t = t.clamp(0.0, 1.0);
    let center_lin = linear_rgb(center);
    let blurred = gaussian_blur_linear(base, xy, kernel);
    let mut out = [0u8; 3];
    for channel in 0..3 {
        let value = center_lin[channel] + (blurred[channel] - center_lin[channel]) * t;
        out[channel] = linear_to_srgb_u8(value);
    }
    Rgba8::new(out[0], out[1], out[2], center.a)
}

/// Mélange sRGB de `pixel` vers `target`, alpha de `pixel` préservé.
fn blend_rgb(pixel: Rgba8, target: [f32; 3], t: f32) -> Rgba8 {
    if !t.is_finite() || t <= 0.0 {
        return pixel;
    }
    let t = t.clamp(0.0, 1.0);
    let mix = |value: u8, toward: f32| -> u8 {
        (value as f32 + (toward - value as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Rgba8::new(
        mix(pixel.r, target[0]),
        mix(pixel.g, target[1]),
        mix(pixel.b, target[2]),
        pixel.a,
    )
}

/// Clonage : copie la source au décalage stable en prémultiplié, couleur et
/// alpha mis à jour par la couverture `t`. Une source transparente est ignorée.
fn clone_pixel(base: &TileGrid, pixel: Rgba8, xy: (i32, i32), offset: (i32, i32), t: f32) -> Rgba8 {
    if !t.is_finite() || t <= 0.0 {
        return pixel;
    }
    let source = base.get(xy.0 + offset.0, xy.1 + offset.1);
    if source.a == 0 {
        return pixel;
    }
    let t = t.clamp(0.0, 1.0);
    let dst = pixel.to_linear_premultiplied();
    let src = source.to_linear_premultiplied();
    let blended = LinRgba {
        r: dst.r + (src.r - dst.r) * t,
        g: dst.g + (src.g - dst.g) * t,
        b: dst.b + (src.b - dst.b) * t,
        a: dst.a + (src.a - dst.a) * t,
    };
    Rgba8::from_linear_premultiplied(blended)
}

/// Réparation : copie le patch choisi ou retombe sur la moyenne de l'anneau.
fn repair_pixel(base: &TileGrid, pixel: Rgba8, xy: (i32, i32), plan: RepairPlan, t: f32) -> Rgba8 {
    if pixel.a == 0 || t <= 0.0 {
        return pixel;
    }
    let fill = match plan.offset {
        Some((ox, oy)) => {
            let source = base.get(xy.0 + ox, xy.1 + oy);
            if source.a > 0 {
                Some([source.r as f32, source.g as f32, source.b as f32])
            } else {
                None
            }
        }
        None => None,
    }
    .or_else(|| {
        plan.fallback
            .map(|rgb| [rgb[0] as f32, rgb[1] as f32, rgb[2] as f32])
    });
    match fill {
        Some(rgb) => blend_rgb(pixel, rgb, t),
        None => pixel,
    }
}

/// Échantillonnage bilinéaire linéaire prémultiplié (centres à `x + 0.5`).
///
/// Si `clamp_edges` est vrai, les coordonnées sont bornées au canevas ; sinon
/// toute lecture hors document vaut transparent (utilisé par la déformation).
fn sample_grid_linear(grid: &TileGrid, coord_x: f32, coord_y: f32, clamp_edges: bool) -> LinRgba {
    let width = grid.width();
    let height = grid.height();
    if width == 0 || height == 0 || !coord_x.is_finite() || !coord_y.is_finite() {
        return LinRgba::TRANSPARENT;
    }
    let max_x = width as f32 - 1.0;
    let max_y = height as f32 - 1.0;
    let (sx, sy) = if clamp_edges {
        (
            (coord_x - 0.5).clamp(0.0, max_x),
            (coord_y - 0.5).clamp(0.0, max_y),
        )
    } else {
        (coord_x - 0.5, coord_y - 0.5)
    };
    let x0 = sx.floor() as i32;
    let y0 = sy.floor() as i32;
    let x1 = if clamp_edges {
        x0.saturating_add(1).min(width as i32 - 1)
    } else {
        x0.saturating_add(1)
    };
    let y1 = if clamp_edges {
        y0.saturating_add(1).min(height as i32 - 1)
    } else {
        y0.saturating_add(1)
    };
    let fx = (sx - x0 as f32).clamp(0.0, 1.0);
    let fy = (sy - y0 as f32).clamp(0.0, 1.0);
    let samples = [
        (grid.get(x0, y0), (1.0 - fx) * (1.0 - fy)),
        (grid.get(x1, y0), fx * (1.0 - fy)),
        (grid.get(x0, y1), (1.0 - fx) * fy),
        (grid.get(x1, y1), fx * fy),
    ];
    let mut out = LinRgba::TRANSPARENT;
    for (pixel, weight) in samples {
        if weight <= 0.0 {
            continue;
        }
        let linear = pixel.to_linear_premultiplied();
        out.r += linear.r * weight;
        out.g += linear.g * weight;
        out.b += linear.b * weight;
        out.a += linear.a * weight;
    }
    out
}

/// Étalement : dépose le tampon porté prémultiplié avec la couverture de la
/// touche (la sélection limite la destination).
fn smudge_pixel(
    current: Rgba8,
    carried: LinRgba,
    params: &DabParams,
    coverage: f32,
    selection: f32,
) -> Rgba8 {
    if params.strength <= 0.0 || coverage <= 0.0 || selection <= 0.0 {
        return current;
    }
    let weight = (params.strength * coverage * selection * params.pressure_scale).clamp(0.0, 1.0);
    if weight <= 0.0 {
        return current;
    }
    let dst = current.to_linear_premultiplied();
    Rgba8::from_linear_premultiplied(dst.lerp(carried, weight))
}

/// Décalage de clonage stable choisi depuis la position initiale du trait.
fn compute_clone_offset(width: u32, height: u32, size: f32, position: (f32, f32)) -> (i32, i32) {
    if width == 0 || height == 0 {
        return (0, 0);
    }
    let distance = size.round().clamp(8.0, 1.0e6) as i32;
    let px = position.0.floor() as i32;
    let py = position.1.floor() as i32;
    let candidates = [(distance, 0), (-distance, 0), (0, distance), (0, -distance)];
    for (ox, oy) in candidates {
        let sx = px + ox;
        let sy = py + oy;
        if sx >= 0 && sy >= 0 && sx < width as i32 && sy < height as i32 {
            return (ox, oy);
        }
    }
    (distance, 0)
}

/// Construit le plan de réparation d'une touche (meilleur patch + anneau).
fn build_repair_plan(
    width: u32,
    height: u32,
    base: &TileGrid,
    position: (f32, f32),
    radius: f32,
) -> RepairPlan {
    let ring_radius = (radius * 1.15).max(1.0);
    let mut sum = [0.0f32; 3];
    let mut count = 0u32;
    for &(dx, dy) in &RING_DIRS {
        let rx = (position.0 + dx * ring_radius).floor() as i32;
        let ry = (position.1 + dy * ring_radius).floor() as i32;
        if rx < 0 || ry < 0 || rx >= width as i32 || ry >= height as i32 {
            continue;
        }
        let pixel = base.get(rx, ry);
        if pixel.a == 0 {
            continue;
        }
        sum[0] += pixel.r as f32;
        sum[1] += pixel.g as f32;
        sum[2] += pixel.b as f32;
        count += 1;
    }
    let fallback = if count > 0 {
        let inv = 1.0 / count as f32;
        Some([
            (sum[0] * inv).round().clamp(0.0, 255.0) as u8,
            (sum[1] * inv).round().clamp(0.0, 255.0) as u8,
            (sum[2] * inv).round().clamp(0.0, 255.0) as u8,
        ])
    } else {
        None
    };

    if width == 0 || height == 0 {
        return RepairPlan {
            offset: None,
            fallback,
        };
    }
    let base_distance = (radius * 2.0).max(4.0);
    let px = position.0.floor() as i32;
    let py = position.1.floor() as i32;
    let mut best_offset = None;
    let mut best_score = f64::INFINITY;
    for &factor in &[1.0f32, 1.5f32] {
        let magnitude = base_distance * factor;
        for &(dx, dy) in &PATCH_DIRS {
            let ox = (dx * magnitude).round() as i32;
            let oy = (dy * magnitude).round() as i32;
            let source_center_x = px + ox;
            let source_center_y = py + oy;
            if source_center_x < 0
                || source_center_y < 0
                || source_center_x >= width as i32
                || source_center_y >= height as i32
            {
                continue;
            }
            let mut score = 0.0f64;
            for &(rx_dir, ry_dir) in &RING_DIRS {
                let rx = (position.0 + rx_dir * ring_radius).floor() as i32;
                let ry = (position.1 + ry_dir * ring_radius).floor() as i32;
                if rx < 0 || ry < 0 || rx >= width as i32 || ry >= height as i32 {
                    continue;
                }
                let reference = base.get(rx, ry);
                if reference.a == 0 {
                    continue;
                }
                let sx = rx + ox;
                let sy = ry + oy;
                if sx < 0 || sy < 0 || sx >= width as i32 || sy >= height as i32 {
                    score += 1.0e6;
                    continue;
                }
                let candidate = base.get(sx, sy);
                if candidate.a == 0 {
                    score += 1.0e6;
                    continue;
                }
                let dr = reference.r as f64 - candidate.r as f64;
                let dg = reference.g as f64 - candidate.g as f64;
                let db = reference.b as f64 - candidate.b as f64;
                score += dr * dr + dg * dg + db * db;
            }
            if score < best_score {
                best_score = score;
                best_offset = Some((ox, oy));
            }
        }
    }
    RepairPlan {
        offset: best_offset,
        fallback,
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

/// Borne une coordonnée flottante avant conversion entière.
fn clamp_coord(value: f32) -> i32 {
    if value.is_nan() {
        return 0;
    }
    value.clamp(-COORD_LIMIT, COORD_LIMIT) as i32
}

/// Borne une valeur finie dans `[0, 1]`.
fn clamp_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Espacement borné `[0.01, 2]`.
fn sanitize_spacing(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.02, 0.25)
    } else {
        0.10
    }
}

/// Libellé d'intervalle → énumération (tolérant casse et accents).
fn parse_range(label: &str) -> ToneRange {
    let normalized = label.trim().to_lowercase();
    if normalized.contains("ombre") || normalized.contains("shadow") {
        ToneRange::Shadows
    } else if normalized.contains("haute")
        || normalized.contains("high")
        || normalized.contains("lumiere")
        || normalized.contains("lumière")
    {
        ToneRange::Highlights
    } else {
        ToneRange::Midtones
    }
}

/// Libellé de mode de déformation → énumération (tolérant casse).
fn parse_warp_mode(label: &str) -> WarpMode {
    let normalized = label.trim().to_lowercase();
    if normalized.contains("tir") || normalized.contains("pull") {
        WarpMode::Pull
    } else if normalized.contains("contract") || normalized.contains("pinch") {
        WarpMode::Contract
    } else if normalized.contains("expans") || normalized.contains("bloat") {
        WarpMode::Expand
    } else if normalized.contains("tour") || normalized.contains("twirl") {
        WarpMode::Turn
    } else {
        WarpMode::Push
    }
}

/// Applique les bornes documentées aux réglages de retouche.
fn sanitize_settings(mut settings: RetouchSettings) -> RetouchSettings {
    let (min_size, max_size) = match settings.kind {
        RetouchKind::Warp => (10.0, 500.0),
        _ => (1.0, 300.0),
    };
    settings.size = if settings.size.is_finite() {
        settings.size.clamp(min_size, max_size)
    } else {
        min_size
    };
    settings.hardness = clamp_unit(settings.hardness);
    settings.strength = clamp_unit(settings.strength);
    settings.exposure = clamp_unit(settings.exposure);
    settings.spacing = sanitize_spacing(settings.spacing);
    settings.pressure_sensitivity = clamp_unit(settings.pressure_sensitivity);
    settings.smoothing = clamp_unit(settings.smoothing);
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
