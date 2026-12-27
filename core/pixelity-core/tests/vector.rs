use std::f32::consts::PI;

use pixelity_core::{
    Affine, BooleanOp, DropShadow, Fill, FillRule, GradientStop, LayerStyle, LineCap, LineJoin,
    PathNode, Rect, Rgba8, ShapeGeometry, ShapeKind, StrokePosition, StyleStroke, Subpath,
    TextData, Vec2, VectorPath,
};

fn approx(a: f32, b: f32, epsilon: f32) -> bool {
    (a - b).abs() <= epsilon
}

fn assert_close(a: Vec2, b: Vec2, epsilon: f32) {
    assert!(
        approx(a.x, b.x, epsilon) && approx(a.y, b.y, epsilon),
        "{a:?} != {b:?} (tolérance {epsilon})"
    );
}

fn shape_path(kind: ShapeKind, rect: Rect) -> VectorPath {
    ShapeGeometry::new(kind, rect).to_path()
}

fn polygon_area(points: &[Vec2]) -> f32 {
    if points.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for (index, point) in points.iter().enumerate() {
        let next = points[(index + 1) % points.len()];
        sum += point.x * next.y - next.x * point.y;
    }
    sum.abs() * 0.5
}

fn flattened_bounds(polylines: &[Vec<Vec2>]) -> (Vec2, Vec2) {
    let mut min = Vec2::new(f32::INFINITY, f32::INFINITY);
    let mut max = Vec2::new(f32::NEG_INFINITY, f32::NEG_INFINITY);
    for line in polylines {
        for point in line {
            min.x = min.x.min(point.x);
            min.y = min.y.min(point.y);
            max.x = max.x.max(point.x);
            max.y = max.y.max(point.y);
        }
    }
    (min, max)
}

fn manual_path(subpaths: Vec<Subpath>) -> VectorPath {
    VectorPath { subpaths }
}

fn closed_subpath(points: &[(f32, f32)]) -> Subpath {
    Subpath {
        nodes: points
            .iter()
            .map(|&(x, y)| PathNode::corner(Vec2::new(x, y)))
            .collect(),
        closed: true,
    }
}

#[test]
fn toutes_les_formes_sont_dans_le_rectangle_et_non_vides() {
    let rect = Rect::new(10, 20, 200, 120);
    for kind in ShapeKind::ALL {
        let path = shape_path(kind, rect);
        assert!(!path.subpaths.is_empty(), "{kind:?}");
        assert_eq!(path.bounds(), rect, "{kind:?}");
        for subpath in &path.subpaths {
            assert!(!subpath.nodes.is_empty(), "{kind:?}");
            assert_eq!(subpath.closed, kind != ShapeKind::Line, "{kind:?}");
            for node in &subpath.nodes {
                assert!(node.point.is_finite(), "{kind:?}");
                assert!((rect.x as f32..=rect.right() as f32).contains(&node.point.x));
                assert!((rect.y as f32..=rect.bottom() as f32).contains(&node.point.y));
            }
        }
        let flattened = path.flatten(0.5);
        assert_eq!(flattened.len(), 1, "{kind:?}");
        assert!(flattened[0].len() >= 2, "{kind:?}");
        let (min, max) = flattened_bounds(&flattened);
        assert!(min.x >= rect.x as f32 - 0.01, "{kind:?}");
        assert!(min.y >= rect.y as f32 - 0.01, "{kind:?}");
        assert!(max.x <= rect.right() as f32 + 0.01, "{kind:?}");
        assert!(max.y <= rect.bottom() as f32 + 0.01, "{kind:?}");
        for point in &flattened[0] {
            assert!(point.is_finite(), "{kind:?}");
        }
    }
}

#[test]
fn nombre_de_noeuds_et_conventions_des_formes() {
    let rect = Rect::new(0, 0, 200, 100);
    let expected = [
        (ShapeKind::Rectangle, 4),
        (ShapeKind::RoundedRectangle, 4),
        (ShapeKind::Ellipse, 4),
        (ShapeKind::Line, 2),
        (ShapeKind::Triangle, 3),
        (ShapeKind::Diamond, 4),
        (ShapeKind::Pentagon, 5),
        (ShapeKind::Star, 10),
        (ShapeKind::Arrow, 7),
        (ShapeKind::Heart, 6),
    ];
    for (kind, count) in expected {
        let path = shape_path(kind, rect);
        assert_eq!(path.subpaths[0].nodes.len(), count, "{kind:?}");
    }

    let rectangle = shape_path(ShapeKind::Rectangle, rect);
    assert_close(
        rectangle.subpaths[0].nodes[0].point,
        Vec2::new(0.0, 0.0),
        1e-4,
    );
    assert_close(
        rectangle.subpaths[0].nodes[2].point,
        Vec2::new(200.0, 100.0),
        1e-4,
    );
    for node in &rectangle.subpaths[0].nodes {
        assert!(node.in_handle.is_none() && node.out_handle.is_none());
        assert!(!node.smooth);
    }

    let line = shape_path(ShapeKind::Line, rect);
    assert!(!line.subpaths[0].closed);
    assert_close(line.subpaths[0].nodes[0].point, Vec2::new(0.0, 0.0), 1e-4);
    assert_close(
        line.subpaths[0].nodes[1].point,
        Vec2::new(200.0, 100.0),
        1e-4,
    );

    let triangle = shape_path(ShapeKind::Triangle, rect);
    assert_close(
        triangle.subpaths[0].nodes[0].point,
        Vec2::new(100.0, 0.0),
        1e-4,
    );
    assert_close(
        triangle.subpaths[0].nodes[1].point,
        Vec2::new(200.0, 100.0),
        1e-4,
    );
    assert_close(
        triangle.subpaths[0].nodes[2].point,
        Vec2::new(0.0, 100.0),
        1e-4,
    );

    let diamond = shape_path(ShapeKind::Diamond, rect);
    assert_close(
        diamond.subpaths[0].nodes[0].point,
        Vec2::new(100.0, 0.0),
        1e-4,
    );
    assert_close(
        diamond.subpaths[0].nodes[1].point,
        Vec2::new(200.0, 50.0),
        1e-4,
    );
    assert_close(
        diamond.subpaths[0].nodes[2].point,
        Vec2::new(100.0, 100.0),
        1e-4,
    );
    assert_close(
        diamond.subpaths[0].nodes[3].point,
        Vec2::new(0.0, 50.0),
        1e-4,
    );

    let arrow = shape_path(ShapeKind::Arrow, rect);
    let tip = arrow.subpaths[0].nodes[3].point;
    assert_close(tip, Vec2::new(200.0, 50.0), 1e-4);

    let heart = shape_path(ShapeKind::Heart, rect);
    assert!(heart.subpaths[0]
        .nodes
        .iter()
        .any(|node| node.in_handle.is_some() || node.out_handle.is_some()));
    assert_close(
        heart.subpaths[0].nodes[0].point,
        Vec2::new(100.0, 100.0),
        1e-4,
    );

    let pentagon = shape_path(ShapeKind::Pentagon, rect);
    assert_close(
        pentagon.subpaths[0].nodes[0].point,
        Vec2::new(100.0, 0.0),
        1e-3,
    );

    let star = shape_path(ShapeKind::Star, rect);
    assert!(star.subpaths[0].nodes.len() > pentagon.subpaths[0].nodes.len());
    assert_close(star.subpaths[0].nodes[0].point, Vec2::new(100.0, 0.0), 1e-3);
}

