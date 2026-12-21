//! Geste de déplacement de calque interactif et coalescé (M6.1).

use pixelity_app::{EventKind, SessionCommand, SessionState};
use pixelity_core::{LayerKind, NewDocumentSpec};

fn state_with_layer() -> (SessionState, String) {
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::CreateDocument(NewDocumentSpec::square(
            "Live", 64,
        )))
        .expect("document");
    let id = state.snapshot().selected_layer.expect("calque");
    assert_eq!(state.snapshot().layers.len(), 1);
    (state, id)
}

fn transform_of(state: &SessionState, id: &str) -> pixelity_core::Affine {
    state
        .snapshot()
        .layers
        .into_iter()
        .find(|layer| layer.id == id)
        .expect("calque")
        .transform
}

#[test]
fn les_mises_a_jour_sont_coalescees_et_annulables() {
    let (mut state, id) = state_with_layer();
    let layers_before = state.snapshot().layers.len();
    let history_before = state.snapshot().history.len();

    state
        .apply(SessionCommand::BeginLayerTransform { id: id.clone() })
        .expect("début");
    for step in 1..=10 {
        let kind = state
            .apply(SessionCommand::UpdateLayerTransform {
                id: id.clone(),
                dx: step as f32 * 2.0,
                dy: step as f32,
            })
            .expect("déplacement");
        assert_eq!(kind, EventKind::Content);
    }
    state.apply(SessionCommand::EndLayerTransform).expect("fin");

    assert_eq!(state.snapshot().layers.len(), layers_before);
    assert_eq!(
        state.snapshot().history.len(),
        history_before + 1,
        "un geste de déplacement = une seule entrée d'historique"
    );
    assert_eq!(
        state.snapshot().history.last().expect("libellé").label,
        "Déplacer — Calque 1"
    );
    let moved = transform_of(&state, &id);
    assert!((moved.e - 20.0).abs() < 1e-6);
    assert!((moved.f - 10.0).abs() < 1e-6);

    state.apply(SessionCommand::Undo).expect("undo");
    let restored = transform_of(&state, &id);
    assert!(restored.is_identity());
    state.apply(SessionCommand::Redo).expect("redo");
    let redone = transform_of(&state, &id);
    assert!((redone.e - 20.0).abs() < 1e-6);
    assert!((redone.f - 10.0).abs() < 1e-6);
}

#[test]
fn annuler_le_geste_restaure_la_transformation_initiale() {
    let (mut state, id) = state_with_layer();
    let history_before = state.snapshot().history.len();
    state
        .apply(SessionCommand::BeginLayerTransform { id: id.clone() })
        .expect("début");
    state
        .apply(SessionCommand::UpdateLayerTransform {
            id: id.clone(),
            dx: 12.0,
            dy: -4.0,
        })
        .expect("déplacement");
    state
        .apply(SessionCommand::CancelLayerTransform)
        .expect("annulation");
    assert!(transform_of(&state, &id).is_identity());
    assert_eq!(state.snapshot().history.len(), history_before);
}

#[test]
fn un_geste_sans_mouvement_ne_cree_pas_d_historique() {
    let (mut state, id) = state_with_layer();
    let history_before = state.snapshot().history.len();
    state
        .apply(SessionCommand::BeginLayerTransform { id })
        .expect("début");
    state.apply(SessionCommand::EndLayerTransform).expect("fin");
    assert_eq!(state.snapshot().history.len(), history_before);
    assert!(state
        .snapshot()
        .layers
        .iter()
        .all(|layer| layer.kind == LayerKind::Raster && layer.transform.is_identity()));
}
