//! Session M5 : réglages avec contrôles, contournement d'aperçu, profil
//! colorimétrique et histogramme.

use pixelity_app::{ControlChoice, ControlNumber, EventKind, SessionCommand, SessionState};
use pixelity_core::{AdjustmentInfo, ColorProfile, NewDocumentSpec};

fn exposure_info() -> AdjustmentInfo {
    AdjustmentInfo::new(
        "exposure",
        "Exposition",
        "Lumière et couleur",
        "Luminosité globale",
    )
}

#[test]
fn apply_adjustment_with_controls_cree_une_seule_entree_et_resout_l_operateur() {
    let mut state = SessionState::seeded();
    let history_before = state.snapshot().history.len();
    let kind = state
        .apply(SessionCommand::ApplyAdjustmentWithControls {
            info: exposure_info(),
            numbers: vec![ControlNumber {
                control_id: "exposure".into(),
                value: 0.5,
            }],
            choices: vec![ControlChoice {
                control_id: "mode".into(),
                value: "Doux".into(),
            }],
        })
        .expect("commande acceptée");
    assert_eq!(kind, EventKind::Adjustments);

    let snapshot = state.snapshot();
    assert_eq!(snapshot.history.len(), history_before + 1);
    assert_eq!(
        snapshot.history.last().expect("historique").label,
        "Réglage — Exposition"
    );
    assert_eq!(snapshot.applied_adjustments.len(), 2);

    let exposure = snapshot
        .controls
        .iter()
        .find(|entry| entry.owner_id == "adj:adj-1" && entry.control_id == "exposure")
        .expect("contrôle numérique");
    assert_eq!(exposure.value, pixelity_core::ControlValue::Number(0.5));
    let mode = snapshot
        .controls
        .iter()
        .find(|entry| entry.owner_id == "adj:adj-1" && entry.control_id == "mode")
        .expect("contrôle de choix");
    assert_eq!(
        mode.value,
        pixelity_core::ControlValue::Choice("Doux".to_string())
    );

    let layer = snapshot
        .layers
        .iter()
        .find(|layer| layer.name == "Réglage — Exposition")
        .expect("calque de réglage");
    assert_eq!(layer.adjustment_instance.as_deref(), Some("adj-1"));

    let model = state.document_model();
    let node = model.find(&layer.id).expect("nœud");
    let op = node.adjustment.as_ref().expect("opérateur résolu");
    assert_eq!(op.id, "exposure");
    assert!(!op.is_neutral());
}

#[test]
fn set_number_sur_reglage_invalide_le_rendu() {
    let mut state = SessionState::seeded();
    state.take_dirty();
    let before = state.render_revision();
    state
        .apply(SessionCommand::SetNumber {
            owner_id: "adj:adj-1".into(),
            control_id: "exposure".into(),
            value: 0.25,
        })
        .unwrap();
    assert!(state.render_revision() > before);
    assert!(state.snapshot().document.expect("document").dirty);
    assert!(!state.take_dirty().is_empty());
}

#[test]
fn set_preview_bypass_retire_les_operateurs_et_invalide() {
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::ApplyAdjustmentWithControls {
            info: exposure_info(),
            numbers: vec![ControlNumber {
                control_id: "exposure".into(),
                value: 0.5,
            }],
            choices: Vec::new(),
        })
        .unwrap();
    let layer_id = state
        .snapshot()
        .layers
        .into_iter()
        .find(|layer| layer.name == "Réglage — Exposition")
        .expect("calque")
        .id;
    assert!(state
        .document_model()
        .find(&layer_id)
        .expect("nœud")
        .adjustment
        .is_some());

    let before = state.render_revision();
    state.apply(SessionCommand::SetPreviewBypass(true)).unwrap();
    assert!(state.render_revision() > before);
    assert!(state.snapshot().preview_bypass);
    assert!(state
        .document_model()
        .find(&layer_id)
        .expect("nœud")
        .adjustment
        .is_none());

    let bypassed = state.render_revision();
    state
        .apply(SessionCommand::SetPreviewBypass(false))
        .unwrap();
    assert!(state.render_revision() > bypassed);
    assert!(!state.snapshot().preview_bypass);
    assert!(state
        .document_model()
        .find(&layer_id)
        .expect("nœud")
        .adjustment
        .is_some());
}