#[test]
fn rectangle_arrondi_borne_et_coherent() {
    let rect = Rect::new(0, 0, 200, 120);
    let rectangle = shape_path(ShapeKind::Rectangle, rect);

    let mut geometry = ShapeGeometry::new(ShapeKind::RoundedRectangle, rect);
    assert_eq!(geometry.to_path(), rectangle);

    geometry.corner_radius = 20.0;
    let rounded = geometry.to_path();
    assert_eq!(rounded.subpaths[0].nodes.len(), 8);
    assert!(rounded.subpaths[0].closed);
    assert_close(
        rounded.subpaths[0].nodes[0].point,
        Vec2::new(20.0, 0.0),
        1e-4,
    );
    assert_close(
        rounded.subpaths[0].nodes[2].point,
        Vec2::new(200.0, 20.0),
        1e-4,
    );
    let flattened = rounded.flatten(0.1);
    let (min, max) = flattened_bounds(&flattened);
    assert_close(min, Vec2::new(0.0, 0.0), 0.05);
    assert_close(max, Vec2::new(200.0, 120.0), 0.05);
    // Le coin (0, 0) n'appartient pas à la silhouette arrondie.
    assert!(!rounded.hit_test_fill(Vec2::new(1.0, 1.0), FillRule::NonZero));

    geometry.corner_radius = 10_000.0;
    let clamped = geometry.to_path();
    // Rayon borné à min(200, 120) / 2 = 60.
    assert_close(
        clamped.subpaths[0].nodes[0].point,
        Vec2::new(60.0, 0.0),
        1e-4,
    );
    assert_close(
        clamped.subpaths[0].nodes[2].point,
        Vec2::new(200.0, 60.0),
        1e-4,
    );
    let flattened = clamped.flatten(0.1);
    let (min, max) = flattened_bounds(&flattened);
    assert_close(min, Vec2::new(0.0, 0.0), 0.05);
    assert_close(max, Vec2::new(200.0, 120.0), 0.05);

    geometry.corner_radius = -25.0;
    assert_eq!(geometry.to_path(), rectangle);
    geometry.corner_radius = f32::NAN;
    assert_eq!(geometry.to_path(), rectangle);
}

#[test]
fn ellipse_bornes_poignees_et_courbe() {
    let rect = Rect::new(0, 0, 200, 100);
    let path = shape_path(ShapeKind::Ellipse, rect);
    let nodes = &path.subpaths[0].nodes;
    assert_eq!(nodes.len(), 4);
    assert!(path.subpaths[0].closed);
    for node in nodes {
        assert!(node.smooth);
        assert!(node.in_handle.is_some() && node.out_handle.is_some());
    }
    assert_close(nodes[0].point, Vec2::new(200.0, 50.0), 1e-4);
    assert_close(
        nodes[0].out_handle.unwrap(),
        Vec2::new(0.0, 50.0 * 0.552_284_8),
        1e-3,
    );
    assert_close(
        nodes[0].in_handle.unwrap(),
        Vec2::new(0.0, -50.0 * 0.552_284_8),
        1e-3,
    );
    assert_close(nodes[2].point, Vec2::new(0.0, 50.0), 1e-4);
    assert_close(nodes[3].point, Vec2::new(100.0, 0.0), 1e-4);

    let flattened = path.flatten(0.1);
    let line = &flattened[0];
    assert!(line.len() > 16);
    assert_close(*line.first().unwrap(), *line.last().unwrap(), 1e-4);
    for point in line {
        let dx = (point.x - 100.0) / 100.0;
        let dy = (point.y - 50.0) / 50.0;
        let radius = (dx * dx + dy * dy).sqrt();
        assert!((radius - 1.0).abs() < 0.01, "{point:?} -> {radius}");
    }
}

#[test]
fn polygones_et_etoiles_bornent_les_parametres() {
    let rect = Rect::new(0, 0, 100, 100);
    for (sides, expected_nodes) in [(0, 3), (1, 3), (2, 3), (5, 5), (1000, 64)] {
        let mut geometry = ShapeGeometry::new(ShapeKind::Pentagon, rect);
        geometry.sides = sides;
        let path = geometry.to_path();
        assert_eq!(
            path.subpaths[0].nodes.len(),
            expected_nodes,
            "sides={sides}"
        );
        assert_eq!(path.bounds(), rect);
        assert_close(path.subpaths[0].nodes[0].point, Vec2::new(50.0, 0.0), 1e-3);
    }

    for (sides, expected_nodes) in [(0, 6), (1, 6), (3, 6), (5, 10), (1000, 128)] {
        let mut geometry = ShapeGeometry::new(ShapeKind::Star, rect);
        geometry.sides = sides;
        let path = geometry.to_path();
        assert_eq!(
            path.subpaths[0].nodes.len(),
            expected_nodes,
            "sides={sides}"
        );
        assert_eq!(path.bounds(), rect);
        for node in &path.subpaths[0].nodes {
            assert!(node.point.is_finite());
        }
    }

    // Étoile à 4 branches dans un carré : le rayon interne est direct.
    let center = Vec2::new(50.0, 50.0);
    for (ratio, expected_ratio) in [
        (0.0, 0.05),
        (-3.0, 0.05),
        (1.0, 0.95),
        (12.0, 0.95),
        (f32::NAN, 0.5),
        (0.5, 0.5),
    ] {
        let mut geometry = ShapeGeometry::new(ShapeKind::Star, rect);
        geometry.sides = 4;
        geometry.inner_ratio = ratio;
        let path = geometry.to_path();
        let inner = path.subpaths[0].nodes[1].point;
        let outer = path.subpaths[0].nodes[0].point;
        let outer_distance = outer.sub(center).length();
        let inner_distance = inner.sub(center).length();
        let actual_ratio = inner_distance / outer_distance;
        assert!(
            approx(actual_ratio, expected_ratio, 1e-3),
            "ratio={ratio} -> {actual_ratio} (attendu {expected_ratio})"
        );
    }
}

