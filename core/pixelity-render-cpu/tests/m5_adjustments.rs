//! Intégration M5 dans le rendu CPU : calques de réglage et profils couleur.
//!
//! Vérifie que le compositeur public (`compose_document`, `compose_tile`) et
//! le renderer parallèle (`CpuRenderer`) appliquent les réglages non
//! destructifs et le profil colorimétrique du document, y compris à travers
//! plusieurs tuiles et une vue recadrée.

mod support;

use std::sync::Arc;

use pixelity_app::ports::{RenderRequest, Renderer};
use pixelity_core::{
    compose_document, compose_tile, AdjustmentInfo, AdjustmentOp, Affine, ColorProfile, ContentMap,
    ControlStore, DocModel, Layer, LayerKind, Rgba8, TileGrid, TileId, Viewport,
};
use pixelity_render_cpu::CpuRenderer;

use support::frame_pixel;

fn exposure_op(exposure: f64) -> AdjustmentOp {
    let info = AdjustmentInfo::new("exposure", "Exposition", "Lumière", "Test M5");
    let mut controls = ControlStore::new();
    controls.set_number("adj:x", "exposure", exposure);
    AdjustmentOp::resolve(&info, "adj:x", &controls)
}

fn render_request(doc: &DocModel) -> RenderRequest {
    RenderRequest {
        viewport: Viewport::fit(doc.width, doc.height, doc.width, doc.height),
        dirty: Vec::new(),
    }
}

#[test]
fn reglage_multituile_et_renderer_identiques() {
    let (width, height) = (520, 300);
    let base = Rgba8::rgb(90, 120, 150);
    let mut content = ContentMap::new();
    content.set_raster("bas", support::solid(width, height, base));
    let layers = vec![
        Layer::new("reglage", "Réglage", LayerKind::Adjustment),
        Layer::new("bas", "Bas", LayerKind::Raster),
    ];
    let adjustments = vec![("reglage".to_string(), exposure_op(1.0))];
    let doc = DocModel::from_layers_with_render(
        width,
        height,
        width,
        height,
        Affine::IDENTITY,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        7,
    );
    let frame = compose_document(&doc);

    let original = base.to_linear_premultiplied();
    let adjusted = pixelity_core::LinRgba {
        r: (original.r * 2.0).clamp(0.0, original.a),
        g: (original.g * 2.0).clamp(0.0, original.a),
        b: (original.b * 2.0).clamp(0.0, original.a),
        a: original.a,
    };
    let expected = Rgba8::from_linear_premultiplied(adjusted);
    for (x, y) in [(0, 0), (255, 255), (256, 255), (300, 20), (519, 299)] {
        assert_eq!(frame_pixel(&frame, x, y), expected, "pixel ({x}, {y})");
    }
    assert!(frame.pixels.chunks_exact(4).all(|pixel| {
        pixel[0] == expected.r
            && pixel[1] == expected.g
            && pixel[2] == expected.b
            && pixel[3] == expected.a
    }));

    let tile = compose_tile(&doc, TileId::new(1, 1)).expect("tuile (1, 1)");
    assert_eq!(tile.get(20, 20), expected);

    let mut renderer = CpuRenderer::new();
    let rendered = renderer
        .render_viewport(&doc, &render_request(&doc))
        .expect("rendu viewport 1:1");
    assert_eq!(rendered.pixels, frame.pixels);
}

#[test]
fn reglage_masque_suit_la_vue() {
    let (width, height) = (128, 128);
    let base = Rgba8::rgb(100, 100, 100);
    let mut content = ContentMap::new();
    content.set_raster("bas", support::solid(256, 256, base));
    content.set_mask(
        "reglage",
        Arc::new(TileGrid::from_fn(256, 256, |x, _| {
            if x < 64 {
                Rgba8::WHITE
            } else {
                Rgba8::BLACK
            }
        })),
    );
    let layers = vec![
        Layer::new("reglage", "Réglage", LayerKind::Adjustment),
        Layer::new("bas", "Bas", LayerKind::Raster),
    ];
    let adjustments = vec![("reglage".to_string(), exposure_op(1.0))];
    let view = Affine::translation(32.0, 16.0);
    let doc = DocModel::from_layers_with_render(
        width,
        height,
        256,
        256,
        view,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        1,
    );
    let frame = compose_document(&doc);
    // Le masque est lu dans l'espace source : x source < 64, soit x sortie < 32.
    assert!(frame_pixel(&frame, 10, 10).r > base.r);
    assert_eq!(frame_pixel(&frame, 40, 10), base);
}

#[test]
fn inversion_du_canal_alpha_par_un_calque_de_reglage() {
    let (width, height) = (64, 64);
    let mut content = ContentMap::new();
    content.set_raster("bas", support::solid(width, height, Rgba8::WHITE));
    let info = AdjustmentInfo::new("invert", "Inversion", "Couleur", "Test M5");
    let mut controls = ControlStore::new();
    controls.set_choice("adj:x", "channel", "Alpha");
    let op = AdjustmentOp::resolve(&info, "adj:x", &controls);
    let mut layers = vec![
        Layer::new("reglage", "Réglage", LayerKind::Adjustment),
        Layer::new("bas", "Bas", LayerKind::Raster),
    ];
    let adjustments = vec![("reglage".to_string(), op)];
    let doc = DocModel::from_layers_with_render(
        width,
        height,
        width,
        height,
        Affine::IDENTITY,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        4,
    );
    let frame = compose_document(&doc);
    assert_eq!(
        frame_pixel(&frame, 10, 10).a,
        0,
        "alpha opaque inversé en transparent"
    );

    // Opacité 0,5 : l'alpha est mélangé (0,5) et la couleur droite reste blanche.
    layers[0].opacity = 0.5;
    let doc = DocModel::from_layers_with_render(
        width,
        height,
        width,
        height,
        Affine::IDENTITY,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        5,
    );
    let frame = compose_document(&doc);
    let half = frame_pixel(&frame, 10, 10);
    assert_eq!(half.a, 128);
    assert_eq!(half.r, 255);
    assert_eq!(half.g, 255);
    assert_eq!(half.b, 255);
}

#[test]
fn profil_couleur_transmis_au_renderer() {
    let (width, height) = (320, 256);
    let color = Rgba8::rgb(30, 200, 90);
    let mut content = ContentMap::new();
    content.set_raster("l", support::solid(width, height, color));
    let layers = [support::raster("l")];
    let doc = DocModel::from_layers_with_render(
        width,
        height,
        width,
        height,
        Affine::IDENTITY,
        ColorProfile::DisplayP3,
        &layers,
        &content,
        &[],
        3,
    );
    let expected =
        Rgba8::from_linear_premultiplied(color.to_linear_premultiplied_in(ColorProfile::DisplayP3));
    let frame = compose_document(&doc);
    assert_eq!(frame_pixel(&frame, 12, 34), expected);
    let mut renderer = CpuRenderer::new();
    let rendered = renderer
        .render_viewport(&doc, &render_request(&doc))
        .expect("rendu viewport");
    assert_eq!(rendered.pixels, frame.pixels);
}
