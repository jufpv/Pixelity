//! Tests M7 — rastérisation vectorielle, opérations booléennes et intégration
//! au compositeur avec assets.

use std::collections::BTreeMap;
use std::sync::Arc;

use pixelity_app::ports::{RenderRequest, Renderer};
use pixelity_core::Viewport;
use pixelity_core::{
    compose_document_with_assets, compose_tile_with_assets, Affine, BooleanOp, ContentMap,
    DocModel, Fill, FillRule, GradientStop, Layer, LayerKind, LineCap, LineJoin, PathNode,
    PathStroke, Rgba8, Subpath, TileGrid, TileId, Vec2, VectorData, VectorPath,
};
use pixelity_render_cpu::{
    boolean_operation, boolean_operation_with_fill_rules, merge_subpaths_with_fill_rule,
    rasterize_vector_tile, CpuRenderer,
};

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

fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> VectorPath {
    let k = 0.552_284_8;
    let kx = rx * k;
    let ky = ry * k;
    let nodes = vec![
        PathNode {
            point: Vec2::new(cx + rx, cy),
            in_handle: Some(Vec2::new(0.0, -ky)),
            out_handle: Some(Vec2::new(0.0, ky)),
            smooth: true,
        },
        PathNode {
            point: Vec2::new(cx, cy + ry),
            in_handle: Some(Vec2::new(kx, 0.0)),
            out_handle: Some(Vec2::new(-kx, 0.0)),
            smooth: true,
        },
        PathNode {
            point: Vec2::new(cx - rx, cy),
            in_handle: Some(Vec2::new(0.0, ky)),
            out_handle: Some(Vec2::new(0.0, -ky)),
            smooth: true,
        },
        PathNode {
            point: Vec2::new(cx, cy - ry),
            in_handle: Some(Vec2::new(-kx, 0.0)),
            out_handle: Some(Vec2::new(kx, 0.0)),
            smooth: true,
        },
    ];
    VectorPath {
        subpaths: vec![Subpath {
            nodes,
            closed: true,
        }],
    }
}

fn solid_data(path: VectorPath, color: Rgba8) -> VectorData {
    VectorData {
        shape: None,
        path,
        fill: Some(Fill::Solid(color)),
        stroke: None,
        fill_rule: FillRule::NonZero,
        fills: Vec::new(),
        strokes: Vec::new(),
    }
}

fn vector_grid(data: &VectorData, width: u32, height: u32) -> Arc<TileGrid> {
    let mut grid = TileGrid::new(width, height);
    for ty in 0..height.div_ceil(256) {
        for tx in 0..width.div_ceil(256) {
            let id = TileId::new(tx, ty);
            if let Some(tile) = rasterize_vector_tile(data, id, width, height) {
                grid.set_tile(id, Arc::new(tile));
            }
        }
    }
    Arc::new(grid)
}

fn polygon_net_area(path: &VectorPath) -> f64 {
    let mut total = 0.0f64;
    for subpath in &path.subpaths {
        let n = subpath.nodes.len();
        if n < 3 {
            continue;
        }
        let mut sum = 0.0f64;
        for i in 0..n {
            let a = subpath.nodes[i].point;
            let b = subpath.nodes[(i + 1) % n].point;
            sum += a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64;
        }
        total += sum * 0.5;
    }
    total.abs()
}

fn bounds_of(path: &VectorPath) -> (f64, f64, f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for subpath in &path.subpaths {
        for node in &subpath.nodes {
            min_x = min_x.min(node.point.x as f64);
            min_y = min_y.min(node.point.y as f64);
            max_x = max_x.max(node.point.x as f64);
            max_y = max_y.max(node.point.y as f64);
        }
    }
    (min_x, min_y, max_x, max_y)
}

fn frame_pixel(frame: &pixelity_app::ports::Frame, x: u32, y: u32) -> Rgba8 {
    let offset = ((y * frame.width + x) as usize) * 4;
    Rgba8::new(
        frame.pixels[offset],
        frame.pixels[offset + 1],
        frame.pixels[offset + 2],
        frame.pixels[offset + 3],
    )
}

fn frame_from_tiles(doc: &DocModel, assets: &BTreeMap<String, Arc<TileGrid>>) -> Vec<u8> {
    let width = doc.width;
    let height = doc.height;
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let columns = width.div_ceil(256);
    let rows = height.div_ceil(256);
    for row in 0..rows {
        for column in 0..columns {
            let id = TileId::new(column, row);
            let Some(tile) = compose_tile_with_assets(doc, id, assets) else {
                continue;
            };
            let x0 = column * 256;
            let y0 = row * 256;
            let usable_width = (width - x0).min(256);
            let usable_height = (height - y0).min(256);
            for local_y in 0..usable_height {
                let destination = ((y0 + local_y) as usize * width as usize + x0 as usize) * 4;
                let source = (local_y * 256) as usize * 4;
                let length = usable_width as usize * 4;
                pixels[destination..destination + length]
                    .copy_from_slice(&tile.as_bytes()[source..source + length]);
            }
        }
    }
    pixels
}

