//! PP.5 — rendu CPU des vecteurs enrichis : remplissages et contours multiples
//! empilés, opacité par trait, et non-régression du modèle historique.

use pixelity_core::{
    Fill, FillRule, GradientStop, LineCap, LineJoin, PathNode, PathStroke, Rgba8, Subpath, TileId,
    Vec2, VectorData, VectorPath,
};
use pixelity_render_cpu::{rasterize_vector_tile, rasterize_vector_tile_unbounded};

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

fn stroke(color: Rgba8, width: f32, opacity: f32) -> PathStroke {
    PathStroke {
        color,
        width,
        cap: LineCap::Butt,
        join: LineJoin::Miter,
        dash: Vec::new(),
        gradient: None,
        opacity,
    }
}

#[test]
fn remplissages_et_contours_multiples_superposes() {
    let path = rect_path(40.0, 40.0, 120.0, 80.0);
    let first_stroke = stroke(Rgba8::BLACK, 16.0, 0.5);
    let second_stroke = stroke(Rgba8::rgb(255, 255, 0), 6.0, 1.0);
    let data = VectorData {
        shape: None,
        path,
        // Le champ historique diffère : les listes non vides font foi.
        fill: Some(Fill::Solid(Rgba8::rgb(255, 0, 255))),
        stroke: Some(first_stroke.clone()),
        fills: vec![
            Fill::Solid(Rgba8::rgb(255, 0, 0)),
            Fill::LinearGradient {
                start: Vec2::new(40.0, 80.0),
                end: Vec2::new(160.0, 80.0),
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: Rgba8::new(0, 0, 255, 128),
                    },
                    GradientStop {
                        offset: 1.0,
                        color: Rgba8::new(0, 255, 0, 255),
                    },
                ],
            },
        ],
        strokes: vec![first_stroke, second_stroke],
        fill_rule: FillRule::NonZero,
    };
    let tile = rasterize_vector_tile(&data, TileId::new(0, 0), 256, 256).expect("tuile");

    // Remplissage 1 rouge puis remplissage 2 bleu demi-transparent à gauche :
    // composition rouge + bleu ~ violet opaque.
    let left_fill = tile.get(50, 80);
    assert!(left_fill.a > 250, "alpha gauche {}", left_fill.a);
    assert!(
        (105..=140).contains(&left_fill.r) && (115..=140).contains(&left_fill.b),
        "violet attendu à gauche : {left_fill:?}"
    );
    assert!(left_fill.g < 30, "vert gauche : {left_fill:?}");

    // À droite le dégradé devient vert opaque par-dessus le rouge.
    let right_fill = tile.get(150, 80);
    assert!(right_fill.a > 240, "alpha droite {}", right_fill.a);
    assert!(
        right_fill.g > 200 && right_fill.g > right_fill.r + 80,
        "vert attendu à droite : {right_fill:?}"
    );

    // Bord gauche : contour 1 noir à 50 % seul hors du remplissage et du
    // contour 2 -> alpha réduit de moitié.
    let outer_stroke = tile.get(34, 80);
    assert!(
        (122..=132).contains(&outer_stroke.a),
        "alpha contour 0.5 : {outer_stroke:?}"
    );
    assert!(
        outer_stroke.r <= 3 && outer_stroke.g <= 3 && outer_stroke.b <= 3,
        "noir translucide attendu : {outer_stroke:?}"
    );

    // Bord : le contour 2 jaune opaque recouvre le contour 1 et le remplissage.
    let inner_stroke = tile.get(40, 80);
    assert!(inner_stroke.a > 250, "alpha contour 2 {}", inner_stroke.a);
    assert!(
        inner_stroke.r > 245 && inner_stroke.g > 245 && inner_stroke.b < 10,
        "jaune opaque attendu : {inner_stroke:?}"
    );

    // Contour 1 demi-transparent par-dessus le remplissage : assombrit sans
    // modifier l'alpha du remplissage opaque.
    let shade = tile.get(46, 80);
    let plain_fill = tile.get(52, 80);
    assert_eq!(shade.a, 255);
    assert_eq!(plain_fill.a, 255);
    let shade_sum = u32::from(shade.r) + u32::from(shade.g) + u32::from(shade.b);
    let plain_sum = u32::from(plain_fill.r) + u32::from(plain_fill.g) + u32::from(plain_fill.b);
    assert!(
        shade_sum + 60 < plain_sum,
        "le contour 0.5 doit assombrir : {shade:?} vs {plain_fill:?}"
    );
}

