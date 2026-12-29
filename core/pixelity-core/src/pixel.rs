//! Résolveur unique des actions pixel.
//!
//! Toutes les mutations raster de la session passent par [`PixelResolver`] :
//! gestes pinceau/gomme/retouche, rognage d'un calque raster ou d'un masque,
//! transformation d'un masque de sélection, rééchantillonnage d'une
//! couverture, rastérisation d'effets, détourage automatique et
//! super-résolution. Les opérations restent déterministes et travaillent sur
//! la grille de tuiles sparses [`TileGrid`] sans jamais composer ni copier le
//! document complet, sauf pour les actions qui exigent explicitement un
//! échantillonnage du composite (`sampleAll`).
//!
//! Le résolveur est sans état et à dispatch statique : il n'introduit ni
//! allocation intermédiaire ni copie supplémentaire par rapport aux
//! primitives historiques. Le chemin viewport GPU/zéro-copie n'est pas
//! concerné : il reste alimenté par le modèle préparé par le renderer, jamais
//! par ce résolveur.

use std::sync::Arc;

use crate::auto_retouch::{
    background_mask_with_options, super_resolution_grid, BackgroundMaskOptions,
    SuperResolutionError, SuperResolutionOptions,
};
use crate::color::Rgba8;
use crate::controls::ControlStore;
use crate::effects::apply_effect_stack;
use crate::geom::{Affine, Rect};
use crate::layer::EffectInstance;
use crate::paint::{BrushSettings, PaintStroke, PointerSample};
use crate::raster::blend_pixel;
use crate::render::{compose_document, Frame};
use crate::retouch::{CloneSource, RetouchSettings, RetouchStroke};
use crate::selection;
use crate::tile::{read_rgba, write_rgba, Tile, TileGrid, TileId, TILE_SIZE};
use crate::tree::DocModel;
use crate::vector::{BooleanOp, Vec2};

/// Requête de création d'un trait pinceau/gomme.
#[derive(Clone, Debug)]
pub struct PaintStrokeRequest {
    /// Réglages résolus de l'outil.
    pub settings: BrushSettings,
    /// Couleur du pinceau (ignorée par la gomme).
    pub color: Rgba8,
    /// Masque de sélection optionnel dans le repère local du calque.
    pub selection: Option<Arc<TileGrid>>,
}

/// Requête de création d'un trait de retouche classique.
#[derive(Clone, Debug)]
pub struct RetouchStrokeRequest {
    /// Réglages résolus de l'outil de retouche.
    pub settings: RetouchSettings,
    /// Couleur de travail (étalement, etc.).
    pub color: Rgba8,
    /// Masque de sélection optionnel dans le repère local du calque.
    pub selection: Option<Arc<TileGrid>>,
    /// Composite source pour `sample_all`.
    pub sample_source: Option<Arc<TileGrid>>,
    /// Source explicite de l'outil de clonage, si applicable.
    pub clone_source: Option<CloneSource>,
}

/// Requête de déformation raster par grille de contrôle 3×3.
#[derive(Clone, Debug)]
pub struct RasterWarpRequest {
    /// Rectangle source local du contenu (neuf points couvrent cette boîte).
    pub bounds: Rect,
    /// Neuf points de contrôle ligne par ligne (haut-gauche → bas-droite),
    /// en coordonnées locales du calque.
    pub points: Vec<(f32, f32)>,
    /// Masque de sélection local optionnel : hors couverture, la base reste
    /// inchangée ; une couverture partielle mélange base et déformation.
    pub selection: Option<Arc<TileGrid>>,
}

/// Requête unifiée d'un geste pixel.
#[derive(Clone, Debug)]
pub enum PixelStrokeRequest {
    /// Pinceau ou gomme.
    Paint(PaintStrokeRequest),
    /// Retouche classique (clonage, réparation, étalement, etc.).
    Retouch(RetouchStrokeRequest),
}

/// Moteur interne d'un geste pixel : pinceau/gomme ou retouche.
#[derive(Clone, Debug)]
enum PixelStrokeEngine {
    Paint(PaintStroke),
    Retouch(Box<RetouchStroke>),
}

impl PixelStrokeEngine {
    fn begin(&mut self, sample: PointerSample, base: &TileGrid, target: &mut TileGrid) -> Rect {
        match self {
            Self::Paint(stroke) => stroke.begin(sample, base, target),
            Self::Retouch(stroke) => stroke.begin(sample, base, target),
        }
    }