#[test]
fn rectangle_solide_pixels_exacts() {
    let data = solid_data(rect_path(20.0, 20.0, 100.0, 80.0), Rgba8::rgb(220, 40, 60));
    let tile = rasterize_vector_tile(&data, TileId::new(0, 0), 256, 256).expect("tuile");
    assert_eq!(tile.get(60, 60), Rgba8::rgb(220, 40, 60));
    assert_eq!(tile.get(20, 20), Rgba8::rgb(220, 40, 60));
    assert_eq!(tile.get(119, 99), Rgba8::rgb(220, 40, 60));
    assert_eq!(tile.get(10, 10), Rgba8::TRANSPARENT);
    assert_eq!(tile.get(140, 60), Rgba8::TRANSPARENT);
    // Hors canevas : transparent et pas de tuile vide.
    assert!(rasterize_vector_tile(&data, TileId::new(1, 0), 256, 256).is_none());
    // Path vide / couleur alpha 0 / stroke width 0.
    let empty = solid_data(VectorPath::new(), Rgba8::WHITE);
    assert!(rasterize_vector_tile(&empty, TileId::new(0, 0), 256, 256).is_none());
    let transparent = solid_data(rect_path(0.0, 0.0, 10.0, 10.0), Rgba8::new(1, 2, 3, 0));
    assert!(rasterize_vector_tile(&transparent, TileId::new(0, 0), 256, 256).is_none());
    let mut zero_stroke = VectorData {
        shape: None,
        path: rect_path(0.0, 0.0, 10.0, 10.0),
        fill: None,
        stroke: Some(PathStroke {
            color: Rgba8::WHITE,
            width: 0.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            dash: Vec::new(),

            gradient: None,

            opacity: 1.0,
        }),
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    assert!(rasterize_vector_tile(&zero_stroke, TileId::new(0, 0), 256, 256).is_none());
    zero_stroke.stroke.as_mut().unwrap().width = 2.0;
    assert!(rasterize_vector_tile(&zero_stroke, TileId::new(0, 0), 256, 256).is_some());
}

#[test]
fn contour_degrade_lin_aire_rend_deux_couleurs() {
    let data = VectorData {
        shape: None,
        path: rect_path(20.0, 20.0, 100.0, 60.0),
        fill: None,
        stroke: Some(PathStroke {
            color: Rgba8::new(0, 0, 0, 0),
            width: 12.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            dash: Vec::new(),
            gradient: Some(Fill::LinearGradient {
                start: Vec2::new(20.0, 20.0),
                end: Vec2::new(120.0, 20.0),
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
            }),

            opacity: 1.0,
        }),
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let tile = rasterize_vector_tile(&data, TileId::new(0, 0), 256, 256).expect("contour");
    let left = tile.get(30, 20);
    let right = tile.get(110, 20);
    assert!(left.r > 200 && left.b < 80, "gauche rouge : {left:?}");
    assert!(right.b > 200 && right.r < 80, "droite bleue : {right:?}");
}

#[test]
fn ellipse_antialiasee() {
    let data = solid_data(
        ellipse_path(128.0, 128.0, 80.0, 50.0),
        Rgba8::rgb(30, 180, 90),
    );
    let tile = rasterize_vector_tile(&data, TileId::new(0, 0), 256, 256).expect("ellipse");
    assert_eq!(tile.get(128, 128), Rgba8::rgb(30, 180, 90));
    assert_eq!(tile.get(10, 10), Rgba8::TRANSPARENT);
    // Le bord supérieur de l'ellipse tombe autour de y = 78 : des pixels
    // partiellement couverts doivent exister.
    let mut partial = 0;
    for y in 70..90 {
        for x in 120..136 {
            let alpha = tile.get(x, y).a;
            if alpha > 0 && alpha < 255 {
                partial += 1;
            }
        }
    }
    assert!(
        partial > 0,
        "aucun pixel anti-aliasé sur le bord de l'ellipse"
    );
}

#[test]
fn regle_de_remplissage_pair_impair_trou() {
    let path = VectorPath {
        subpaths: vec![
            Subpath {
                nodes: vec![
                    PathNode::corner(Vec2::new(10.0, 10.0)),
                    PathNode::corner(Vec2::new(110.0, 10.0)),
                    PathNode::corner(Vec2::new(110.0, 110.0)),
                    PathNode::corner(Vec2::new(10.0, 110.0)),
                ],
                closed: true,
            },
            Subpath {
                nodes: vec![
                    PathNode::corner(Vec2::new(40.0, 40.0)),
                    PathNode::corner(Vec2::new(80.0, 40.0)),
                    PathNode::corner(Vec2::new(80.0, 80.0)),
                    PathNode::corner(Vec2::new(40.0, 80.0)),
                ],
                closed: true,
            },
        ],
    };
    let mut data = solid_data(path, Rgba8::rgb(200, 100, 20));
    data.fill_rule = FillRule::EvenOdd;
    let tile = rasterize_vector_tile(&data, TileId::new(0, 0), 256, 256).expect("trou");
    assert_eq!(tile.get(20, 20), Rgba8::rgb(200, 100, 20));
    assert_eq!(tile.get(60, 60), Rgba8::TRANSPARENT);

    data.fill_rule = FillRule::NonZero;
    let tile = rasterize_vector_tile(&data, TileId::new(0, 0), 256, 256).expect("plein");
    assert_eq!(tile.get(60, 60), Rgba8::rgb(200, 100, 20));
}

#[test]
fn degrades_lineaire_et_radial() {
    let mut data = solid_data(rect_path(10.0, 10.0, 200.0, 100.0), Rgba8::TRANSPARENT);
    data.fill = Some(Fill::LinearGradient {
        start: Vec2::new(10.0, 0.0),
        end: Vec2::new(210.0, 0.0),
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
    });
    let tile = rasterize_vector_tile(&data, TileId::new(0, 0), 256, 256).expect("dégradé");
    let left = tile.get(20, 50);
    let middle = tile.get(110, 50);
    let right = tile.get(200, 50);
    assert_eq!(left.a, 255);
    assert_eq!(middle.a, 255);
    assert_eq!(right.a, 255);
    assert!(
        left.r < middle.r && middle.r < right.r,
        "{left:?} {middle:?} {right:?}"
    );
    assert!(left.r < 40 && right.r > 215);

    data.path = ellipse_path(128.0, 128.0, 80.0, 80.0);
    data.fill = Some(Fill::RadialGradient {
        center: Vec2::new(128.0, 128.0),
        radius: 80.0,
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Rgba8::WHITE,
            },
            GradientStop {
                offset: 1.0,
                color: Rgba8::rgb(20, 40, 200),
            },
        ],
    });
    let tile = rasterize_vector_tile(&data, TileId::new(0, 0), 256, 256).expect("radial");
    let center = tile.get(128, 128);
    let near_edge = tile.get(190, 128);
    assert!(center.r > 230 && center.b > 230);
    assert!(near_edge.b > near_edge.r);
    assert!(center.r > near_edge.r);
    assert!(near_edge.a > 0);
}

