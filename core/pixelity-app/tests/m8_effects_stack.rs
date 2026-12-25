//! Pile d'effets non destructifs M8 via la session : commandes, contrôles par
//! instance, historique, duplication/suppression, rastérisation et archive.

use std::sync::Arc;

use pixelity_app::{SessionArchive, SessionCommand, SessionState};
use pixelity_core::{
    compose_document, ContentMap, ControlStore, Document, EffectInstance, Layer, LayerKind, Rgba8,
    TileGrid,
};

fn pattern(width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        let band = ((x / 3 + y / 5) % 5) as u8;
        Rgba8::new(
            30 + band * 45,
            255 - band * 35,
            ((x * 7 + y * 11) % 256) as u8,
            255,
        )
    })
}

fn pattern_state() -> SessionState {
    let width = 64;
    let height = 64;
    let document = Document {
        name: "M8 Effets".to_string(),
        width,
        height,
        resolution: 72.0,
        color_space: "sRGB".to_string(),
        bit_depth: 8,
        icc_profile: None,
        dirty: false,
        seed: 4,
    };
    let layer = Layer::new("l-paint", "Peinture", LayerKind::Raster);
    let mut content = ContentMap::new();
    content.set_raster("l-paint", Arc::new(pattern(width, height)));
    let archive = SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers: vec![layer],
        selected_layer: Some("l-paint".to_string()),
        content,
        applied_adjustments: Vec::new(),
        controls: ControlStore::new(),
        source_width: width,
        source_height: height,
        crop: None,
        selection: None,
        preview_bypass: false,
    };
    SessionState::from_archive(archive)
}

fn apply(state: &mut SessionState, command: SessionCommand) {
    state.apply(command).expect("commande acceptée");
}

fn frame(state: &SessionState) -> Vec<u8> {
    compose_document(&state.document_model()).pixels
}

fn layer_effects(state: &SessionState, id: &str) -> Vec<EffectInstance> {
    state
        .snapshot()
        .layers
        .into_iter()
        .find(|layer| layer.id == id)
        .expect("calque")
        .effects
}

fn add_effect(state: &mut SessionState, layer_id: &str, effect_id: &str) -> String {
    apply(
        state,
        SessionCommand::AddEffect {
            layer_id: layer_id.to_string(),
            effect_id: effect_id.to_string(),
        },
    );
    layer_effects(state, layer_id)
        .last()
        .expect("effet ajouté")
        .id
        .clone()
}

#[test]
fn ajout_controles_et_effets_inconnus() {
    let mut state = pattern_state();
    let baseline = frame(&state);
    let revision = state.render_revision();
    let history_len = state.snapshot().history.len();

    let error = state
        .apply(SessionCommand::AddEffect {
            layer_id: "l-paint".to_string(),
            effect_id: "effetInexistant".to_string(),
        })
        .expect_err("effet inconnu refusé");
    assert_eq!(error.code, "effect_not_found");
    assert_eq!(state.render_revision(), revision);
    assert_eq!(state.snapshot().history.len(), history_len);

    let error = state
        .apply(SessionCommand::AddEffect {
            layer_id: "absent".to_string(),
            effect_id: "posterize".to_string(),
        })
        .expect_err("calque inconnu");
    assert_eq!(error.code, "layer_not_found");

    let instance = add_effect(&mut state, "l-paint", "posterize");
    let snapshot = state.snapshot();
    let layer = snapshot
        .layers
        .iter()
        .find(|layer| layer.id == "l-paint")
        .unwrap();
    assert_eq!(layer.effects.len(), 1);
    assert_eq!(layer.effects[0].id, instance);
    assert_eq!(layer.effects[0].effect_id, "posterize");
    assert!(layer.effects[0].enabled);
    assert_eq!(snapshot.history.last().unwrap().label, "Effet — posterize");
    assert!(state.render_revision() > revision);
    let with_default = frame(&state);
    assert_ne!(with_default, baseline);

    // Contrôles sous `effect:<instance_id>`.
    let owner = format!("effect:{instance}");
    apply(
        &mut state,
        SessionCommand::SetNumber {
            owner_id: owner.clone(),
            control_id: "levels".to_string(),
            value: 2.0,
        },
    );
    let snapshot = state.snapshot();
    assert!(snapshot
        .controls
        .iter()
        .any(|entry| entry.owner_id == owner && entry.control_id == "levels"));
    let with_levels = frame(&state);
    assert_ne!(with_levels, with_default);

    // Les tuiles source ne sont jamais modifiées par la pile d'effets.
    let archive = state.to_archive();
    assert_eq!(
        archive.content.tiles("l-paint").expect("tuiles").as_ref(),
        &pattern(64, 64)
    );

    apply(&mut state, SessionCommand::ResetOwner(owner));
    assert_eq!(frame(&state), with_default);
}

