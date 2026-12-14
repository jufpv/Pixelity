//! Composition CPU déterministe par tuile.
//!
//! Le rendu est une fonction pure `DocModel × TileId → Tile` : aucun état, pas
//! d'horloge, pas de parallélisme. `imagin-render-cpu` parallélise les tuiles
//! avec `rayon` et met les résultats en cache ; les goldens appellent
//! directement [`compose_document`].
//!
//! ## Ordre et formules
//!
//! - L'arbre est parcouru **du bas vers le haut** (les enfants d'un groupe sont
//!   stockés du haut vers le bas comme dans le panneau).
//! - Un groupe est composé **isolément** dès qu'il porte une opacité, un
//!   masque ou un mode de fusion autre que `Normal`/`Traversant` ; sinon ses
//!   enfants sont composés directement sur le fond (source-over associatif).
//! - Chaque calque applique, dans cet ordre : masque, opacité, mode de fusion.
//! - Le résultat est converti en sRGB 8 bits **non prémultiplié** ; une tuile
//!   entièrement transparente n'est pas matérialisée.
//!
//! La géométrie M3 n'applique que les translations entières de la
//! transformation de calque ; l'échelle et la rotation seront rendues avec
//! l'outil de transformation libre (M4) via un échantillonnage bilinéaire.

use crate::blend::{composite, BlendMode};
use crate::color::{LinRgba, Rgba8};
use crate::geom::{Affine, Rect};
use crate::tile::{Tile, TileId, TILE_PIXELS, TILE_SIZE};
use crate::tree::{DocModel, LayerNode, NodeKind};

/// Frame composée, prête pour l'affichage ou la comparaison.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Largeur en pixels de sortie.
    pub width: u32,
    /// Hauteur en pixels de sortie.
    pub height: u32,
    /// Pixels RGBA8 sRGB non prémultipliés, ligne par ligne.
    pub pixels: Vec<u8>,
    /// Révision du document composé.
    pub revision: u64,
}

/// Fenêtre demandée pour un rendu de viewport.
///
/// `x`, `y`, `width`, `height` sont en pixels du document (fractionnaires pour
/// un zoom continu) ; `out_width`/`out_height` bornent le coût de sortie à la
/// taille de l'écran.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// Abscisse du coin haut-gauche dans le document.
    pub x: f64,
    /// Ordonnée du coin haut-gauche dans le document.
    pub y: f64,
    /// Largeur demandée en pixels du document.
    pub width: f64,
    /// Hauteur demandée en pixels du document.
    pub height: f64,
    /// Largeur de sortie en pixels écran.
    pub out_width: u32,
    /// Hauteur de sortie en pixels écran.
    pub out_height: u32,
}

impl Viewport {
    /// Fenêtre couvrant tout le document à une taille de sortie donnée.
    pub fn fit(width: u32, height: u32, out_width: u32, out_height: u32) -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: width as f64,
            height: height as f64,
            out_width,
            out_height,
        }
    }

    /// Taille de sortie effective (au moins un pixel).
    pub fn output_size(&self) -> (u32, u32) {
        (self.out_width.max(1), self.out_height.max(1))
    }

    /// Facteur d'échantillonnage horizontal (pixels du document par pixel de
    /// sortie).
    pub fn step_x(&self) -> f64 {
        if self.width <= 0.0 {
            1.0
        } else {
            self.width / self.output_size().0 as f64
        }
    }

    /// Facteur d'échantillonnage vertical.
    pub fn step_y(&self) -> f64 {
        if self.height <= 0.0 {
            1.0
        } else {
            self.height / self.output_size().1 as f64
        }
    }

    /// Rectangle entier du document couvert, arrondi vers l'extérieur.
    pub fn doc_rect(&self) -> Rect {
        let x0 = self.x.floor() as i32;
        let y0 = self.y.floor() as i32;
        let x1 = (self.x + self.width).ceil() as i32;
        let y1 = (self.y + self.height).ceil() as i32;
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
}