#[test]
fn opacite_nulle_rend_le_trait_invisible() {
    let path = rect_path(40.0, 40.0, 120.0, 80.0);

    // Contour seul à opacité nulle : aucune tuile produite.
    let invisible_only = VectorData {
        shape: None,
        path: path.clone(),
        stroke: Some(stroke(Rgba8::BLACK, 24.0, 0.0)),
        fill_rule: FillRule::NonZero,
        ..VectorData::default()
    };
    assert!(rasterize_vector_tile(&invisible_only, TileId::new(0, 0), 256, 256).is_none());

    // Contour à opacité nulle sur un remplissage : le débordement du trait
    // reste transparent.
    let invisible_over_fill = VectorData {
        shape: None,
        path,
        fill: Some(Fill::Solid(Rgba8::rgb(20, 180, 90))),
        strokes: vec![stroke(Rgba8::BLACK, 24.0, 0.0)],
        fill_rule: FillRule::NonZero,
        ..VectorData::default()
    };
    let tile = rasterize_vector_tile(&invisible_over_fill, TileId::new(0, 0), 256, 256)
        .expect("remplissage");
    assert_eq!(tile.get(30, 80).a, 0, "débordement invisible");
    assert_eq!(tile.get(100, 80), Rgba8::rgb(20, 180, 90));
}

#[test]
fn opacite_de_contour_demi_reduit_alpha_couleur_et_degrade() {
    let path = rect_path(40.0, 40.0, 120.0, 80.0);

    // Contour uni à 0.5 : alpha ~128, contre 255 à opacité 1.
    let solid_half = VectorData {
        shape: None,
        path: path.clone(),
        fill: None,
        stroke: Some(stroke(Rgba8::BLACK, 10.0, 0.5)),
        fill_rule: FillRule::NonZero,
        ..VectorData::default()
    };
    let half_tile =
        rasterize_vector_tile(&solid_half, TileId::new(0, 0), 256, 256).expect("contour demi");
    let pixel = half_tile.get(100, 36);
    assert!(
        (123..=133).contains(&pixel.a),
        "alpha 0.5 attendu : {pixel:?}"
    );

    let solid_full = VectorData {
        shape: None,
        path: path.clone(),
        fill: None,
        stroke: Some(stroke(Rgba8::BLACK, 10.0, 1.0)),
        fill_rule: FillRule::NonZero,
        ..VectorData::default()
    };
    let full_tile =
        rasterize_vector_tile(&solid_full, TileId::new(0, 0), 256, 256).expect("contour opaque");
    assert_eq!(full_tile.get(100, 36).a, 255);

    // Contour dégradé à 0.5 : l'opacité s'applique aussi aux arrêts.
    let gradient_half = VectorData {
        shape: None,
        path,
        fill: None,
        stroke: Some(PathStroke {
            color: Rgba8::TRANSPARENT,
            width: 10.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            dash: Vec::new(),
            gradient: Some(Fill::LinearGradient {
                start: Vec2::new(40.0, 0.0),
                end: Vec2::new(160.0, 0.0),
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
            opacity: 0.5,
        }),
        fill_rule: FillRule::NonZero,
        ..VectorData::default()
    };
    let tile =
        rasterize_vector_tile(&gradient_half, TileId::new(0, 0), 256, 256).expect("dégradé demi");
    let left = tile.get(46, 36);
    let right = tile.get(154, 36);
    assert!(
        (120..=136).contains(&left.a),
        "alpha dégradé gauche : {left:?}"
    );
    assert!(
        (120..=136).contains(&right.a),
        "alpha dégradé droite : {right:?}"
    );
    assert!(left.r > left.b + 100, "rouge à gauche : {left:?}");
    assert!(right.b > right.r + 100, "bleu à droite : {right:?}");
}

#[test]
fn legacy_un_seul_remplissage_et_contour_equivaut_aux_listes() {
    let path = rect_path(40.0, 40.0, 120.0, 80.0);
    let fill = Fill::Solid(Rgba8::rgb(30, 200, 110));
    let outline = stroke(Rgba8::rgb(220, 60, 30), 8.0, 1.0);

    let legacy = VectorData {
        shape: None,
        path: path.clone(),
        fill: Some(fill.clone()),
        stroke: Some(outline.clone()),
        fill_rule: FillRule::NonZero,
        ..VectorData::default()
    };
    let listed = VectorData {
        shape: None,
        path,
        fill: None,
        stroke: None,
        fills: vec![fill],
        strokes: vec![outline],
        fill_rule: FillRule::NonZero,
    };

    let legacy_tile = rasterize_vector_tile_unbounded(&legacy, TileId::new(0, 0)).expect("legacy");
    let listed_tile = rasterize_vector_tile_unbounded(&listed, TileId::new(0, 0)).expect("listes");
    assert_eq!(legacy_tile.get(100, 80), Rgba8::rgb(30, 200, 110));
    assert_eq!(legacy_tile.get(100, 40), Rgba8::rgb(220, 60, 30));
    for y in 0..64 {
        for x in 0..64 {
            assert_eq!(
                legacy_tile.get(x, y),
                listed_tile.get(x, y),
                "pixel ({x}, {y})"
            );
        }
    }
}