    fn update(&mut self, sample: PointerSample, base: &TileGrid, target: &mut TileGrid) -> Rect {
        match self {
            Self::Paint(stroke) => stroke.update(sample, base, target),
            Self::Retouch(stroke) => stroke.update(sample, base, target),
        }
    }

    fn finish(&mut self, base: &TileGrid, target: &mut TileGrid) -> Rect {
        match self {
            Self::Paint(stroke) => stroke.finish(base, target),
            Self::Retouch(stroke) => stroke.finish(base, target),
        }
    }

    fn clone_delta(&self) -> Option<(i32, i32)> {
        match self {
            Self::Paint(_) => None,
            Self::Retouch(stroke) => stroke.clone_delta(),
        }
    }
}

/// Geste pixel en cours : base immuable, sortie courante et moteur de trait.
///
/// `base` reste partagée (`Arc`) et n'est jamais mutée ; les tuiles de
/// `target` réutilisent les `Arc` existants en copy-on-write lorsqu'elles ne
/// sont pas touchées. Seule la zone sale renvoyée par chaque échantillon est
/// propagée au document par la session.
#[derive(Clone, Debug)]
pub struct PixelStrokeSession {
    base: Arc<TileGrid>,
    target: TileGrid,
    engine: PixelStrokeEngine,
}

impl PixelStrokeSession {
    /// Grille de base du geste (pour une annulation sans rééchantillonnage).
    pub fn base(&self) -> Arc<TileGrid> {
        Arc::clone(&self.base)
    }

    /// Sortie courante du geste (clonée en surface partagée à la validation).
    pub fn target(&self) -> &TileGrid {
        &self.target
    }

    /// Applique un nouvel échantillon du pointeur et renvoie la zone sale.
    pub fn update(&mut self, sample: PointerSample) -> Rect {
        self.engine.update(sample, &self.base, &mut self.target)
    }

    /// Termine le geste (dernière touche et restauration de l'aperçu live).
    pub fn finish(&mut self) -> Rect {
        self.engine.finish(&self.base, &mut self.target)
    }

    /// Décalage de clonage stabilisé du geste, s'il y en a un.
    pub fn clone_delta(&self) -> Option<(i32, i32)> {
        self.engine.clone_delta()
    }
}

/// Requête de remplissage par diffusion (*flood fill*) d'un calque raster.
#[derive(Clone, Debug)]
pub struct FloodFillRequest {
    /// Graine en coordonnées locales du calque (pixel entier).
    pub seed: (i32, i32),
    /// Couleur de remplissage (alpha avant modulation par l'opacité).
    pub color: Rgba8,
    /// Opacité `[0, 1]` appliquée à la couleur de remplissage.
    pub opacity: f32,
    /// Tolérance colorimétrique `[0, 100]` (`100` accepte tous les pixels).
    pub tolerance: f32,
    /// Vrai pour une diffusion 4-connexe, faux pour remplacer tous les pixels
    /// compatibles du canevas.
    pub contiguous: bool,
    /// Composite visible servant d'échantillon à la place du calque cible.
    pub sample_source: Option<Arc<TileGrid>>,
    /// Source dense pré-échantillonnée du remplissage interactif (réutilisée
    /// entre les changements de tolérance sans recopier les tuiles).
    pub sample_dense: Option<Arc<selection::ColorSelectionSource>>,
    /// Sélection active dans le repère local du calque.
    pub selection: Option<Arc<TileGrid>>,
    /// Largeur du canevas source (document).
    pub source_width: u32,
    /// Hauteur du canevas source (document).
    pub source_height: u32,
    /// Transformation du calque local vers le repère source du document.
    pub transform: Affine,
}

/// Résolveur unique des actions pixel (dispatch statique, sans état).
pub struct PixelResolver;