#[test]
fn transformations_points_poignees_et_smooth() {
    let path = manual_path(vec![Subpath {
        nodes: vec![PathNode {
            point: Vec2::new(10.0, 20.0),
            in_handle: Some(Vec2::new(-4.0, 0.0)),
            out_handle: Some(Vec2::new(4.0, 0.0)),
            smooth: true,
        }],
        closed: false,
    }]);

    assert_eq!(path.transformed(Affine::IDENTITY), path);

    let translated = path.translated(50.0, -30.0);
    let node = &translated.subpaths[0].nodes[0];
    assert_close(node.point, Vec2::new(60.0, -10.0), 1e-5);
    assert_close(node.in_handle.unwrap(), Vec2::new(-4.0, 0.0), 1e-5);
    assert_close(node.out_handle.unwrap(), Vec2::new(4.0, 0.0), 1e-5);
    assert!(node.smooth);

    // Rotation 90° autour de l'origine + translation : les poignées ne
    // subissent que la partie linéaire.
    let affine = Affine {
        a: 0.0,
        b: 1.0,
        c: -1.0,
        d: 0.0,
        e: 100.0,
        f: 50.0,
    };
    let rotated = path.transformed(affine);
    let node = &rotated.subpaths[0].nodes[0];
    assert_close(node.point, Vec2::new(80.0, 60.0), 1e-5);
    assert_close(node.out_handle.unwrap(), Vec2::new(0.0, 4.0), 1e-5);
    assert_close(node.in_handle.unwrap(), Vec2::new(0.0, -4.0), 1e-5);
    assert!(node.smooth);

    let mirrored = path.transformed(Affine::flip(true, false, 5.0, 5.0));
    let node = &mirrored.subpaths[0].nodes[0];
    assert_close(node.point, Vec2::new(0.0, 20.0), 1e-5);
    assert_close(node.out_handle.unwrap(), Vec2::new(-4.0, 0.0), 1e-5);
    assert_close(node.in_handle.unwrap(), Vec2::new(4.0, 0.0), 1e-5);
    assert!(node.smooth);

    let scaled = path.scaled(2.0, 3.0);
    let node = &scaled.subpaths[0].nodes[0];
    assert_close(node.point, Vec2::new(20.0, 60.0), 1e-5);
    assert_close(node.out_handle.unwrap(), Vec2::new(8.0, 0.0), 1e-5);
    assert_close(node.in_handle.unwrap(), Vec2::new(-8.0, 0.0), 1e-5);
    assert_eq!(scaled, path.transformed(Affine::scale_xy(2.0, 3.0)));
}

#[test]
fn flatten_lignes_fermeture_et_courbes_adaptatives() {
    let rect = shape_path(ShapeKind::Rectangle, Rect::new(0, 0, 100, 50));
    let flattened = rect.flatten(0.5);
    assert_eq!(flattened.len(), 1);
    assert_eq!(flattened[0].len(), 5);
    assert_close(flattened[0][0], Vec2::new(0.0, 0.0), 1e-5);
    assert_close(flattened[0][2], Vec2::new(100.0, 50.0), 1e-5);
    assert_close(flattened[0][4], flattened[0][0], 1e-5);

    let line = shape_path(ShapeKind::Line, Rect::new(0, 0, 10, 20));
    let flattened = line.flatten(0.5);
    assert_eq!(flattened[0].len(), 2);
    assert_close(flattened[0][0], Vec2::new(0.0, 0.0), 1e-5);
    assert_close(flattened[0][1], Vec2::new(10.0, 20.0), 1e-5);

    let triangle = shape_path(ShapeKind::Triangle, Rect::new(0, 0, 100, 100));
    let flattened = triangle.flatten(0.5);
    assert_eq!(flattened[0].len(), 4);
    assert_close(*flattened[0].last().unwrap(), flattened[0][0], 1e-5);

    assert!(VectorPath::new().flatten(1.0).is_empty());
    assert_eq!(
        manual_path(vec![Subpath::default()]).flatten(1.0),
        vec![Vec::<Vec2>::new()]
    );
    let single = manual_path(vec![Subpath {
        nodes: vec![PathNode::corner(Vec2::new(3.0, 4.0))],
        closed: true,
    }]);
    assert_eq!(single.flatten(1.0), vec![vec![Vec2::new(3.0, 4.0)]]);

    let curve = manual_path(vec![Subpath {
        nodes: vec![
            PathNode {
                point: Vec2::new(0.0, 100.0),
                in_handle: None,
                out_handle: Some(Vec2::new(30.0, -100.0)),
                smooth: false,
            },
            PathNode {
                point: Vec2::new(100.0, 100.0),
                in_handle: Some(Vec2::new(-30.0, -100.0)),
                out_handle: None,
                smooth: false,
            },
        ],
        closed: false,
    }]);
    let coarse = curve.flatten(4.0);
    let fine = curve.flatten(0.05);
    assert!(fine[0].len() > coarse[0].len());
    assert!(fine[0].len() > 2);
    assert_close(*fine[0].first().unwrap(), Vec2::new(0.0, 100.0), 1e-5);
    assert_close(*fine[0].last().unwrap(), Vec2::new(100.0, 100.0), 1e-5);
    for point in &fine[0] {
        assert!(point.is_finite());
    }
    assert!(fine[0].iter().all(|point| point.y <= 100.0 + 1e-3));
    // Tolérance négative ou non finie bornée au minimum 0.05.
    assert_eq!(curve.flatten(-10.0), fine);
    assert_eq!(curve.flatten(f32::NAN), fine);
}