#[test]
fn contour_tirets_caps_et_jonctions() {
    let line = VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(20.0, 50.0)),
                PathNode::corner(Vec2::new(220.0, 50.0)),
            ],
            closed: false,
        }],
    };
    let data = VectorData {
        shape: None,
        path: line.clone(),
        fill: None,
        stroke: Some(PathStroke {
            color: Rgba8::WHITE,
            width: 10.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            dash: vec![20.0, 20.0],

            gradient: None,

            opacity: 1.0,
        }),
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let tile = rasterize_vector_tile(&data, TileId::new(0, 0), 256, 256).expect("tirets");
    assert!(tile.get(25, 50).a > 200);
    assert_eq!(tile.get(45, 50).a, 0);
    assert!(tile.get(65, 50).a > 200);

    // Cap rond vs cap plat sur une ligne verticale ouverte.
    let vertical = VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(50.0, 60.0)),
                PathNode::corner(Vec2::new(50.0, 160.0)),
            ],
            closed: false,
        }],
    };
    let mut cap_data = VectorData {
        shape: None,
        path: vertical,
        fill: None,
        stroke: Some(PathStroke {
            color: Rgba8::WHITE,
            width: 10.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            dash: Vec::new(),

            gradient: None,

            opacity: 1.0,
        }),
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let butt = rasterize_vector_tile(&cap_data, TileId::new(0, 0), 256, 256).expect("butt");
    assert_eq!(butt.get(50, 55).a, 0);
    cap_data.stroke.as_mut().unwrap().cap = LineCap::Round;
    let round = rasterize_vector_tile(&cap_data, TileId::new(0, 0), 256, 256).expect("round");
    assert!(round.get(50, 55).a > 0);
    cap_data.stroke.as_mut().unwrap().cap = LineCap::Square;
    let square = rasterize_vector_tile(&cap_data, TileId::new(0, 0), 256, 256).expect("square");
    assert!(square.get(50, 55).a > 0);

    // Jonction miter vs bevel sur un angle droit.
    let corner = VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(50.0, 150.0)),
                PathNode::corner(Vec2::new(50.0, 50.0)),
                PathNode::corner(Vec2::new(150.0, 50.0)),
            ],
            closed: false,
        }],
    };
    let mut join_data = VectorData {
        shape: None,
        path: corner,
        fill: None,
        stroke: Some(PathStroke {
            color: Rgba8::WHITE,
            width: 20.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            dash: Vec::new(),

            gradient: None,

            opacity: 1.0,
        }),
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let miter = rasterize_vector_tile(&join_data, TileId::new(0, 0), 256, 256).expect("miter");
    join_data.stroke.as_mut().unwrap().join = LineJoin::Bevel;
    let bevel = rasterize_vector_tile(&join_data, TileId::new(0, 0), 256, 256).expect("bevel");
    join_data.stroke.as_mut().unwrap().join = LineJoin::Round;
    let round_join = rasterize_vector_tile(&join_data, TileId::new(0, 0), 256, 256).expect("round");
    // Coin extérieur : le miter remplit (40, 40), pas le bevel.
    assert_eq!(miter.get(40, 40).a, 255);
    assert_eq!(bevel.get(40, 40).a, 0);
    // (43, 43) : dans le miter et la jonction ronde (rayon 10), hors bevel.
    assert_eq!(miter.get(43, 43).a, 255);
    assert_eq!(bevel.get(43, 43).a, 0);
    assert!(round_join.get(43, 43).a > 0);
    assert!(miter.get(50, 50).a == 255);
}

