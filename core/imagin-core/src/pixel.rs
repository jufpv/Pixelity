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
use crate::render::{compose_document, Frame};
use crate::retouch::{CloneSource, RetouchSettings, RetouchStroke};
use crate::selection;
use crate::tile::{Tile, TileGrid, TileId, TILE_SIZE};
use crate::tree::DocModel;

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

/// Résolveur unique des actions pixel (dispatch statique, sans état).
pub struct PixelResolver;

impl PixelResolver {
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

    /// Rogne le masque bitmap d'un calque (texte) dans `source_rect`, en
    /// respectant la transformation du calque. Retourne la grille rognée et
    /// le rectangle local couvert.
    pub fn crop_mask_layer(
        existing: Option<&TileGrid>,
        width: u32,
        height: u32,
        transform: Affine,
        source_rect: Rect,
    ) -> (TileGrid, Rect) {
        let inverse = transform.inverse().unwrap_or(Affine::IDENTITY);
        let local_box = inverse.transform_rect(source_rect);
        let local_rect = local_box.clip(width, height);
        let mut mask = TileGrid::new(width, height);
        for py in local_rect.y..local_rect.bottom() {
            for px in local_rect.x..local_rect.right() {
                let (sx, sy) = transform.apply(px as f32 + 0.5, py as f32 + 0.5);
                if sx < source_rect.x as f32
                    || sy < source_rect.y as f32
                    || sx >= source_rect.right() as f32
                    || sy >= source_rect.bottom() as f32
                {
                    continue;
                }
                let value = match existing {
                    Some(old) => old.get(px, py).r,
                    None => 255,
                };
                if value > 0 {
                    mask.set(px, py, Rgba8::new(value, value, value, 255));
                }
            }
        }
        (mask, local_rect)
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