#[test]
fn ordre_non_commutatif_undo_redo_toggle_et_remove() {
    let mut state = pattern_state();
    let baseline = frame(&state);

    let first = add_effect(&mut state, "l-paint", "posterize");
    let second = add_effect(&mut state, "l-paint", "gaussian");
    assert_eq!(
        layer_effects(&state, "l-paint")
            .iter()
            .map(|effect| effect.effect_id.as_str())
            .collect::<Vec<_>>(),
        ["posterize", "gaussian"]
    );
    let ordered = frame(&state);

    // Désactiver le second effet laisse exactement l'identité du premier.
    apply(
        &mut state,
        SessionCommand::ToggleEffect {
            layer_id: "l-paint".to_string(),
            instance_id: second.clone(),
        },
    );
    assert!(!layer_effects(&state, "l-paint")[1].enabled);
    let without_second = frame(&state);
    assert_ne!(without_second, ordered);
    apply(
        &mut state,
        SessionCommand::ToggleEffect {
            layer_id: "l-paint".to_string(),
            instance_id: second.clone(),
        },
    );
    assert_eq!(frame(&state), ordered);

    // Réordonner change le résultat (posterize et gaussian ne commutent pas).
    apply(
        &mut state,
        SessionCommand::MoveEffect {
            layer_id: "l-paint".to_string(),
            instance_id: first.clone(),
            delta: 1,
        },
    );
    assert_eq!(
        layer_effects(&state, "l-paint")
            .iter()
            .map(|effect| effect.id.as_str())
            .collect::<Vec<_>>(),
        [second.as_str(), first.as_str()]
    );
    let reordered = frame(&state);
    assert_ne!(reordered, ordered);

    // Undo restaure l'ordre et le rendu exacts ; Redo réapplique.
    apply(&mut state, SessionCommand::Undo);
    assert_eq!(
        layer_effects(&state, "l-paint")
            .iter()
            .map(|effect| effect.effect_id.as_str())
            .collect::<Vec<_>>(),
        ["posterize", "gaussian"]
    );
    assert_eq!(frame(&state), ordered);
    apply(&mut state, SessionCommand::Redo);
    assert_eq!(frame(&state), reordered);

    // Contrôles sur le second effet puis suppression de celui-ci.
    let second_owner = format!("effect:{second}");
    apply(
        &mut state,
        SessionCommand::SetNumber {
            owner_id: second_owner.clone(),
            control_id: "radius".to_string(),
            value: 10.0,
        },
    );
    let with_radius = frame(&state);
    apply(
        &mut state,
        SessionCommand::RemoveEffect {
            layer_id: "l-paint".to_string(),
            instance_id: second.clone(),
        },
    );
    assert_eq!(layer_effects(&state, "l-paint").len(), 1);
    assert_eq!(layer_effects(&state, "l-paint")[0].id, first);
    assert!(!state
        .snapshot()
        .controls
        .iter()
        .any(|entry| entry.owner_id == second_owner));
    let removed = frame(&state);
    assert_ne!(removed, with_radius);

    // Undo restaure l'effet, ses contrôles et le rendu.
    apply(&mut state, SessionCommand::Undo);
    assert_eq!(layer_effects(&state, "l-paint").len(), 2);
    assert!(state
        .snapshot()
        .controls
        .iter()
        .any(|entry| entry.owner_id == second_owner
            && entry.value == pixelity_core::ControlValue::Number(10.0)));
    assert_eq!(frame(&state), with_radius);

    // Un effet désactivé est une identité exacte : retour au rendu de base.
    let mut baseline_state = pattern_state();
    let instance = add_effect(&mut baseline_state, "l-paint", "sepia");
    apply(
        &mut baseline_state,
        SessionCommand::ToggleEffect {
            layer_id: "l-paint".to_string(),
            instance_id: instance,
        },
    );
    assert_eq!(frame(&baseline_state), baseline);
}

