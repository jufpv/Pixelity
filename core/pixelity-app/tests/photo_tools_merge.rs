//! Outils photo fusionnés à modes : variantes de retouche, clonage unifié et
//! sélection par couleur avec adoucissement de plage.

use std::sync::Arc;

use pixelity_app::{SessionCommand, SessionState};
use pixelity_core::{compose_document, Affine, NewDocumentSpec, Rgba8, TileGrid};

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
            name: "Fusion".to_string(),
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

fn patterned_state() -> SessionState {
    let mut state = new_state(64, 64);
    paint_brush(&mut state, 0xFF7A5A3C, 500.0, &[(32.0, 32.0)]);
    for row in 0..4 {
        for column in 0..4 {
            if (row + column) % 2 == 0 {
                let x = column as f32 * 16.0 + 8.0;
                let y = row as f32 * 16.0 + 8.0;
                paint_brush(&mut state, 0xFFD8E8F0, 15.0, &[(x, y)]);
            }
        }
    }
    paint_brush(&mut state, 0xFFB02030, 12.0, &[(40.0, 40.0)]);
    paint_brush(&mut state, 0xFF20A040, 12.0, &[(48.0, 24.0)]);
    state
}

fn configure_retouch(state: &mut SessionState, tool: &str, mode: &str) {
    apply(state, SessionCommand::SelectTool(tool.to_string()));
    set_choice(state, &format!("tool:{tool}"), "mode", mode);
    set_number(state, &format!("tool:{tool}"), "size", 50.0);
    set_number(state, &format!("tool:{tool}"), "hardness", 1.0);
    set_number(state, &format!("tool:{tool}"), "spacing", 0.1);
    set_number(state, &format!("tool:{tool}"), "smoothing", 0.0);
    set_number(state, &format!("tool:{tool}"), "pressure", 0.0);
}

#[test]
fn outils_fusionnes_resolvent_la_variante_et_l_historique() {
    let cases = [
        ("patch", "Clonage", "Clonage"),
        ("patch", "Objet", "Réparation"),
        ("patch", "Réparation", "Réparation"),
        ("patch", "Correcteur", "Réparation"),
        ("draw", "Estompe", "Estompe"),
        ("draw", "Netteté", "Netteté"),
        ("draw", "Adoucir", "Adoucir"),
        ("draw", "Saturer", "Saturer"),
        ("draw", "Clonage", "Clonage"),
        ("draw", "Réparation", "Réparation"),
        ("draw", "Exposition", "Exposition"),
        ("detailBrush", "Netteté", "Netteté"),
        ("detailBrush", "Adoucir", "Adoucir"),
        ("detailBrush", "Saturer", "Saturer"),
    ];
    for (tool, mode, expected_label) in cases {
        let mut state = patterned_state();
        let baseline = frame_pixels(&state);
        configure_retouch(&mut state, tool, mode);
        stroke_points(
            &mut state,
            &[
                (16.0, 16.0),
                (24.0, 24.0),
                (32.0, 32.0),
                (40.0, 40.0),
                (48.0, 48.0),
            ],
        );

        let snapshot = state.snapshot();
        assert_eq!(
            snapshot.history.last().expect("entrée").label,
            format!("{expected_label} — Calque 1"),
            "{tool}/{mode}"
        );
        let after = frame_pixels(&state);
        assert_ne!(after, baseline, "{tool}/{mode} doit modifier des pixels");
        apply(&mut state, SessionCommand::Undo);
        assert_eq!(frame_pixels(&state), baseline, "{tool}/{mode} : annulation");
    }
}

#[test]
fn patch_clonage_lit_la_source_et_les_controles_de_l_outil_fusionne() {
    let mut state = new_state(32, 32);
    paint_brush(&mut state, 0xFF202020, 500.0, &[(16.0, 16.0)]);
    paint_brush(&mut state, 0xFFE03020, 10.0, &[(8.5, 8.5)]);
    let source = pixel_at(&state, 8, 8);
    let background = pixel_at(&state, 20, 20);
    assert_ne!(source, background);

    configure_retouch(&mut state, "patch", "Clonage");
    set_number(&mut state, "tool:patch", "aligned", 1.0);
    set_number(&mut state, "tool:patch", "sourceX", 8.5);
    set_number(&mut state, "tool:patch", "sourceY", 8.5);
    stroke_points(&mut state, &[(20.5, 20.5)]);

    assert_eq!(pixel_at(&state, 20, 20), source);
    assert_eq!(
        state.snapshot().history.last().expect("entrée").label,
        "Clonage — Calque 1"
    );
}

#[test]
fn selection_couleur_fusionnee_respecte_l_adoucissement_de_plage() {
    let mut state = new_state(4, 1);
    let tiles = TileGrid::from_fn(4, 1, |x, _| {
        let v = (x as u8) * 10;
        Rgba8::new(v, 0, 0, 255)
    });
    apply(
        &mut state,
        SessionCommand::AddRasterLayer {
            name: "Plage".to_string(),
            tiles: Arc::new(tiles),
            transform: Affine::IDENTITY,
        },
    );

    set_number(&mut state, "tool:wand", "smoothness", 20.0);
    apply(
        &mut state,
        SessionCommand::MagicWand {
            x: 0,
            y: 0,
            tolerance: 0.0,
            contiguous: false,
            sample_all: false,
            feather: 0.0,
            mode: "Nouveau".to_string(),
        },
    );
    let smooth = state.snapshot().selection.expect("sélection douce");
    assert!(
        smooth.coverage > 0.5,
        "l'adoucissement doit produire des couvertures partielles : {}",
        smooth.coverage
    );

    set_number(&mut state, "tool:wand", "smoothness", 0.0);
    apply(
        &mut state,
        SessionCommand::MagicWand {
            x: 0,
            y: 0,
            tolerance: 0.0,
            contiguous: false,
            sample_all: false,
            feather: 0.0,
            mode: "Nouveau".to_string(),
        },
    );
    let hard = state.snapshot().selection.expect("sélection dure");
    assert!((hard.coverage - 0.25).abs() < 0.01, "{}", hard.coverage);
    assert!(smooth.coverage > hard.coverage + 0.3);
}
