//! PP.5 — styles de calque étendus façon PSD : contours multiples, ombres
//! internes, lueurs externe/interne, biseau et satin, sur silhouettes raster
//! et vectorielle.

use std::sync::Arc;

use pixelity_app::ports::Renderer;
use pixelity_core::{
    Bevel, ContentMap, DocModel, DropShadow, Fill, FillRule, Glow, InnerShadow, Layer, LayerKind,
    LayerStyle, PathNode, Rgba8, Satin, StrokePosition, StyleStroke, Subpath, TileGrid, Vec2,
    VectorData, VectorPath,
};
use pixelity_render_cpu::{apply_styles_to_grid, CpuRenderer};

const BASE_COLOR: Rgba8 = Rgba8::new(20, 80, 200, 255);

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
    rect_grid(256, 256, (100, 100, 140, 140), BASE_COLOR)
}

fn stroke(color: Rgba8, width: f32, position: StrokePosition) -> StyleStroke {
    StyleStroke {
        color,
        width,
        position,
    }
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
fn contours_multiples_empiles_sans_doublon() {
    let red = stroke(Rgba8::rgb(255, 0, 0), 8.0, StrokePosition::Outside);
    let green = stroke(Rgba8::rgb(0, 255, 0), 4.0, StrokePosition::Inside);
    let blue = stroke(Rgba8::rgb(0, 0, 255), 4.0, StrokePosition::Outside);
    let style = LayerStyle {
        // Legacy + contour additionnel distinct : les deux sont rendus.
        stroke: Some(red.clone()),
        strokes: vec![green.clone(), blue.clone()],
        ..LayerStyle::default()
    };
    assert_eq!(style.stroke_list().len(), 3);
    let grid = apply_styles_to_grid(&base_rect(), &style, 256, 256);
    // Contour bleu extérieur le plus externe (largeur 4) : x=98 est couvert.
    assert_eq!(grid.get(98, 120), Rgba8::rgb(0, 0, 255));
    // Contour rouge extérieur plus large (8) : x=94 n'est couvert que par lui.
    assert_eq!(grid.get(94, 120), Rgba8::rgb(255, 0, 0));
    assert_eq!(grid.get(90, 120).a, 0);
    // Contour vert intérieur : bord intérieur x=102, contenu préservé au centre.
    assert_eq!(grid.get(102, 120), Rgba8::rgb(0, 255, 0));
    assert_eq!(grid.get(120, 120), BASE_COLOR);

    // Forme canonique avec doublon : `strokes` commence par le legacy, il ne
    // doit pas être composé deux fois (mêmes pixels exactement).
    let dedup = LayerStyle {
        stroke: Some(red.clone()),
        strokes: vec![red, green, blue],
        ..LayerStyle::default()
    };
    let grid_dedup = apply_styles_to_grid(&base_rect(), &dedup, 256, 256);
    for (x, y) in [(94, 120), (98, 120), (102, 120), (120, 120), (90, 120)] {
        assert_eq!(grid_dedup.get(x, y), grid.get(x, y), "pixel ({x}, {y})");
    }
}

#[test]
fn ombre_interne_offset_et_choke() {
    let style = LayerStyle {
        inner_shadows: vec![InnerShadow {
            color: Rgba8::BLACK,
            offset_x: 6.0,
            offset_y: 0.0,
            blur: 0.0,
            spread: 0.0,
        }],
        ..LayerStyle::default()
    };
    let grid = apply_styles_to_grid(&base_rect(), &style, 256, 256);
    // Ombre projetée depuis le bord gauche vers l'intérieur (décalage +6).
    assert_eq!(grid.get(103, 120), Rgba8::BLACK);
    // Bord droit et centre intacts.
    assert_eq!(grid.get(137, 120), BASE_COLOR);
    assert_eq!(grid.get(120, 120), BASE_COLOR);
    // Aucun débordement hors de la silhouette.
    assert_eq!(grid.get(96, 120).a, 0);
    assert_eq!(grid.get(103, 97).a, 0);

    // Choke (`spread`) sans décalage : l'ombre mange le bord intérieur.
    let choke = LayerStyle {
        inner_shadows: vec![InnerShadow {
            color: Rgba8::new(0, 0, 0, 255),
            offset_x: 0.0,
            offset_y: 0.0,
            blur: 0.0,
            spread: 5.0,
        }],
        ..LayerStyle::default()
    };
    let grid_choke = apply_styles_to_grid(&base_rect(), &choke, 256, 256);
    assert_eq!(grid_choke.get(102, 120), Rgba8::BLACK);
    assert_eq!(grid_choke.get(103, 120), Rgba8::BLACK);
    let fringe = grid_choke.get(104, 120);
    assert!(
        fringe.r < BASE_COLOR.r && fringe.b < BASE_COLOR.b,
        "bord du choke attendu assombri, obtenu {fringe:?}"
    );
    assert_eq!(grid_choke.get(112, 120), BASE_COLOR);
}

#[test]
fn lueur_externe_halo_colore_autour_de_la_silhouette() {
    let style = LayerStyle {
        outer_glow: Some(Glow {
            color: Rgba8::rgb(255, 200, 0),
            blur: 10.0,
            spread: 0.0,
        }),
        ..LayerStyle::default()
    };
    let grid = apply_styles_to_grid(&base_rect(), &style, 256, 256);
    // Halo juste à l'extérieur du bord gauche.
    let near = grid.get(97, 120);
    assert!(
        near.a > 20 && near.r > 200 && near.g > 150 && near.b < 40,
        "halo attendu jaune translucide, obtenu {near:?}"
    );
    let closer = grid.get(99, 120);
    assert!(
        closer.a > near.a,
        "le halo doit décroître vers l'extérieur : {closer:?} vs {near:?}"
    );
    // Décroissance et disparition loin du calque.
    let far = grid.get(75, 120);
    assert_eq!(far.a, 0, "halo résiduel loin du calque : {far:?}");
    // Le contenu reste au-dessus de la lueur.
    assert_eq!(grid.get(120, 120), BASE_COLOR);
    // La lueur n'altère pas le bord intérieur.
    assert_eq!(grid.get(101, 120), BASE_COLOR);
}

#[test]
fn lueur_interne_halo_dans_la_silhouette() {
    let style = LayerStyle {
        inner_glow: Some(Glow {
            color: Rgba8::rgb(255, 0, 255),
            blur: 8.0,
            spread: 5.0,
        }),
        ..LayerStyle::default()
    };
    let grid = apply_styles_to_grid(&base_rect(), &style, 256, 256);
    // Bord intérieur teinté magenta sur le bleu.
    let edge = grid.get(102, 120);
    assert!(
        edge.a == 255 && edge.r > 150 && edge.b > 180,
        "bord interne attendu magenta, obtenu {edge:?}"
    );
    let deeper = grid.get(120, 120);
    assert_eq!(deeper, BASE_COLOR, "le centre doit rester non teinté");
    // Aucun halo à l'extérieur de la silhouette.
    assert_eq!(grid.get(96, 120).a, 0);
    assert_eq!(grid.get(120, 96).a, 0);
}

#[test]
fn biseau_relief_directionnel_highlight_et_ombre() {
    let style = LayerStyle {
        bevel: Some(Bevel {
            size: 8.0,
            angle_degrees: 135.0,
            altitude: 45.0,
            soften: 1.0,
            highlight_color: Rgba8::WHITE,
            shadow_color: Rgba8::BLACK,
        }),
        ..LayerStyle::default()
    };
    let grid = apply_styles_to_grid(&base_rect(), &style, 256, 256);
    // Lumière en haut à gauche : bord supérieur/gauche éclairci.
    let highlight = grid.get(101, 101);
    assert!(
        highlight.r > 150 && highlight.g > 150 && highlight.b > 150,
        "biseau : highlight attendu clair, obtenu {highlight:?}"
    );
    // Bord opposé assombri.
    let shadow = grid.get(138, 138);
    assert!(
        shadow.r < 60 && shadow.g < 60 && shadow.b < 120,
        "biseau : ombre attendue sombre, obtenu {shadow:?}"
    );
    // Centre de la silhouette non modifié (gradient nul).
    assert_eq!(grid.get(120, 120), BASE_COLOR);
    // Aucun débordement extérieur.
    assert_eq!(grid.get(97, 120).a, 0);
}

#[test]
fn satin_motif_doux_a_l_interieur_de_la_silhouette() {
    let style = LayerStyle {
        satin: Some(Satin {
            color: Rgba8::new(255, 0, 0, 220),
            angle_degrees: 0.0,
            distance: 6.0,
            size: 10.0,
            blur: 2.0,
        }),
        ..LayerStyle::default()
    };
    let grid = apply_styles_to_grid(&base_rect(), &style, 256, 256);
    // Bande de satin près du bord gauche : rouge dominant.
    let band = grid.get(102, 120);
    assert!(
        band.a == 255 && band.r > 150 && band.g < 120,
        "satin attendu rouge sur le bord, obtenu {band:?}"
    );
    // Intérieur profond épargné par le motif.
    let center = grid.get(120, 120);
    assert_eq!(
        center, BASE_COLOR,
        "centre attendu intact, obtenu {center:?}"
    );
    // Aucun effet hors silhouette.
    assert_eq!(grid.get(96, 120).a, 0);
}

#[test]
fn styles_combines_sur_calque_vectoriel_et_fill() {
    let path = VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(40.0, 40.0)),
                PathNode::corner(Vec2::new(88.0, 40.0)),
                PathNode::corner(Vec2::new(88.0, 88.0)),
                PathNode::corner(Vec2::new(40.0, 88.0)),
            ],
            closed: true,
        }],
    };
    let vector = VectorData {
        shape: None,
        path,
        fill: Some(Fill::Solid(BASE_COLOR)),
        stroke: None,
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let style = LayerStyle {
        strokes: vec![
            stroke(Rgba8::rgb(255, 0, 0), 8.0, StrokePosition::Outside),
            stroke(Rgba8::rgb(0, 255, 0), 3.0, StrokePosition::Inside),
        ],
        outer_glow: Some(Glow {
            color: Rgba8::rgb(255, 220, 0),
            blur: 16.0,
            spread: 2.0,
        }),
        inner_shadows: vec![InnerShadow {
            color: Rgba8::new(0, 0, 0, 220),
            offset_x: 8.0,
            offset_y: 8.0,
            blur: 0.0,
            spread: 0.0,
        }],
        bevel: Some(Bevel {
            size: 6.0,
            angle_degrees: 135.0,
            altitude: 45.0,
            soften: 1.0,
            highlight_color: Rgba8::new(255, 255, 255, 180),
            shadow_color: Rgba8::new(0, 0, 0, 180),
        }),
        fill: Some(Fill::LinearGradient {
            start: Vec2::new(40.0, 40.0),
            end: Vec2::new(88.0, 88.0),
            stops: vec![
                pixelity_core::GradientStop {
                    offset: 0.0,
                    color: Rgba8::rgb(250, 50, 50),
                },
                pixelity_core::GradientStop {
                    offset: 1.0,
                    color: Rgba8::rgb(50, 50, 250),
                },
            ],
        }),
        ..LayerStyle::default()
    };
    let layer = Layer::new("vec", "Vecteur stylé", LayerKind::Vector)
        .with_vector(vector)
        .with_styles(style);
    let doc = DocModel::from_layers(128, 128, &[layer], &ContentMap::new(), 1);
    let mut renderer = CpuRenderer::new();
    let frame = renderer
        .render_document(&doc)
        .expect("rendu document vectoriel stylé");

    // Contour extérieur rouge à x=35, contour intérieur vert à x=41.
    let outside = frame_pixel(&frame, 35, 64);
    assert!(
        outside.r > 200 && outside.g < 60,
        "contour extérieur rouge attendu, obtenu {outside:?}"
    );
    let inside_stroke = frame_pixel(&frame, 41, 64);
    assert!(
        inside_stroke.g > 180,
        "contour intérieur vert attendu, obtenu {inside_stroke:?}"
    );
    // Lueur externe visible au-delà du contour, en jaune.
    let glow = frame_pixel(&frame, 30, 64);
    assert!(
        glow.a > 10 && glow.r > 150 && glow.g > 120,
        "lueur externe jaune attendue, obtenu {glow:?}"
    );
    // Incrustation dégradé : haut-gauche rougeâtre, bas-droite bleuâtre.
    let top_left = frame_pixel(&frame, 62, 46);
    let bottom_right = frame_pixel(&frame, 75, 84);
    assert!(
        top_left.r > top_left.b,
        "dégradé haut-gauche attendu rougeâtre, obtenu {top_left:?}"
    );
    assert!(
        bottom_right.b > bottom_right.r,
        "dégradé bas-droite attendu bleuâtre, obtenu {bottom_right:?}"
    );
    // Ombre interne en haut à gauche (décalage +4,+4).
    let inner = frame_pixel(&frame, 46, 46);
    assert!(
        inner.r < 80 && inner.g < 80,
        "ombre interne attendue sombre au bord haut-gauche, obtenu {inner:?}"
    );
}

