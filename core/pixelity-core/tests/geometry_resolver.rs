//! Résolveur géométrique unique : repère monde des calques (groupes compris),
//! résolution forme/tracé et invariants finis des données vectorielles.

use pixelity_core::{
    layer_frame_in, Affine, Fill, FillRule, Layer, LayerKind, PathNode, PathStroke, Rect, Rgba8,
    ShapeGeometry, ShapeKind, Subpath, Vec2, VectorData, VectorPath,
};

fn unit_square() -> VectorPath {
    VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(0.0, 0.0)),
                PathNode::corner(Vec2::new(10.0, 0.0)),
                PathNode::corner(Vec2::new(10.0, 10.0)),
                PathNode::corner(Vec2::new(0.0, 10.0)),
            ],
            closed: true,
        }],
    }
}

#[test]
fn layer_frame_compose_groupe_parent_puis_calque_local() {
    let parent = Affine::translation(10.0, 20.0) * Affine::scale(2.0);
    let local = Affine::translation(5.0, 6.0) * Affine::rotation(0.0);
    let layers = vec![
        Layer::new("g", "Groupe", LayerKind::Group).with_transform(parent),
        Layer::new("c", "Enfant", LayerKind::Vector)
            .with_depth(1)
            .with_transform(local)
            .with_vector(VectorData {
                shape: None,
                path: unit_square(),
                fill: None,
                stroke: None,
                fill_rule: FillRule::NonZero,

                fills: Vec::new(),
                strokes: Vec::new(),
            }),
    ];
    let frame = layer_frame_in(&layers, "c").expect("repère du calque");
    assert_eq!(frame.to_document(), parent * local);
    let inverse = frame.from_document().expect("inversible");
    assert_eq!(inverse * frame.to_document(), Affine::IDENTITY);
    assert_eq!(
        frame.path_to_document(&unit_square()),
        unit_square().transformed(frame.to_document())
    );
    let roundtrip = frame
        .path_from_document(&frame.path_to_document(&unit_square()))
        .expect("retour local");
    assert_eq!(roundtrip, unit_square());
}

#[test]
fn resolved_vector_normalise_forme_et_resout_en_document() {
    let shape = ShapeGeometry::new(ShapeKind::Rectangle, Rect::new(4, 8, 20, 10));
    let mut data = VectorData {
        shape: Some(shape),
        path: VectorPath::new(),
        fill: Some(Fill::Solid(Rgba8::WHITE)),
        stroke: None,
        fill_rule: FillRule::EvenOdd,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    assert_eq!(data.resolved_path(), shape.to_path());
    data.normalize_geometry();
    assert_eq!(data.path, shape.to_path());
    let frame = layer_frame_in(
        &[Layer::new("l", "Rectangle", LayerKind::Vector)
            .with_transform(Affine::translation(30.0, 40.0))
            .with_vector(data.clone())],
        "l",
    )
    .expect("repère");
    let resolved = data.resolve_in(frame);
    assert_eq!(resolved.fill_rule(), FillRule::EvenOdd);
    assert_eq!(
        resolved.path_in_document(),
        data.path.transformed(Affine::translation(30.0, 40.0))
    );
    assert_eq!(
        resolved.path_from_document(&resolved.path_in_document()),
        Some(data.path.clone())
    );
}

#[test]
fn invariants_vectoriels_refusent_les_valeurs_non_finies() {
    let mut data = VectorData {
        shape: None,
        path: unit_square(),
        fill: Some(Fill::LinearGradient {
            start: Vec2::new(0.0, 0.0),
            end: Vec2::new(10.0, 0.0),
            stops: vec![pixelity_core::GradientStop {
                offset: 0.0,
                color: Rgba8::WHITE,
            }],
        }),
        stroke: Some(PathStroke {
            color: Rgba8::WHITE,
            width: 2.0,
            cap: Default::default(),
            join: Default::default(),
            dash: vec![4.0, 2.0],
            gradient: None,

            opacity: 1.0,
        }),
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    assert!(data.is_valid());

    data.path.subpaths[0].nodes[0].point = Vec2::new(f32::NAN, 0.0);
    assert!(!data.is_valid());
    data.path = unit_square();

    data.fill = Some(Fill::RadialGradient {
        center: Vec2::new(0.0, 0.0),
        radius: 0.0,
        stops: vec![pixelity_core::GradientStop {
            offset: 0.0,
            color: Rgba8::WHITE,
        }],
    });
    assert!(!data.is_valid());
    data.fill = None;

    data.stroke.as_mut().expect("contour").width = f32::INFINITY;
    assert!(!data.is_valid());
    data.stroke = None;

    data.shape = Some(ShapeGeometry {
        kind: ShapeKind::RoundedRectangle,
        rect: Rect::new(0, 0, 10, 10),
        corner_radius: f32::NAN,
        sides: 5,
        inner_ratio: 0.5,
    });
    assert!(!data.is_valid());
}