#[test]
fn flatten_cercle_converge_avec_la_tolerance() {
    let rect = Rect::new(0, 0, 200, 200);
    let circle = shape_path(ShapeKind::Ellipse, rect);
    let coarse = circle.flatten(2.0);
    let fine = circle.flatten(0.05);
    assert!(fine[0].len() > coarse[0].len());
    let expected = PI * 100.0 * 100.0;
    let area_coarse = polygon_area(&coarse[0]);
    let area_fine = polygon_area(&fine[0]);
    assert!(area_coarse <= expected * 1.005);
    assert!(area_fine > area_coarse);
    let relative_error = (area_fine - expected).abs() / expected;
    assert!(relative_error < 0.005, "erreur relative {relative_error}");
    let (min, max) = flattened_bounds(&fine);
    assert_close(min, Vec2::new(0.0, 0.0), 0.15);
    assert_close(max, Vec2::new(200.0, 200.0), 0.15);
}

#[test]
fn echantillonnage_par_longueur_d_arc_et_tangentes() {
    let empty = VectorPath::new();
    assert!(empty.sample_at(0.5).is_none());

    let circle = shape_path(ShapeKind::Ellipse, Rect::new(0, 0, 200, 200));
    let center = Vec2::new(100.0, 100.0);
    for t in [0.0_f32, 0.125, 0.25, 0.5, 0.75, 1.0] {
        let (position, tangent) = circle.sample_at(t).unwrap();
        let radial = position.sub(center);
        assert!(
            approx(radial.length(), 100.0, 0.6),
            "t={t} position={position:?}"
        );
        assert!(approx(tangent.length(), 1.0, 1e-4), "t={t}");
        let dot = radial.x * tangent.x + radial.y * tangent.y;
        assert!(
            dot.abs() / radial.length() < 0.2,
            "t={t} tangente non perpendiculaire : {dot}"
        );
    }
    let (start, start_tangent) = circle.sample_at(0.0).unwrap();
    assert_close(start, Vec2::new(200.0, 100.0), 0.5);
    assert_close(start_tangent, Vec2::new(0.0, 1.0), 0.2);
    let (end, _) = circle.sample_at(1.0).unwrap();
    assert_close(end, start, 0.5);

    let line = manual_path(vec![Subpath {
        nodes: vec![
            PathNode::corner(Vec2::new(0.0, 0.0)),
            PathNode::corner(Vec2::new(10.0, 0.0)),
        ],
        closed: false,
    }]);
    let (position, tangent) = line.sample_at(0.5).unwrap();
    assert_close(position, Vec2::new(5.0, 0.0), 1e-4);
    assert_close(tangent, Vec2::new(1.0, 0.0), 1e-4);
    assert_eq!(line.sample_at(-5.0), line.sample_at(0.0));
    assert_eq!(line.sample_at(5.0), line.sample_at(1.0));
    assert_eq!(line.sample_at(f32::NAN), line.sample_at(0.0));

    // Longueur cumulée sur deux sous-tracés ouverts.
    let two_lines = manual_path(vec![
        Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(0.0, 0.0)),
                PathNode::corner(Vec2::new(10.0, 0.0)),
            ],
            closed: false,
        },
        Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(10.0, 0.0)),
                PathNode::corner(Vec2::new(10.0, 10.0)),
            ],
            closed: false,
        },
    ]);
    assert_close(
        two_lines.sample_at(0.25).unwrap().0,
        Vec2::new(5.0, 0.0),
        1e-4,
    );
    assert_close(
        two_lines.sample_at(0.75).unwrap().0,
        Vec2::new(10.0, 5.0),
        1e-4,
    );
    let tangent = two_lines.sample_at(0.75).unwrap().1;
    assert_close(tangent, Vec2::new(0.0, 1.0), 1e-4);

    let single = manual_path(vec![Subpath {
        nodes: vec![PathNode::corner(Vec2::new(7.0, 8.0))],
        closed: false,
    }]);
    let (position, tangent) = single.sample_at(0.4).unwrap();
    assert_close(position, Vec2::new(7.0, 8.0), 1e-5);
    assert_close(tangent, Vec2::new(1.0, 0.0), 1e-5);

    let degenerate = manual_path(vec![Subpath {
        nodes: vec![
            PathNode::corner(Vec2::new(5.0, 5.0)),
            PathNode::corner(Vec2::new(5.0, 5.0)),
        ],
        closed: true,
    }]);
    let (position, tangent) = degenerate.sample_at(0.5).unwrap();
    assert_close(position, Vec2::new(5.0, 5.0), 1e-5);
    assert!(tangent.is_finite());
    assert_close(tangent, Vec2::new(1.0, 0.0), 1e-5);
}