#[test]
fn tuiles_sans_couture_sur_rectangle_et_ellipse() {
    let width = 512;
    let height = 512;

    // Rectangle solide à cheval sur x = 256 et y = 256.
    let rect = solid_data(
        rect_path(200.0, 200.0, 120.0, 120.0),
        Rgba8::rgb(40, 120, 220),
    );
    let mut assets = BTreeMap::new();
    assets.insert("v".to_string(), vector_grid(&rect, width, height));
    let pixels = frame_from_tiles(&doc_with_vector(&rect), &assets);
    let pixel = |x: u32, y: u32| -> Rgba8 {
        let offset = ((y * width + x) as usize) * 4;
        Rgba8::new(
            pixels[offset],
            pixels[offset + 1],
            pixels[offset + 2],
            pixels[offset + 3],
        )
    };
    for y in 200..320 {
        for x in 200..320 {
            assert_eq!(pixel(x, y), Rgba8::rgb(40, 120, 220), "rectangle ({x},{y})");
        }
    }
    assert_eq!(pixel(199, 250), Rgba8::TRANSPARENT);
    assert_eq!(pixel(320, 250), Rgba8::TRANSPARENT);

    // Ellipse centrée sur la frontière des quatre tuiles, symétrique et sans
    // bande transparente au niveau de x = 256 / y = 256.
    let ellipse = solid_data(
        ellipse_path(256.0, 256.0, 90.0, 60.0),
        Rgba8::rgb(230, 120, 40),
    );
    let grid = vector_grid(&ellipse, width, height);
    assert_eq!(grid.tile_count(), 4);
    let mut assembled = vec![0u8; (width * height * 4) as usize];
    for (id, tile) in grid.iter_tiles() {
        let x0 = id.x * 256;
        let y0 = id.y * 256;
        for ly in 0..256 {
            for lx in 0..256 {
                let color = tile.get(lx, ly);
                let offset = (((y0 + ly) * width + x0 + lx) as usize) * 4;
                assembled[offset..offset + 4]
                    .copy_from_slice(&[color.r, color.g, color.b, color.a]);
            }
        }
    }
    let alpha = |x: u32, y: u32| -> u8 { assembled[((y * width + x) as usize) * 4 + 3] };
    assert_eq!(alpha(255, 256), 255);
    assert_eq!(alpha(256, 256), 255);
    for offset in 1..80i32 {
        assert_eq!(
            alpha((256 - offset) as u32, 256),
            alpha((256 + offset - 1) as u32, 256)
        );
        assert_eq!(
            alpha(256, (256 - offset) as u32),
            alpha(256, (256 + offset - 1) as u32)
        );
    }
    assert_eq!(alpha(256, 180), 0);
    // Aucune couture verticale/horizontale : la couverture reste continue.
    assert!(alpha(255, 256) > 200 && alpha(256, 256) > 200);
}

fn doc_with_vector(data: &VectorData) -> DocModel {
    let mut layer = Layer::new("v", "Vecteur", LayerKind::Vector).with_vector(data.clone());
    layer.styles = None;
    DocModel::from_layers(512, 512, &[layer], &ContentMap::new(), 1)
}

#[test]
fn operations_booleennes_basiques() {
    let base = rect_path(0.0, 0.0, 10.0, 10.0);
    let other = rect_path(5.0, 0.0, 10.0, 10.0);

    let union = boolean_operation(&base, &other, BooleanOp::Union);
    assert!((polygon_net_area(&union) - 150.0).abs() < 0.1);
    assert_eq!(bounds_of(&union), (0.0, 0.0, 15.0, 10.0));

    let subtract = boolean_operation(&base, &other, BooleanOp::Subtract);
    assert!((polygon_net_area(&subtract) - 50.0).abs() < 0.1);
    assert_eq!(bounds_of(&subtract), (0.0, 0.0, 5.0, 10.0));

    let intersect = boolean_operation(&base, &other, BooleanOp::Intersect);
    assert!((polygon_net_area(&intersect) - 50.0).abs() < 0.1);
    assert_eq!(bounds_of(&intersect), (5.0, 0.0, 10.0, 10.0));

    let exclude = boolean_operation(&base, &other, BooleanOp::Exclude);
    assert!((polygon_net_area(&exclude) - 100.0).abs() < 0.1);
    assert_eq!(bounds_of(&exclude), (0.0, 0.0, 15.0, 10.0));
    // Toutes les sous-tracés produits sont fermés et angulaires.
    for op in [
        BooleanOp::Union,
        BooleanOp::Subtract,
        BooleanOp::Intersect,
        BooleanOp::Exclude,
    ] {
        let result = boolean_operation(&base, &other, op);
        for subpath in &result.subpaths {
            assert!(subpath.closed);
            assert!(subpath.nodes.len() >= 3);
            assert!(subpath.nodes.iter().all(|node| !node.smooth));
        }
    }
}

