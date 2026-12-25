//! PP.5 — vecteurs enrichis : listes de remplissages/contours, opacité par
//! trait et normalisation rétrocompatible.

use pixelity_core::PathStroke;
use pixelity_core::{
    Fill, FillRule, GradientStop, LineCap, LineJoin, PathNode, Rgba8, Vec2, VectorData, VectorPath,
};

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

fn path() -> VectorPath {
    VectorPath {
        subpaths: Vec::new(),
    }
}

#[test]
fn listes_effectives_prioritaires_et_sans_doublon() {
    let red = Fill::Solid(Rgba8::rgb(255, 0, 0));
    let blue = Fill::Solid(Rgba8::rgb(0, 0, 255));
    let green = Fill::Solid(Rgba8::rgb(0, 255, 0));

    // Rétrocompatibilité : listes vides -> champs historiques effectifs.
    let legacy = VectorData {
        path: path(),
        fill: Some(red.clone()),
        stroke: Some(stroke(Rgba8::BLACK, 2.0, 1.0)),
        ..VectorData::default()
    };
    assert_eq!(legacy.effective_fills(), vec![&red]);
    assert_eq!(legacy.effective_strokes().len(), 1);

    // Liste identique au champ historique : pas de doublon.
    let duplicate = VectorData {
        path: path(),
        fill: Some(red.clone()),
        fills: vec![red.clone()],
        ..VectorData::default()
    };
    assert_eq!(duplicate.effective_fills(), vec![&red]);

    // Liste non vide : elle fait foi, même si le champ historique diffère.
    let multiple = VectorData {
        path: path(),
        fill: Some(green.clone()),
        fills: vec![red.clone(), blue.clone()],
        ..VectorData::default()
    };
    assert_eq!(multiple.effective_fills(), vec![&red, &blue]);

    let a = stroke(Rgba8::rgb(10, 20, 30), 2.0, 0.5);
    let b = stroke(Rgba8::rgb(40, 50, 60), 4.0, 0.25);
    let c = stroke(Rgba8::rgb(70, 80, 90), 6.0, 1.0);
    let legacy_stroke = VectorData {
        path: path(),
        stroke: Some(a.clone()),
        ..VectorData::default()
    };
    assert_eq!(legacy_stroke.effective_strokes(), vec![&a]);

    let listed_strokes = VectorData {
        path: path(),
        stroke: Some(a.clone()),
        strokes: vec![a.clone(), b.clone()],
        ..VectorData::default()
    };
    assert_eq!(listed_strokes.effective_strokes(), vec![&a, &b]);

    let override_strokes = VectorData {
        path: path(),
        stroke: Some(c),
        strokes: vec![a.clone(), b.clone()],
        ..VectorData::default()
    };
    assert_eq!(override_strokes.effective_strokes(), vec![&a, &b]);
}

#[test]
fn normalisation_conserve_le_format_legacy_et_les_listes_multiples() {
    let red = Fill::Solid(Rgba8::rgb(255, 0, 0));
    let blue = Fill::Solid(Rgba8::rgb(0, 0, 255));
    let a = stroke(Rgba8::rgb(10, 20, 30), 2.0, 0.5);
    let b = stroke(Rgba8::rgb(40, 50, 60), 4.0, 0.25);

    let mut single = VectorData {
        path: path(),
        fills: vec![red.clone()],
        strokes: vec![a.clone()],
        ..VectorData::default()
    };
    single.normalize_fills_strokes();
    assert_eq!(single.fill, Some(red.clone()));
    assert!(single.fills.is_empty());
    assert_eq!(single.stroke, Some(a.clone()));
    assert!(single.strokes.is_empty());

    let mut multi = VectorData {
        path: path(),
        fill: Some(Fill::Solid(Rgba8::rgb(0, 255, 0))),
        fills: vec![red.clone(), blue.clone()],
        stroke: Some(b.clone()),
        strokes: vec![a.clone(), b.clone()],
        ..VectorData::default()
    };
    multi.normalize_fills_strokes();
    assert_eq!(multi.fill, Some(red.clone()));
    assert_eq!(multi.fills, vec![red, blue]);
    assert_eq!(multi.stroke, Some(a.clone()));
    assert_eq!(multi.strokes, vec![a, b]);

    let mut legacy = VectorData {
        path: path(),
        fill: Some(Fill::Solid(Rgba8::rgb(1, 2, 3))),
        stroke: Some(stroke(Rgba8::BLACK, 1.0, 1.0)),
        ..VectorData::default()
    };
    legacy.normalize_fills_strokes();
    assert!(legacy.fills.is_empty());
    assert!(legacy.strokes.is_empty());
    assert_eq!(legacy.fill, Some(Fill::Solid(Rgba8::rgb(1, 2, 3))));
}

#[test]
fn validite_et_opacite_des_contours() {
    let valid = stroke(Rgba8::BLACK, 2.0, 0.5);
    assert!(valid.is_valid());
    assert!(valid.is_visible());

    let invisible = stroke(Rgba8::BLACK, 2.0, 0.0);
    assert!(invisible.is_valid());
    assert!(!invisible.is_visible());

    assert!(!stroke(Rgba8::BLACK, 2.0, -0.1).is_valid());
    assert!(!stroke(Rgba8::BLACK, 2.0, 1.5).is_valid());
    assert!(!stroke(Rgba8::BLACK, 2.0, f32::NAN).is_valid());

    assert_eq!(valid.clamped_opacity(), 0.5);
    assert_eq!(stroke(Rgba8::BLACK, 2.0, 2.0).clamped_opacity(), 1.0);
    assert_eq!(stroke(Rgba8::BLACK, 2.0, -1.0).clamped_opacity(), 0.0);
    assert_eq!(stroke(Rgba8::BLACK, 2.0, f32::NAN).clamped_opacity(), 1.0);

    let valid_multi = VectorData {
        path: path(),
        fills: vec![
            Fill::Solid(Rgba8::rgb(255, 0, 0)),
            Fill::LinearGradient {
                start: Vec2::new(0.0, 0.0),
                end: Vec2::new(10.0, 0.0),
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
            },
        ],
        strokes: vec![valid.clone(), stroke(Rgba8::WHITE, 4.0, 1.0)],
        fill_rule: FillRule::EvenOdd,
        ..VectorData::default()
    };
    assert!(valid_multi.is_valid());

    let invalid_fill = VectorData {
        fills: vec![Fill::LinearGradient {
            start: Vec2::new(0.0, 0.0),
            end: Vec2::new(1.0, 1.0),
            stops: Vec::new(),
        }],
        ..VectorData::default()
    };
    assert!(!invalid_fill.is_valid());

    let invalid_stroke = VectorData {
        strokes: vec![stroke(Rgba8::BLACK, 2.0, 1.5)],
        ..VectorData::default()
    };
    assert!(!invalid_stroke.is_valid());
}

#[test]
fn chemin_vectoriel_vide_reste_valide() {
    let data = VectorData {
        path: path(),
        ..VectorData::default()
    };
    assert!(data.is_valid());
    assert!(data.effective_fills().is_empty());
    assert!(data.effective_strokes().is_empty());
    let _ = PathNode::corner(Vec2::new(0.0, 0.0));
}
