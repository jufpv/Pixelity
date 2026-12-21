//! Outils de retouche M8 (clone, réparation, estompe, éclaircir, assombrir,
//! netteté, adoucir, saturer, déformation) via la session et l'acteur.

use pixelity_app::{SessionActor, SessionCommand, SessionState};
use pixelity_core::{compose_document, NewDocumentSpec};

const RETOUCH_CASES: [(&str, Option<&str>, &str, &str); 10] = [
    ("patch", Some("Clonage"), "Clonage", "content_copy"),
    ("patch", Some("Réparation"), "Réparation", "healing"),
    ("draw", Some("Estompe"), "Estompe", "blur_on"),
    ("draw", Some("Netteté"), "Netteté", "details"),
    ("draw", Some("Adoucir"), "Adoucir", "blur_circular"),
    ("draw", Some("Exposition"), "Exposition", "exposure"),
    ("draw", Some("Saturer"), "Saturer", "palette"),
    ("draw", Some("Clonage"), "Clonage", "content_copy"),
    ("draw", Some("Réparation"), "Réparation", "healing"),
    ("warp", None, "Déformation", "waves"),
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

fn pixel_at(state: &SessionState, x: usize, y: usize) -> [u8; 4] {
    let frame = compose_document(&state.document_model());
    let width = frame.width as usize;
    let offset = (y * width + x) * 4;
    [
        frame.pixels[offset],
        frame.pixels[offset + 1],
        frame.pixels[offset + 2],
        frame.pixels[offset + 3],
    ]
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
    apply(state, SessionCommand::SelectTool("draw".to_string()));
    set_number(state, "tool:draw", "color", color as f64);
    set_number(state, "tool:draw", "size", size);
    set_number(state, "tool:draw", "hardness", 1.0);
    set_number(state, "tool:draw", "opacity", 1.0);
    set_number(state, "tool:draw", "flow", 1.0);
    set_number(state, "tool:draw", "smoothing", 0.0);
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

fn select_retouch(state: &mut SessionState, tool: &str, mode: Option<&str>) {
    apply(state, SessionCommand::SelectTool(tool.to_string()));
    if let Some(mode) = mode {
        set_choice(state, &format!("tool:{tool}"), "mode", mode);
    }
    if tool == "draw" {
        set_number(state, "tool:draw", "size", 40.0);
    }
}

fn retouch_gesture(state: &mut SessionState, tool: &str, mode: Option<&str>) {
    select_retouch(state, tool, mode);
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
    for (tool, mode, label, icon) in RETOUCH_CASES {
        let mut state = patterned_state();
        let baseline = frame_pixels(&state);
        let history_before = state.snapshot().history.len();

        retouch_gesture(&mut state, tool, mode);

        let snapshot = state.snapshot();
        assert_eq!(
            snapshot.history.len(),
            history_before + 1,
            "{tool}/{mode:?} doit créer une seule entrée d'historique"
        );
        let entry = snapshot.history.last().expect("entrée d'historique");
        assert_eq!(
            entry.label,
            format!("{label} — Calque 1"),
            "libellé {tool}/{mode:?}"
        );
        assert_eq!(entry.icon, icon, "icône {tool}/{mode:?}");

        let after = frame_pixels(&state);
        assert_ne!(after, baseline, "{tool}/{mode:?} doit modifier des pixels");

        apply(&mut state, SessionCommand::Undo);
        assert_eq!(
            frame_pixels(&state),
            baseline,
            "{tool}/{mode:?} : annuler doit restaurer le calque de base"
        );
        apply(&mut state, SessionCommand::Redo);
        assert_eq!(
            frame_pixels(&state),
            after,
            "{tool}/{mode:?} : rétablir doit restaurer le geste"
        );
    }
}

#[test]
fn annuler_un_geste_de_retouche_ne_laisse_aucune_trace() {
    let mut state = patterned_state();
    let baseline = frame_pixels(&state);
    let history_before = state.snapshot().history.len();

    for (tool, mode, _, _) in RETOUCH_CASES {
        select_retouch(&mut state, tool, mode);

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
        assert_eq!(
            state.snapshot().history.len(),
            history_before,
            "{tool}/{mode:?}"
        );
        assert_eq!(frame_pixels(&state), baseline, "{tool}/{mode:?}");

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
        assert_eq!(
            state.snapshot().history.len(),
            history_before,
            "{tool}/{mode:?}"
        );
        assert_eq!(frame_pixels(&state), baseline, "{tool}/{mode:?}");
    }
}

#[test]
fn calque_verrouille_masque_ou_non_raster_est_sans_effet() {
    // Calque raster cible : verrouillé puis masqué.
    for (tool, mode, _, _) in RETOUCH_CASES {
        let mut state = new_state(64, 64);
        let layer_id = state.snapshot().selected_layer.expect("calque");
        paint_brush(&mut state, 0xFF7A5A3C, 12.0, &[(20.0, 20.0)]);
        let baseline = frame_pixels(&state);
        let history_before = state.snapshot().history.len();

        apply(
            &mut state,
            SessionCommand::ToggleLayerLock(layer_id.clone()),
        );
        retouch_gesture(&mut state, tool, mode);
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
        retouch_gesture(&mut state, tool, mode);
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
    for (tool, mode, _, _) in RETOUCH_CASES {
        select_retouch(&mut seeded, tool, mode);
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
        "Déformation — Calque 1"
    );
    let after = actor.render_document().expect("rendu final").pixels;
    assert_ne!(after, baseline);
}

fn set_clone_controls(state: &mut SessionState, size: f64) {
    apply(state, SessionCommand::SelectTool("patch".to_string()));
    set_choice(state, "tool:patch", "mode", "Clonage");
    set_number(state, "tool:patch", "size", size);
    set_number(state, "tool:patch", "hardness", 1.0);
    set_number(state, "tool:patch", "spacing", 0.1);
    set_number(state, "tool:patch", "smoothing", 0.0);
    set_number(state, "tool:patch", "pressure", 0.0);
}

#[test]
fn source_clone_utilisateur_et_persistance_aligned_dans_la_session() {
    let mut state = new_state(64, 64);
    // Fond sombre uniforme, puis deux sources et une destination bien distinctes.
    paint_brush(&mut state, 0xFF202020, 500.0, &[(32.0, 32.0)]);
    paint_brush(&mut state, 0xFFE03020, 10.0, &[(10.5, 10.5)]);
    paint_brush(&mut state, 0xFF20D040, 10.0, &[(15.5, 15.5)]);
    let source_red = pixel_at(&state, 10, 10);
    let source_green = pixel_at(&state, 15, 15);
    let background = pixel_at(&state, 40, 40);
    assert_ne!(source_red, background);
    assert_ne!(source_green, source_red);

    set_clone_controls(&mut state, 6.0);
    set_number(&mut state, "tool:patch", "aligned", 1.0);
    set_number(&mut state, "tool:patch", "sourceX", 10.5);
    set_number(&mut state, "tool:patch", "sourceY", 10.5);

    // Premier geste : destination (40,40) → source explicite (10,10).
    stroke_points(&mut state, &[(40.5, 40.5)]);
    assert_eq!(pixel_at(&state, 40, 40), source_red);
    assert_eq!(
        state.snapshot().history.last().expect("entrée").label,
        "Clonage — Calque 1"
    );

    // Second geste aligné : le décalage (-30,-30) est conservé, la source
    // n'est pas ré-ancrée sur la nouvelle destination (45,45) → (15,15).
    stroke_points(&mut state, &[(45.5, 45.5)]);
    assert_eq!(pixel_at(&state, 45, 45), source_green);
    assert_ne!(pixel_at(&state, 45, 45), source_red);

    // aligned = 0 : ré-ancrage sur la nouvelle destination (35,35) → (10,10).
    set_number(&mut state, "tool:patch", "aligned", 0.0);
    stroke_points(&mut state, &[(35.5, 35.5)]);
    assert_eq!(pixel_at(&state, 35, 35), source_red);

    // Redéfinir la source ré-ancre aussi le premier geste aligné.
    set_number(&mut state, "tool:patch", "aligned", 1.0);
    set_number(&mut state, "tool:patch", "sourceX", 15.5);
    set_number(&mut state, "tool:patch", "sourceY", 15.5);
    stroke_points(&mut state, &[(25.5, 25.5)]);
    assert_eq!(pixel_at(&state, 25, 25), source_green);
}

#[test]
fn sample_all_clone_et_reparation_lisent_le_composite_et_ecrivent_le_calque_actif() {
    // --- Clone sampleAll ---
    let mut state = new_state(64, 64);
    let bottom = state.snapshot().selected_layer.expect("calque bas");
    paint_brush(&mut state, 0xFF3050A0, 500.0, &[(32.0, 32.0)]);
    paint_brush(&mut state, 0xFF20D040, 10.0, &[(10.5, 10.5)]);
    let bottom_spot = pixel_at(&state, 10, 10);

    apply(
        &mut state,
        SessionCommand::AddLayer {
            kind: pixelity_core::LayerKind::Raster,
            name: "Dessus".to_string(),
        },
    );
    let top = state.snapshot().selected_layer.expect("calque haut");
    paint_brush(&mut state, 0xFFE0C030, 10.0, &[(10.5, 10.5)]);
    let top_spot = pixel_at(&state, 10, 10);
    assert_ne!(top_spot, bottom_spot);

    apply(&mut state, SessionCommand::SelectLayer(bottom.clone()));
    set_clone_controls(&mut state, 6.0);
    set_number(&mut state, "tool:patch", "aligned", 1.0);
    set_number(&mut state, "tool:patch", "sourceX", 10.5);
    set_number(&mut state, "tool:patch", "sourceY", 10.5);

    // sampleAll = 1 : la source est le composite visible (jaune du calque haut).
    set_number(&mut state, "tool:patch", "sampleAll", 1.0);
    stroke_points(&mut state, &[(40.5, 40.5)]);
    assert_eq!(pixel_at(&state, 40, 40), top_spot);

    // Le calque haut n'a pas été modifié en (40,40) : cacher le bas laisse
    // cette zone transparente.
    apply(
        &mut state,
        SessionCommand::ToggleLayerVisibility(bottom.clone()),
    );
    assert_eq!(
        pixel_at(&state, 40, 40)[3],
        0,
        "le calque haut reste intact"
    );
    apply(
        &mut state,
        SessionCommand::ToggleLayerVisibility(bottom.clone()),
    );
    // Le calque actif bas a bien reçu la copie : cacher le haut la révèle.
    apply(
        &mut state,
        SessionCommand::ToggleLayerVisibility(top.clone()),
    );
    assert_eq!(pixel_at(&state, 40, 40), top_spot);
    apply(
        &mut state,
        SessionCommand::ToggleLayerVisibility(top.clone()),
    );

    // sampleAll = 0 : même source explicite, mais lecture du calque actif seul.
    set_number(&mut state, "tool:patch", "aligned", 0.0);
    set_number(&mut state, "tool:patch", "sampleAll", 0.0);
    stroke_points(&mut state, &[(50.5, 50.5)]);
    apply(
        &mut state,
        SessionCommand::ToggleLayerVisibility(top.clone()),
    );
    assert_eq!(pixel_at(&state, 50, 50), bottom_spot);

    // --- Réparation sampleAll ---
    let repair_state = |sample_all: f64| -> ([u8; 4], String) {
        let mut state = new_state(64, 64);
        let bottom = state.snapshot().selected_layer.expect("calque bas");
        paint_brush(&mut state, 0xFF806040, 500.0, &[(32.0, 32.0)]);
        paint_brush(&mut state, 0xFFE02020, 12.0, &[(32.5, 32.5)]);
        apply(
            &mut state,
            SessionCommand::AddLayer {
                kind: pixelity_core::LayerKind::Raster,
                name: "Dessus".to_string(),
            },
        );
        let top = state.snapshot().selected_layer.expect("calque haut");
        paint_brush(&mut state, 0xFF2040E0, 500.0, &[(32.0, 32.0)]);
        apply(&mut state, SessionCommand::SelectLayer(bottom));
        select_retouch(&mut state, "patch", Some("Réparation"));
        set_number(&mut state, "tool:patch", "size", 16.0);
        set_number(&mut state, "tool:patch", "hardness", 1.0);
        set_number(&mut state, "tool:patch", "spacing", 0.1);
        set_number(&mut state, "tool:patch", "smoothing", 0.0);
        set_number(&mut state, "tool:patch", "sampleAll", sample_all);
        stroke_points(&mut state, &[(32.5, 32.5)]);
        let label = state
            .snapshot()
            .history
            .last()
            .expect("entrée réparation")
            .label
            .clone();
        apply(&mut state, SessionCommand::ToggleLayerVisibility(top));
        (pixel_at(&state, 32, 32), label)
    };

    let (local_center, local_label) = repair_state(0.0);
    assert_eq!(local_label, "Réparation — Calque 1");
    assert!(
        local_center[0] > local_center[2],
        "sans sampleAll la réparation lit le calque actif (brun) : {local_center:?}"
    );
    assert!(
        local_center[0] < 200,
        "l'objet rouge doit avoir disparu : {local_center:?}"
    );
    let (composite_center, composite_label) = repair_state(1.0);
    assert_eq!(composite_label, "Réparation — Calque 1");
    assert!(
        composite_center[2] > composite_center[0],
        "avec sampleAll la réparation lit le composite (bleu) : {composite_center:?}"
    );
}

#[test]
fn modes_reparation_transmis_par_la_session() {
    // Dégradé horizontal par bandes, avec un petit objet coloré au centre.
    let mut base = new_state(64, 64);
    for band in 0..16u32 {
        let value = 70 + (band * 110) / 15;
        let color = 0xFF00_0000 | (value << 16) | (value << 8) | value;
        let points: Vec<(f32, f32)> = (0..17)
            .map(|i| (band as f32 * 4.0 + 2.0, i as f32 * 4.0))
            .collect();
        paint_brush(&mut base, color, 4.0, &points);
    }
    paint_brush(&mut base, 0xFFF00A0A, 14.0, &[(32.5, 32.5)]);

    let run = |mode: &str| -> Vec<u8> {
        let mut state = base.clone();
        select_retouch(&mut state, "patch", Some(mode));
        set_number(&mut state, "tool:patch", "size", 20.0);
        set_number(&mut state, "tool:patch", "hardness", 1.0);
        set_number(&mut state, "tool:patch", "spacing", 0.1);
        set_number(&mut state, "tool:patch", "smoothing", 0.0);
        set_number(&mut state, "tool:patch", "sampleAll", 0.0);
        stroke_points(&mut state, &[(32.5, 32.5)]);
        assert_eq!(
            state.snapshot().history.last().expect("entrée").label,
            "Réparation — Calque 1"
        );
        frame_pixels(&state)
    };

    let standard = run("Réparation");
    let object = run("Objet");
    let heal = run("Correcteur");
    let baseline = frame_pixels(&base);
    assert_ne!(standard, baseline);
    assert_ne!(object, baseline);
    assert_ne!(heal, baseline);
    assert!(
        object != standard || heal != standard,
        "les modes de réparation doivent être transmis depuis session.rs"
    );
}
