//! Effets non destructifs M8 dans le rendu CPU : prépass par calque, cache et
//! égalité stricte multi-tuiles / plein buffer / viewport.

use std::sync::Arc;

use pixelity_app::ports::{RenderRequest, Renderer};
use pixelity_core::effects::apply_effect_stack;
use pixelity_core::{
    compose_document, Affine, ContentMap, ControlStore, DocModel, EffectInstance, Layer, LayerKind,
    Rgba8, TileGrid, Viewport,
};
use pixelity_render_cpu::CpuRenderer;

fn pattern(width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        let cell = ((x / 17 + y / 13) % 4) as u8;
        Rgba8::new(
            20 + cell * 55,
            (x / 2 % 256) as u8,
            (y * 3 % 256) as u8,
            255,
        )
    })
}

fn doc_with(
    width: u32,
    height: u32,
    layer: Layer,
    grid: &TileGrid,
    controls: ControlStore,
    revision: u64,
) -> DocModel {
    let mut content = ContentMap::new();
    content.set_raster("l", Arc::new(grid.clone()));
    DocModel::from_layers(width, height, &[layer], &content, revision)
        .with_effect_controls(controls)
}

fn request(width: u32, height: u32) -> RenderRequest {
    RenderRequest {
        viewport: Viewport::fit(width, height, width, height),
        dirty: Vec::new(),
    }
}

#[test]
fn golden_multituile_egal_plein_buffer_et_renderer() {
    let (width, height) = (520, 300);
    let grid = pattern(width, height);
    let effects = vec![
        EffectInstance::new("fx-post", "posterize"),
        EffectInstance::new("fx-flou", "gaussian"),
    ];
    let layer = Layer::new("l", "Calque", LayerKind::Raster).with_effects(effects);
    let mut controls = ControlStore::new();
    controls.set_number("effect:fx-post", "levels", 4.0);
    controls.set_number("effect:fx-flou", "radius", 6.0);
    let doc = doc_with(width, height, layer, &grid, controls, 11);

    let reference = compose_document(&doc);
    assert_eq!(reference.width, width);
    assert_eq!(reference.height, height);

    // Le renderer parallèle doit produire exactement le même buffer que la
    // composition séquentielle pleine.
    let mut renderer = CpuRenderer::new();
    let rendered_doc = renderer.render_document(&doc).expect("rendu document");
    assert_eq!(rendered_doc.pixels, reference.pixels);

    // Viewport 1:1 multi-tuiles : même résultat, aucune couture de tuile.
    let mut renderer = CpuRenderer::new();
    let frame = renderer
        .render_viewport(&doc, &request(width, height))
        .expect("rendu viewport");
    assert_eq!(frame.pixels, reference.pixels);

    // Un rendu avec pile vide reste identique au contenu brut via le chemin
    // rapide (pas de prépass).
    let mut plain_layer = Layer::new("l", "Calque", LayerKind::Raster);
    plain_layer.effects.clear();
    let plain = doc_with(width, height, plain_layer, &grid, ControlStore::new(), 12);
    let plain_ref = compose_document(&plain);
    let mut renderer = CpuRenderer::new();
    let plain_frame = renderer
        .render_viewport(&plain, &request(width, height))
        .expect("rendu sans effet");
    assert_eq!(plain_frame.pixels, plain_ref.pixels);
    assert_ne!(plain_frame.pixels, reference.pixels);
}

#[test]
fn ordre_et_desactivation_dans_le_renderer() {
    let (width, height) = (300, 300);
    let grid = pattern(width, height);
    let controls = ControlStore::new();
    let first_layer = Layer::new("l", "Calque", LayerKind::Raster).with_effects(vec![
        EffectInstance::new("fx-a", "posterize"),
        EffectInstance::new("fx-b", "gaussian"),
    ]);
    let second_layer = Layer::new("l", "Calque", LayerKind::Raster).with_effects(vec![
        EffectInstance::new("fx-b", "gaussian"),
        EffectInstance::new("fx-a", "posterize"),
    ]);
    let doc_first = doc_with(
        width,
        height,
        first_layer.clone(),
        &grid,
        controls.clone(),
        1,
    );
    let doc_second = doc_with(width, height, second_layer, &grid, controls.clone(), 2);
    let mut renderer = CpuRenderer::new();
    let first = renderer
        .render_viewport(&doc_first, &request(width, height))
        .expect("ordre 1");
    let second = renderer
        .render_viewport(&doc_second, &request(width, height))
        .expect("ordre 2");
    assert_ne!(first.pixels, second.pixels);

    // Désactiver tous les effets = identité exacte du contenu sans effet.
    let mut disabled = first_layer;
    for effect in &mut disabled.effects {
        effect.enabled = false;
    }
    let mut plain = Layer::new("l", "Calque", LayerKind::Raster);
    plain.effects.clear();
    let baseline_doc = doc_with(width, height, plain, &grid, controls, 3);
    let baseline = compose_document(&baseline_doc);
    let disabled_doc = doc_with(width, height, disabled, &grid, ControlStore::new(), 4);
    assert_eq!(compose_document(&disabled_doc).pixels, baseline.pixels);
    let mut renderer = CpuRenderer::new();
    let rendered = renderer
        .render_viewport(&disabled_doc, &request(width, height))
        .expect("désactivé");
    assert_eq!(rendered.pixels, baseline.pixels);

    // Effets puis opacité/masque : le cache du renderer donne le même résultat
    // que le compositeur de référence avec la grille pré-transformée.
    let mut masked_layer = Layer::new("l", "Calque", LayerKind::Raster)
        .with_effects(vec![EffectInstance::new("fx-sep", "sepia")]);
    masked_layer.opacity = 0.5;
    let mut content = ContentMap::new();
    content.set_raster("l", Arc::new(grid.clone()));
    content.set_mask(
        "l",
        Arc::new(TileGrid::from_fn(width, height, |x, _| {
            if x < width / 2 {
                Rgba8::WHITE
            } else {
                Rgba8::BLACK
            }
        })),
    );
    let doc = DocModel::from_layers(width, height, &[masked_layer.clone()], &content, 5)
        .with_effect_controls(ControlStore::new());
    let with_effects = compose_document(&doc).pixels;
    let processed = apply_effect_stack(
        &masked_layer.effects,
        &ControlStore::new(),
        &grid,
        width,
        height,
    );
    let mut processed_content = ContentMap::new();
    processed_content.set_raster("l", Arc::new(processed));
    processed_content.set_mask("l", content.mask("l").expect("masque").clone());
    let mut plain_layer = masked_layer;
    plain_layer.effects.clear();
    let doc_plain = DocModel::from_layers(width, height, &[plain_layer], &processed_content, 6);
    assert_eq!(with_effects, compose_document(&doc_plain).pixels);
    let mut renderer = CpuRenderer::new();
    let rendered = renderer
        .render_viewport(&doc, &request(width, height))
        .expect("masque");
    assert_eq!(rendered.pixels, with_effects);
}