#[test]
fn style_etendu_conserve_sa_vigueur_avec_fill_opacity() {
    let style = LayerStyle {
        outer_glow: Some(Glow {
            color: Rgba8::rgb(255, 200, 0),
            blur: 8.0,
            spread: 0.0,
        }),
        inner_shadows: vec![InnerShadow {
            color: Rgba8::BLACK,
            offset_x: 4.0,
            offset_y: 0.0,
            blur: 0.0,
            spread: 0.0,
        }],
        shadows: vec![DropShadow {
            color: Rgba8::BLACK,
            offset_x: 12.0,
            offset_y: 0.0,
            blur: 0.0,
            spread: 0.0,
        }],
        ..LayerStyle::default()
    };
    let make = |fill_opacity: f32, revision: u64| {
        let mut content = ContentMap::new();
        content.set_raster("l", base_rect());
        let layer = Layer::new("l", "Calque", LayerKind::Raster)
            .with_styles(style.clone())
            .with_fill_opacity(fill_opacity);
        DocModel::from_layers(256, 256, &[layer], &content, revision)
    };
    let mut renderer = CpuRenderer::new();
    let full = renderer.render_document(&make(1.0, 1)).unwrap();
    let half = renderer.render_document(&make(0.5, 2)).unwrap();
    // Contenu atténué (la lueur externe reste à pleine force derrière lui).
    assert_ne!(
        frame_pixel(&half, 120, 120),
        frame_pixel(&full, 120, 120),
        "le contenu doit être atténué par fill_opacity"
    );
    // Ombre externe, lueur externe et ombre interne conservent leur force.
    assert_eq!(
        frame_pixel(&half, 150, 120),
        frame_pixel(&full, 150, 120),
        "ombre externe non atténuée"
    );
    assert_eq!(
        frame_pixel(&half, 97, 120).a,
        frame_pixel(&full, 97, 120).a,
        "lueur externe non atténuée"
    );
    assert_eq!(
        frame_pixel(&half, 102, 120),
        frame_pixel(&full, 102, 120),
        "ombre interne non atténuée"
    );
}