/// Compose une tuile du document.
///
/// Retourne `None` si la tuile est entièrement transparente (aucune source
/// visible dans cette zone). Les tuiles de bord sont complétées de transparent.
pub fn compose_tile(doc: &DocModel, tile: TileId) -> Option<Tile> {
    let mut buffer = vec![LinRgba::TRANSPARENT; TILE_PIXELS];
    let canvas = Rect::from_size(doc.width, doc.height);
    let area = tile.rect().intersection(&canvas);
    if area.is_empty() {
        return None;
    }

    let mut ctx = TileContext {
        tile,
        canvas,
        any_source: false,
    };
    composite_children(
        &doc.root.children,
        &mut buffer,
        &mut ctx,
        doc.root.opacity,
        doc.root.mask.as_deref(),
        doc.root.visible,
    );

    if !ctx.any_source {
        return None;
    }

    let mut output = Tile::transparent();
    for (index, pixel) in buffer.iter().enumerate() {
        if pixel.a <= 0.0 {
            continue;
        }
        let color = Rgba8::from_linear_premultiplied(*pixel);
        let local_x = (index % TILE_SIZE as usize) as u32;
        let local_y = (index / TILE_SIZE as usize) as u32;
        output.set(local_x, local_y, color);
    }
    Some(output)
}

/// Compose tout le document à l'échelle 1:1 (référence, goldens, export).
///
/// Fonction séquentielle volontairement simple : les mesures de performance et
/// le viewport passent par `imagin-render-cpu`.
pub fn compose_document(doc: &DocModel) -> Frame {
    let width = doc.width;
    let height = doc.height;
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let columns = width.div_ceil(TILE_SIZE);
    let rows = height.div_ceil(TILE_SIZE);
    for row in 0..rows {
        for column in 0..columns {
            let id = TileId::new(column, row);
            let Some(tile) = compose_tile(doc, id) else {
                continue;
            };
            let x0 = column * TILE_SIZE;
            let y0 = row * TILE_SIZE;
            let usable_width = (width - x0).min(TILE_SIZE);
            let usable_height = (height - y0).min(TILE_SIZE);
            for local_y in 0..usable_height {
                let destination = ((y0 + local_y) as usize * width as usize + x0 as usize) * 4;
                let source = (local_y * TILE_SIZE) as usize * 4;
                let length = usable_width as usize * 4;
                pixels[destination..destination + length]
                    .copy_from_slice(&tile.as_bytes()[source..source + length]);
            }
        }
    }
    Frame {
        width,
        height,
        pixels,
        revision: doc.revision,
    }
}

/// Rééchantillonne une frame par plus proche voisin.
///
/// Utilisé pour produire une sortie de viewport à partir des tuiles composées
/// à la résolution du document. Le filtre bilinéaire et les mipmaps sont des
/// optimisations de M9 ; M3 reste déterministe et sans halo.
pub fn resample_nearest(
    source: &[u8],
    source_width: u32,
    source_height: u32,
    out_width: u32,
    out_height: u32,
) -> Vec<u8> {
    let out_width = out_width.max(1);
    let out_height = out_height.max(1);
    if source_width == out_width && source_height == out_height {
        return source.to_vec();
    }
    let mut out = vec![0u8; out_width as usize * out_height as usize * 4];
    for y in 0..out_height {
        let sy = ((y as u64 * source_height as u64) / out_height as u64)
            .min(source_height.saturating_sub(1) as u64) as u32;
        for x in 0..out_width {
            let sx = ((x as u64 * source_width as u64) / out_width as u64)
                .min(source_width.saturating_sub(1) as u64) as u32;
            let src = ((sy * source_width + sx) as usize) * 4;
            let dst = ((y * out_width + x) as usize) * 4;
            out[dst..dst + 4].copy_from_slice(&source[src..src + 4]);
        }
    }
    out
}

struct TileContext {
    tile: TileId,
    canvas: Rect,
    any_source: bool,
}

fn composite_children(
    children: &[LayerNode],
    buffer: &mut [LinRgba],
    ctx: &mut TileContext,
    parent_opacity: f32,
    parent_mask: Option<&crate::tile::TileGrid>,
    parent_visible: bool,
) {
    if !parent_visible || parent_opacity <= 0.0 {
        return;
    }
    for child in children.iter().rev() {
        composite_node(child, buffer, ctx, parent_opacity, parent_mask);
    }
}