#[test]
fn edition_de_noeuds_et_poignees() {
    let mut path = shape_path(ShapeKind::Rectangle, Rect::new(0, 0, 100, 100));
    path.move_node(0, 1, Vec2::new(10.0, 20.0));
    assert_close(
        path.subpaths[0].nodes[1].point,
        Vec2::new(110.0, 20.0),
        1e-5,
    );
    // Index invalide : sans effet.
    path.move_node(4, 0, Vec2::new(1.0, 1.0));
    path.move_node(0, 9, Vec2::new(1.0, 1.0));

    // Poignée sur nœud lisse : symétrie de l'opposée.
    let node = &mut path.subpaths[0].nodes[0];
    node.smooth = true;
    node.in_handle = Some(Vec2::new(0.0, 0.0));
    node.out_handle = Some(Vec2::new(0.0, 0.0));
    assert!(path.move_handle(0, 0, Vec2::new(6.0, -4.0), false));
    let node = &path.subpaths[0].nodes[0];
    assert_eq!(node.out_handle, Some(Vec2::new(6.0, -4.0)));
    assert_eq!(node.in_handle, Some(Vec2::new(-6.0, 4.0)));
    assert!(path.move_handle(0, 0, Vec2::new(2.0, 3.0), true));
    let node = &path.subpaths[0].nodes[0];
    assert_eq!(node.in_handle, Some(Vec2::new(2.0, 3.0)));
    assert_eq!(node.out_handle, Some(Vec2::new(-2.0, -3.0)));
    assert!(!path.move_handle(0, 0, Vec2::new(f32::NAN, 0.0), false));
    assert!(!path.move_handle(0, 99, Vec2::new(1.0, 0.0), false));

    // Poignée sur nœud angulaire : seule la poignée demandée change.
    path.subpaths[0].nodes[0].smooth = false;
    assert!(path.move_handle(0, 0, Vec2::new(1.0, 2.0), false));
    let node = &path.subpaths[0].nodes[0];
    assert_eq!(node.out_handle, Some(Vec2::new(1.0, 2.0)));
    assert_eq!(node.in_handle, Some(Vec2::new(2.0, 3.0)));

    // set_node_position déplace l'ancre à des coordonnées locales exactes.
    let mut positioned = shape_path(ShapeKind::Triangle, Rect::new(0, 0, 100, 100));
    let before = positioned.subpaths[0].nodes[1].point;
    assert!(positioned.set_node_position(0, 1, Vec2::new(42.5, 37.25)));
    assert_close(
        positioned.subpaths[0].nodes[1].point,
        Vec2::new(42.5, 37.25),
        1e-6,
    );
    assert!(!positioned.set_node_position(0, 1, Vec2::new(f32::NAN, 0.0)));
    assert!(!positioned.set_node_position(0, 99, Vec2::new(1.0, 1.0)));
    assert!(!positioned.set_node_position(9, 0, Vec2::new(1.0, 1.0)));
    assert_close(
        positioned.subpaths[0].nodes[1].point,
        Vec2::new(42.5, 37.25),
        1e-6,
    );
    assert!(before != positioned.subpaths[0].nodes[1].point);

    // toggle_smooth cycle coin → lisse → poignées indépendantes → coin.
    let mut corner = shape_path(ShapeKind::Triangle, Rect::new(0, 0, 100, 100));
    assert!(corner.toggle_smooth(0, 0));
    let node = &corner.subpaths[0].nodes[0];
    assert!(node.smooth);
    assert_close(node.out_handle.unwrap(), Vec2::new(12.0, 0.0), 1e-5);
    assert_close(node.in_handle.unwrap(), Vec2::new(-12.0, 0.0), 1e-5);
    // Lisse → poignées indépendantes : les poignées sont conservées.
    assert!(corner.toggle_smooth(0, 0));
    assert!(!corner.subpaths[0].nodes[0].smooth);
    assert!(corner.subpaths[0].nodes[0].out_handle.is_some());
    // Poignées indépendantes → coin net : les poignées sont supprimées.
    assert!(corner.toggle_smooth(0, 0));
    assert!(!corner.subpaths[0].nodes[0].smooth);
    assert!(corner.subpaths[0].nodes[0].in_handle.is_none());
    assert!(corner.subpaths[0].nodes[0].out_handle.is_none());
    // Coin → lisse : de nouvelles poignées sont recréées.
    assert!(corner.toggle_smooth(0, 0));
    assert!(corner.subpaths[0].nodes[0].smooth);
    assert!(!corner.toggle_smooth(0, 99));
    assert!(!corner.toggle_smooth(9, 0));

    // Un nœud avec une seule poignée est indépendant puis redevient un coin.
    let mut one_handle = manual_path(vec![Subpath {
        nodes: vec![PathNode {
            point: Vec2::new(0.0, 0.0),
            in_handle: None,
            out_handle: Some(Vec2::new(0.0, 5.0)),
            smooth: false,
        }],
        closed: false,
    }]);
    assert!(one_handle.toggle_smooth(0, 0));
    assert!(one_handle.subpaths[0].nodes[0].in_handle.is_none());
    assert!(one_handle.subpaths[0].nodes[0].out_handle.is_none());

    // round_corner remplace un coin droit par deux nœuds tangents et leurs
    // poignées d'arc (arrondi de rayon 20 sur un carré 100 × 100).
    let mut rounded = shape_path(ShapeKind::Rectangle, Rect::new(0, 0, 100, 100));
    assert!(rounded.round_corner(0, 1, 20.0));
    let nodes = &rounded.subpaths[0].nodes;
    assert_eq!(nodes.len(), 5);
    assert_close(nodes[1].point, Vec2::new(80.0, 0.0), 1e-5);
    assert_close(nodes[2].point, Vec2::new(100.0, 20.0), 1e-5);
    let handle = 20.0 * 0.552_284_8;
    assert!(nodes[1].in_handle.is_none());
    assert_close(nodes[1].out_handle.unwrap(), Vec2::new(handle, 0.0), 1e-4);
    assert_close(nodes[2].in_handle.unwrap(), Vec2::new(0.0, -handle), 1e-4);
    assert!(nodes[2].out_handle.is_none());
    assert!(!nodes[1].smooth && !nodes[2].smooth);
    // Un rayon démesuré est borné à la moitié des segments adjacents.
    let mut clamped = shape_path(ShapeKind::Rectangle, Rect::new(0, 0, 100, 100));
    assert!(clamped.round_corner(0, 0, 10_000.0));
    assert_close(
        clamped.subpaths[0].nodes[0].point,
        Vec2::new(0.0, 50.0),
        1e-5,
    );
    assert_close(
        clamped.subpaths[0].nodes[1].point,
        Vec2::new(50.0, 0.0),
        1e-5,
    );
    // Un coin déjà arrondi peut être ajusté en place depuis l'un ou l'autre
    // des deux nœuds tangents, borné comme au premier arrondi.
    let mut adjustable = shape_path(ShapeKind::Rectangle, Rect::new(0, 0, 100, 100));
    assert!(adjustable.set_corner_radius(0, 1, 20.0));
    assert_eq!(adjustable.subpaths[0].nodes.len(), 5);
    assert!(adjustable.adjust_rounded_corner(0, 2, 30.0));
    let nodes = &adjustable.subpaths[0].nodes;
    assert_eq!(nodes.len(), 5);
    assert_close(nodes[1].point, Vec2::new(70.0, 0.0), 1e-5);
    assert_close(nodes[2].point, Vec2::new(100.0, 30.0), 1e-5);
    let handle30 = 30.0 * 0.552_284_8;
    assert_close(nodes[1].out_handle.unwrap(), Vec2::new(handle30, 0.0), 1e-4);
    assert_close(nodes[2].in_handle.unwrap(), Vec2::new(0.0, -handle30), 1e-4);
    // Rayon démesuré borné à la moitié des segments ; rayon nul restaure le
    // coin angulaire d'origine.
    assert!(adjustable.set_corner_radius(0, 1, 10_000.0));
    assert_eq!(adjustable.subpaths[0].nodes.len(), 5);
    assert_close(
        adjustable.subpaths[0].nodes[1].point,
        Vec2::new(50.0, 0.0),
        1e-5,
    );
    assert_close(
        adjustable.subpaths[0].nodes[2].point,
        Vec2::new(100.0, 50.0),
        1e-5,
    );
    assert!(adjustable.set_corner_radius(0, 2, 0.0));
    let nodes = &adjustable.subpaths[0].nodes;
    assert_eq!(nodes.len(), 4);
    assert_close(nodes[1].point, Vec2::new(100.0, 0.0), 1e-5);
    assert!(nodes[1].in_handle.is_none() && nodes[1].out_handle.is_none());
    assert!(!adjustable.adjust_rounded_corner(0, 1, 10.0));
    assert!(!adjustable.adjust_rounded_corner(0, 1, f32::NAN));

    // Refus sans mutation sur extrémité ouverte, courbe ou segment dégénéré.
    let mut open = manual_path(vec![Subpath {
        nodes: vec![
            PathNode::corner(Vec2::new(0.0, 0.0)),
            PathNode::corner(Vec2::new(50.0, 0.0)),
            PathNode::corner(Vec2::new(50.0, 50.0)),
        ],
        closed: false,
    }]);
    assert!(!open.round_corner(0, 0, 10.0));
    assert!(!open.round_corner(0, 2, 10.0));
    open.subpaths[0].nodes[1].smooth = true;
    assert!(!open.round_corner(0, 1, 10.0));
    assert_eq!(open.subpaths[0].nodes.len(), 3);

    // insert_node borne l'index et refuse les coordonnées non finies.
    let mut square = shape_path(ShapeKind::Rectangle, Rect::new(0, 0, 10, 10));
    assert!(square.insert_node(0, 2, Vec2::new(5.0, 0.0)));
    assert_eq!(square.subpaths[0].nodes.len(), 5);
    assert_close(square.subpaths[0].nodes[2].point, Vec2::new(5.0, 0.0), 1e-5);
    assert!(square.insert_node(0, 999, Vec2::new(1.0, 1.0)));
    assert_eq!(square.subpaths[0].nodes.len(), 6);
    assert!(!square.insert_node(9, 0, Vec2::new(0.0, 0.0)));
    assert!(!square.insert_node(0, 0, Vec2::new(f32::INFINITY, 0.0)));

    // remove_node refuse de descendre sous deux nœuds.
    assert!(square.remove_node(0, 0));
    assert_eq!(square.subpaths[0].nodes.len(), 5);
    while square.subpaths[0].nodes.len() > 2 {
        assert!(square.remove_node(0, 0));
    }
    assert!(!square.remove_node(0, 0));
    assert_eq!(square.subpaths[0].nodes.len(), 2);
    assert!(!square.remove_node(0, 9));
    assert!(!square.remove_node(9, 0));

    let mut tiny = manual_path(vec![Subpath {
        nodes: vec![PathNode::corner(Vec2::new(0.0, 0.0))],
        closed: false,
    }]);
    assert!(!tiny.remove_node(0, 0));
    let mut empty = manual_path(vec![Subpath::default()]);
    assert!(!empty.remove_node(0, 0));
}

