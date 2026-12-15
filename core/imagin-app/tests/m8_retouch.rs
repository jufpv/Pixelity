//! Outils de retouche M8 (clone, réparation, estompe, éclaircir, assombrir,
//! netteté, adoucir, saturer, déformation) via la session et l'acteur.

use imagin_app::{SessionActor, SessionCommand, SessionState};
use imagin_core::{compose_document, NewDocumentSpec};

const RETOUCH_TOOLS: [(&str, &str, &str); 9] = [
    ("clone", "Tampon de clonage", "content_copy"),
    ("repair", "Réparation", "healing"),
    ("smudge", "Estompe", "blur_on"),
    ("dodge", "Éclaircir", "brightness_high"),
    ("burn", "Assombrir", "brightness_low"),
    ("sharpenBrush", "Netteté", "details"),
    ("softenBrush", "Adoucir", "blur_circular"),
    ("saturate", "Saturer", "palette"),
    ("warp", "Déformation", "waves"),
];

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

fn new_state(width: u32, height: u32) -> SessionState {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::CreateDocument(NewDocumentSpec {
            name: "M8".to_string(),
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

fn frame_pixels(state: &SessionState) -> Vec<u8> {
    compose_document(&state.document_model()).pixels
}

fn stroke_points(state: &mut SessionState, points: &[(f32, f32)]) {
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

fn paint_brush(state: &mut SessionState, color: u32, size: f64, points: &[(f32, f32)]) {
    apply(state, SessionCommand::SelectTool("brush".to_string()));
    apply(state, SessionCommand::SetForegroundColor(color));
    set_number(state, "tool:brush", "size", size);
    set_number(state, "tool:brush", "hardness", 1.0);
    set_number(state, "tool:brush", "opacity", 1.0);
    set_number(state, "tool:brush", "flow", 1.0);
    set_number(state, "tool:brush", "smoothing", 0.0);
    stroke_points(state, points);
}

/// Document 64×64 avec un fond opaque et un damier de couleurs contrastées,
/// pour que tous les outils (y compris clone/estompe) aient de la matière.
fn patterned_state() -> SessionState {
    let mut state = new_state(64, 64);
    paint_brush(&mut state, 0xFF7A5A3C, 500.0, &[(32.0, 32.0)]);
    // Damier 16 px : cases claires aux positions paires.
    for row in 0..4 {
        for column in 0..4 {
            if (row + column) % 2 == 0 {
                let x = column as f32 * 16.0 + 8.0;
                let y = row as f32 * 16.0 + 8.0;
                paint_brush(&mut state, 0xFFD8E8F0, 15.0, &[(x, y)]);
            }
        }
    }
    // Accents colorés pour saturer/estomper.
    paint_brush(&mut state, 0xFFB02030, 12.0, &[(40.0, 40.0)]);
    paint_brush(&mut state, 0xFF20A040, 12.0, &[(48.0, 24.0)]);
    state
}

fn retouch_gesture(state: &mut SessionState, tool: &str) {
    apply(state, SessionCommand::SelectTool(tool.to_string()));
    stroke_points(
        state,
        &[
            (16.0, 16.0),
            (24.0, 24.0),
            (32.0, 32.0),
            (40.0, 40.0),
            (48.0, 48.0),
        ],
    );
}

#[test]
fn chaque_outil_modifie_les_pixels_et_cree_une_entree_annulable() {
    for (tool, label, icon) in RETOUCH_TOOLS {
        let mut state = patterned_state();
        let baseline = frame_pixels(&state);
        let history_before = state.snapshot().history.len();

        retouch_gesture(&mut state, tool);

        let snapshot = state.snapshot();
        assert_eq!(
            snapshot.history.len(),
            history_before + 1,
            "{tool} doit créer une seule entrée d'historique"
        );
        let entry = snapshot.history.last().expect("entrée d'historique");
        assert_eq!(entry.label, label, "libellé {tool}");
        assert_eq!(entry.icon, icon, "icône {tool}");

        let after = frame_pixels(&state);
        assert_ne!(after, baseline, "{tool} doit modifier des pixels");

        apply(&mut state, SessionCommand::Undo);
        assert_eq!(
            frame_pixels(&state),
            baseline,
            "{tool} : annuler doit restaurer le calque de base"
        );
        apply(&mut state, SessionCommand::Redo);
        assert_eq!(
            frame_pixels(&state),
            after,
            "{tool} : rétablir doit restaurer le geste"
        );
    }
}

#[test]
fn annuler_un_geste_de_retouche_ne_laisse_aucune_trace() {
    let mut state = patterned_state();
    let baseline = frame_pixels(&state);
    let history_before = state.snapshot().history.len();

    for (tool, _, _) in RETOUCH_TOOLS {
        apply(&mut state, SessionCommand::SelectTool(tool.to_string()));

        // Annulation après le seul début du geste.
        apply(
            &mut state,
            SessionCommand::BeginStroke {
                x: 16.0,
                y: 16.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            },
        );
        apply(&mut state, SessionCommand::CancelStroke);
        assert_eq!(state.snapshot().history.len(), history_before, "{tool}");
        assert_eq!(frame_pixels(&state), baseline, "{tool}");

        // Annulation après déplacements.
        apply(
            &mut state,
            SessionCommand::BeginStroke {
                x: 16.0,
                y: 16.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            },
        );
        apply(
            &mut state,
            SessionCommand::UpdateStroke {
                x: 32.0,
                y: 32.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            },
        );
        apply(
            &mut state,
            SessionCommand::UpdateStroke {
                x: 48.0,
                y: 48.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            },
        );
        apply(&mut state, SessionCommand::CancelStroke);
        assert_eq!(state.snapshot().history.len(), history_before, "{tool}");
        assert_eq!(frame_pixels(&state), baseline, "{tool}");
    }
}

#[test]
fn calque_verrouille_masque_ou_non_raster_est_sans_effet() {
    // Calque raster cible : verrouillé puis masqué.
    for (tool, _, _) in RETOUCH_TOOLS {
        let mut state = new_state(64, 64);
        let layer_id = state.snapshot().selected_layer.expect("calque");
        paint_brush(&mut state, 0xFF7A5A3C, 12.0, &[(20.0, 20.0)]);
        let baseline = frame_pixels(&state);
        let history_before = state.snapshot().history.len();

        apply(
            &mut state,
            SessionCommand::ToggleLayerLock(layer_id.clone()),
        );
        retouch_gesture(&mut state, tool);
        assert_eq!(
            state.snapshot().history.len(),
            history_before,
            "{tool} sur calque verrouillé"
        );
        assert_eq!(frame_pixels(&state), baseline, "{tool} verrouillé");

        apply(
            &mut state,
            SessionCommand::ToggleLayerLock(layer_id.clone()),
        );
        apply(&mut state, SessionCommand::ToggleLayerVisibility(layer_id));
        let masked_baseline = frame_pixels(&state);
        let history_masked = state.snapshot().history.len();
        retouch_gesture(&mut state, tool);
        assert_eq!(
            state.snapshot().history.len(),
            history_masked,
            "{tool} sur calque masqué"
        );
        assert_eq!(frame_pixels(&state), masked_baseline, "{tool} masqué");
    }

    // Calque non raster (texte de la graine M1) : aucun effet.
    let mut seeded = SessionState::seeded();
    apply(
        &mut seeded,
        SessionCommand::SelectLayer("l-title".to_string()),
    );
    let history_before = seeded.snapshot().history.len();
    let revision_before = seeded.snapshot().render_revision;
    for (tool, _, _) in RETOUCH_TOOLS {
        apply(&mut seeded, SessionCommand::SelectTool(tool.to_string()));
        stroke_points(&mut seeded, &[(16.0, 16.0), (32.0, 32.0)]);
    }
    assert_eq!(seeded.snapshot().history.len(), history_before);
    assert_eq!(seeded.snapshot().render_revision, revision_before);
}

#[test]
fn commit_en_lot_via_l_acteur_coalesce_en_une_entree() {
    let mut state = patterned_state();
    apply(&mut state, SessionCommand::SelectTool("warp".to_string()));
    let baseline = frame_pixels(&state);
    let history_before = state.snapshot().history.len();

    let actor = SessionActor::spawn_with_state(state, |_| {}).expect("acteur");
    let before = actor.render_document().expect("rendu initial").pixels;
    assert_eq!(before, baseline);

    actor
        .dispatch_batch([
            SessionCommand::BeginStroke {
                x: 16.0,
                y: 16.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            },
            SessionCommand::UpdateStroke {
                x: 28.0,
                y: 28.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            },
            SessionCommand::UpdateStroke {
                x: 44.0,
                y: 44.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            },
            SessionCommand::EndStroke,
        ])
        .expect("lot de trait");

    let snapshot = actor.snapshot();
    assert_eq!(snapshot.history.len(), history_before + 1);
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Déformation"
    );
    let after = actor.render_document().expect("rendu final").pixels;
    assert_ne!(after, baseline);
}