fn composite_node(
    node: &LayerNode,
    buffer: &mut [LinRgba],
    ctx: &mut TileContext,
    parent_opacity: f32,
    parent_mask: Option<&crate::tile::TileGrid>,
) {
    if !node.visible || node.opacity <= 0.0 {
        return;
    }
    let opacity = (node.opacity * parent_opacity).clamp(0.0, 1.0);
    match node.kind {
        NodeKind::Raster => {
            let Some(tiles) = node.content.tiles() else {
                return;
            };
            if tiles.is_empty() {
                return;
            }
            ctx.any_source = true;
            let tile_rect = ctx.tile.rect();
            let rect = tile_rect.intersection(&ctx.canvas);
            let blend = node.blend;
            let use_normal = matches!(blend, BlendMode::Normal | BlendMode::PassThrough);
            let identity = node.transform.is_identity();
            let inverse = node.transform.inverse().unwrap_or(Affine::IDENTITY);
            let grid_width = tiles.width() as i32;
            let grid_height = tiles.height() as i32;
            let mask = node.mask.as_deref();
            let parent = parent_mask;

            for y in rect.y..rect.bottom() {
                let local_y = (y - tile_rect.y) as u32;
                let source_local_y = y as u32 % TILE_SIZE;
                let row = local_y as usize * TILE_SIZE as usize;
                // Une tuile (source ou masque) est réutilisée pour tout un
                // segment horizontal : un seul accès à la carte par tuile.
                let mut cached: Option<(TileId, &Tile)> = None;
                let mut mask_cached: Option<(TileId, &Tile)> = None;
                let mut parent_cached: Option<(TileId, &Tile)> = None;
                for x in rect.x..rect.right() {
                    let local_x = (x - tile_rect.x) as u32;
                    let doc_tile = TileId::of_pixel(x as u32, y as u32);
                    let source_local_x = x as u32 % TILE_SIZE;

                    let mut factor = opacity;
                    if let Some(mask_tiles) = mask {
                        if mask_cached.map(|(id, _)| id) != Some(doc_tile) {
                            mask_cached = mask_tiles.tile(doc_tile).map(|tile| (doc_tile, &**tile));
                        }
                        if let Some((_, mask_value)) = mask_cached {
                            factor *= mask_value.get(source_local_x, source_local_y).r as f32
                                * (1.0 / 255.0);
                        }
                    }
                    if let Some(parent_tiles) = parent {
                        if parent_cached.map(|(id, _)| id) != Some(doc_tile) {
                            parent_cached =
                                parent_tiles.tile(doc_tile).map(|tile| (doc_tile, &**tile));
                        }
                        if let Some((_, mask_value)) = parent_cached {
                            factor *= mask_value.get(source_local_x, source_local_y).r as f32
                                * (1.0 / 255.0);
                        }
                    }
                    if factor <= 0.0 {
                        continue;
                    }

                    let (source_x, source_y) = if identity {
                        (x, y)
                    } else {
                        let (fx, fy) = inverse.apply(x as f32 + 0.5, y as f32 + 0.5);
                        (fx.floor() as i32, fy.floor() as i32)
                    };
                    if source_x < 0
                        || source_y < 0
                        || source_x >= grid_width
                        || source_y >= grid_height
                    {
                        continue;
                    }
                    let source_tile = TileId::of_pixel(source_x as u32, source_y as u32);
                    if cached.map(|(id, _)| id) != Some(source_tile) {
                        cached = tiles.tile(source_tile).map(|tile| (source_tile, &**tile));
                    }
                    let Some((_, tile)) = cached else {
                        continue;
                    };
                    let color = tile.get(source_x as u32 % TILE_SIZE, source_y as u32 % TILE_SIZE);
                    if color.a == 0 {
                        continue;
                    }
                    let source = color.to_linear_premultiplied();
                    let source = if factor >= 1.0 {
                        source
                    } else {
                        source.with_alpha(factor)
                    };
                    let index = row + local_x as usize;
                    let backdrop = buffer[index];
                    buffer[index] = if use_normal {
                        normal(backdrop, source)
                    } else {
                        composite(backdrop, source, blend)
                    };
                }
            }
        }
        NodeKind::Group => {
            let flattened = matches!(node.blend, BlendMode::Normal | BlendMode::PassThrough)
                && node.opacity >= 1.0
                && node.mask.is_none()
                && parent_mask.is_none();
            if flattened {
                composite_children(
                    &node.children,
                    buffer,
                    ctx,
                    opacity,
                    parent_mask,
                    node.visible,
                );
            } else {
                let mut inner = vec![LinRgba::TRANSPARENT; TILE_PIXELS];
                composite_children(&node.children, &mut inner, ctx, 1.0, None, node.visible);
                let mask_tile = node.mask.as_ref().and_then(|mask| mask.tile(ctx.tile));
                let parent_mask_tile = parent_mask.and_then(|mask| mask.tile(ctx.tile));
                let rect = ctx.tile.rect().intersection(&ctx.canvas);
                let blend = if node.blend == BlendMode::PassThrough {
                    BlendMode::Normal
                } else {
                    node.blend
                };
                for y in rect.y..rect.bottom() {
                    let local_y = (y - ctx.tile.rect().y) as u32;
                    let row = local_y as usize * TILE_SIZE as usize;
                    for x in rect.x..rect.right() {
                        let local_x = (x - ctx.tile.rect().x) as u32;
                        let index = row + local_x as usize;
                        let mut factor = opacity;
                        if let Some(mask) = mask_tile {
                            factor *= mask.get(local_x, local_y).r as f32 * (1.0 / 255.0);
                        }
                        if let Some(mask) = parent_mask_tile {
                            factor *= mask.get(local_x, local_y).r as f32 * (1.0 / 255.0);
                        }
                        let source = inner[index];
                        if source.a <= 0.0 || factor <= 0.0 {
                            continue;
                        }
                        let source = source.with_alpha(factor);
                        let backdrop = buffer[index];
                        buffer[index] = if blend == BlendMode::Normal {
                            normal(backdrop, source)
                        } else {
                            composite(backdrop, source, blend)
                        };
                    }
                }
            }
        }
        // Le texte est rasterisé en M7, les réglages composés en M5.
        NodeKind::Text | NodeKind::Adjustment => {}
    }
}