#[test]
fn set_document_profile_met_a_jour_modele_et_s_annule() {
    let mut state = SessionState::seeded();
    let before = state.render_revision();
    let kind = state
        .apply(SessionCommand::SetDocumentProfile("Display P3".into()))
        .expect("profil accepté");
    assert_eq!(kind, EventKind::Document);

    let snapshot = state.snapshot();
    assert_eq!(
        snapshot.document.expect("document").color_space,
        "Display P3"
    );
    assert_eq!(
        snapshot.history.last().expect("historique").label,
        "Profil — Display P3"
    );
    assert_eq!(
        snapshot.history.last().expect("historique").icon,
        "color_lens"
    );
    assert!(state.render_revision() > before);
    assert_eq!(state.document_model().profile, ColorProfile::DisplayP3);

    // Même profil : aucune nouvelle entrée.
    let history_len = state.snapshot().history.len();
    state
        .apply(SessionCommand::SetDocumentProfile("Display P3".into()))
        .unwrap();
    assert_eq!(state.snapshot().history.len(), history_len);

    // Profil inconnu : erreur typée.
    let error = state
        .apply(SessionCommand::SetDocumentProfile("Nébuleuse".into()))
        .expect_err("profil inconnu");
    assert_eq!(error.code, "invalid_profile");
    assert!(error.message.contains("Nébuleuse"));

    state.apply(SessionCommand::Undo).unwrap();
    let snapshot = state.snapshot();
    assert_eq!(snapshot.document.expect("document").color_space, "sRGB");
    assert_eq!(state.document_model().profile, ColorProfile::Srgb);
}

#[test]
fn remove_adjustment_retire_le_calque_lie_et_invalide() {
    let mut state = SessionState::seeded();
    // Le premier réglage réutilise l'identifiant historique `adj-1` (parité
    // M1) ; le second reçoit un identifiant unique `adj-3`.
    state
        .apply(SessionCommand::ApplyAdjustment(exposure_info()))
        .unwrap();
    state
        .apply(SessionCommand::ApplyAdjustment(AdjustmentInfo::new(
            "sharpness",
            "Netteté",
            "Détails",
            "Rayon 1,0 px",
        )))
        .unwrap();
    let snapshot = state.snapshot();
    let applied = snapshot
        .applied_adjustments
        .first()
        .expect("instance")
        .clone();
    assert_eq!(applied.instance_id, "adj-3");
    let layer_id = snapshot
        .layers
        .iter()
        .find(|layer| layer.adjustment_instance.as_deref() == Some("adj-3"))
        .expect("calque lié")
        .id
        .clone();
    assert!(state.document_model().find(&layer_id).is_some());

    let history_len = state.snapshot().history.len();
    let before = state.render_revision();
    state
        .apply(SessionCommand::RemoveAdjustment(applied.instance_id))
        .unwrap();
    let snapshot = state.snapshot();
    assert!(snapshot.layers.iter().all(|layer| layer.id != layer_id));
    assert_eq!(snapshot.history.len(), history_len);
    assert!(state.render_revision() > before);
}

#[test]
fn profil_s_annule_aussi_apres_creation_de_document() {
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::CreateDocument(NewDocumentSpec::square(
            "Profil", 8,
        )))
        .unwrap();
    assert_eq!(
        state
            .apply(SessionCommand::SetDocumentProfile("Adobe RGB".into()))
            .unwrap(),
        EventKind::Document
    );
    assert_eq!(state.document_model().profile, ColorProfile::AdobeRgb);
    state.apply(SessionCommand::Undo).unwrap();
    assert_eq!(
        state.snapshot().document.expect("document").color_space,
        "sRGB"
    );
}