#[test]
fn tests_de_collision_noeuds_poignees_et_contour() {
    let mut path = shape_path(ShapeKind::Ellipse, Rect::new(0, 0, 100, 100));
    // Les poignées de l'ellipse : entrée/sortie à (50, 0) etc.
    assert_eq!(path.hit_test_node(Vec2::new(49.0, 1.0), 5.0), Some((0, 3)));
    assert_eq!(path.hit_test_node(Vec2::new(600.0, 600.0), 5.0), None);
    assert_eq!(path.hit_test_node(Vec2::new(0.0, 0.0), -1.0), None);

    // Nœud 0 : (100, 50), out = (0, +27.6), in = (0, -27.6).
    let out_tip = path.subpaths[0].nodes[0].point.add(Vec2::new(0.0, 27.6));
    assert_eq!(path.hit_test_handle(out_tip, 2.0), Some((0, 0, false)));
    let in_tip = path.subpaths[0].nodes[0].point.add(Vec2::new(0.0, -27.6));
    assert_eq!(path.hit_test_handle(in_tip, 2.0), Some((0, 0, true)));
    assert_eq!(path.hit_test_handle(Vec2::new(-500.0, -500.0), 3.0), None);
    assert_eq!(path.hit_test_handle(in_tip, f32::NAN), None);

    // Sur un nœud angulaire sans poignée, aucune poignée n'est touchée.
    path.subpaths[0].nodes[0].in_handle = None;
    path.subpaths[0].nodes[0].out_handle = None;
    assert_eq!(path.hit_test_handle(in_tip, 2.0), None);
    assert_eq!(path.hit_test_handle(out_tip, 2.0), None);
}

#[test]
fn point_le_plus_proche_et_test_de_contour() {
    let square = shape_path(ShapeKind::Rectangle, Rect::new(0, 0, 100, 100));
    let (point, distance, subpath, segment) =
        square.closest_point_on_path(Vec2::new(50.0, -10.0), 16);
    assert_close(point, Vec2::new(50.0, 0.0), 1e-4);
    assert!(approx(distance, 10.0, 1e-4));
    assert_eq!((subpath, segment), (0, 0));

    let (point, distance, subpath, segment) =
        square.closest_point_on_path(Vec2::new(110.0, 50.0), 16);
    assert_close(point, Vec2::new(100.0, 50.0), 1e-4);
    assert!(approx(distance, 10.0, 1e-4));
    assert_eq!((subpath, segment), (0, 1));

    // Segment de fermeture : arête gauche (nœud 3 -> nœud 0), segment 3.
    let (point, distance, subpath, segment) =
        square.closest_point_on_path(Vec2::new(-10.0, 50.0), 16);
    assert_close(point, Vec2::new(0.0, 50.0), 1e-4);
    assert!(approx(distance, 10.0, 1e-4));
    assert_eq!((subpath, segment), (0, 3));

    let empty = VectorPath::new();
    let (_, distance, subpath, segment) = empty.closest_point_on_path(Vec2::new(1.0, 2.0), 16);
    assert!(distance.is_infinite());
    assert_eq!((subpath, segment), (usize::MAX, usize::MAX));

    let single = manual_path(vec![Subpath {
        nodes: vec![PathNode::corner(Vec2::new(0.0, 0.0))],
        closed: false,
    }]);
    let (point, distance, subpath, segment) = single.closest_point_on_path(Vec2::new(3.0, 4.0), 16);
    assert_close(point, Vec2::new(0.0, 0.0), 1e-5);
    assert!(approx(distance, 5.0, 1e-4));
    assert_eq!((subpath, segment), (0, 0));

    let circle = shape_path(ShapeKind::Ellipse, Rect::new(0, 0, 200, 200));
    let target = Vec2::new(170.710_68, 170.710_68);
    let (point, distance, subpath, segment) = circle.closest_point_on_path(target, 256);
    assert_eq!((subpath, segment), (0, 0));
    assert!(distance < 0.25, "distance={distance} point={point:?}");
    let radial = point.sub(Vec2::new(100.0, 100.0));
    assert!(approx(radial.length(), 100.0, 0.5));

    let line = manual_path(vec![Subpath {
        nodes: vec![
            PathNode::corner(Vec2::new(0.0, 0.0)),
            PathNode::corner(Vec2::new(100.0, 0.0)),
        ],
        closed: false,
    }]);
    assert!(line.hit_test_stroke(Vec2::new(50.0, 3.0), 10.0));
    assert!(!line.hit_test_stroke(Vec2::new(50.0, 6.0), 10.0));
    assert!(!line.hit_test_stroke(Vec2::new(50.0, 0.0), 0.0));
    assert!(!line.hit_test_stroke(Vec2::new(50.0, 0.0), f32::NAN));
    assert!(!empty.hit_test_stroke(Vec2::new(0.0, 0.0), 10.0));
}