#[test]
fn operations_booleennes_respectent_la_regle_de_remplissage() {
    let mut nested = rect_path(0.0, 0.0, 100.0, 100.0);
    nested
        .subpaths
        .extend(rect_path(25.0, 25.0, 50.0, 50.0).subpaths);
    let empty = VectorPath::new();
    let normalized = boolean_operation_with_fill_rules(
        &nested,
        FillRule::EvenOdd,
        &empty,
        FillRule::NonZero,
        BooleanOp::Union,
    );
    assert!((polygon_net_area(&normalized) - 7500.0).abs() < 0.5);
}

#[test]
fn fusion_des_sous_traces_respecte_la_regle_de_remplissage() {
    let mut overlapping = rect_path(0.0, 0.0, 10.0, 10.0);
    overlapping
        .subpaths
        .extend(rect_path(5.0, 0.0, 10.0, 10.0).subpaths);
    let merged = merge_subpaths_with_fill_rule(&overlapping, FillRule::NonZero);
    assert!(
        (polygon_net_area(&merged) - 150.0).abs() < 0.5,
        "aire fusionnée = {}",
        polygon_net_area(&merged)
    );

    let mut nested = rect_path(0.0, 0.0, 100.0, 100.0);
    nested
        .subpaths
        .extend(rect_path(25.0, 25.0, 50.0, 50.0).subpaths);
    let merged = merge_subpaths_with_fill_rule(&nested, FillRule::EvenOdd);
    assert!(
        (polygon_net_area(&merged) - 7500.0).abs() < 0.5,
        "le trou EvenOdd doit être conservé : {}",
        polygon_net_area(&merged)
    );
    let merged = merge_subpaths_with_fill_rule(&nested, FillRule::NonZero);
    assert!(
        (polygon_net_area(&merged) - 10000.0).abs() < 0.5,
        "NonZero remplit l'ensemble : {}",
        polygon_net_area(&merged)
    );
}

#[test]
fn operations_booleennes_cas_limites() {
    let a = rect_path(0.0, 0.0, 10.0, 10.0);
    let disjoint = rect_path(20.0, 0.0, 10.0, 10.0);
    let same = rect_path(0.0, 0.0, 10.0, 10.0);
    let empty = VectorPath::new();

    let union = boolean_operation(&a, &disjoint, BooleanOp::Union);
    assert!((polygon_net_area(&union) - 200.0).abs() < 0.1);
    assert_eq!(union.subpaths.len(), 2);
    let subtract = boolean_operation(&a, &disjoint, BooleanOp::Subtract);
    assert!((polygon_net_area(&subtract) - 100.0).abs() < 0.1);
    let intersect = boolean_operation(&a, &disjoint, BooleanOp::Intersect);
    assert!(intersect.subpaths.is_empty() || polygon_net_area(&intersect) < 0.01);
    let exclude = boolean_operation(&a, &disjoint, BooleanOp::Exclude);
    assert!((polygon_net_area(&exclude) - 200.0).abs() < 0.1);

    let union = boolean_operation(&a, &same, BooleanOp::Union);
    assert!((polygon_net_area(&union) - 100.0).abs() < 0.1);
    let intersect = boolean_operation(&a, &same, BooleanOp::Intersect);
    assert!((polygon_net_area(&intersect) - 100.0).abs() < 0.1);
    let subtract = boolean_operation(&a, &same, BooleanOp::Subtract);
    assert!(subtract.subpaths.is_empty() || polygon_net_area(&subtract) < 0.01);
    let exclude = boolean_operation(&a, &same, BooleanOp::Exclude);
    assert!(exclude.subpaths.is_empty() || polygon_net_area(&exclude) < 0.01);

    for op in [
        BooleanOp::Union,
        BooleanOp::Subtract,
        BooleanOp::Intersect,
        BooleanOp::Exclude,
    ] {
        let empty_left = boolean_operation(&empty, &a, op);
        let empty_right = boolean_operation(&a, &empty, op);
        let _ = (empty_left, empty_right);
        let both = boolean_operation(&empty, &empty, op);
        assert!(both.subpaths.is_empty());
    }
    assert!(
        (polygon_net_area(&boolean_operation(&empty, &a, BooleanOp::Union)) - 100.0).abs() < 0.1
    );
    assert!(
        (polygon_net_area(&boolean_operation(&a, &empty, BooleanOp::Subtract)) - 100.0).abs() < 0.1
    );
    assert!(boolean_operation(&a, &empty, BooleanOp::Intersect)
        .subpaths
        .is_empty());
    assert!(boolean_operation(&empty, &a, BooleanOp::Subtract)
        .subpaths
        .is_empty());
    assert!(
        (polygon_net_area(&boolean_operation(&empty, &a, BooleanOp::Exclude)) - 100.0).abs() < 0.1
    );

    // Chevauchement / auto-intersection : aucune panique, aire cohérente.
    let bowtie = VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(0.0, 0.0)),
                PathNode::corner(Vec2::new(10.0, 10.0)),
                PathNode::corner(Vec2::new(10.0, 0.0)),
                PathNode::corner(Vec2::new(0.0, 10.0)),
            ],
            closed: true,
        }],
    };
    let result = boolean_operation(&bowtie, &a, BooleanOp::Union);
    assert!(polygon_net_area(&result) > 0.0);
    let result = boolean_operation(&a, &bowtie, BooleanOp::Intersect);
    assert!(polygon_net_area(&result) > 0.0);
}