#[test]
fn cache_invalide_au_changement_de_controle_et_de_revision() {
    let (width, height) = (128, 128);
    let grid = pattern(width, height);
    let layer = Layer::new("l", "Calque", LayerKind::Raster)
        .with_effects(vec![EffectInstance::new("fx-g", "gaussian")]);
    let mut controls_small = ControlStore::new();
    controls_small.set_number("effect:fx-g", "radius", 1.0);
    let mut controls_large = ControlStore::new();
    controls_large.set_number("effect:fx-g", "radius", 18.0);

    let doc_small = doc_with(width, height, layer.clone(), &grid, controls_small, 1);
    let doc_large = doc_with(width, height, layer.clone(), &grid, controls_large, 2);

    let expected_small = compose_document(&doc_small);
    let expected_large = compose_document(&doc_large);
    assert_ne!(expected_small.pixels, expected_large.pixels);

    let mut renderer = CpuRenderer::new();
    let frame1 = renderer
        .render_viewport(&doc_small, &request(width, height))
        .expect("petit rayon");
    assert_eq!(frame1.pixels, expected_small.pixels);
    // Même révision et même contenu : résultat identique (cache).
    let frame1_bis = renderer
        .render_viewport(&doc_small, &request(width, height))
        .expect("cache");
    assert_eq!(frame1_bis.pixels, frame1.pixels);
    // Changement de contrôle d'effet : la nouvelle révision recalcule.
    let frame2 = renderer
        .render_viewport(&doc_large, &request(width, height))
        .expect("grand rayon");
    assert_eq!(frame2.pixels, expected_large.pixels);
    assert_ne!(frame2.pixels, frame1.pixels);
}

fn max_pixel_delta(first: &[u8], second: &[u8]) -> u8 {
    first
        .iter()
        .zip(second.iter())
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0)
}

#[test]
fn effet_unique_par_tuile_avec_halo_et_transformation() {
    let (width, height) = (520u32, 300u32);
    let grid = pattern(width, height);
    let mut controls = ControlStore::new();
    controls.set_number("effect:fx-g", "radius", 6.0);
    for (name, transform) in [
        ("identite", Affine::IDENTITY),
        ("translation_fractionnaire", Affine::translation(1.5, -0.75)),
        (
            "rotation",
            Affine::around(260.0, 150.0, Affine::rotation(0.12)),
        ),
    ] {
        let layer = Layer::new("l", "Calque", LayerKind::Raster)
            .with_effects(vec![EffectInstance::new("fx-g", "gaussian")])
            .with_transform(transform);
        let doc = doc_with(width, height, layer, &grid, controls.clone(), 21);
        let reference = compose_document(&doc);
        let mut renderer = CpuRenderer::new();
        let frame = renderer
            .render_viewport(&doc, &request(width, height))
            .expect("rendu viewport tuilé");
        assert_eq!(frame.pixels.len(), reference.pixels.len());
        let delta = max_pixel_delta(&frame.pixels, &reference.pixels);
        assert!(
            delta <= 1,
            "{name} : écart max {delta} entre tuiles avec halo et plein buffer"
        );
        assert_eq!(
            frame.pixels.len(),
            width as usize * height as usize * 4,
            "{name}"
        );
    }
}

#[test]
fn generateur_effet_unique_sur_calque_vide_par_tuile() {
    let (width, height) = (300u32, 200u32);
    let empty = TileGrid::new(width, height);
    let mut controls = ControlStore::new();
    controls.set_number("effect:fx-clouds", "seed", 17.0);
    let layer = Layer::new("l", "Nuages", LayerKind::Raster)
        .with_effects(vec![EffectInstance::new("fx-clouds", "clouds")]);
    let doc = doc_with(width, height, layer, &empty, controls, 31);
    let reference = compose_document(&doc);
    assert!(
        reference.pixels.chunks_exact(4).any(|pixel| pixel[3] != 0),
        "l'effet générateur doit produire un contenu"
    );
    let mut renderer = CpuRenderer::new();
    let frame = renderer
        .render_viewport(&doc, &request(width, height))
        .expect("rendu générateur");
    assert_eq!(
        frame.pixels, reference.pixels,
        "générateur par tuile identique au plein buffer"
    );
    let full = renderer.render_document(&doc).expect("document générateur");
    assert_eq!(full.pixels, reference.pixels);
}