#[test]
fn rasteriser_les_effets_est_reversible_et_sans_perte() {
    let mut state = pattern_state();
    let first = add_effect(&mut state, "l-paint", "posterize");
    let second = add_effect(&mut state, "l-paint", "gaussian");
    apply(
        &mut state,
        SessionCommand::SetNumber {
            owner_id: format!("effect:{first}"),
            control_id: "levels".to_string(),
            value: 4.0,
        },
    );
    apply(
        &mut state,
        SessionCommand::SetNumber {
            owner_id: format!("effect:{second}"),
            control_id: "radius".to_string(),
            value: 5.0,
        },
    );
    let before = frame(&state);
    let original_content = state.to_archive().content.tiles("l-paint").cloned();

    apply(
        &mut state,
        SessionCommand::RasterizeEffects {
            layer_id: "l-paint".to_string(),
        },
    );
    let snapshot = state.snapshot();
    let layer = snapshot
        .layers
        .iter()
        .find(|layer| layer.id == "l-paint")
        .unwrap();
    assert!(layer.effects.is_empty());
    assert!(snapshot.controls.is_empty());
    assert_eq!(
        snapshot.history.last().unwrap().label,
        "Rastériser les effets — Peinture"
    );
    let after = frame(&state);
    assert_eq!(after, before, "la rastérisation doit conserver les pixels");
    assert_ne!(
        state.to_archive().content.tiles("l-paint").unwrap(),
        original_content.as_ref().unwrap(),
        "les tuiles doivent être aplaties"
    );
    assert_eq!(
        original_content.as_ref().unwrap().as_ref(),
        &pattern(64, 64),
        "l'instantané antérieur reste intact (COW)"
    );

    apply(&mut state, SessionCommand::Undo);
    assert_eq!(layer_effects(&state, "l-paint").len(), 2);
    assert_eq!(state.snapshot().controls.len(), 2);
    assert_eq!(frame(&state), before);

    apply(&mut state, SessionCommand::Redo);
    assert!(layer_effects(&state, "l-paint").is_empty());
    assert_eq!(frame(&state), after);
}

#[test]
fn duplication_et_suppression_propage_les_effets_et_controles() {
    let mut state = pattern_state();
    let instance = add_effect(&mut state, "l-paint", "posterize");
    let owner = format!("effect:{instance}");
    apply(
        &mut state,
        SessionCommand::SetNumber {
            owner_id: owner.clone(),
            control_id: "levels".to_string(),
            value: 3.0,
        },
    );
    let single = frame(&state);

    apply(
        &mut state,
        SessionCommand::DuplicateLayer("l-paint".to_string()),
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers.len(), 2);
    let copy_id = snapshot.selected_layer.clone().expect("copie sélectionnée");
    assert_ne!(copy_id, "l-paint");
    let copy = snapshot
        .layers
        .iter()
        .find(|layer| layer.id == copy_id)
        .unwrap();
    assert_eq!(copy.effects.len(), 1);
    assert_eq!(copy.effects[0].effect_id, "posterize");
    assert_ne!(copy.effects[0].id, instance);
    let copy_owner = format!("effect:{}", copy.effects[0].id);
    assert!(snapshot.controls.iter().any(|entry| {
        entry.owner_id == copy_owner
            && entry.control_id == "levels"
            && entry.value == pixelity_core::ControlValue::Number(3.0)
    }));
    assert_eq!(frame(&state), single);

    // Supprimer l'original efface ses contrôles mais conserve la copie.
    apply(
        &mut state,
        SessionCommand::DeleteLayer("l-paint".to_string()),
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers.len(), 1);
    assert_eq!(snapshot.layers[0].id, copy_id);
    assert!(!snapshot
        .controls
        .iter()
        .any(|entry| entry.owner_id == owner));
    assert!(snapshot
        .controls
        .iter()
        .any(|entry| entry.owner_id == copy_owner));
    assert_eq!(frame(&state), single);

    // Undo restaure calque, pile et contrôles.
    apply(&mut state, SessionCommand::Undo);
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers.len(), 2);
    assert!(snapshot.layers.iter().any(|layer| layer.id == "l-paint"));
    assert!(snapshot
        .controls
        .iter()
        .any(|entry| entry.owner_id == owner));
    assert_eq!(frame(&state), single);
}

