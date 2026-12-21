//! Pile d'effets non destructifs M8 côté cœur : ordre, identité d'un effet
//! désactivé/inconnu, contrôles par instance et intégration au compositeur.

use std::sync::Arc;

use pixelity_core::effects::{apply_effect, apply_effect_stack, has_active_effects};
use pixelity_core::{
    compose_document, Affine, ContentMap, ControlStore, DocModel, EffectInstance, Layer, LayerKind,
    Rgba8, TileGrid,
};

fn pattern(width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        let band = ((x / 3 + y / 5) % 5) as u8;
        Rgba8::new(
            30 + band * 45,
            255 - band * 35,
            ((x * 7 + y * 11) % 256) as u8,
            if (x + y) % 13 == 0 { 128 } else { 255 },
        )
    })
}

fn stack(effects: &[(&str, &str, bool)]) -> Vec<EffectInstance> {
    effects
        .iter()
        .map(|(id, effect_id, enabled)| EffectInstance {
            id: (*id).to_string(),
            effect_id: (*effect_id).to_string(),
            enabled: *enabled,
        })
        .collect()
}

fn render_single(layer: Layer, content: &ContentMap, controls: ControlStore) -> Vec<u8> {
    let doc = DocModel::from_layers(64, 64, &[layer], content, 1).with_effect_controls(controls);
    compose_document(&doc).pixels
}

#[test]
fn pile_ordonnee_non_commutative() {
    let input = pattern(64, 64);
    let controls = ControlStore::new();
    let posterize_gaussian = stack(&[("fx-a", "posterize", true), ("fx-b", "gaussian", true)]);
    let gaussian_posterize = stack(&[("fx-b", "gaussian", true), ("fx-a", "posterize", true)]);
    let first = apply_effect_stack(&posterize_gaussian, &controls, &input, 64, 64);
    let second = apply_effect_stack(&gaussian_posterize, &controls, &input, 64, 64);
    assert_ne!(
        first, second,
        "posterize→gaussian doit différer de l'inverse"
    );

    // L'ordre d'application est exactement celui du vecteur (premier → dernier).
    let expected_first = apply_effect(
        "gaussian",
        &controls,
        "effect:fx-b",
        &apply_effect("posterize", &controls, "effect:fx-a", &input, 64, 64).unwrap(),
        64,
        64,
    )
    .unwrap();
    assert_eq!(first, expected_first);
}

#[test]
fn desactive_et_inconnu_sont_identites_exactes() {
    let input = pattern(48, 48);
    let controls = ControlStore::new();

    let disabled = stack(&[
        ("fx-off", "posterize", false),
        ("fx-off2", "gaussian", false),
    ]);
    assert!(!has_active_effects(&disabled));
    assert_eq!(
        apply_effect_stack(&disabled, &controls, &input, 48, 48),
        input,
        "désactivé = identité exacte"
    );

    let unknown = stack(&[("fx-future", "effetDeVersionFuture", true)]);
    assert!(!has_active_effects(&unknown));
    assert_eq!(
        apply_effect_stack(&unknown, &controls, &input, 48, 48),
        input,
        "effet inconnu ignoré sans panique"
    );

    // Un inconnu dans une pile active est sauté sans empêcher les autres.
    let mixed = stack(&[("fx-future", "inconnu", true), ("fx-sepia", "sepia", true)]);
    let only_sepia = stack(&[("fx-sepia", "sepia", true)]);
    assert_eq!(
        apply_effect_stack(&mixed, &controls, &input, 48, 48),
        apply_effect_stack(&only_sepia, &controls, &input, 48, 48)
    );
}

#[test]
fn controles_adresses_sous_effect_instance_id() {
    let input = pattern(64, 64);
    let effects = stack(&[("fx-42", "posterize", true)]);
    let mut controls = ControlStore::new();
    controls.set_number("effect:fx-42", "levels", 3.0);
    let with_controls = apply_effect_stack(&effects, &controls, &input, 64, 64);
    let expected = apply_effect("posterize", &controls, "effect:fx-42", &input, 64, 64).unwrap();
    assert_eq!(with_controls, expected);

    // Le propriétaire d'une autre instance n'influence pas celle-ci.
    let mut other = ControlStore::new();
    other.set_number("effect:fx-99", "levels", 64.0);
    let defaults = apply_effect_stack(&effects, &other, &input, 64, 64);
    assert_ne!(defaults, with_controls);
    assert_eq!(
        defaults,
        apply_effect_stack(&effects, &ControlStore::new(), &input, 64, 64)
    );
}

#[test]
fn effets_appliques_avant_opacite_masque_transformation_et_fusion() {
    let input = pattern(64, 64);
    let effects = stack(&[("fx-post", "posterize", true), ("fx-sep", "sepia", true)]);
    let mut controls = ControlStore::new();
    controls.set_number("effect:fx-post", "levels", 4.0);
    controls.set_number("effect:fx-sep", "intensity", 0.7);

    // Calque complet : opacité, masque bitmap, transformation et fusion.
    let mut layer = Layer::new("l", "Calque", LayerKind::Raster)
        .with_effects(effects.clone())
        .with_transform(Affine::translation(5.0, -3.0));
    layer.opacity = 0.6;
    layer.blend = "Produit".to_string();
    let mut content = ContentMap::new();
    content.set_raster("l", Arc::new(input.clone()));
    content.set_mask(
        "l",
        Arc::new(TileGrid::from_fn(64, 64, |x, _| {
            if x < 32 {
                Rgba8::WHITE
            } else {
                Rgba8::BLACK
            }
        })),
    );
    let with_effects = render_single(layer.clone(), &content, controls.clone());

    // Même calque dont le contenu est pré-transformé par la pile, sans effets.
    let processed = apply_effect_stack(&effects, &controls, &input, 64, 64);
    let mut content_pre = ContentMap::new();
    content_pre.set_raster("l", Arc::new(processed));
    content_pre.set_mask("l", content.mask("l").expect("masque").clone());
    let mut plain = layer;
    plain.effects.clear();
    let pre_applied = render_single(plain, &content_pre, ControlStore::new());
    assert_eq!(
        with_effects, pre_applied,
        "les effets doivent précéder opacité/masque/transformation/fusion"
    );
}