impl PixelResolver {
    /// Applique un remplissage par diffusion dans le calque cible.
    ///
    /// Le calque est décompressé en copie-sur-écriture : seules les tuiles
    /// réellement modifiées sont clonées. La zone parcourue est bornée au
    /// canevas source et, si elle existe, à la sélection active. La couleur de
    /// remplissage est composée en source-over sur les pixels retenus.
    /// Retourne `None` si aucun pixel n'a réellement changé.
    pub fn flood_fill(
        base: Option<&TileGrid>,
        request: &FloodFillRequest,
    ) -> Option<(TileGrid, Rect)> {
        let width = request.source_width;
        let height = request.source_height;
        if width == 0 || height == 0 {
            return None;
        }
        let opacity = if request.opacity.is_finite() {
            request.opacity.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if request.color.a == 0 || opacity <= 0.0 {
            return None;
        }
        let tolerance = if request.tolerance.is_finite() {
            request.tolerance.clamp(0.0, 100.0)
        } else {
            0.0
        };
        let tolerance_all = tolerance >= 100.0;
        let empty = TileGrid::new_unbounded();
        let base_ref = base.unwrap_or(&empty);
        let mut grid = base_ref.clone();

        let transform = request.transform;
        let identity = transform.is_identity();
        let canvas = Rect::from_size(width, height);
        let inverse = if identity {
            Affine::IDENTITY
        } else {
            transform.inverse().unwrap_or(Affine::IDENTITY)
        };
        let local_box = if identity {
            canvas
        } else {
            inverse.transform_rect(canvas)
        };
        let mut bounds = local_box;
        if !base_ref.is_unbounded() {
            bounds = bounds.intersection(&Rect::from_size(base_ref.width(), base_ref.height()));
        }
        if let Some(selection) = request.selection.as_deref() {
            let selection_bounds = selection.content_rect();
            if selection_bounds.is_empty() {
                return None;
            }
            bounds = bounds.intersection(&selection_bounds);
        }
        if bounds.is_empty() {
            return None;
        }
        let w = bounds.width as usize;
        let h = bounds.height as usize;
        let total = match w.checked_mul(h) {
            Some(total) if total > 0 => total,
            _ => return None,
        };

        let in_canvas = |x: i32, y: i32| -> bool {
            if identity {
                x >= 0 && y >= 0 && x < width as i32 && y < height as i32
            } else {
                let (sx, sy) = transform.apply(x as f32 + 0.5, y as f32 + 0.5);
                sx.is_finite()
                    && sy.is_finite()
                    && sx >= 0.0
                    && sy >= 0.0
                    && sx < width as f32
                    && sy < height as f32
            }
        };
        let selection_coverage = |x: i32, y: i32| -> u8 {
            request
                .selection
                .as_deref()
                .map_or(255, |mask| mask.get(x, y).r)
        };
        // Source dense une seule fois par appel (ou réutilisée par le geste
        // interactif) : le flood-fill ne fait plus de lookup de tuile par pixel.
        let owned_dense = if identity && request.sample_dense.is_none() {
            let grid = request.sample_source.as_deref().unwrap_or(base_ref);
            Some(selection::ColorSelectionSource::from_grid(
                grid, width, height,
            ))
        } else {
            None
        };
        let dense_source = if identity {
            request.sample_dense.as_deref().or(owned_dense.as_ref())
        } else {
            None
        };
        let sample_at = |x: i32, y: i32| -> Rgba8 {
            if let Some(dense) = dense_source {
                return dense.pixel_rgba(x, y);
            }
            match request.sample_source.as_deref() {
                Some(source) => {
                    let (sx, sy) = transform.apply(x as f32 + 0.5, y as f32 + 0.5);
                    source.get(sx.floor() as i32, sy.floor() as i32)
                }
                None => base_ref.get(x, y),
            }
        };

        let seed = request.seed;
        if !bounds.contains(seed.0, seed.1)
            || !in_canvas(seed.0, seed.1)
            || (request.selection.is_some() && selection_coverage(seed.0, seed.1) == 0)
        {
            return None;
        }
        let seed_color = sample_at(seed.0, seed.1);
        let matches = |x: i32, y: i32| -> bool {
            if tolerance_all {
                true
            } else {
                crate::selection::color_within_tolerance(sample_at(x, y), seed_color, tolerance)
            }
        };
        let eligible = |x: i32, y: i32| -> bool {
            if !in_canvas(x, y) {
                return false;
            }
            if request.selection.is_some() && selection_coverage(x, y) == 0 {
                return false;
            }
            matches(x, y)
        };
        if !eligible(seed.0, seed.1) {
            return None;
        }

        // Collecte des plages horizontales retenues : le parcours reste
        // déterministe et la phase d'écriture travaille tuile par tuile.
        let mut spans: Vec<(i32, i32, i32)> = Vec::new();
        if request.contiguous {
            let mut visited = vec![0u8; total];
            let index_of =
                |x: i32, y: i32| -> usize { (y - bounds.y) as usize * w + (x - bounds.x) as usize };
            let mut stack: Vec<(i32, i32)> = vec![seed];
            while let Some((sx, sy)) = stack.pop() {
                let start_index = index_of(sx, sy);
                if visited[start_index] != 0 || !eligible(sx, sy) {
                    continue;
                }
                let mut left = sx;
                while left > bounds.x {
                    let idx = index_of(left - 1, sy);
                    if visited[idx] != 0 || !eligible(left - 1, sy) {
                        break;
                    }
                    left -= 1;
                }
                let mut right = sx;
                while right < bounds.right() - 1 {
                    let idx = index_of(right + 1, sy);
                    if visited[idx] != 0 || !eligible(right + 1, sy) {
                        break;
                    }
                    right += 1;
                }
                for x in left..=right {
                    visited[index_of(x, sy)] = 1;
                }
                spans.push((sy, left, right + 1));
                for ny in [sy - 1, sy + 1] {
                    if ny < bounds.y || ny >= bounds.bottom() {
                        continue;
                    }
                    let mut x = left;
                    while x <= right {
                        let idx = index_of(x, ny);
                        if visited[idx] == 0 && eligible(x, ny) {
                            stack.push((x, ny));
                            while x <= right {
                                let idx = index_of(x, ny);
                                if visited[idx] != 0 || !eligible(x, ny) {
                                    break;
                                }
                                x += 1;
                            }
                        } else {
                            x += 1;
                        }
                    }
                }
            }
        } else {
            for y in bounds.y..bounds.bottom() {
                let mut run_start: Option<i32> = None;
                for x in bounds.x..bounds.right() {
                    if eligible(x, y) {
                        run_start.get_or_insert(x);
                    } else if let Some(start) = run_start.take() {
                        spans.push((y, start, x));
                    }
                }
                if let Some(start) = run_start {
                    spans.push((y, start, bounds.right()));
                }
            }
        }
        if spans.is_empty() {
            return None;
        }

        let base_alpha = request.color.a as f32 * opacity;
        let mut changed = false;
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for (y, x0, x1) in spans {
            let mut x = x0;
            while x < x1 {
                let tile_id = TileId::of_pixel_signed(x, y);
                let tile_end =
                    (((tile_id.signed_x() as i64 + 1) * TILE_SIZE as i64).min(x1 as i64)) as i32;
                let end = tile_end.max(x + 1).min(x1);
                let Some(tile) = grid.tile_mut(tile_id) else {
                    x = end;
                    continue;
                };
                let selection_tile = match request.selection.as_deref() {
                    Some(mask) => match mask.tile(tile_id) {
                        Some(tile) => Some(tile.as_bytes()),
                        None => {
                            x = end;
                            continue;
                        }
                    },
                    None => None,
                };
                let (_, local_y) = TileId::local_pixel(x, y);
                let row_offset = local_y as usize * TILE_SIZE as usize * 4;
                let bytes = tile.as_bytes_mut();
                for px in x..end {
                    let (local_x, _) = TileId::local_pixel(px, y);
                    let offset = row_offset + local_x as usize * 4;
                    let coverage = match selection_tile {
                        Some(mask) => mask[offset],
                        None => 255,
                    };
                    if coverage == 0 {
                        continue;
                    }
                    let alpha = (base_alpha * coverage as f32 / 255.0)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    if alpha == 0 {
                        continue;
                    }
                    let source =
                        Rgba8::new(request.color.r, request.color.g, request.color.b, alpha);
                    let dst = read_rgba(bytes, offset);
                    let blended = blend_pixel(dst, source);
                    if blended == dst {
                        continue;
                    }
                    write_rgba(bytes, offset, blended);
                    changed = true;
                    min_x = min_x.min(px);
                    max_x = max_x.max(px);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
                x = end;
            }
        }
        if !changed {
            return None;
        }
        let dirty = Rect::new(min_x, min_y, max_x - min_x + 1, max_y - min_y + 1);
        if grid.is_unbounded() {
            grid.include_content_bounds(dirty);
        }
        Some((grid, dirty))
    }
}

impl PixelResolver {
    /// Déforme une grille raster par une grille de contrôle 3×3 (quatre coins,
    /// quatre bords et centre) en échantillonnage bilinéaire prémultiplié.
    ///
    /// Retourne `None` pour une grille identité ou une requête invalide.
    pub fn warp_raster_layer(base: &TileGrid, request: &RasterWarpRequest) -> Option<TileGrid> {
        crate::warp_mesh::warp_raster_mesh(
            base,
            request.bounds,
            &request.points,
            request.selection.as_deref(),
        )
    }

    /// Prépare et démarre un geste pixel.
    ///
    /// Une base bornée est convertie en grille non bornée une seule fois avant
    /// le clone de travail ; une base absente donne une grille non bornée
    /// vide. Le coût par pointeur reste limité à la/aux tuiles touchées.
    pub fn begin_stroke(
        base: Option<Arc<TileGrid>>,
        request: PixelStrokeRequest,
        sample: PointerSample,
    ) -> (PixelStrokeSession, Rect) {
        let base = match base {
            Some(grid) if grid.is_unbounded() => grid,
            Some(grid) => Arc::new(grid.as_ref().clone().into_unbounded()),
            None => Arc::new(TileGrid::new_unbounded()),
        };
        let target = (*base).clone();
        let engine = match request {
            PixelStrokeRequest::Paint(request) => {
                let stroke =
                    PaintStroke::new_unbounded(request.settings, request.color, request.selection)
                        .with_live_preview(true);
                PixelStrokeEngine::Paint(stroke)
            }
            PixelStrokeRequest::Retouch(request) => {
                let mut stroke = RetouchStroke::new_unbounded(
                    request.settings,
                    request.color,
                    request.selection,
                )
                .with_live_preview(true);
                if let Some(source) = request.sample_source {
                    stroke = stroke.with_sample_source(source);
                }
                if let Some(clone_source) = request.clone_source {
                    stroke = match clone_source {
                        CloneSource::Delta((dx, dy)) => stroke.with_clone_source_delta(dx, dy),
                        CloneSource::Point((x, y)) => stroke.with_clone_source_point(x, y),
                    };
                }
                PixelStrokeEngine::Retouch(Box::new(stroke))
            }
        };
        let mut session = PixelStrokeSession {
            base,
            target,
            engine,
        };
        let dirty = session
            .engine
            .begin(sample, &session.base, &mut session.target);
        (session, dirty)
    }

    /// Grille pleine du document remplie d'une couleur unie, en partageant la
    /// même tuile `Arc` entre toutes les tuiles (coût mémoire minimal).
    pub fn filled_grid(width: u32, height: u32, color: Rgba8) -> TileGrid {
        let mut grid = TileGrid::new(width, height);
        let tile = Arc::new(Tile::filled(color));
        for y in 0..grid.tile_rows() {
            for x in 0..grid.tile_columns() {
                grid.set_tile(TileId::new(x, y), Arc::clone(&tile));
            }
        }
        grid
    }

    /// Convertit une frame RGBA8 en grille de tuiles sparses.
    ///
    /// Les tuiles entièrement transparentes ne sont pas stockées et les lignes
    /// utiles sont copiées en bloc (pas d'appel pixel par pixel).
    pub fn grid_from_frame(frame: &Frame) -> TileGrid {
        let width = frame.width;
        let height = frame.height;
        if width == 0 || height == 0 {
            return TileGrid::new(width, height);
        }
        let expected = match (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
        {
            Some(expected) => expected,
            None => return TileGrid::new(width, height),
        };
        if frame.pixels.len() < expected {
            return TileGrid::new(width, height);
        }
        let mut grid = TileGrid::new(width, height);
        let columns = width.div_ceil(TILE_SIZE);
        let rows = height.div_ceil(TILE_SIZE);
        let stride = width as usize * 4;
        for tile_y in 0..rows {
            let y0 = tile_y * TILE_SIZE;
            let usable_height = (height - y0).min(TILE_SIZE) as usize;
            for tile_x in 0..columns {
                let x0 = tile_x * TILE_SIZE;
                let usable_width = (width - x0).min(TILE_SIZE) as usize;
                let byte_len = usable_width * 4;
                let mut tile = Tile::transparent();
                let mut any = false;
                for local_y in 0..usable_height {
                    let source_start = (y0 as usize + local_y) * stride + x0 as usize * 4;
                    let destination_start = local_y * TILE_SIZE as usize * 4;
                    let row = &frame.pixels[source_start..source_start + byte_len];
                    tile.as_bytes_mut()[destination_start..destination_start + byte_len]
                        .copy_from_slice(row);
                    if row.chunks_exact(4).any(|pixel| pixel[3] != 0) {
                        any = true;
                    }
                }
                if any {
                    grid.set_tile(TileId::new(tile_x, tile_y), Arc::new(tile));
                }
            }
        }
        grid
    }

    /// Compose le document source en une grille de tuiles (échantillonnage
    /// `sampleAll`). Coût identique à une composition complète du modèle.
    pub fn compose_source_grid(model: &DocModel) -> TileGrid {
        let frame = compose_document(model);
        Self::grid_from_frame(&frame)
    }

    /// Rogne un calque raster dans la fenêtre `source_rect` exprimée dans le
    /// repère document, en tenant compte de la transformation du calque.
    ///
    /// Les pixels conservés restent dans la grille non bornée du calque, sans
    /// masque permanent : seules les tuiles réellement touchées sont
    /// parcourues et la boîte de contenu est recalculée.
    pub fn crop_raster_layer(grid: &TileGrid, transform: Affine, source_rect: Rect) -> TileGrid {
        let mut cropped = TileGrid::new_unbounded();
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        let mut any = false;
        for (id, tile) in grid.iter_tiles() {
            if tile.is_empty() {
                continue;
            }
            let tile_rect = id.rect();
            if !transform.transform_rect(tile_rect).intersects(&source_rect) {
                continue;
            }
            let mut kept: Option<Tile> = None;
            for ly in 0..TILE_SIZE {
                for lx in 0..TILE_SIZE {
                    let color = tile.get(lx, ly);
                    if color.a == 0 {
                        continue;
                    }
                    let px = tile_rect.x + lx as i32;
                    let py = tile_rect.y + ly as i32;
                    let (sx, sy) = transform.apply(px as f32 + 0.5, py as f32 + 0.5);
                    if sx < source_rect.x as f32
                        || sy < source_rect.y as f32
                        || sx >= source_rect.right() as f32
                        || sy >= source_rect.bottom() as f32
                    {
                        continue;
                    }
                    kept.get_or_insert_with(Tile::transparent)
                        .set(lx, ly, color);
                    min_x = min_x.min(px);
                    min_y = min_y.min(py);
                    max_x = max_x.max(px);
                    max_y = max_y.max(py);
                    any = true;
                }
            }
            if let Some(tile) = kept {
                cropped.set_tile(id, Arc::new(tile));
            }
        }
        if any {
            cropped.set_content_bounds(Some(Rect::new(
                min_x,
                min_y,
                max_x - min_x + 1,
                max_y - min_y + 1,
            )));
        } else {
            cropped.set_content_bounds(None);
        }
        cropped
    }

    /// Exprime un masque de sélection document dans le repère local d'un
    /// calque transformé.
    ///
    /// Chemin rapide : transformation identité → simple clone d'`Arc` (aucune
    /// copie de pixels). Sinon seul le rectangle local couvert par la
    /// sélection est parcouru.
    pub fn transform_selection_mask(
        mask: &Arc<TileGrid>,
        width: u32,
        height: u32,
        world: Affine,
    ) -> Arc<TileGrid> {
        if world.is_identity() {
            return Arc::clone(mask);
        }
        let summary = selection::summary(mask);
        if summary.bounds.is_empty() {
            return Arc::new(TileGrid::new_unbounded());
        }
        let inverse = world.inverse().unwrap_or(Affine::IDENTITY);
        let local_bounds = inverse.transform_rect(summary.bounds);
        if local_bounds.is_empty() {
            return Arc::new(TileGrid::new_unbounded());
        }
        let source_width = width as f32;
        let source_height = height as f32;
        let rect = Rect::new(
            local_bounds.x - 1,
            local_bounds.y - 1,
            local_bounds.width + 2,
            local_bounds.height + 2,
        );
        let mut local_mask = TileGrid::new_unbounded();
        for ly in rect.y..rect.bottom() {
            for lx in rect.x..rect.right() {
                let (wx, wy) = world.apply(lx as f32 + 0.5, ly as f32 + 0.5);
                if !wx.is_finite()
                    || !wy.is_finite()
                    || wx < 0.0
                    || wy < 0.0
                    || wx >= source_width
                    || wy >= source_height
                {
                    continue;
                }
                let value = mask.get(wx.floor() as i32, wy.floor() as i32).r;
                if value > 0 {
                    local_mask.set(lx, ly, Rgba8::new(value, value, value, 255));
                }
            }
        }
        Arc::new(local_mask)
    }

    /// Rééchantillonne une couverture (masque ou sélection) en bilinéaire.
    pub fn resample_coverage_grid(
        source: &TileGrid,
        src_width: u32,
        src_height: u32,
        dst_width: u32,
        dst_height: u32,
    ) -> TileGrid {
        if dst_width == 0 || dst_height == 0 {
            return TileGrid::new(dst_width, dst_height);
        }
        if src_width == 0 || src_height == 0 || source.is_empty() {
            return TileGrid::new(dst_width, dst_height);
        }
        if src_width == dst_width && src_height == dst_height {
            return source.clone();
        }
        let max_x = src_width.saturating_sub(1) as f32;
        let max_y = src_height.saturating_sub(1) as f32;
        TileGrid::from_fn(dst_width, dst_height, |x, y| {
            let sx =
                (((x as f32 + 0.5) * src_width as f32 / dst_width as f32) - 0.5).clamp(0.0, max_x);
            let sy = (((y as f32 + 0.5) * src_height as f32 / dst_height as f32) - 0.5)
                .clamp(0.0, max_y);
            let x0 = sx.floor() as i32;
            let y0 = sy.floor() as i32;
            let x1 = (x0 + 1).min(src_width as i32 - 1);
            let y1 = (y0 + 1).min(src_height as i32 - 1);
            let tx = sx - x0 as f32;
            let ty = sy - y0 as f32;
            let sample = |px: i32, py: i32| source.get(px, py).r as f32;
            let top = sample(x0, y0) * (1.0 - tx) + sample(x1, y0) * tx;
            let bottom = sample(x0, y1) * (1.0 - tx) + sample(x1, y1) * tx;
            let value = (top * (1.0 - ty) + bottom * ty).clamp(0.0, 255.0).round() as u8;
            if value == 0 {
                Rgba8::TRANSPARENT
            } else {
                Rgba8::new(value, value, value, 255)
            }
        })
    }

    /// Rastérise la pile d'effets d'un calque raster.
    pub fn rasterize_effects(
        grid: &TileGrid,
        effects: &[EffectInstance],
        controls: &ControlStore,
        width: u32,
        height: u32,
    ) -> TileGrid {
        apply_effect_stack(effects, controls, grid, width, height)
    }

    /// Calcule le masque de détourage automatique d'une grille source.
    pub fn background_mask(
        grid: &TileGrid,
        width: u32,
        height: u32,
        options: BackgroundMaskOptions,
    ) -> TileGrid {
        background_mask_with_options(grid, width, height, options)
    }

    /// Applique la super-résolution classique à une grille raster.
    pub fn super_resolution_raster(
        grid: &TileGrid,
        width: u32,
        height: u32,
        options: SuperResolutionOptions,
    ) -> Result<TileGrid, SuperResolutionError> {
        super_resolution_grid(grid, width, height, options)
    }
}

impl PixelResolver {
    /// Transforme une grille raster (pixels RGBA droits) dans un autre repère
    /// local en échantillonnant au plus proche voisin.
    ///
    /// `transform` exprime les coordonnées source vers le repère cible. La
    /// grille résultat est non bornée et ne contient que les pixels opaques
    /// ou partiellement opaques de la source transformée.
    pub fn transform_raster_grid(source: &TileGrid, transform: Affine) -> TileGrid {
        if transform.is_identity() {
            return source.clone();
        }
        let bounds = source.content_rect();
        if bounds.is_empty() {
            return TileGrid::new_unbounded();
        }
        let Some(inverse) = transform.inverse() else {
            return TileGrid::new_unbounded();
        };
        let corners = [
            (bounds.x as f32, bounds.y as f32),
            (bounds.right() as f32, bounds.y as f32),
            (bounds.x as f32, bounds.bottom() as f32),
            (bounds.right() as f32, bounds.bottom() as f32),
        ];
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for (x, y) in corners {
            let (tx, ty) = transform.apply(x, y);
            if !tx.is_finite() || !ty.is_finite() {
                return TileGrid::new_unbounded();
            }
            min_x = min_x.min(tx);
            min_y = min_y.min(ty);
            max_x = max_x.max(tx);
            max_y = max_y.max(ty);
        }
        let x0 = min_x.floor() as i32;
        let y0 = min_y.floor() as i32;
        let x1 = max_x.ceil() as i32;
        let y1 = max_y.ceil() as i32;
        let mut out = TileGrid::new_unbounded();
        for y in y0..y1 {
            for x in x0..x1 {
                let (sx, sy) = inverse.apply(x as f32 + 0.5, y as f32 + 0.5);
                if !sx.is_finite() || !sy.is_finite() {
                    continue;
                }
                let color = source.get(sx.floor() as i32, sy.floor() as i32);
                if color.a > 0 {
                    out.set(x, y, color);
                }
            }
        }
        out
    }

    /// Combine deux grilles raster dans un même repère local par l'opération
    /// booléenne `op` sur leurs couvertures alpha.
    ///
    /// La base `A` (calque du dessous) conserve son type de grille. La couleur
    /// RGB du résultat préserve l'ordre visuel initial : l'opérande `B`
    /// (calque du dessus) est composé par-dessus `A` (source-over), y compris
    /// dans les zones de recouvrement ; pour une Soustraction, seules les
    /// parties restantes de `A` sont conservées avec sa couleur. La couverture
    /// résulte de `max(A,B)` (Union), `A×(1−B)` (Soustraction), `A×B`
    /// (Intersection) ou `|A−B|` (Exclusion).
    pub fn combine_boolean_grids(base: &TileGrid, operand: &TileGrid, op: BooleanOp) -> TileGrid {
        let mut out = if base.is_unbounded() {
            TileGrid::new_unbounded()
        } else {
            TileGrid::new(base.width(), base.height())
        };
        let mut bounds = base.content_rect().union(&operand.content_rect());
        if bounds.is_empty() {
            return out;
        }
        if !base.is_unbounded() {
            bounds = bounds.clip(base.width(), base.height());
        }
        if bounds.is_empty() {
            return out;
        }
        let mul = |a: u8, b: u8| -> u8 { ((u16::from(a) * u16::from(b) + 127) / 255) as u8 };
        for y in bounds.y..bounds.bottom() {
            for x in bounds.x..bounds.right() {
                let a = base.get(x, y);
                let b = operand.get(x, y);
                let alpha = match op {
                    BooleanOp::Union => a.a.max(b.a),
                    BooleanOp::Subtract => mul(a.a, 255 - b.a),
                    BooleanOp::Intersect => mul(a.a, b.a),
                    BooleanOp::Exclude => a.a.abs_diff(b.a),
                };
                if alpha == 0 {
                    continue;
                }
                let (r, g, blue) = if op == BooleanOp::Subtract {
                    (a.r, a.g, a.b)
                } else {
                    let visual = blend_pixel(a, b);
                    (visual.r, visual.g, visual.b)
                };
                out.set(x, y, Rgba8::new(r, g, blue, alpha));
            }
        }
        out
    }

    /// Contours vectoriels (repère de la grille) de la silhouette alpha d'une
    /// grille raster, seuil `alpha >= 128`, trous compris.
    pub fn alpha_outline(grid: &TileGrid) -> Vec<Vec<Vec2>> {
        let bounds = grid.content_rect();
        if bounds.is_empty() || bounds.width <= 0 || bounds.height <= 0 {
            return Vec::new();
        }
        let mut mask = TileGrid::new(bounds.width as u32, bounds.height as u32);
        for y in 0..bounds.height {
            for x in 0..bounds.width {
                let color = grid.get(bounds.x + x, bounds.y + y);
                if color.a >= 128 {
                    mask.set(x, y, Rgba8::new(255, 255, 255, 255));
                }
            }
        }
        let contours = selection::outline_in_bounds(
            &mask,
            Rect::from_size(bounds.width as u32, bounds.height as u32),
        );
        contours
            .into_iter()
            .map(|contour| {
                contour
                    .into_iter()
                    .map(|point| Vec2::new(point.x + bounds.x as f32, point.y + bounds.y as f32))
                    .collect()
            })
            .collect()
    }
}
