//! Outil Dessin fusionné : Peinture, Estompe et Gomme partagent les mêmes
//! réglages (`tool:draw`) et changent uniquement de comportement selon `mode`.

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
            name: "Dessin".to_string(),
            width,
            height,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            background: "Transparent".to_string(),
        }),
    );
    state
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
fn dessin_partage_taille_et_durete_entre_peinture_et_gomme() {
    let mut state = new_state(64, 64);
    apply(&mut state, SessionCommand::SelectTool("draw".to_string()));
    assert_eq!(state.snapshot().active_tool, "draw");
    set_number(&mut state, "tool:draw", "color", 0xFFFF0000u32 as f64);
    set_number(&mut state, "tool:draw", "size", 20.0);
    set_number(&mut state, "tool:draw", "hardness", 1.0);
    set_number(&mut state, "tool:draw", "opacity", 1.0);
    set_number(&mut state, "tool:draw", "flow", 1.0);
    set_number(&mut state, "tool:draw", "smoothing", 0.0);

    // Mode par défaut : Peinture.
    stroke(&mut state, &[(20.0, 32.0), (44.0, 32.0)]);
    assert_eq!(pixel_at(&state, 32, 32), Rgba8::new(255, 0, 0, 255));
    assert_eq!(
        state.snapshot().history.last().expect("historique").label,
        "Pinceau"
    );

    // Bascule Gomme : la même taille/dureté est réutilisée sans les redéfinir.
    set_choice(&mut state, "tool:draw", "mode", "Gomme");
    assert_eq!(state.snapshot().active_tool, "draw");
    let snapshot = state.snapshot();
    assert_eq!(
        snapshot
            .controls
            .iter()
            .find_map(|c| (c.owner_id == "tool:draw" && c.control_id == "mode")
                .then_some(c.value.clone())),
        Some(pixelity_core::ControlValue::Choice("Gomme".into()))
    );
    stroke(&mut state, &[(32.0, 32.0)]);
    assert_eq!(pixel_at(&state, 32, 32).a, 0);
    assert_eq!(
        state.snapshot().history.last().expect("historique").label,
        "Gomme"
    );
    assert_eq!(
        snapshot
            .controls
            .iter()
            .find_map(|c| (c.owner_id == "tool:draw" && c.control_id == "size")
                .then_some(c.value.clone())),
        Some(pixelity_core::ControlValue::Number(20.0))
    );
    assert_eq!(
        snapshot
            .controls
            .iter()
            .find_map(
                |c| (c.owner_id == "tool:draw" && c.control_id == "hardness")
                    .then_some(c.value.clone())
            ),
        Some(pixelity_core::ControlValue::Number(1.0))
    );
}

#[test]
fn dessin_partage_les_reglages_avec_le_mode_estompe() {
    let mut state = new_state(64, 64);
    apply(&mut state, SessionCommand::SelectTool("draw".to_string()));
    set_number(&mut state, "tool:draw", "color", 0xFF2040A0u32 as f64);
    set_number(&mut state, "tool:draw", "size", 20.0);
    set_number(&mut state, "tool:draw", "hardness", 1.0);
    set_number(&mut state, "tool:draw", "opacity", 1.0);
    set_number(&mut state, "tool:draw", "flow", 1.0);
    set_number(&mut state, "tool:draw", "smoothing", 0.0);
    set_number(&mut state, "tool:draw", "spacing", 0.08);
    // Ancienne force héritée sans effet : l'Estompe suit opacité × flux.
    set_number(&mut state, "tool:draw", "strength", 0.0);

    // Peinture d'une bande pour donner de la matière à l'Estompe.
    stroke(&mut state, &[(16.0, 32.0), (48.0, 32.0)]);
    let baseline = compose_document(&state.document_model()).pixels;

    // Bascule Estompe : mêmes réglages `tool:draw`, comportement de retouche.
    // La couleur partagée change pour rendre l'étalement visible sur la bande.
    set_number(&mut state, "tool:draw", "color", 0xFFFF0000u32 as f64);
    set_choice(&mut state, "tool:draw", "mode", "Estompe");
    assert_eq!(state.snapshot().active_tool, "draw");
    let snapshot_after_mode = state.snapshot();
    assert_eq!(
        snapshot_after_mode
            .controls
            .iter()
            .find_map(|c| (c.owner_id == "tool:draw" && c.control_id == "mode")
                .then_some(c.value.clone())),
        Some(pixelity_core::ControlValue::Choice("Estompe".into()))
    );
    stroke(&mut state, &[(24.0, 32.0), (40.0, 32.0)]);

    let snapshot = state.snapshot();
    let entry = snapshot.history.last().expect("historique");
    assert_eq!(entry.label, "Estompe — Calque 1");
    assert_eq!(entry.icon, "blur_on");
    let after = compose_document(&state.document_model()).pixels;
    assert_ne!(after, baseline, "l'Estompe doit étaler les pixels peints");
    assert_eq!(
        snapshot
            .controls
            .iter()
            .find_map(|c| (c.owner_id == "tool:draw" && c.control_id == "size")
                .then_some(c.value.clone())),
        Some(pixelity_core::ControlValue::Number(20.0))
    );
    assert_eq!(
        snapshot
            .controls
            .iter()
            .find_map(|c| (c.owner_id == "tool:draw" && c.control_id == "opacity")
                .then_some(c.value.clone())),
        Some(pixelity_core::ControlValue::Number(1.0))
    );
    assert_eq!(
        snapshot
            .controls
            .iter()
            .find_map(|c| (c.owner_id == "tool:draw" && c.control_id == "flow")
                .then_some(c.value.clone())),
        Some(pixelity_core::ControlValue::Number(1.0))
    );
}