#[test]
fn calque_vectoriel_seul_visible_et_transformé() {
    let data = solid_data(rect_path(20.0, 20.0, 60.0, 40.0), Rgba8::rgb(50, 200, 80));
    let mut layer = Layer::new("v", "Vecteur", LayerKind::Vector).with_vector(data.clone());
    let doc = DocModel::from_layers(256, 256, &[layer.clone()], &ContentMap::new(), 1);
    let mut assets = BTreeMap::new();
    assets.insert("v".to_string(), vector_grid(&data, 256, 256));
    let tile = compose_tile_with_assets(&doc, TileId::new(0, 0), &assets)
        .expect("calque vectoriel visible");
    assert_eq!(tile.get(50, 40), Rgba8::rgb(50, 200, 80));
    assert_eq!(tile.get(5, 5), Rgba8::TRANSPARENT);
    // Sans assets, un calque vectoriel seul reste ignoré.
    assert!(compose_tile_with_assets(&doc, TileId::new(0, 0), &BTreeMap::new()).is_none());

    // Translation entière du calque.
    layer.transform = Affine::translation(100.0, 50.0);
    let translated = DocModel::from_layers(256, 256, &[layer.clone()], &ContentMap::new(), 2);
    let tile =
        compose_tile_with_assets(&translated, TileId::new(0, 0), &assets).expect("translaté");
    assert_eq!(tile.get(150, 90), Rgba8::rgb(50, 200, 80));
    assert_eq!(tile.get(50, 40), Rgba8::TRANSPARENT);

    // Échelle x2 : le rectangle 20..80 × 20..60 devient 40..160 × 40..120.
    layer.transform = Affine::scale(2.0);
    let scaled = DocModel::from_layers(256, 256, &[layer.clone()], &ContentMap::new(), 3);
    let tile = compose_tile_with_assets(&scaled, TileId::new(0, 0), &assets).expect("échelle");
    assert_eq!(tile.get(100, 80), Rgba8::rgb(50, 200, 80));
    assert_eq!(tile.get(30, 30), Rgba8::TRANSPARENT);

    // Rotation de 90° autour du centre du document : le point (50, 40) du
    // calque est envoyé vers (216, 50) environ.
    layer.transform = Affine::around(128.0, 128.0, Affine::rotation(std::f32::consts::FRAC_PI_2));
    let rotated = DocModel::from_layers(256, 256, &[layer.clone()], &ContentMap::new(), 4);
    let tile = compose_tile_with_assets(&rotated, TileId::new(0, 0), &assets).expect("rotation");
    let expected = layer.transform.apply(50.0, 40.0);
    assert!((expected.0 - 216.0).abs() < 1e-3, "{expected:?}");
    assert!((expected.1 - 50.0).abs() < 1e-3, "{expected:?}");
    let rotated_pixel = tile.get(215, 50);
    assert!(
        rotated_pixel.a > 200 && rotated_pixel.g > 150,
        "{rotated_pixel:?}"
    );

    // Opacité, masque et mode de fusion.
    layer.transform = Affine::IDENTITY;
    layer.opacity = 0.5;
    let translucent = DocModel::from_layers(256, 256, &[layer.clone()], &ContentMap::new(), 5);
    let tile = compose_tile_with_assets(&translucent, TileId::new(0, 0), &assets).expect("opacité");
    assert!((tile.get(50, 40).a as i32 - 128).abs() <= 1);

    let mut content = ContentMap::new();
    content.set_mask(
        "v",
        Arc::new(TileGrid::from_fn(256, 256, |x, _| {
            if x < 50 {
                Rgba8::WHITE
            } else {
                Rgba8::BLACK
            }
        })),
    );
    layer.opacity = 1.0;
    let masked = DocModel::from_layers(256, 256, &[layer.clone()], &content, 6);
    let tile = compose_tile_with_assets(&masked, TileId::new(0, 0), &assets).expect("masque");
    assert_eq!(tile.get(30, 40).a, 255);
    assert_eq!(tile.get(70, 40).a, 0);

    // Fusion Produit sur un fond blanc.
    let mut content = ContentMap::new();
    content.set_raster(
        "bg",
        Arc::new(TileGrid::from_fn(256, 256, |_, _| Rgba8::WHITE)),
    );
    layer.blend = "Produit".to_string();
    let background = Layer::new("bg", "Fond", LayerKind::Raster);
    let blended = DocModel::from_layers(256, 256, &[layer, background], &content, 7);
    let mut assets2 = assets.clone();
    assets2.insert("v".to_string(), vector_grid(&data, 256, 256));
    let tile = compose_tile_with_assets(&blended, TileId::new(0, 0), &assets2).expect("fusion");
    let composite_pixel = tile.get(50, 40);
    assert_eq!(composite_pixel.a, 255);
    assert_eq!(composite_pixel.r, 50);
    assert_eq!(composite_pixel.g, 200);
    assert_eq!(composite_pixel.b, 80);
}