#[test]
fn remplissage_rectangle_ellipse_et_bords() {
    let rect = shape_path(ShapeKind::Rectangle, Rect::new(0, 0, 100, 100));
    for rule in [FillRule::NonZero, FillRule::EvenOdd] {
        assert!(rect.hit_test_fill(Vec2::new(50.0, 50.0), rule));
        assert!(!rect.hit_test_fill(Vec2::new(-5.0, 50.0), rule));
        assert!(!rect.hit_test_fill(Vec2::new(101.0, 50.0), rule));
        assert!(!rect.hit_test_fill(Vec2::new(50.0, 101.0), rule));
        // Bords et coins inclus de façon cohérente.
        assert!(rect.hit_test_fill(Vec2::new(0.0, 50.0), rule));
        assert!(rect.hit_test_fill(Vec2::new(100.0, 50.0), rule));
        assert!(rect.hit_test_fill(Vec2::new(50.0, 100.0), rule));
        assert!(rect.hit_test_fill(Vec2::new(100.0, 100.0), rule));
        assert!(!rect.hit_test_fill(Vec2::new(f32::NAN, 50.0), rule));
    }

    let ellipse = shape_path(ShapeKind::Ellipse, Rect::new(0, 0, 100, 100));
    for rule in [FillRule::NonZero, FillRule::EvenOdd] {
        assert!(ellipse.hit_test_fill(Vec2::new(50.0, 50.0), rule));
        assert!(ellipse.hit_test_fill(Vec2::new(99.0, 50.0), rule));
        assert!(!ellipse.hit_test_fill(Vec2::new(104.0, 50.0), rule));
        assert!(!ellipse.hit_test_fill(Vec2::new(1.0, 1.0), rule));
    }

    let star = shape_path(ShapeKind::Star, Rect::new(0, 0, 200, 200));
    for rule in [FillRule::NonZero, FillRule::EvenOdd] {
        assert!(star.hit_test_fill(Vec2::new(100.0, 100.0), rule));
        assert!(star.hit_test_fill(Vec2::new(100.0, 5.0), rule));
        assert!(!star.hit_test_fill(Vec2::new(5.0, 5.0), rule));
        assert!(star.hit_test_fill(Vec2::new(100.0, 0.0), rule));
    }
}

#[test]
fn remplissage_deux_sous_traces_trou_et_regles() {
    let outer = closed_subpath(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]);
    let inner_same = closed_subpath(&[(30.0, 30.0), (70.0, 30.0), (70.0, 70.0), (30.0, 70.0)]);
    let inner_reversed = closed_subpath(&[(30.0, 30.0), (30.0, 70.0), (70.0, 70.0), (70.0, 30.0)]);

    let same_orientation = manual_path(vec![outer.clone(), inner_same]);
    // Même sens : NonZero garde le centre plein (enroulement 2), EvenOdd le
    // perce (parité paire).
    assert!(same_orientation.hit_test_fill(Vec2::new(50.0, 50.0), FillRule::NonZero));
    assert!(!same_orientation.hit_test_fill(Vec2::new(50.0, 50.0), FillRule::EvenOdd));
    assert!(same_orientation.hit_test_fill(Vec2::new(20.0, 50.0), FillRule::NonZero));
    assert!(same_orientation.hit_test_fill(Vec2::new(20.0, 50.0), FillRule::EvenOdd));

    let opposite_orientation = manual_path(vec![outer, inner_reversed]);
    // Sens opposés : l'enroulement s'annule, le trou existe pour les deux règles.
    for rule in [FillRule::NonZero, FillRule::EvenOdd] {
        assert!(!opposite_orientation.hit_test_fill(Vec2::new(50.0, 50.0), rule));
        assert!(opposite_orientation.hit_test_fill(Vec2::new(20.0, 50.0), rule));
        assert!(!opposite_orientation.hit_test_fill(Vec2::new(120.0, 50.0), rule));
    }
}

#[test]
fn remplissage_sous_trace_ouvert_ferme_implicitement() {
    let triangle = manual_path(vec![Subpath {
        nodes: vec![
            PathNode::corner(Vec2::new(0.0, 0.0)),
            PathNode::corner(Vec2::new(100.0, 0.0)),
            PathNode::corner(Vec2::new(50.0, 100.0)),
        ],
        closed: false,
    }]);
    for rule in [FillRule::NonZero, FillRule::EvenOdd] {
        assert!(triangle.hit_test_fill(Vec2::new(50.0, 30.0), rule));
        assert!(!triangle.hit_test_fill(Vec2::new(50.0, 120.0), rule));
        assert!(!triangle.hit_test_fill(Vec2::new(5.0, 50.0), rule));
    }
}

