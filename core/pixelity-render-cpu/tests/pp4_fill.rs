//! PP.4 — calques de remplissage (couleur unie / dégradé) et masques
//! vectoriels : rendu CPU de référence.

use pixelity_app::ports::Renderer;
use pixelity_core::{
    ContentMap, DocModel, Fill, FillRule, GradientStop, Layer, LayerKind, PathNode, Rgba8, Subpath,
    Vec2, VectorData, VectorPath,
};
use pixelity_render_cpu::CpuRenderer;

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

fn mask(path: VectorPath) -> VectorData {
    VectorData {
        shape: None,
        path,
        fill: None,
        stroke: None,
        fill_rule: FillRule::NonZero,
        fills: Vec::new(),
        strokes: Vec::new(),
    }
}

fn pixel(frame: &pixelity_app::ports::Frame, x: u32, y: u32) -> Rgba8 {
    let offset = ((y * frame.width + x) as usize) * 4;
    Rgba8::new(
        frame.pixels[offset],
        frame.pixels[offset + 1],
        frame.pixels[offset + 2],
        frame.pixels[offset + 3],
    )
}

fn render(layer: Layer) -> pixelity_app::ports::Frame {
    let doc = DocModel::from_layers(64, 48, &[layer], &ContentMap::new(), 1);
    let mut renderer = CpuRenderer::new();
    renderer.render_document(&doc).expect("rendu document")
}

#[test]
fn calque_de_remplissage_unie_sans_masque_couvre_le_canevas() {
    let color = Rgba8::rgb(200, 50, 80);
    let layer = Layer::new("fill", "Remplissage", LayerKind::Fill).with_fill(Fill::Solid(color));
    let frame = render(layer);
    for (x, y) in [(0, 0), (32, 24), (63, 47), (10, 40)] {
        assert_eq!(pixel(&frame, x, y), color, "pixel ({x},{y})");
    }

    // Opacité de remplissage distincte : alpha réduit sans changer la teinte.
    let mut half = Layer::new("fill", "Remplissage", LayerKind::Fill).with_fill(Fill::Solid(color));
    half.fill_opacity = 0.5;
    let frame = render(half);
    let center = pixel(&frame, 32, 24);
    assert_eq!((center.r, center.g, center.b), (color.r, color.g, color.b));
    assert!((center.a as i32 - 128).abs() <= 1, "alpha={}", center.a);
}

#[test]
fn calque_de_remplissage_degrade_borne_par_masque_vectoriel() {
    let gradient = Fill::LinearGradient {
        start: Vec2::new(16.0, 24.0),
        end: Vec2::new(48.0, 24.0),
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Rgba8::rgb(255, 0, 0),
            },
            GradientStop {
                offset: 1.0,
                color: Rgba8::rgb(0, 0, 255),
            },
        ],
    };
    let layer = Layer::new("fill", "Dégradé", LayerKind::Fill)
        .with_fill(gradient)
        .with_vector_mask(mask(rect_path(16.0, 12.0, 32.0, 24.0)));
    let frame = render(layer);

    // Hors du rectangle : transparent.
    assert_eq!(pixel(&frame, 4, 4).a, 0);
    assert_eq!(pixel(&frame, 55, 24).a, 0);
    assert_eq!(pixel(&frame, 32, 4).a, 0);

    // Dans le rectangle : dégradé rouge → bleu.
    let left = pixel(&frame, 20, 24);
    let right = pixel(&frame, 44, 24);
    assert!(left.a > 240 && right.a > 240);
    assert!(left.r > left.b + 80, "gauche rouge: {left:?}");
    assert!(right.b > right.r + 80, "droite bleue: {right:?}");
}

#[test]
fn calque_de_remplissage_respecte_la_transformation_et_le_clipping_partiel() {
    let color = Rgba8::rgb(30, 180, 90);
    let mut layer = Layer::new("fill", "Remplissage", LayerKind::Fill)
        .with_fill(Fill::Solid(color))
        .with_vector_mask(mask(rect_path(0.0, 0.0, 16.0, 16.0)));
    layer.transform = pixelity_core::Affine::translation(20.0, 10.0);
    let frame = render(layer);
    assert_eq!(pixel(&frame, 5, 5).a, 0);
    assert_eq!(pixel(&frame, 24, 14), color);
    assert_eq!(pixel(&frame, 40, 30).a, 0);
}