#[test]
fn renderer_viewport_document_et_cache_revision() {
    let data = solid_data(rect_path(32.0, 32.0, 64.0, 64.0), Rgba8::rgb(180, 60, 220));
    let layer = Layer::new("v", "Vecteur", LayerKind::Vector).with_vector(data.clone());
    let doc = DocModel::from_layers(
        256,
        256,
        std::slice::from_ref(&layer),
        &ContentMap::new(),
        1,
    );
    let mut renderer = CpuRenderer::new();
    let frame = renderer.render_document(&doc).expect("rendu document");
    assert_eq!(frame_pixel(&frame, 60, 60), Rgba8::rgb(180, 60, 220));
    assert_eq!(frame_pixel(&frame, 5, 5), Rgba8::TRANSPARENT);

    let request = RenderRequest {
        viewport: Viewport::fit(256, 256, 256, 256),
        dirty: Vec::new(),
    };
    let viewport = renderer.render_viewport(&doc, &request).expect("viewport");
    assert_eq!(viewport.pixels, frame.pixels);
    let second = renderer
        .render_viewport(&doc, &request)
        .expect("viewport 2");
    assert_eq!(second.pixels, frame.pixels);
    assert_eq!(renderer.stats().tiles_composed, 0);

    // Nouvelle révision : l'asset vectoriel est reconstruit.
    let mut changed = data.clone();
    changed.fill = Some(Fill::Solid(Rgba8::rgb(20, 220, 90)));
    let layer2 = Layer::new("v", "Vecteur", LayerKind::Vector).with_vector(changed);
    let doc2 = DocModel::from_layers(256, 256, &[layer2], &ContentMap::new(), 2);
    let frame2 = renderer.render_document(&doc2).expect("rendu révision 2");
    assert_eq!(frame_pixel(&frame2, 60, 60), Rgba8::rgb(20, 220, 90));

    // compose_document_with_assets délègue au même rendu.
    let mut assets = BTreeMap::new();
    assets.insert("v".to_string(), vector_grid(&data, 256, 256));
    let direct = compose_document_with_assets(&doc, &assets);
    assert_eq!(direct.pixels, frame.pixels);

    // reset() vide les assets : le rendu suivant reconstruit.
    renderer.reset(2);
    let after_reset = renderer.render_document(&doc2).expect("après reset");
    assert_eq!(after_reset.pixels, frame2.pixels);
}

#[test]
fn rasterisation_vectorielle_non_bornee_conserve_hors_document() {
    let color = Rgba8::rgb(212, 97, 60);
    let data = solid_data(rect_path(-300.0, -40.0, 900.0, 300.0), color);
    let grid = pixelity_render_cpu::rasterize_vector_content(&data);
    assert!(grid.is_unbounded());
    // Coordonnées négatives (hors coin haut-gauche) et positives au-delà d'un
    // petit document restent rasterisées.
    assert_eq!(grid.get(-250, 10), color);
    assert_eq!(grid.get(-10, -10), color);
    assert_eq!(grid.get(500, 100), color);
    assert_eq!(grid.get(-350, 100), Rgba8::TRANSPARENT);
}

#[test]
fn vecteur_etendu_hors_document_reste_rendu_apres_translation() {
    let orange = Rgba8::rgb(212, 97, 60);
    // Tracé local plus grand que le document (400 > 256), comme après édition
    // de nœuds ; le calque est ensuite décalé pour que la zone hors grille
    // documentaire entre dans le cadre du document.
    let data = solid_data(rect_path(0.0, 0.0, 400.0, 400.0), orange);
    let mut layer = Layer::new("v", "Vecteur", LayerKind::Vector).with_vector(data.clone());
    layer.transform = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: -100.0,
        f: -100.0,
    };
    let doc = DocModel::from_layers(256, 256, &[layer], &ContentMap::new(), 1);
    let mut renderer = CpuRenderer::new();
    let frame = renderer.render_document(&doc).expect("rendu document");
    // (220, 60) → local (320, 160) : au-delà de source_width = 256.
    assert_eq!(frame_pixel(&frame, 220, 60), orange);
    assert_eq!(frame_pixel(&frame, 20, 20), orange);

    // Symétrique : coordonnées locales négatives décalées dans le document.
    let data = solid_data(rect_path(-100.0, -100.0, 400.0, 400.0), orange);
    let mut layer = Layer::new("v", "Vecteur", LayerKind::Vector).with_vector(data);
    layer.transform = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 80.0,
        f: 80.0,
    };
    let doc = DocModel::from_layers(256, 256, &[layer], &ContentMap::new(), 2);
    let frame = renderer
        .render_document(&doc)
        .expect("rendu document négatif");
    // (5, 5) → local (-75, -75) : hors grille documentaire (négatif).
    assert_eq!(frame_pixel(&frame, 5, 5), orange);
    assert_eq!(frame_pixel(&frame, 250, 250), orange);
}

