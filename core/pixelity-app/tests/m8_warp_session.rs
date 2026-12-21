//! Déformation par grille 3×3 au niveau session : aperçu depuis une base
//! immuable, validation en une entrée d'historique, annulation exacte.

use pixelity_app::{SessionCommand, SessionState};
use pixelity_core::{compose_document, NewDocumentSpec};

fn apply(state: &mut SessionState, command: SessionCommand) {
    state.apply(command).expect("commande acceptée");
}

fn new_state(size: u32) -> SessionState {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::CreateDocument(NewDocumentSpec {
            name: "Warp".to_string(),
            width: size,
            height: size,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            background: "Blanc".to_string(),
        }),
    );
    state
}

fn frame(state: &SessionState) -> Vec<u8> {
    compose_document(&state.document_model()).pixels
}

fn regular_points(size: f32) -> Vec<(f32, f32)> {
    let mut points = Vec::with_capacity(9);
    for row in 0..3 {
        for col in 0..3 {
            points.push((size * col as f32 / 2.0, size * row as f32 / 2.0));
        }
    }
    points
}

fn moved_corner_points(size: f32) -> Vec<(f32, f32)> {
    let mut points = regular_points(size);
    points[0] = (size * 0.25, 0.0);
    points
}

fn moved_center_points(size: f32) -> Vec<(f32, f32)> {
    let mut points = regular_points(size);
    points[4] = (size * 0.7, size * 0.5);
    points
}

fn update(state: &mut SessionState, layer_id: &str, points: &[(f32, f32)]) {
    apply(
        state,
        SessionCommand::UpdateLayerWarp {
            layer_id: layer_id.to_string(),
            points: points
                .iter()
                .map(|&(x, y)| pixelity_app::PointF::new(x, y))
                .collect(),
        },
    );
}

#[test]
fn apercu_depuis_la_base_puis_validation_en_une_entree_et_undo_exact() {
    let mut state = new_state(32);
    let layer_id = state.snapshot().layers[0].id.clone();
    let baseline = frame(&state);
    let history_before = state.snapshot().history.len();

    apply(
        &mut state,
        SessionCommand::BeginLayerWarp {
            layer_id: layer_id.clone(),
        },
    );
    update(&mut state, &layer_id, &moved_corner_points(32.0));
    let after_corner = frame(&state);
    assert_ne!(after_corner, baseline, "le coin déplacé modifie les pixels");
    assert_eq!(
        state.snapshot().history.len(),
        history_before,
        "aucune entrée avant validation"
    );

    // Un second déplacement (centre) repart toujours de la base d'origine.
    update(&mut state, &layer_id, &moved_center_points(32.0));
    let after_center = frame(&state);
    assert_ne!(after_center, after_corner, "le centre déforme à son tour");
    assert_ne!(after_center, baseline);

    apply(&mut state, SessionCommand::CommitLayerWarp);
    let snapshot = state.snapshot();
    assert_eq!(snapshot.history.len(), history_before + 1);
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Déformation — Fond"
    );
    assert_eq!(snapshot.history.last().expect("entrée").icon, "waves");
    let committed = frame(&state);

    apply(&mut state, SessionCommand::Undo);
    assert_eq!(
        frame(&state),
        baseline,
        "annulation restaure les pixels exacts"
    );
    apply(&mut state, SessionCommand::Redo);
    assert_eq!(
        frame(&state),
        committed,
        "rétablissement restaure la déformation"
    );
}

#[test]
fn annulation_restaure_la_base_sans_historique() {
    let mut state = new_state(32);
    let layer_id = state.snapshot().layers[0].id.clone();
    let baseline = frame(&state);
    let history_before = state.snapshot().history.len();

    apply(
        &mut state,
        SessionCommand::BeginLayerWarp {
            layer_id: layer_id.clone(),
        },
    );
    update(&mut state, &layer_id, &moved_center_points(32.0));
    assert_ne!(frame(&state), baseline);
    apply(&mut state, SessionCommand::CancelLayerWarp);
    assert_eq!(frame(&state), baseline);
    assert_eq!(state.snapshot().history.len(), history_before);
}

#[test]
fn une_autre_commande_valide_automatiquement_la_deformation() {
    let mut state = new_state(32);
    let layer_id = state.snapshot().layers[0].id.clone();
    let baseline = frame(&state);
    let history_before = state.snapshot().history.len();

    apply(
        &mut state,
        SessionCommand::BeginLayerWarp {
            layer_id: layer_id.clone(),
        },
    );
    update(&mut state, &layer_id, &moved_corner_points(32.0));
    let preview = frame(&state);
    assert_ne!(preview, baseline);
    apply(&mut state, SessionCommand::SelectTool("hand".to_string()));
    assert_eq!(frame(&state), preview, "la déformation est conservée");
    assert_eq!(state.snapshot().history.len(), history_before + 1);
    assert_eq!(
        state.snapshot().history.last().expect("entrée").label,
        "Déformation — Fond"
    );
}

#[test]
fn grille_identique_et_calque_verrouille_sont_sans_effet() {
    let mut state = new_state(32);
    let layer_id = state.snapshot().layers[0].id.clone();
    let baseline = frame(&state);
    let history_before = state.snapshot().history.len();

    apply(
        &mut state,
        SessionCommand::BeginLayerWarp {
            layer_id: layer_id.clone(),
        },
    );
    update(&mut state, &layer_id, &regular_points(32.0));
    apply(&mut state, SessionCommand::CommitLayerWarp);
    assert_eq!(frame(&state), baseline);
    assert_eq!(state.snapshot().history.len(), history_before);

    apply(
        &mut state,
        SessionCommand::ToggleLayerLock(layer_id.clone()),
    );
    apply(
        &mut state,
        SessionCommand::BeginLayerWarp {
            layer_id: layer_id.clone(),
        },
    );
    update(&mut state, &layer_id, &moved_center_points(32.0));
    apply(&mut state, SessionCommand::CommitLayerWarp);
    assert_eq!(frame(&state), baseline);
    assert_eq!(state.snapshot().history.len(), history_before);
}

#[test]
fn points_non_finis_ou_incomplets_ne_corrompent_pas_le_calque() {
    let mut state = new_state(16);
    let layer_id = state.snapshot().layers[0].id.clone();
    let baseline = frame(&state);
    let history_before = state.snapshot().history.len();

    apply(
        &mut state,
        SessionCommand::BeginLayerWarp {
            layer_id: layer_id.clone(),
        },
    );
    let mut bad = moved_corner_points(16.0);
    bad[4] = (f32::NAN, 4.0);
    update(&mut state, &layer_id, &bad);
    update(&mut state, &layer_id, &moved_center_points(16.0)[..8]);
    apply(&mut state, SessionCommand::CommitLayerWarp);
    assert_eq!(frame(&state), baseline);
    assert_eq!(state.snapshot().history.len(), history_before);
}
