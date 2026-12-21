//! Outil Remplissage : pixels, contrôles, sélection, opacité, échantillonnage
//! multi-calques et historique.

use std::sync::Arc;

use pixelity_app::{SessionCommand, SessionState};
use pixelity_core::raster::blend_pixel;
use pixelity_core::{compose_document, Affine, Frame, LayerKind, NewDocumentSpec, Rgba8, TileGrid};

fn new_state(width: u32, height: u32, background: &str) -> SessionState {
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::CreateDocument(NewDocumentSpec {
            name: "Fill".to_string(),
            width,
            height,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            background: background.to_string(),
        }))
        .expect("document");
    state
}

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

fn pixel(frame: &Frame, x: u32, y: u32) -> Rgba8 {
    let offset = ((y * frame.width + x) as usize) * 4;
    Rgba8::new(
        frame.pixels[offset],
        frame.pixels[offset + 1],
        frame.pixels[offset + 2],
        frame.pixels[offset + 3],
    )
}

fn fill(state: &mut SessionState, x: f32, y: f32, tolerance: f32, sample_all: bool) {
    apply(
        state,
        SessionCommand::FloodFill {
            x,
            y,
            tolerance,
            contiguous: true,
            sample_all,
        },
    );
}

#[test]
fn remplissage_une_entree_historique_et_annulation() {
    let mut state = new_state(8, 8, "Blanc");
    set_number(&mut state, "tool:fill", "color", f64::from(0xFFFF_0000u32));
    set_number(&mut state, "tool:fill", "tolerance", 37.0);
    let before_history = state.snapshot().history.len();

    fill(&mut state, 2.0, 2.0, 100.0, false);

    let frame = compose_document(&state.document_model());
    for y in 0..8 {
        for x in 0..8 {
            assert_eq!(pixel(&frame, x, y), Rgba8::rgb(255, 0, 0));
        }
    }
    let snapshot = state.snapshot();
    assert_eq!(snapshot.history.len(), before_history + 1);
    assert_eq!(snapshot.history.last().unwrap().label, "Remplissage — Fond");
    assert_eq!(snapshot.history.last().unwrap().icon, "format_color_fill");

    apply(&mut state, SessionCommand::Undo);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 3, 3), Rgba8::WHITE);
    apply(&mut state, SessionCommand::Redo);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 3, 3), Rgba8::rgb(255, 0, 0));
}

#[test]
fn remplissage_respecte_selection_et_opacite() {
    let mut state = new_state(8, 8, "Blanc");
    set_number(&mut state, "tool:fill", "color", f64::from(0xFFFF_0000u32));
    set_number(&mut state, "tool:fill", "opacity", 0.5);
    apply(
        &mut state,
        SessionCommand::SelectRectangle {
            x: 2,
            y: 2,
            width: 4,
            height: 4,
            feather: 0.0,
            mode: "Nouveau".to_string(),
            antialias: false,
        },
    );
    let before_history = state.snapshot().history.len();

    fill(&mut state, 3.0, 3.0, 100.0, false);

    let frame = compose_document(&state.document_model());
    let expected = blend_pixel(Rgba8::WHITE, Rgba8::new(255, 0, 0, 128));
    assert_eq!(pixel(&frame, 2, 2), expected);
    assert_eq!(pixel(&frame, 5, 5), expected);
    assert_eq!(pixel(&frame, 1, 1), Rgba8::WHITE);
    assert_eq!(pixel(&frame, 6, 6), Rgba8::WHITE);
    assert_eq!(state.snapshot().history.len(), before_history + 1);
    assert_eq!(
        state.snapshot().history.last().unwrap().label,
        "Remplissage — Fond"
    );
}

