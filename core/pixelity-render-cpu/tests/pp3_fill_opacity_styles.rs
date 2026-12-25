//! PP.3 — interaction fine entre opacité de remplissage PSD, styles et
//! effets non destructifs.
//!
//! Sémantique vérifiée : `fill_opacity` atténue uniquement le contenu de base
//! du calque (alpha du contenu, couleurs droites inchangées). Les styles
//! (contour, ombre portée, remplissage de style) et les effets non destructifs
//! s'appliquent ensuite à pleine force et ne sont jamais multipliés par
//! `fill_opacity`.

use std::sync::Arc;

use pixelity_app::ports::Renderer;
use pixelity_core::effects::apply_effect_stack;
use pixelity_core::render::attenuate_grid_alpha;
use pixelity_core::{
    compose_document, ContentMap, ControlStore, DocModel, DropShadow, EffectInstance, Fill,
    FillRule, Layer, LayerKind, LayerStyle, PathNode, Rgba8, StrokePosition, StyleStroke, Subpath,
    TileGrid, Vec2, VectorData, VectorPath,
};
use pixelity_render_cpu::{
    apply_styles_to_grid, apply_styles_to_grid_with_fill_opacity, CpuAssetCache, CpuRenderer,
};

fn pixel(frame: &pixelity_app::ports::Frame, x: u32, y: u32) -> Rgba8 {
    let offset = ((y * frame.width + x) as usize) * 4;
    Rgba8::new(
        frame.pixels[offset],
        frame.pixels[offset + 1],
        frame.pixels[offset + 2],
        frame.pixels[offset + 3],
    )
}

fn render(doc: &DocModel) -> pixelity_app::ports::Frame {
    let mut renderer = CpuRenderer::new();
    renderer.render_document(doc).expect("rendu document")
}

fn rect_grid(width: u32, height: u32, rect: (u32, u32, u32, u32), color: Rgba8) -> Arc<TileGrid> {
    Arc::new(TileGrid::from_fn(width, height, |x, y| {
        if x >= rect.0 && x < rect.2 && y >= rect.1 && y < rect.3 {
            color
        } else {
            Rgba8::TRANSPARENT
        }
    }))
}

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

fn raster_with_style_doc(fill_opacity: f32, revision: u64) -> DocModel {
    let width = 128;
    let height = 128;
    let color = Rgba8::rgb(40, 120, 220);
    let mut content = ContentMap::new();
    content.set_raster("l", rect_grid(width, height, (40, 40, 80, 80), color));
    let style = LayerStyle {
        stroke: Some(StyleStroke {
            color: Rgba8::rgb(255, 0, 0),
            width: 6.0,
            position: StrokePosition::Outside,
        }),
        shadows: vec![DropShadow {
            color: Rgba8::BLACK,
            offset_x: 20.0,
            offset_y: 0.0,
            blur: 0.0,
            spread: 0.0,
        }],
        fill: None,

        ..LayerStyle::default()
    };
    let layer = Layer::new("l", "Calque stylé", LayerKind::Raster)
        .with_styles(style)
        .with_fill_opacity(fill_opacity);
    DocModel::from_layers(width, height, &[layer], &content, revision)
}

