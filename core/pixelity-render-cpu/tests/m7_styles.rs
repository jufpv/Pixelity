//! Tests M7 — styles de calque non destructifs (contour, ombres, remplissage).

use std::sync::Arc;

use pixelity_app::ports::{RenderRequest, Renderer};
use pixelity_core::{
    ContentMap, DocModel, DropShadow, Fill, GradientStop, Layer, LayerKind, LayerStyle, PathNode,
    Rgba8, StrokePosition, StyleStroke, Subpath, TextData, TileGrid, Vec2, VectorData, VectorPath,
    Viewport,
};
use pixelity_render_cpu::{apply_styles_to_grid, CpuRenderer};

fn rect_grid(width: u32, height: u32, rect: (i32, i32, i32, i32), color: Rgba8) -> Arc<TileGrid> {
    Arc::new(TileGrid::from_fn(width, height, |x, y| {
        let (x0, y0, x1, y1) = rect;
        if (x as i32) >= x0 && (x as i32) < x1 && (y as i32) >= y0 && (y as i32) < y1 {
            color
        } else {
            Rgba8::TRANSPARENT
        }
    }))
}

fn base_rect() -> Arc<TileGrid> {
    rect_grid(256, 256, (100, 100, 140, 140), Rgba8::rgb(20, 80, 200))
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

#[test]
fn contours_outside_center_inside() {
    for (position, inside_x, outside_x, far_x, center_survives) in [
        (StrokePosition::Outside, 120, 98, 90, true),
        (StrokePosition::Center, 102, 96, 92, true),
        (StrokePosition::Inside, 102, 98, 98, true),
    ] {
        let style = LayerStyle {
            stroke: Some(StyleStroke {
                color: Rgba8::rgb(255, 0, 0),
                width: if position == StrokePosition::Center {
                    10.0
                } else {
                    8.0
                },
                position,
            }),
            shadows: Vec::new(),
            fill: None,

            ..LayerStyle::default()
        };
        let grid = apply_styles_to_grid(&base_rect(), &style, 256, 256);
        let inside = grid.get(inside_x, 120);
        assert!(inside.a > 200, "{position:?} intérieur {inside:?}");
        if position != StrokePosition::Inside {
            let outside = grid.get(outside_x, 120);
            assert!(outside.a > 200, "{position:?} extérieur {outside:?}");
            assert_eq!(outside.r, 255, "{position:?}");
        } else {
            // Un contour intérieur ne déborde pas hors de la silhouette.
            assert_eq!(grid.get(outside_x, 120).a, 0);
        }
        assert_eq!(grid.get(far_x, 120).a, 0, "{position:?} loin");
        if center_survives {
            assert_eq!(
                grid.get(120, 120),
                Rgba8::rgb(20, 80, 200),
                "{position:?} centre"
            );
        }
    }
}

#[test]
fn ombre_decalee_derriere_le_contenu() {
    let style = LayerStyle {
        stroke: None,
        shadows: vec![DropShadow {
            color: Rgba8::BLACK,
            offset_x: 20.0,
            offset_y: 10.0,
            blur: 0.0,
            spread: 0.0,
        }],
        fill: None,

        ..LayerStyle::default()
    };
    let grid = apply_styles_to_grid(&base_rect(), &style, 256, 256);
    // Zone d'ombre seule (hors du rectangle d'origine).
    assert_eq!(grid.get(150, 120), Rgba8::BLACK);
    // Le contenu reste au-dessus de l'ombre dans la zone de recouvrement.
    assert_eq!(grid.get(130, 130), Rgba8::rgb(20, 80, 200));
    // Contenu hors de l'ombre décalée, et hors contenu/ombre.
    assert_eq!(grid.get(105, 105), Rgba8::rgb(20, 80, 200));
    assert_eq!(grid.get(90, 105), Rgba8::TRANSPARENT);
    assert_eq!(grid.get(180, 120).a, 0);
}

#[test]
fn ombre_floue_et_spread() {
    let blur_style = LayerStyle {
        stroke: None,
        shadows: vec![DropShadow {
            color: Rgba8::new(0, 0, 0, 255),
            offset_x: 0.0,
            offset_y: 0.0,
            blur: 10.0,
            spread: 0.0,
        }],
        fill: None,

        ..LayerStyle::default()
    };
    let blurred = apply_styles_to_grid(&base_rect(), &blur_style, 256, 256);
    let near = blurred.get(98, 120).a;
    let far = blurred.get(92, 120).a;
    assert!(near > far, "flou non décroissant : {near} vs {far}");
    assert!(far > 0, "halo du flou absent");
    assert!(near < 255, "bord flou trop dur : {near}");
    let far_away = blurred.get(50, 120).a;
    assert!(far_away < far, "{far_away} vs {far}");
    // Le centre du contenu opaque reste intact.
    assert_eq!(blurred.get(120, 120), Rgba8::rgb(20, 80, 200));

    let spread_style = LayerStyle {
        stroke: None,
        shadows: vec![DropShadow {
            color: Rgba8::BLACK,
            offset_x: 0.0,
            offset_y: 0.0,
            blur: 0.0,
            spread: 10.0,
        }],
        fill: None,

        ..LayerStyle::default()
    };
    let spread = apply_styles_to_grid(&base_rect(), &spread_style, 256, 256);
    assert_eq!(spread.get(92, 120), Rgba8::BLACK);
    assert!(spread.get(95, 120).a > 200);
    assert_eq!(spread.get(84, 120).a, 0);
}

#[test]
fn ordre_des_ombres_multiples() {
    let style = LayerStyle {
        stroke: None,
        shadows: vec![
            DropShadow {
                color: Rgba8::rgb(255, 0, 0),
                offset_x: 20.0,
                offset_y: 0.0,
                blur: 0.0,
                spread: 0.0,
            },
            DropShadow {
                color: Rgba8::rgb(0, 0, 255),
                offset_x: 20.0,
                offset_y: 0.0,
                blur: 0.0,
                spread: 0.0,
            },
        ],
        fill: None,

        ..LayerStyle::default()
    };
    let grid = apply_styles_to_grid(&base_rect(), &style, 256, 256);
    // La seconde ombre est composée par-dessus la première.
    assert_eq!(grid.get(150, 120), Rgba8::rgb(0, 0, 255));
    // Le contenu reste devant les deux ombres.
    assert_eq!(grid.get(130, 120), Rgba8::rgb(20, 80, 200));
}

#[test]
fn remplissage_solide_et_degrade_conserve_alpha() {
    let solid = LayerStyle {
        stroke: None,
        shadows: Vec::new(),
        fill: Some(Fill::Solid(Rgba8::rgb(0, 200, 40))),

        ..LayerStyle::default()
    };
    let grid = apply_styles_to_grid(&base_rect(), &solid, 256, 256);
    assert_eq!(grid.get(120, 120), Rgba8::rgb(0, 200, 40));
    assert_eq!(grid.get(50, 50), Rgba8::TRANSPARENT);

    // Contenu semi-transparent : l'alpha d'origine est conservé.
    let translucent = rect_grid(256, 256, (100, 100, 140, 140), Rgba8::new(20, 80, 200, 128));
    let grid = apply_styles_to_grid(&translucent, &solid, 256, 256);
    let pixel = grid.get(120, 120);
    assert_eq!(pixel.a, 128);
    assert_eq!((pixel.r, pixel.g, pixel.b), (0, 200, 40));

    let gradient = LayerStyle {
        stroke: None,
        shadows: Vec::new(),
        fill: Some(Fill::LinearGradient {
            start: Vec2::new(100.0, 0.0),
            end: Vec2::new(140.0, 0.0),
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
        }),

        ..LayerStyle::default()
    };
    let grid = apply_styles_to_grid(&base_rect(), &gradient, 256, 256);
    let left = grid.get(102, 120);
    let middle = grid.get(120, 120);
    let right = grid.get(137, 120);
    assert_eq!(left.a, 255);
    assert_eq!(middle.a, 255);
    assert_eq!(right.a, 255);
    assert!(
        left.r < middle.r && middle.r < right.r,
        "{left:?} {middle:?} {right:?}"
    );
    assert!(left.r < 40 && right.r > 215);
}

fn vector_rect_data(color: Rgba8) -> VectorData {
    VectorData {
        shape: None,
        path: VectorPath {
            subpaths: vec![Subpath {
                nodes: vec![
                    PathNode::corner(Vec2::new(60.0, 60.0)),
                    PathNode::corner(Vec2::new(140.0, 60.0)),
                    PathNode::corner(Vec2::new(140.0, 140.0)),
                    PathNode::corner(Vec2::new(60.0, 140.0)),
                ],
                closed: true,
            }],
        },
        fill: Some(Fill::Solid(color)),
        stroke: None,
        fill_rule: pixelity_core::FillRule::NonZero,
        fills: Vec::new(),
        strokes: Vec::new(),
    }
}

#[test]
fn style_sur_calque_vectoriel_et_cache() {
    let style = LayerStyle {
        stroke: Some(StyleStroke {
            color: Rgba8::BLACK,
            width: 6.0,
            position: StrokePosition::Outside,
        }),
        shadows: vec![DropShadow {
            color: Rgba8::rgb(255, 0, 0),
            offset_x: 20.0,
            offset_y: 20.0,
            blur: 0.0,
            spread: 0.0,
        }],
        fill: Some(Fill::Solid(Rgba8::rgb(0, 220, 100))),

        ..LayerStyle::default()
    };
    let layer = Layer::new("v", "Vecteur", LayerKind::Vector)
        .with_vector(vector_rect_data(Rgba8::rgb(230, 130, 30)))
        .with_styles(style.clone());
    let doc = DocModel::from_layers(
        256,
        256,
        std::slice::from_ref(&layer),
        &ContentMap::new(),
        10,
    );
    let mut renderer = CpuRenderer::new();
    let frame = renderer.render_document(&doc).expect("rendu stylé");
    // Le remplissage de style remplace la couleur du contenu.
    assert_eq!(frame_pixel(&frame, 100, 100), Rgba8::rgb(0, 220, 100));
    // Contour extérieur noir autour du rectangle.
    assert_eq!(frame_pixel(&frame, 57, 100), Rgba8::BLACK);
    // Ombre rouge décalée derrière le contenu.
    assert_eq!(frame_pixel(&frame, 150, 150), Rgba8::rgb(255, 0, 0));
    // Recouvrement contenu/ombre : le contenu reste devant.
    assert_eq!(frame_pixel(&frame, 130, 130), Rgba8::rgb(0, 220, 100));
    // Hors effets.
    assert_eq!(frame_pixel(&frame, 5, 5), Rgba8::TRANSPARENT);

    let request = RenderRequest {
        viewport: Viewport::fit(256, 256, 256, 256),
        dirty: Vec::new(),
    };
    let viewport = renderer.render_viewport(&doc, &request).expect("viewport");
    assert_eq!(viewport.pixels, frame.pixels);
    let cached = renderer.render_viewport(&doc, &request).expect("cache");
    assert_eq!(cached.pixels, frame.pixels);
    assert_eq!(renderer.stats().tiles_composed, 0);

    // Révision suivante : style modifié, le cache d'assets est invalidé.
    let mut new_style = style;
    new_style.fill = Some(Fill::Solid(Rgba8::rgb(30, 60, 240)));
    let layer2 = Layer::new("v", "Vecteur", LayerKind::Vector)
        .with_vector(vector_rect_data(Rgba8::rgb(230, 130, 30)))
        .with_styles(new_style);
    let doc2 = DocModel::from_layers(256, 256, &[layer2], &ContentMap::new(), 11);
    let frame2 = renderer.render_document(&doc2).expect("révision 2");
    assert_eq!(frame_pixel(&frame2, 100, 100), Rgba8::rgb(30, 60, 240));
}

#[test]
fn style_sur_calque_raster_avec_alpha_et_bords() {
    let base = rect_grid(300, 200, (260, 40, 280, 60), Rgba8::new(200, 40, 40, 180));
    let style = LayerStyle {
        stroke: Some(StyleStroke {
            color: Rgba8::rgb(250, 250, 0),
            width: 4.0,
            position: StrokePosition::Outside,
        }),
        shadows: vec![DropShadow {
            color: Rgba8::BLACK,
            offset_x: 30.0,
            offset_y: 10.0,
            blur: 0.0,
            spread: 0.0,
        }],
        fill: None,

        ..LayerStyle::default()
    };
    let content = ContentMap::new();
    let mut content = content;
    content.set_raster("r", Arc::clone(&base));
    let layer = Layer::new("r", "Raster", LayerKind::Raster).with_styles(style);
    let doc = DocModel::from_layers(300, 200, &[layer], &content, 20);
    let mut renderer = CpuRenderer::new();
    let frame = renderer.render_document(&doc).expect("raster stylé");
    assert_eq!(frame_pixel(&frame, 295, 55), Rgba8::BLACK);
    assert_eq!(frame_pixel(&frame, 5, 55), Rgba8::TRANSPARENT);
    assert_eq!(frame_pixel(&frame, 270, 50).a, 180);
    assert_eq!(frame_pixel(&frame, 256, 50), Rgba8::rgb(250, 250, 0));
    // Bords du canevas respectés, pas de débordement hors document.
    assert_eq!(frame_pixel(&frame, 299, 199), Rgba8::TRANSPARENT);
    assert_eq!(frame_pixel(&frame, 0, 0), Rgba8::TRANSPARENT);

    // Grille de sortie aux dimensions du document, bordures transparentes.
    let styled = apply_styles_to_grid(
        &base,
        &LayerStyle {
            stroke: None,
            shadows: vec![DropShadow {
                color: Rgba8::BLACK,
                offset_x: 30.0,
                offset_y: 10.0,
                blur: 0.0,
                spread: 0.0,
            }],
            fill: None,

            ..LayerStyle::default()
        },
        300,
        200,
    );
    assert_eq!((styled.width(), styled.height()), (300, 200));
    assert_eq!(styled.get(295, 55), Rgba8::BLACK);
    assert_eq!(styled.get(0, 0), Rgba8::TRANSPARENT);

    // Style vide : grille identique, et dimensions nulles gérées.
    let unchanged = apply_styles_to_grid(&base, &LayerStyle::default(), 300, 200);
    assert_eq!(unchanged.get(270, 50), base.get(270, 50));
    let zero = apply_styles_to_grid(&base, &LayerStyle::default(), 0, 0);
    assert!(zero.is_empty());
}

#[test]
fn style_sur_calque_texte_via_renderer() {
    let text = TextData {
        content: "H".to_string(),
        font_size: 96.0,
        color: Rgba8::WHITE,
        position: Vec2::new(40.0, 40.0),
        ..TextData::default()
    };
    let layer = Layer::new("t", "Texte", LayerKind::Text).with_text(text.clone());
    let doc = DocModel::from_layers(256, 256, &[layer], &ContentMap::new(), 30);
    let mut renderer = CpuRenderer::new();
    let plain = renderer.render_document(&doc).expect("texte rendu");
    let has_white = (0..256).any(|y| {
        (0..256).any(|x| {
            let pixel = frame_pixel(&plain, x, y);
            pixel.a > 200 && pixel.r > 200 && pixel.g > 200 && pixel.b > 200
        })
    });
    assert!(has_white, "aucun pixel de texte blanc rendu");

    let styled_layer = Layer::new("t", "Texte", LayerKind::Text)
        .with_text(text)
        .with_styles(LayerStyle {
            stroke: None,
            shadows: Vec::new(),
            fill: Some(Fill::Solid(Rgba8::rgb(255, 0, 0))),

            ..LayerStyle::default()
        });
    let styled_doc = DocModel::from_layers(256, 256, &[styled_layer], &ContentMap::new(), 31);
    let styled = renderer.render_document(&styled_doc).expect("texte stylé");
    let has_red = (0..256).any(|y| {
        (0..256).any(|x| {
            let pixel = frame_pixel(&styled, x, y);
            pixel.a > 200 && pixel.r == 255 && pixel.g == 0 && pixel.b == 0
        })
    });
    assert!(
        has_red,
        "le remplissage du style n'est pas appliqué au texte"
    );
}