#[test]
fn glissement_de_controle_coalesce_en_une_entree_d_historique() {
    let mut state = pattern_state();
    let instance = add_effect(&mut state, "l-paint", "gaussian");
    let owner = format!("effect:{instance}");
    let entries_before = state.snapshot().history.len();
    apply(
        &mut state,
        SessionCommand::SetNumber {
            owner_id: owner.clone(),
            control_id: "radius".to_string(),
            value: 4.0,
        },
    );
    apply(
        &mut state,
        SessionCommand::SetNumber {
            owner_id: owner.clone(),
            control_id: "radius".to_string(),
            value: 16.0,
        },
    );
    apply(
        &mut state,
        SessionCommand::SetChoice {
            owner_id: owner.clone(),
            control_id: "quality".to_string(),
            value: "Haute".to_string(),
        },
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.history.len(), entries_before + 1);
    assert_eq!(
        snapshot.history.last().unwrap().label,
        format!("Effet — {owner}")
    );
    let with_gauss = frame(&state);
    apply(&mut state, SessionCommand::Undo);
    let snapshot = state.snapshot();
    assert!(snapshot
        .controls
        .iter()
        .all(|entry| entry.owner_id != owner));
    assert_ne!(frame(&state), with_gauss);
    apply(&mut state, SessionCommand::Redo);
    assert!(state
        .snapshot()
        .controls
        .iter()
        .any(|entry| entry.owner_id == owner
            && entry.control_id == "radius"
            && entry.value == pixelity_core::ControlValue::Number(16.0)));
    assert_eq!(frame(&state), with_gauss);
}

#[test]
fn archive_et_effet_inconnu_ignore_au_rendu() {
    let mut state = pattern_state();
    let first = add_effect(&mut state, "l-paint", "posterize");
    let second = add_effect(&mut state, "l-paint", "gaussian");
    apply(
        &mut state,
        SessionCommand::ToggleEffect {
            layer_id: "l-paint".to_string(),
            instance_id: second.clone(),
        },
    );
    apply(
        &mut state,
        SessionCommand::SetNumber {
            owner_id: format!("effect:{first}"),
            control_id: "levels".to_string(),
            value: 5.0,
        },
    );
    let archive = state.to_archive();
    let imported = SessionState::from_archive(archive.clone());
    assert_eq!(imported.to_archive(), archive);
    let imported_snapshot = imported.snapshot();
    let effects = &imported_snapshot
        .layers
        .iter()
        .find(|layer| layer.id == "l-paint")
        .unwrap()
        .effects;
    assert_eq!(effects.len(), 2);
    assert_eq!(effects[0].effect_id, "posterize");
    assert!(effects[0].enabled);
    assert_eq!(effects[1].effect_id, "gaussian");
    assert!(!effects[1].enabled);
    assert_eq!(frame(&imported), frame(&state));

    // Document d'une version future : l'effet inconnu est conservé mais ignoré
    // au rendu (aucune panique, pixels identiques).
    let mut future = archive.clone();
    future
        .layers
        .iter_mut()
        .find(|layer| layer.id == "l-paint")
        .unwrap()
        .effects
        .push(EffectInstance::new("fx-future", "effetDeVersionFuture"));
    let future_state = SessionState::from_archive(future);
    assert_eq!(frame(&future_state), frame(&state));
    assert_eq!(
        future_state
            .snapshot()
            .layers
            .iter()
            .find(|layer| layer.id == "l-paint")
            .unwrap()
            .effects
            .len(),
        3
    );
}