#[test]
fn grand_vecteur_transforme_est_rendu_sans_ecretage_local() {
    let color = Rgba8::rgb(218, 98, 64);
    let nodes = vec![
        PathNode {
            point: Vec2::new(20000.0, 9000.0),
            in_handle: Some(Vec2::new(-3000.0, 0.0)),
            out_handle: Some(Vec2::new(3000.0, 0.0)),
            smooth: true,
        },
        PathNode {
            point: Vec2::new(24500.0, 13500.0),
            in_handle: Some(Vec2::new(0.0, -3000.0)),
            out_handle: Some(Vec2::new(0.0, 3000.0)),
            smooth: true,
        },
        PathNode {
            point: Vec2::new(20000.0, 18000.0),
            in_handle: Some(Vec2::new(3000.0, 0.0)),
            out_handle: Some(Vec2::new(-3000.0, 0.0)),
            smooth: true,
        },
        PathNode {
            point: Vec2::new(15500.0, 13500.0),
            in_handle: Some(Vec2::new(0.0, 3000.0)),
            out_handle: Some(Vec2::new(0.0, -3000.0)),
            smooth: true,
        },
    ];
    let path = VectorPath {
        subpaths: vec![Subpath {
            nodes,
            closed: true,
        }],
    };
    let data = VectorData {
        shape: None,
        path: path.clone(),
        fill: Some(Fill::LinearGradient {
            start: Vec2::new(15500.0, 13500.0),
            end: Vec2::new(24500.0, 13500.0),
            stops: vec![
                GradientStop { offset: 0.0, color },
                GradientStop {
                    offset: 1.0,
                    color: Rgba8::rgb(40, 120, 220),
                },
            ],
        }),
        stroke: Some(PathStroke {
            color: Rgba8::rgb(250, 245, 230),
            width: 600.0,
            cap: LineCap::Round,
            join: LineJoin::Round,
            dash: Vec::new(),
            gradient: None,

            opacity: 1.0,
        }),
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    // Échelle 0.03, miroir, rotation et grand tracé local (> 512 tuiles) :
    // l'asset doit être pré-transformé dans l'espace source et rester complet.
    let world = Affine::translation(256.0, 192.0)
        * Affine::rotation(0.6)
        * Affine::scale_xy(-0.02, 0.02)
        * Affine::translation(-20000.0, -13500.0);
    let mut layer = Layer::new("v", "Vecteur", LayerKind::Vector).with_vector(data.clone());
    layer.transform = world;
    let doc = DocModel::from_layers(512, 384, &[layer], &ContentMap::new(), 1);

    let mut cache = pixelity_render_cpu::CpuAssetCache::new();
    let (assets, source_space) = cache.prepare_with_source_space(&doc);
    assert!(
        source_space.contains("v"),
        "un tracé trop grand doit être pré-transformé dans l'espace source"
    );
    assert!(!assets["v"].is_unbounded());

    let request = RenderRequest {
        viewport: Viewport::fit(512, 384, 512, 384),
        dirty: Vec::new(),
    };
    let mut renderer = CpuRenderer::new();
    let transformed = renderer.render_viewport(&doc, &request).expect("rendu");

    // Référence : le même tracé transformé dans le repère source, sans
    // transformation de calque.
    let path_world = path.transformed(world);
    let fill_world = Fill::LinearGradient {
        start: {
            let (x, y) = world.apply(15500.0, 13500.0);
            Vec2::new(x, y)
        },
        end: {
            let (x, y) = world.apply(24500.0, 13500.0);
            Vec2::new(x, y)
        },
        stops: match &data.fill {
            Some(Fill::LinearGradient { stops, .. }) => stops.clone(),
            _ => unreachable!(),
        },
    };
    let world_data = VectorData {
        shape: None,
        path: path_world,
        fill: Some(fill_world),
        stroke: Some(PathStroke {
            color: Rgba8::rgb(250, 245, 230),
            width: 12.0,
            cap: LineCap::Round,
            join: LineJoin::Round,
            dash: Vec::new(),
            gradient: None,

            opacity: 1.0,
        }),
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let layer_world = Layer::new("v", "Vecteur", LayerKind::Vector).with_vector(world_data);
    let doc_world = DocModel::from_layers(512, 384, &[layer_world], &ContentMap::new(), 1);
    let mut reference_renderer = CpuRenderer::new();
    let reference = reference_renderer
        .render_viewport(&doc_world, &request)
        .expect("référence");

    let mut filled = 0usize;
    let mut differing = 0usize;
    for (a, b) in transformed
        .pixels
        .chunks_exact(4)
        .zip(reference.pixels.chunks_exact(4))
    {
        if a[3] > 128 {
            filled += 1;
        }
        if a.iter()
            .zip(b.iter())
            .any(|(left, right)| (*left as i32 - *right as i32).abs() > 40)
        {
            differing += 1;
        }
    }
    assert!(filled > 20_000, "forme attendue visible : {filled} pixels");
    assert!(
        differing * 20 < filled,
        "le rendu pré-transformé doit coïncider avec la référence ({differing} écarts pour {filled} pixels)"
    );
    assert_eq!(
        frame_pixel(&transformed, 256, 192),
        frame_pixel(&reference, 256, 192)
    );
    assert_eq!(frame_pixel(&transformed, 256, 192).a, 255);
}