#[test]
fn style_conserve_sa_force_avec_fill_opacity() {
    let reference = render(&raster_with_style_doc(1.0, 1));
    let half = render(&raster_with_style_doc(0.5, 2));

    // Contenu de base : atténué (alpha ~128), teinte et couleurs inchangées.
    // Point (50, 60) : contenu seul, sans ombre ni contour.
    let content_ref = pixel(&reference, 50, 60);
    let content_half = pixel(&half, 50, 60);
    assert_eq!(
        (content_ref.r, content_ref.g, content_ref.b),
        (40, 120, 220)
    );
    assert_eq!(content_ref.a, 255);
    assert_eq!(
        (content_half.r, content_half.g, content_half.b),
        (40, 120, 220)
    );
    assert!(
        (content_half.a as i32 - 128).abs() <= 1,
        "alpha du contenu attendu ~128, obtenu {}",
        content_half.a
    );

    // Ombre portée seule (décalée de +20 px) : pleine force, jamais × 0,5.
    let shadow_ref = pixel(&reference, 92, 60);
    let shadow_half = pixel(&half, 92, 60);
    assert_eq!(shadow_ref, Rgba8::new(0, 0, 0, 255));
    assert_eq!(shadow_half, shadow_ref, "l'ombre ne doit pas être atténuée");

    // Contour extérieur seul : pleine force lui aussi.
    let stroke_ref = pixel(&reference, 36, 60);
    let stroke_half = pixel(&half, 36, 60);
    assert!(stroke_ref.a > 240, "contour de référence {stroke_ref:?}");
    assert_eq!(
        stroke_half, stroke_ref,
        "le contour ne doit pas être atténué"
    );
    assert_eq!((stroke_half.r, stroke_half.g, stroke_half.b), (255, 0, 0));

    // Cas limite fill_opacity = 0 : le contenu disparaît, la silhouette
    // d'origine conserve donc les styles à pleine force.
    let zero = render(&raster_with_style_doc(0.0, 3));
    assert_eq!(pixel(&zero, 50, 60).a, 0, "contenu masqué à fill_opacity=0");
    assert_eq!(pixel(&zero, 92, 60), shadow_ref);
    assert_eq!(pixel(&zero, 36, 60), stroke_ref);
}

#[test]
fn effet_nondestructif_s_applique_pleine_vigueur_sur_contenu_attenue() {
    // Effet de couleur préservant l'alpha : le résultat doit être exactement
    // `posterize(contenu × fill_opacity)`, et non `posterize(contenu) × 0,5`
    // appliqué après coup à la grille finale.
    let (width, height) = (64, 64);
    let source = Rgba8::rgb(200, 100, 50);
    let mut content = ContentMap::new();
    content.set_raster(
        "l",
        Arc::new(TileGrid::from_fn(width, height, |_, _| source)),
    );
    let effects = vec![EffectInstance::new("fx-post", "posterize")];
    let mut controls = ControlStore::new();
    controls.set_number("effect:fx-post", "levels", 4.0);
    let layer = Layer::new("l", "Calque effet", LayerKind::Raster)
        .with_effects(effects.clone())
        .with_fill_opacity(0.5);
    let doc = DocModel::from_layers(width, height, &[layer], &content, 1)
        .with_effect_controls(controls.clone());
    let frame = render(&doc);

    let base = TileGrid::from_fn(width, height, |_, _| source);
    let attenuated = attenuate_grid_alpha(&base, 0.5);
    let expected_grid = apply_effect_stack(&effects, &controls, &attenuated, width, height);
    let expected = expected_grid.get(10, 10);
    let actual = pixel(&frame, 10, 10);
    assert_eq!(actual, expected);
    assert!(
        (actual.a as i32 - 128).abs() <= 1,
        "alpha du contenu atténué attendu ~128, obtenu {}",
        actual.a
    );
    // Le compositeur de référence et l'adaptateur CPU coïncident pour ce
    // chemin (effet unique évalué par tuile côté adaptateur).
    assert_eq!(frame.pixels, compose_document(&doc).pixels);

    // Effet générateur non homothétique (clouds) : appliqué APRÈS
    // l'atténuation de la base, il produit son champ opaque à pleine vigueur.
    // L'ancien bake `fill_opacity × (grille finale)` aurait divisé son alpha
    // par deux ; ce n'est plus le cas.
    let mut generator_content = ContentMap::new();
    generator_content.set_raster(
        "l",
        Arc::new(TileGrid::from_fn(width, height, |_, _| source)),
    );
    let generator_layer = Layer::new("l", "Nuages", LayerKind::Raster)
        .with_effects(vec![EffectInstance::new("fx-clouds", "clouds")])
        .with_fill_opacity(0.5);
    let generator_doc =
        DocModel::from_layers(width, height, &[generator_layer], &generator_content, 2);
    let generator_frame = render(&generator_doc);
    let generated = pixel(&generator_frame, 10, 10);
    assert_eq!(
        generated.a, 255,
        "l'effet générateur doit s'appliquer à pleine vigueur, sans second ×0,5"
    );
    assert!(
        pixel(&generator_frame, 40, 40) != generated || pixel(&generator_frame, 5, 50) != generated,
        "le champ généré ne doit pas être un aplat uniforme"
    );
    assert_eq!(
        generator_frame.pixels,
        compose_document(&generator_doc).pixels
    );
}

