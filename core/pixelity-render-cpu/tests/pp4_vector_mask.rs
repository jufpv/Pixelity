//! PP.4 — masques vectoriels appliqués aux calques non-Fill (raster, groupe)
//! et combinaison avec un masque bitmap : rendu CPU de référence.

use std::sync::Arc;

use pixelity_app::ports::{Frame, Renderer};
use pixelity_core::{
    ContentMap, DocModel, FillRule, Layer, LayerKind, PathNode, Rgba8, Subpath, TileGrid, Vec2,
    VectorData, VectorPath,
};
use pixelity_render_cpu::{CpuAssetCache, CpuRenderer};

fn rect_path(x: f32, y: f32, width: f32, height: f32) -> VectorPath {
    VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(x, y)),
                PathNode::corner(Vec2::new(x + width, y)),
                PathNode::corner(Vec2::new(x + width, y + height)),
                PathNode::corner(Vec2::new(x, y + height)),
            ],
            closed: true,
        }],
    }
}

fn vector_mask(x: f32, y: f32, width: f32, height: f32) -> VectorData {
    VectorData {
        shape: None,
        path: rect_path(x, y, width, height),
        fill: None,
        stroke: None,
        fill_rule: FillRule::NonZero,
        fills: Vec::new(),
        strokes: Vec::new(),
    }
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

const WIDTH: u32 = 64;
const HEIGHT: u32 = 48;
const COLOR: Rgba8 = Rgba8::rgb(210, 60, 40);

fn raster_content() -> ContentMap {
    let mut content = ContentMap::new();
    content.set_raster(
        "calque",
        Arc::new(TileGrid::from_fn(WIDTH, HEIGHT, |_, _| COLOR)),
    );
    content
}

fn render(layers: &[Layer], content: &ContentMap) -> Frame {
    let doc = DocModel::from_layers(WIDTH, HEIGHT, layers, content, 1);
    let mut renderer = CpuRenderer::new();
    renderer.render_document(&doc).expect("rendu document")
}

#[test]
fn masque_vectoriel_limite_la_visibilite_du_calque_raster() {
    let content = raster_content();
    let unmasked = render(
        &[Layer::new("calque", "Raster", LayerKind::Raster)],
        &content,
    );
    for (x, y) in [(0, 0), (24, 16), (63, 47), (40, 30)] {
        assert_eq!(pixel(&unmasked, x, y), COLOR, "sans masque ({x},{y})");
    }

    let masked_layer = Layer::new("calque", "Raster", LayerKind::Raster)
        .with_vector_mask(vector_mask(16.0, 12.0, 32.0, 24.0));
    let frame = render(&[masked_layer], &content);

    // Intérieur du tracé : pixels opaques de la couleur du calque.
    for (x, y) in [(17, 13), (24, 20), (40, 30), (46, 34)] {
        assert_eq!(pixel(&frame, x, y), COLOR, "intérieur ({x},{y})");
    }
    // Extérieur du tracé : totalement masqué.
    for (x, y) in [(0, 0), (10, 20), (32, 4), (55, 24), (32, 44)] {
        assert_eq!(pixel(&frame, x, y).a, 0, "extérieur ({x},{y})");
    }
}

#[test]
fn options_du_masque_vectoriel_densite_inversion_plume_et_desactivation() {
    let content = raster_content();

    // Inversion : la zone du tracé devient invisible, l'extérieur visible.
    let mut inverted = Layer::new("calque", "Raster", LayerKind::Raster)
        .with_vector_mask(vector_mask(16.0, 12.0, 32.0, 24.0));
    inverted.mask_inverted = true;
    let frame = render(&[inverted], &content);
    assert_eq!(pixel(&frame, 32, 24).a, 0);
    assert_eq!(pixel(&frame, 4, 4), COLOR);

    // Densité 0,5 : l'intérieur reste opaque, l'extérieur devient semi-visible.
    let mut density = Layer::new("calque", "Raster", LayerKind::Raster)
        .with_vector_mask(vector_mask(16.0, 12.0, 32.0, 24.0));
    density.mask_density = 0.5;
    let frame = render(&[density], &content);
    assert_eq!(pixel(&frame, 32, 24), COLOR);
    let outside = pixel(&frame, 4, 4);
    assert!(
        (127..=129).contains(&outside.a),
        "densité 0,5 extérieur : alpha={}",
        outside.a
    );

    // Plume : le bord du tracé est adouci (alpha intermédiaire).
    let mut feather = Layer::new("calque", "Raster", LayerKind::Raster)
        .with_vector_mask(vector_mask(16.0, 12.0, 32.0, 24.0));
    feather.mask_feather = 2.0;
    let frame = render(&[feather], &content);
    assert_eq!(pixel(&frame, 32, 24), COLOR);
    assert_eq!(pixel(&frame, 4, 4).a, 0);
    let edge = pixel(&frame, 15, 24).a;
    assert!(edge > 0 && edge < 255, "bord plume non adouci : {edge}");

    // Masque désactivé : le calque redevient entièrement visible.
    let mut disabled = Layer::new("calque", "Raster", LayerKind::Raster)
        .with_vector_mask(vector_mask(16.0, 12.0, 32.0, 24.0));
    disabled.mask_disabled = true;
    let frame = render(&[disabled], &content);
    for (x, y) in [(0, 0), (32, 24), (63, 47)] {
        assert_eq!(pixel(&frame, x, y), COLOR, "désactivé ({x},{y})");
    }
}

#[test]
fn masque_vectoriel_de_groupe_agit_comme_un_masque_de_groupe() {
    let content = raster_content();
    let group = Layer::new("groupe", "Groupe", LayerKind::Group)
        .with_vector_mask(vector_mask(16.0, 12.0, 32.0, 24.0));
    let child = Layer::new("calque", "Raster", LayerKind::Raster).with_depth(1);
    let frame = render(&[group, child], &content);
    assert_eq!(pixel(&frame, 32, 24), COLOR);
    assert_eq!(pixel(&frame, 4, 4).a, 0);

    // Inversion sur le groupe.
    let mut inverted = Layer::new("groupe", "Groupe", LayerKind::Group)
        .with_vector_mask(vector_mask(16.0, 12.0, 32.0, 24.0));
    inverted.mask_inverted = true;
    let child = Layer::new("calque", "Raster", LayerKind::Raster).with_depth(1);
    let frame = render(&[inverted, child], &content);
    assert_eq!(pixel(&frame, 32, 24).a, 0);
    assert_eq!(pixel(&frame, 4, 4), COLOR);
}

#[test]
fn masques_bitmap_et_vectoriel_se_multiplient() {
    let mut content = raster_content();
    let bitmap = Arc::new(TileGrid::from_fn(WIDTH, HEIGHT, |_, _| {
        Rgba8::new(128, 128, 128, 255)
    }));
    content.set_mask("calque", bitmap);
    let layer = Layer::new("calque", "Raster", LayerKind::Raster)
        .with_vector_mask(vector_mask(16.0, 12.0, 32.0, 24.0));
    let frame = render(&[layer], &content);

    // Dans le tracé : couverture bitmap (128/255) × couverture vectorielle (1).
    let inside = pixel(&frame, 32, 24);
    assert!(
        (126..=130).contains(&inside.a),
        "produit des masques : alpha={}",
        inside.a
    );
    // Hors du tracé : le masque vectoriel annule la couverture.
    assert_eq!(pixel(&frame, 4, 4).a, 0);
}

#[test]
fn cache_des_masques_vectoriels_reutilise_et_invalide() {
    let content = raster_content();
    let make_doc = |mask| {
        let layer = Layer::new("calque", "Raster", LayerKind::Raster).with_vector_mask(mask);
        DocModel::from_layers(WIDTH, HEIGHT, &[layer], &content, 1)
    };
    let mut cache = CpuAssetCache::new();
    let doc = make_doc(vector_mask(16.0, 12.0, 32.0, 24.0));
    let (_, _, masks) = cache.prepare_with_source_space_and_masks(&doc);
    let first = Arc::clone(masks.get("calque").expect("masque préparé"));
    let built = cache.masks_built_count();
    assert_eq!(built, 1);

    let (_, _, masks) = cache.prepare_with_source_space_and_masks(&doc);
    let second = Arc::clone(masks.get("calque").expect("masque préparé"));
    assert!(Arc::ptr_eq(&first, &second), "masque inchangé réutilisé");
    assert_eq!(cache.masks_built_count(), 1);

    let changed = make_doc(vector_mask(8.0, 8.0, 40.0, 40.0));
    let (_, _, masks) = cache.prepare_with_source_space_and_masks(&changed);
    let third = Arc::clone(masks.get("calque").expect("masque préparé"));
    assert!(!Arc::ptr_eq(&first, &third), "masque modifié reconstruit");
    assert_eq!(cache.masks_built_count(), 2);
}