#[test]
fn remplissage_limite_au_calque_actif_et_ignore_sample_all() {
    let mut state = new_state(16, 16, "Transparent");
    apply(&mut state, SessionCommand::SelectTool("brush".to_string()));
    set_number(&mut state, "tool:draw", "color", f64::from(0xFFFF_0000u32));
    for (id, value) in [
        ("size", 4.0),
        ("hardness", 1.0),
        ("opacity", 1.0),
        ("flow", 1.0),
        ("smoothing", 0.0),
    ] {
        set_number(&mut state, "tool:draw", id, value);
    }
    apply(
        &mut state,
        SessionCommand::BeginStroke {
            x: 8.0,
            y: 2.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    apply(
        &mut state,
        SessionCommand::UpdateStroke {
            x: 8.0,
            y: 14.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    apply(&mut state, SessionCommand::EndStroke);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 8, 8), Rgba8::rgb(255, 0, 0));

    apply(
        &mut state,
        SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Remplissage".to_string(),
        },
    );
    set_number(&mut state, "tool:fill", "color", f64::from(0xFF00_00FFu32));

    // Même avec sample_all = true, le remplissage ignore le calque inférieur
    // et remplit uniquement le calque actif (transparent) sur toute sa zone.
    for sample_all in [true, false] {
        fill(&mut state, 3.0, 8.0, 0.0, sample_all);
        let frame = compose_document(&state.document_model());
        assert_eq!(pixel(&frame, 3, 8), Rgba8::rgb(0, 0, 255));
        assert_eq!(pixel(&frame, 8, 8), Rgba8::rgb(0, 0, 255));
        assert_eq!(pixel(&frame, 12, 8), Rgba8::rgb(0, 0, 255));
        apply(&mut state, SessionCommand::Undo);
        let frame = compose_document(&state.document_model());
        assert_eq!(pixel(&frame, 8, 8), Rgba8::rgb(255, 0, 0));
        assert_eq!(pixel(&frame, 12, 8), Rgba8::TRANSPARENT);
    }
}

#[test]
fn mode_remplissage_de_dessin_reutilise_couleur_et_opacite_partagees() {
    let mut state = new_state(8, 8, "Blanc");
    apply(&mut state, SessionCommand::SelectTool("draw".to_string()));
    set_choice(&mut state, "tool:draw", "mode", "Remplissage");
    set_number(&mut state, "tool:draw", "color", f64::from(0xFFFF_0000u32));
    set_number(&mut state, "tool:draw", "opacity", 0.5);
    // Les valeurs de l'ancien outil racine restent ignorées en mode Dessin.
    set_number(&mut state, "tool:fill", "color", f64::from(0xFF00_00FFu32));
    set_number(&mut state, "tool:fill", "opacity", 0.25);
    let before_history = state.snapshot().history.len();

    fill(&mut state, 2.0, 2.0, 100.0, false);

    let frame = compose_document(&state.document_model());
    let expected = blend_pixel(Rgba8::WHITE, Rgba8::new(255, 0, 0, 128));
    for y in 0..8 {
        for x in 0..8 {
            assert_eq!(pixel(&frame, x, y), expected, "({x}, {y})");
        }
    }
    let snapshot = state.snapshot();
    assert_eq!(snapshot.active_tool, "draw");
    assert_eq!(snapshot.history.len(), before_history + 1);
    assert_eq!(snapshot.history.last().unwrap().label, "Remplissage — Fond");
    assert_eq!(snapshot.history.last().unwrap().icon, "format_color_fill");
}

#[test]
fn remplissage_live_met_a_jour_l_apercu_et_valide_une_seule_fois() {
    let mut state = new_state(8, 8, "Transparent");
    let color_a = Rgba8::rgb(100, 100, 100);
    let color_b = Rgba8::rgb(120, 100, 100);
    let tiles = TileGrid::from_fn(8, 8, |x, _| if x < 4 { color_a } else { color_b });
    apply(
        &mut state,
        SessionCommand::AddRasterLayer {
            name: "Live".to_string(),
            tiles: Arc::new(tiles),
            transform: Affine::IDENTITY,
        },
    );
    set_number(&mut state, "tool:fill", "color", f64::from(0xFFFF_0000u32));
    let before_history = state.snapshot().history.len();

    apply(
        &mut state,
        SessionCommand::BeginFloodFill {
            x: 1.5,
            y: 1.5,
            tolerance: 0.0,
            contiguous: true,
            sample_all: false,
        },
    );
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 1, 1), Rgba8::rgb(255, 0, 0));
    assert_eq!(pixel(&frame, 6, 1), color_b);
    assert_eq!(state.snapshot().history.len(), before_history);

    // Tolérance 10 % : la moitié droite (distance ≈ 3,9 %) devient compatible.
    apply(
        &mut state,
        SessionCommand::UpdateFloodFill { tolerance: 10.0 },
    );
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 1, 1), Rgba8::rgb(255, 0, 0));
    assert_eq!(pixel(&frame, 6, 1), Rgba8::rgb(255, 0, 0));
    assert_eq!(state.snapshot().history.len(), before_history);

    // Retour à 0 : l'aperçu est recalculé depuis la base, pas depuis l'aperçu.
    apply(
        &mut state,
        SessionCommand::UpdateFloodFill { tolerance: 0.0 },
    );
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 1, 1), Rgba8::rgb(255, 0, 0));
    assert_eq!(pixel(&frame, 6, 1), color_b);

    // La mise à jour du contrôle de tolérance pendant le geste n'annule pas
    // la prévisualisation en cours.
    set_number(&mut state, "tool:fill", "tolerance", 10.0);
    apply(&mut state, SessionCommand::EndFloodFill { tolerance: 10.0 });
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 6, 1), Rgba8::rgb(255, 0, 0));
    let snapshot = state.snapshot();
    assert_eq!(snapshot.history.len(), before_history + 1);
    assert_eq!(snapshot.history.last().unwrap().label, "Remplissage — Live");

    apply(&mut state, SessionCommand::Undo);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 1, 1), color_a);
    assert_eq!(pixel(&frame, 6, 1), color_b);
}

#[test]
fn remplissage_live_annule_restaure_la_base_sans_historique() {
    let mut state = new_state(8, 8, "Transparent");
    let color_a = Rgba8::rgb(100, 100, 100);
    let color_b = Rgba8::rgb(120, 100, 100);
    let tiles = TileGrid::from_fn(8, 8, |x, _| if x < 4 { color_a } else { color_b });
    apply(
        &mut state,
        SessionCommand::AddRasterLayer {
            name: "Live".to_string(),
            tiles: Arc::new(tiles),
            transform: Affine::IDENTITY,
        },
    );
    set_number(&mut state, "tool:fill", "color", f64::from(0xFF00_00FFu32));
    let before_history = state.snapshot().history.len();

    apply(
        &mut state,
        SessionCommand::BeginFloodFill {
            x: 1.5,
            y: 1.5,
            tolerance: 0.0,
            contiguous: true,
            sample_all: false,
        },
    );
    apply(
        &mut state,
        SessionCommand::UpdateFloodFill { tolerance: 10.0 },
    );
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 6, 1), Rgba8::rgb(0, 0, 255));

    apply(&mut state, SessionCommand::CancelFloodFill);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 1, 1), color_a);
    assert_eq!(pixel(&frame, 6, 1), color_b);
    assert_eq!(state.snapshot().history.len(), before_history);
}