#[test]
fn calque_fill_avec_style_et_fill_opacity() {
    let (width, height) = (64, 64);
    let color = Rgba8::rgb(30, 180, 90);
    let mask = VectorData {
        shape: None,
        path: rect_path(16.0, 16.0, 32.0, 32.0),
        fill: None,
        stroke: None,
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let style = LayerStyle {
        stroke: Some(StyleStroke {
            color: Rgba8::rgb(255, 220, 0),
            width: 4.0,
            position: StrokePosition::Outside,
        }),
        shadows: vec![DropShadow {
            color: Rgba8::rgb(0, 0, 0),
            offset_x: 10.0,
            offset_y: 0.0,
            blur: 0.0,
            spread: 0.0,
        }],
        fill: None,

        ..LayerStyle::default()
    };
    let make = |fill_opacity: f32, revision: u64| {
        let layer = Layer::new("fill", "Remplissage", LayerKind::Fill)
            .with_fill(Fill::Solid(color))
            .with_vector_mask(mask.clone())
            .with_styles(style.clone())
            .with_fill_opacity(fill_opacity);
        DocModel::from_layers(width, height, &[layer], &ContentMap::new(), revision)
    };

    let reference = render(&make(1.0, 1));
    let half = render(&make(0.5, 2));

    // Partie gauche du rectangle hors ombre (l'ombre est décalée de +10 px)
    // et hors contour : contenu atténué seul.
    let center_ref = pixel(&reference, 20, 32);
    let center_half = pixel(&half, 20, 32);
    assert_eq!(center_ref, Rgba8::new(30, 180, 90, 255));
    assert_eq!((center_half.r, center_half.g, center_half.b), (30, 180, 90));
    assert!(
        (center_half.a as i32 - 128).abs() <= 1,
        "alpha du remplissage attendu ~128, obtenu {}",
        center_half.a
    );

    // Contour extérieur gauche (x ≈ 14) et ombre décalée droite (x ≈ 54) :
    // styles à pleine force, identiques à fill_opacity = 1.
    let stroke_ref = pixel(&reference, 14, 32);
    let stroke_half = pixel(&half, 14, 32);
    assert!(stroke_ref.a > 240, "contour de référence {stroke_ref:?}");
    assert_eq!(stroke_half, stroke_ref);
    assert_eq!((stroke_half.r, stroke_half.g, stroke_half.b), (255, 220, 0));

    let shadow_ref = pixel(&reference, 54, 32);
    let shadow_half = pixel(&half, 54, 32);
    assert_eq!(shadow_ref, Rgba8::BLACK);
    assert_eq!(shadow_half, shadow_ref);

    // Cas vectoriel : même sémantique pour un calque Vector stylé.
    let vector = VectorData {
        shape: None,
        path: rect_path(16.0, 16.0, 32.0, 32.0),
        fill: Some(Fill::Solid(color)),
        stroke: None,
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let vector_layer = Layer::new("vec", "Vecteur", LayerKind::Vector)
        .with_vector(vector)
        .with_styles(style)
        .with_fill_opacity(0.5);
    let vector_doc = DocModel::from_layers(width, height, &[vector_layer], &ContentMap::new(), 3);
    let vector_frame = render(&vector_doc);
    let vector_center = pixel(&vector_frame, 20, 32);
    assert!((vector_center.a as i32 - 128).abs() <= 1);
    assert_eq!(pixel(&vector_frame, 14, 32), stroke_ref);
}

#[test]
fn sans_style_ni_effet_le_contenu_reste_attenue_comme_avant() {
    let width = 64;
    let height = 64;
    let color = Rgba8::rgb(200, 40, 80);
    let mut content = ContentMap::new();
    content.set_raster(
        "l",
        Arc::new(TileGrid::from_fn(width, height, |_, _| color)),
    );
    let layer = Layer::new("l", "Raster", LayerKind::Raster).with_fill_opacity(0.5);
    let doc = DocModel::from_layers(width, height, std::slice::from_ref(&layer), &content, 1);

    let frame = render(&doc);
    let center = pixel(&frame, 32, 32);
    assert_eq!((center.r, center.g, center.b), (200, 40, 80));
    assert!((center.a as i32 - 128).abs() <= 1);
    // Le compositeur pur (lecture directe de node.content) et le renderer
    // restent strictement identiques pour ce chemin rapide.
    assert_eq!(frame.pixels, compose_document(&doc).pixels);

    // Contenu déjà semi-transparent : alpha_source × fill_opacity.
    let mut translucent_content = ContentMap::new();
    translucent_content.set_raster(
        "l",
        Arc::new(TileGrid::from_fn(width, height, |_, _| {
            Rgba8::new(200, 40, 80, 180)
        })),
    );
    let doc = DocModel::from_layers(width, height, &[layer], &translucent_content, 2);
    let frame = render(&doc);
    let center = pixel(&frame, 32, 32);
    assert!(
        (center.a as i32 - 90).abs() <= 1,
        "alpha attendu 90 (180 × 0,5), obtenu {}",
        center.a
    );
    assert_eq!(frame.pixels, compose_document(&doc).pixels);
}

#[test]
fn cache_invalide_asset_au_changement_de_fill_opacity_et_fill_1_inchange() {
    // Clé de cache d'asset (adaptateur partagé CPU/GPU) : modifier uniquement
    // fill_opacity reconstruit bien la grille.
    let mut cache = CpuAssetCache::new();
    let first = raster_with_style_doc(1.0, 1);
    let _ = cache.prepare(&first);
    assert_eq!(cache.built_count(), 1);
    let _ = cache.prepare(&first);
    assert_eq!(cache.built_count(), 1, "cache réutilisé sans changement");

    let second = raster_with_style_doc(0.5, 2);
    let asset = cache
        .prepare(&second)
        .get("l")
        .cloned()
        .expect("asset stylé préparé");
    assert_eq!(
        cache.built_count(),
        2,
        "fill_opacity doit invalider l'asset"
    );
    assert!(
        (asset.get(50, 60).a as i32 - 128).abs() <= 1,
        "l'asset reconstruit doit refléter fill_opacity=0,5 (alpha={})",
        asset.get(50, 60).a
    );

    // Renderer complet : pas de réutilisation périmée entre deux révisions.
    let mut renderer = CpuRenderer::new();
    let before = renderer.render_document(&first).expect("rendu fill=1");
    let after = renderer.render_document(&second).expect("rendu fill=0,5");
    assert_ne!(before.pixels, after.pixels);
    assert_eq!(pixel(&before, 50, 60).a, 255);
    assert!((pixel(&after, 50, 60).a as i32 - 128).abs() <= 1);
    assert_eq!(pixel(&before, 92, 60), pixel(&after, 92, 60));
    assert_eq!(pixel(&before, 36, 60), pixel(&after, 36, 60));

    // Avec fill_opacity = 1, la nouvelle API de styles est strictement
    // identique à l'ancienne (aucune régression des goldens existants).
    let base = TileGrid::from_fn(128, 128, |x, y| {
        if (40..80).contains(&x) && (40..80).contains(&y) {
            Rgba8::rgb(40, 120, 220)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let style = raster_with_style_doc(1.0, 1)
        .find("l")
        .and_then(|node| node.styles.clone())
        .expect("style du document de test");
    let legacy = apply_styles_to_grid(&base, &style, 128, 128);
    let with_one = apply_styles_to_grid_with_fill_opacity(&base, &style, 128, 128, 1.0);
    for (id, tile) in legacy.iter_tiles() {
        assert_eq!(
            with_one.tile(id).map(|value| value.as_bytes()),
            Some(tile.as_bytes()),
            "tuile {id:?} divergente avec fill_opacity=1"
        );
    }
    assert_eq!(legacy.tile_count(), with_one.tile_count());
}
