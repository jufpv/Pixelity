//! Disposition — mode Déformation : le pinceau warp et la validation de
//! grille sont portés par `tool:arrange` sans exposer d'outil racine `warp`.

use pixelity_app::{SessionCommand, SessionState};
use pixelity_core::{compose_document, NewDocumentSpec, Rgba8};

fn apply(state: &mut SessionState, command: SessionCommand) {
    state.apply(command).expect("commande acceptée");
}

fn set_number(state: &mut SessionState, owner: &str, id: &str, value: f64) {
    apply(
        state,
        SessionCommand::SetNumber {
            owner_id: owner.to_string(),
            control_id: id.to_string(),
            value,
        },
    );
}

fn set_choice(state: &mut SessionState, owner: &str, id: &str, value: &str) {
    apply(
        state,
        SessionCommand::SetChoice {
            owner_id: owner.to_string(),
            control_id: id.to_string(),
            value: value.to_string(),
        },
    );
}

fn new_state(width: u32, height: u32) -> SessionState {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::CreateDocument(NewDocumentSpec {
            name: "Disposition".to_string(),
            width,
            height,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            background: "Blanc".to_string(),
        }),
    );
    state
}

fn frame_pixels(state: &SessionState) -> Vec<u8> {
    compose_document(&state.document_model()).pixels
}

fn pixel_at(state: &SessionState, x: usize, y: usize) -> Rgba8 {
    let frame = compose_document(&state.document_model());
    let width = frame.width as usize;
    let offset = (y * width + x) * 4;
    Rgba8::new(
        frame.pixels[offset],
        frame.pixels[offset + 1],
        frame.pixels[offset + 2],
        frame.pixels[offset + 3],
    )
}

fn stroke(state: &mut SessionState, points: &[(f32, f32)]) {
    let first = points[0];
    apply(
        state,
        SessionCommand::BeginStroke {
            x: first.0,
            y: first.1,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    for &(x, y) in &points[1..] {
        apply(
            state,
            SessionCommand::UpdateStroke {
                x,
                y,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            },
        );
    }
    apply(state, SessionCommand::EndStroke);
}

#[test]
fn mode_deformation_porte_le_pinceau_warp_et_ses_reglages() {
    let mut state = new_state(64, 64);
    apply(&mut state, SessionCommand::SelectTool("draw".to_string()));
    set_number(&mut state, "tool:draw", "color", 0xFFFF0000u32 as f64);
    set_number(&mut state, "tool:draw", "size", 10.0);
    set_number(&mut state, "tool:draw", "hardness", 1.0);
    set_number(&mut state, "tool:draw", "opacity", 1.0);
    set_number(&mut state, "tool:draw", "flow", 1.0);
    set_number(&mut state, "tool:draw", "smoothing", 0.0);
    stroke(&mut state, &[(8.0, 32.0), (56.0, 32.0)]);
    assert_eq!(pixel_at(&state, 32, 32), Rgba8::rgb(255, 0, 0));

    apply(
        &mut state,
        SessionCommand::SelectTool("arrange".to_string()),
    );
    set_choice(&mut state, "tool:arrange", "mode", "Déformation");
    set_number(&mut state, "tool:arrange", "size", 30.0);
    set_number(&mut state, "tool:arrange", "strength", 1.0);
    set_choice(&mut state, "tool:arrange", "warpMode", "Tourner");
    let baseline = frame_pixels(&state);
    let history_before = state.snapshot().history.len();

    // En mode Déformation, le trait de Disposition est un pinceau warp et
    // non un déplacement de calque.
    stroke(&mut state, &[(20.0, 32.0), (44.0, 32.0)]);

    let snapshot = state.snapshot();
    assert_ne!(
        frame_pixels(&state),
        baseline,
        "le pinceau warp doit déformer le contenu existant"
    );
    assert_eq!(snapshot.history.len(), history_before + 1);
    let entry = snapshot.history.last().expect("entrée d'historique");
    assert_eq!(entry.label, "Déformation — Fond");
    assert_eq!(entry.icon, "waves");
    assert_eq!(snapshot.active_tool, "arrange");
}

#[test]
fn retour_mode_classique_commite_la_grille_en_cours() {
    let mut state = new_state(32, 32);
    let layer_id = state.snapshot().layers[0].id.clone();
    let baseline = frame_pixels(&state);
    let history_before = state.snapshot().history.len();

    apply(
        &mut state,
        SessionCommand::SelectTool("arrange".to_string()),
    );
    set_choice(&mut state, "tool:arrange", "mode", "Déformation");
    apply(
        &mut state,
        SessionCommand::BeginLayerWarp {
            layer_id: layer_id.clone(),
        },
    );
    let mut points = Vec::with_capacity(9);
    for row in 0..3 {
        for col in 0..3 {
            points.push(pixelity_app::PointF::new(
                32.0 * col as f32 / 2.0,
                32.0 * row as f32 / 2.0,
            ));
        }
    }
    points[0] = pixelity_app::PointF::new(8.0, 0.0);
    apply(
        &mut state,
        SessionCommand::UpdateLayerWarp { layer_id, points },
    );
    let preview = frame_pixels(&state);
    assert_ne!(preview, baseline);

    // Basculer vers Classique valide la déformation comme un changement
    // d'outil, sans intervention de l'interface.
    set_choice(&mut state, "tool:arrange", "mode", "Classique");

    assert_eq!(frame_pixels(&state), preview);
    assert_eq!(state.snapshot().history.len(), history_before + 1);
    assert_eq!(
        state.snapshot().history.last().expect("entrée").label,
        "Déformation — Fond"
    );
}