#[test]
fn dessin_saturer_est_un_mode_de_dessin_sur_les_reglages_communs() {
    let mut state = new_state(64, 64);
    apply(&mut state, SessionCommand::SelectTool("draw".to_string()));
    set_number(&mut state, "tool:draw", "color", 0xFF2040A0u32 as f64);
    set_number(&mut state, "tool:draw", "size", 24.0);
    set_number(&mut state, "tool:draw", "hardness", 1.0);
    set_number(&mut state, "tool:draw", "opacity", 1.0);
    set_number(&mut state, "tool:draw", "flow", 1.0);
    set_number(&mut state, "tool:draw", "smoothing", 0.0);
    set_number(&mut state, "tool:draw", "spacing", 0.08);
    stroke(&mut state, &[(12.0, 32.0), (52.0, 32.0)]);
    let baseline = compose_document(&state.document_model()).pixels;

    set_choice(&mut state, "tool:draw", "mode", "Saturer");
    set_number(&mut state, "tool:draw", "flow", 0.5);
    stroke(&mut state, &[(20.0, 32.0), (44.0, 32.0)]);

    let snapshot = state.snapshot();
    let entry = snapshot.history.last().expect("historique");
    assert_eq!(entry.label, "Saturer — Calque 1");
    assert_eq!(entry.icon, "palette");
    assert_ne!(
        compose_document(&state.document_model()).pixels,
        baseline,
        "Saturer doit modifier les couleurs peintes"
    );
    assert_eq!(
        snapshot
            .controls
            .iter()
            .find_map(|c| (c.owner_id == "tool:draw" && c.control_id == "mode")
                .then_some(c.value.clone())),
        Some(pixelity_core::ControlValue::Choice("Saturer".into()))
    );
}

fn dessin_motif_pour_clone_et_reparation() -> SessionState {
    let mut state = new_state(64, 64);
    apply(&mut state, SessionCommand::SelectTool("draw".to_string()));
    for (id, value) in [
        ("hardness", 1.0),
        ("opacity", 1.0),
        ("flow", 1.0),
        ("smoothing", 0.0),
        ("spacing", 0.08),
    ] {
        set_number(&mut state, "tool:draw", id, value);
    }
    set_number(&mut state, "tool:draw", "color", 0xFF2040A0u32 as f64);
    set_number(&mut state, "tool:draw", "size", 500.0);
    stroke(&mut state, &[(32.0, 32.0)]);
    set_number(&mut state, "tool:draw", "color", 0xFFD02020u32 as f64);
    set_number(&mut state, "tool:draw", "size", 12.0);
    stroke(&mut state, &[(32.0, 32.0)]);
    state
}

#[test]
fn dessin_clonage_et_reparation_reutilisent_les_reglages_communs() {
    // Clonage : source automatique à droite, taille/durété/opacité/flux du Dessin.
    let mut clone = dessin_motif_pour_clone_et_reparation();
    let clone_baseline = compose_document(&clone.document_model()).pixels;
    set_choice(&mut clone, "tool:draw", "mode", "Clonage");
    set_number(&mut clone, "tool:draw", "size", 12.0);
    set_number(&mut clone, "tool:draw", "hardness", 1.0);
    set_number(&mut clone, "tool:draw", "opacity", 1.0);
    set_number(&mut clone, "tool:draw", "flow", 1.0);
    set_number(&mut clone, "tool:draw", "spacing", 0.08);
    set_number(&mut clone, "tool:draw", "smoothing", 0.0);
    stroke(&mut clone, &[(20.0, 32.0)]);
    let clone_snapshot = clone.snapshot();
    let clone_entry = clone_snapshot.history.last().expect("historique clone");
    assert_eq!(clone_entry.label, "Clonage — Calque 1");
    assert_eq!(clone_entry.icon, "content_copy");
    assert_ne!(
        compose_document(&clone.document_model()).pixels,
        clone_baseline,
        "le clonage doit copier la source sur le calque actif"
    );

    // Réparation : mêmes variables partagées, sans options Tampon dédiées.
    let mut repair = dessin_motif_pour_clone_et_reparation();
    let repair_baseline = compose_document(&repair.document_model()).pixels;
    set_choice(&mut repair, "tool:draw", "mode", "Réparation");
    set_number(&mut repair, "tool:draw", "size", 20.0);
    set_number(&mut repair, "tool:draw", "hardness", 1.0);
    set_number(&mut repair, "tool:draw", "opacity", 1.0);
    set_number(&mut repair, "tool:draw", "flow", 1.0);
    set_number(&mut repair, "tool:draw", "spacing", 0.08);
    set_number(&mut repair, "tool:draw", "smoothing", 0.0);
    stroke(&mut repair, &[(32.0, 32.0), (36.0, 32.0)]);
    let repair_snapshot = repair.snapshot();
    let repair_entry = repair_snapshot
        .history
        .last()
        .expect("historique réparation");
    assert_eq!(repair_entry.label, "Réparation — Calque 1");
    assert_eq!(repair_entry.icon, "healing");
    assert_ne!(
        compose_document(&repair.document_model()).pixels,
        repair_baseline,
        "la réparation doit reconstruire la zone marquée"
    );
}