#[test]
fn cas_limites_et_geometries_degenerees() {
    let empty = VectorPath::new();
    assert!(empty.subpaths.is_empty());
    assert_eq!(empty.bounds(), Rect::empty());
    assert!(empty.flatten(1.0).is_empty());
    assert!(empty.sample_at(0.5).is_none());
    assert!(!empty.hit_test_fill(Vec2::new(0.0, 0.0), FillRule::NonZero));
    assert!(!empty.hit_test_fill(Vec2::new(0.0, 0.0), FillRule::EvenOdd));
    assert_eq!(empty.hit_test_node(Vec2::new(0.0, 0.0), 10.0), None);
    assert_eq!(empty.hit_test_handle(Vec2::new(0.0, 0.0), 10.0), None);

    let degenerate_rects = [
        Rect::empty(),
        Rect::new(5, 7, 0, 10),
        Rect::new(5, 7, 10, 0),
        Rect {
            x: 0,
            y: 0,
            width: -4,
            height: 10,
        },
    ];
    for rect in degenerate_rects {
        for kind in ShapeKind::ALL {
            let mut geometry = ShapeGeometry::new(kind, rect);
            geometry.corner_radius = 50.0;
            geometry.sides = 0;
            geometry.inner_ratio = f32::NAN;
            let path = geometry.to_path();
            assert!(path.subpaths.is_empty(), "{kind:?}");
            assert!(path.flatten(0.5).is_empty());
            assert!(path.sample_at(0.5).is_none());
            assert!(!path.hit_test_fill(Vec2::new(0.0, 0.0), FillRule::NonZero));
        }
    }

    // Nœuds dégénérés : points confondus, poignées nulles, handles non finis.
    let degenerate = manual_path(vec![
        Subpath {
            nodes: vec![
                PathNode {
                    point: Vec2::new(5.0, 5.0),
                    in_handle: Some(Vec2::new(0.0, 0.0)),
                    out_handle: Some(Vec2::new(0.0, 0.0)),
                    smooth: true,
                },
                PathNode {
                    point: Vec2::new(5.0, 5.0),
                    in_handle: Some(Vec2::new(0.0, 0.0)),
                    out_handle: None,
                    smooth: false,
                },
            ],
            closed: true,
        },
        Subpath {
            nodes: vec![PathNode {
                point: Vec2::new(10.0, 10.0),
                in_handle: None,
                out_handle: Some(Vec2::new(f32::NAN, 0.0)),
                smooth: false,
            }],
            closed: false,
        },
    ]);
    let flattened = degenerate.flatten(0.5);
    assert_eq!(flattened.len(), 2);
    for point in flattened.iter().flatten() {
        assert!(point.is_finite());
    }
    let (position, tangent) = degenerate.sample_at(0.5).unwrap();
    assert!(position.is_finite() && tangent.is_finite());
    assert!(approx(tangent.length(), 1.0, 1e-4));
    assert!(!degenerate.hit_test_fill(Vec2::new(5.0, 5.0), FillRule::NonZero));
    assert!(!degenerate.hit_test_fill(Vec2::new(10.0, 10.0), FillRule::EvenOdd));
    let (point, distance, _, _) = degenerate.closest_point_on_path(Vec2::new(0.0, 0.0), 0);
    assert!(point.is_finite() && distance.is_finite());
}

#[test]
fn styles_remplissages_et_libelles() {
    let solid = Fill::Solid(Rgba8::WHITE);
    assert!(solid.is_solid());
    assert!(!solid.is_gradient());
    assert!(solid.is_valid());

    let linear = Fill::LinearGradient {
        start: Vec2::new(0.0, 0.0),
        end: Vec2::new(50.0, 0.0),
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Rgba8::BLACK,
            },
            GradientStop {
                offset: 1.0,
                color: Rgba8::WHITE,
            },
        ],
    };
    assert!(!linear.is_solid());
    assert!(linear.is_gradient());
    assert!(linear.is_valid());
    let mut invalid_linear = linear.clone();
    if let Fill::LinearGradient { stops, .. } = &mut invalid_linear {
        stops[1].offset = 1.5;
    }
    assert!(!invalid_linear.is_valid());

    let radial = Fill::RadialGradient {
        center: Vec2::new(10.0, 10.0),
        radius: 5.0,
        stops: vec![GradientStop {
            offset: 0.5,
            color: Rgba8::new(255, 0, 0, 128),
        }],
    };
    assert!(radial.is_valid());
    let mut invalid_radial = radial.clone();
    if let Fill::RadialGradient { radius, .. } = &mut invalid_radial {
        *radius = -1.0;
    }
    assert!(!invalid_radial.is_valid());

    let stop = GradientStop {
        offset: 2.0,
        color: Rgba8::WHITE,
    };
    assert!(!stop.is_valid());
    let clamped = stop.clamped();
    assert!(clamped.is_valid());
    assert!(approx(clamped.offset, 1.0, 1e-6));
    assert_eq!(
        GradientStop {
            offset: f32::NAN,
            color: Rgba8::BLACK,
        }
        .clamped()
        .offset,
        0.0
    );

    let style = LayerStyle {
        stroke: Some(StyleStroke {
            color: Rgba8::BLACK,
            width: 2.0,
            position: StrokePosition::Outside,
        }),
        shadows: vec![DropShadow {
            color: Rgba8::new(0, 0, 0, 100),
            offset_x: 1.0,
            offset_y: 2.0,
            blur: 3.0,
            spread: 0.5,
        }],
        fill: Some(solid),

        ..LayerStyle::default()
    };
    assert!(!style.is_empty());
    assert!(style.is_valid());
    assert_eq!(style.clone(), style);

    for kind in ShapeKind::ALL {
        assert_eq!(ShapeKind::parse(kind.as_str()), Some(kind));
    }
    assert_eq!(ShapeKind::parse("inconnue"), None);
    for cap in [LineCap::Butt, LineCap::Round, LineCap::Square] {
        assert_eq!(LineCap::parse(cap.as_str()), Some(cap));
    }
    assert_eq!(LineCap::parse("inconnu"), None);
    for join in [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel] {
        assert_eq!(LineJoin::parse(join.as_str()), Some(join));
    }
    assert_eq!(LineJoin::parse("inconnu"), None);
    for op in [
        BooleanOp::Union,
        BooleanOp::Subtract,
        BooleanOp::Intersect,
        BooleanOp::Exclude,
    ] {
        assert_eq!(BooleanOp::parse(op.as_str()), Some(op));
    }
    assert_eq!(BooleanOp::parse("inconnue"), None);
    for position in [
        StrokePosition::Outside,
        StrokePosition::Center,
        StrokePosition::Inside,
    ] {
        assert_eq!(StrokePosition::parse(position.as_str()), Some(position));
    }
    assert_eq!(StrokePosition::parse("inconnue"), None);

    let mut text = TextData::default();
    assert!(!text.is_on_path());
    assert!(approx(text.path_offset_clamped(), 0.0, 1e-6));
    text.path_layer_id = Some("calque-1".to_string());
    text.path_offset = 1.4;
    assert!(text.is_on_path());
    assert!(approx(text.path_offset_clamped(), 1.0, 1e-6));
    text.path_offset = f32::NAN;
    assert!(approx(text.path_offset_clamped(), 0.0, 1e-6));
}