/// Source-over en prémultiplié linéaire (chemin chaud, sans division).
#[inline]
fn normal(backdrop: LinRgba, source: LinRgba) -> LinRgba {
    let inverse = 1.0 - source.a;
    LinRgba {
        r: source.r + backdrop.r * inverse,
        g: source.g + backdrop.g * inverse,
        b: source.b + backdrop.b * inverse,
        a: source.a + backdrop.a * inverse,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::Layer;
    use crate::tree::ContentMap;
    use std::sync::Arc;

    fn model_with(layers: Vec<Layer>, content: ContentMap) -> DocModel {
        DocModel::from_layers(256, 256, &layers, &content, 1)
    }

    fn solid(width: u32, height: u32, color: Rgba8) -> Arc<crate::tile::TileGrid> {
        Arc::new(crate::tile::TileGrid::from_fn(width, height, |_, _| color))
    }

    fn pixel(frame: &Frame, x: u32, y: u32) -> Rgba8 {
        let offset = ((y * frame.width + x) as usize) * 4;
        Rgba8::new(
            frame.pixels[offset],
            frame.pixels[offset + 1],
            frame.pixels[offset + 2],
            frame.pixels[offset + 3],
        )
    }

    #[test]
    fn document_vide_est_transparent() {
        let doc = DocModel::empty(256, 256, 0);
        let frame = compose_document(&doc);
        assert_eq!(frame.pixels.len(), 256 * 256 * 4);
        assert!(frame.pixels.iter().all(|value| *value == 0));
        assert!(compose_tile(&doc, TileId::new(0, 0)).is_none());
    }

    #[test]
    fn calque_unique_opaque_conserve_la_couleur() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(256, 256, Rgba8::rgb(200, 40, 80)));
        let layers = vec![Layer::new("l", "L", crate::layer::LayerKind::Raster)];
        let doc = model_with(layers, content);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 0, 0), Rgba8::rgb(200, 40, 80));
        assert_eq!(pixel(&frame, 255, 255), Rgba8::rgb(200, 40, 80));
    }

    #[test]
    fn ordre_de_peinture_du_haut_vers_le_bas() {
        let mut content = ContentMap::new();
        content.set_raster("top", solid(256, 256, Rgba8::WHITE));
        content.set_raster("bottom", solid(256, 256, Rgba8::BLACK));
        let layers = vec![
            Layer::new("top", "Haut", crate::layer::LayerKind::Raster),
            Layer::new("bottom", "Bas", crate::layer::LayerKind::Raster),
        ];
        let doc = model_with(layers, content);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 10, 10), Rgba8::WHITE);
    }

    #[test]
    fn opacite_et_visibilite() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(256, 256, Rgba8::WHITE));
        let mut layer = Layer::new("l", "L", crate::layer::LayerKind::Raster);
        layer.opacity = 0.5;
        let doc = model_with(vec![layer], content);
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 0, 0).a, 128);

        let mut content = ContentMap::new();
        content.set_raster("l", solid(256, 256, Rgba8::WHITE));
        let mut layer = Layer::new("l", "L", crate::layer::LayerKind::Raster);
        layer.visible = false;
        let doc = model_with(vec![layer], content);
        assert!(compose_document(&doc)
            .pixels
            .iter()
            .all(|value| *value == 0));
    }

    #[test]
    fn masque_multiplie_l_alpha() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(256, 256, Rgba8::WHITE));
        let mask = Arc::new(crate::tile::TileGrid::from_fn(256, 256, |x, _| {
            if x < 128 {
                Rgba8::WHITE
            } else {
                Rgba8::BLACK
            }
        }));
        content.set_mask("l", mask);
        let layers = vec![Layer::new("l", "L", crate::layer::LayerKind::Raster)];
        let frame = compose_document(&model_with(layers, content));
        assert_eq!(pixel(&frame, 10, 10).a, 255);
        assert_eq!(pixel(&frame, 200, 10).a, 0);
    }

    #[test]
    fn groupe_isole_applique_son_opacite_une_seule_fois() {
        // Deux calques opaques qui se recouvrent dans un groupe à 50 % : le
        // groupe isolé doit produire un aplat à 50 % d'alpha, pas deux
        // compositions successives.
        let mut content = ContentMap::new();
        content.set_raster("a", solid(256, 256, Rgba8::WHITE));
        content.set_raster("b", solid(256, 256, Rgba8::WHITE));
        let mut group = Layer::new("g", "Groupe", crate::layer::LayerKind::Group);
        group.opacity = 0.5;
        let layers = vec![
            group,
            Layer::new("a", "A", crate::layer::LayerKind::Raster).with_depth(1),
            Layer::new("b", "B", crate::layer::LayerKind::Raster).with_depth(1),
        ];
        let frame = compose_document(&model_with(layers, content));
        assert_eq!(pixel(&frame, 4, 4).a, 128);
        assert_eq!(pixel(&frame, 4, 4).r, 255);
    }

    #[test]
    fn mode_produit() {
        let mut content = ContentMap::new();
        content.set_raster("top", solid(256, 256, Rgba8::rgb(128, 128, 128)));
        content.set_raster("bottom", solid(256, 256, Rgba8::WHITE));
        let mut top = Layer::new("top", "Haut", crate::layer::LayerKind::Raster);
        top.blend = "Produit".to_string();
        let layers = vec![
            top,
            Layer::new("bottom", "Bas", crate::layer::LayerKind::Raster),
        ];
        let frame = compose_document(&model_with(layers, content));
        let value = pixel(&frame, 0, 0).r;
        // 128 sRGB ≈ 0,216 linéaire ; multiplié par 1 puis reconverti.
        assert!((127..=129).contains(&value));
    }

    #[test]
    fn translation_entieres() {
        let grid = Arc::new(crate::tile::TileGrid::from_fn(64, 64, |_, _| Rgba8::WHITE));
        let mut content = ContentMap::new();
        content.set_raster("l", grid);
        let layer = Layer::new("l", "L", crate::layer::LayerKind::Raster);
        let doc = DocModel::from_layers(256, 256, &[layer], &content, 1);
        // Sans translation, la zone 0..64 est blanche.
        let frame = compose_document(&doc);
        assert_eq!(pixel(&frame, 10, 10), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 100, 100), Rgba8::TRANSPARENT);

        // Avec une translation entière, le contenu se décale sans perte.
        let mut translated = DocModel::from_layers(
            256,
            256,
            &[Layer::new("l", "L", crate::layer::LayerKind::Raster)],
            &content,
            2,
        );
        translated.root.children[0].transform = crate::geom::Affine::translation(50.0, 20.0);
        let frame = compose_document(&translated);
        assert_eq!(pixel(&frame, 60, 30), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 10, 10), Rgba8::TRANSPARENT);
    }

    #[test]
    fn reechantillonnage_plus_proche_voisin() {
        let source = vec![
            1, 2, 3, 255, 4, 5, 6, 255, //
            7, 8, 9, 255, 10, 11, 12, 255,
        ];
        let out = resample_nearest(&source, 2, 2, 1, 1);
        assert_eq!(out, vec![1, 2, 3, 255]);
        let same = resample_nearest(&source, 2, 2, 2, 2);
        assert_eq!(same, source);
        assert_eq!(resample_nearest(&source, 2, 2, 4, 4).len(), 64);
    }

    #[test]
    fn viewport_geometrie() {
        let viewport = Viewport::fit(1000, 500, 500, 250);
        assert_eq!(viewport.step_x(), 2.0);
        assert_eq!(viewport.step_y(), 2.0);
        assert_eq!(viewport.doc_rect(), Rect::from_size(1000, 500));
        let fractional = Viewport {
            x: 0.5,
            y: 0.25,
            width: 10.0,
            height: 10.0,
            out_width: 20,
            out_height: 20,
        };
        assert_eq!(fractional.doc_rect(), Rect::new(0, 0, 11, 11));
        assert_eq!(fractional.output_size(), (20, 20));
    }
}
