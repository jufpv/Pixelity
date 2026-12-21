//! Outils M4 : sélections, pinceau/gomme transactionnels, recadrage non
//! destructif, transformations de calques, masque depuis sélection.

use std::sync::Arc;

use pixelity_app::{PointF, SessionCommand, SessionState};
use pixelity_core::{compose_document, Affine, LayerKind, NewDocumentSpec, Rect, Rgba8, TileGrid};

fn new_state(width: u32, height: u32) -> SessionState {
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::CreateDocument(NewDocumentSpec {
            name: "M4".to_string(),
            width,
            height,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            background: "Transparent".to_string(),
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

fn pixel(frame: &pixelity_core::Frame, x: u32, y: u32) -> Rgba8 {
    let offset = ((y * frame.width + x) as usize) * 4;
    Rgba8::new(
        frame.pixels[offset],
        frame.pixels[offset + 1],
        frame.pixels[offset + 2],
        frame.pixels[offset + 3],
    )
}

fn paint_dab(state: &mut SessionState, x: f32, y: f32) {
    apply(
        state,
        SessionCommand::BeginStroke {
            x,
            y,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    apply(
        state,
        SessionCommand::UpdateStroke {
            x: x + 1.0,
            y,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    apply(state, SessionCommand::EndStroke);
}

fn paint_full(state: &mut SessionState, width: u32, height: u32) {
    set_number(state, "tool:draw", "size", 500.0);
    set_number(state, "tool:draw", "opacity", 1.0);
    set_number(state, "tool:draw", "flow", 1.0);
    set_number(state, "tool:draw", "hardness", 1.0);
    set_number(state, "tool:draw", "smoothing", 0.0);
    apply(
        state,
        SessionCommand::BeginStroke {
            x: width as f32 / 2.0,
            y: height as f32 / 2.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    apply(state, SessionCommand::EndStroke);
}

#[test]
fn selection_rectangle_bornes_et_couverture() {
    let mut state = new_state(128, 64);
    apply(
        &mut state,
        SessionCommand::SelectRectangle {
            x: 10,
            y: 5,
            width: 40,
            height: 30,
            feather: 0.0,
            mode: "Nouveau".to_string(),
            antialias: true,
        },
    );
    let snapshot = state.snapshot();
    let selection = snapshot.selection.expect("sélection");
    assert_eq!(selection.bounds, Rect::new(10, 5, 40, 30));
    let expected = (40.0 * 30.0) / (128.0 * 64.0);
    assert!((selection.coverage - expected).abs() < 0.002);
    assert!(snapshot.history.last().unwrap().label.contains("Rectangle"));

    // Union, soustraction puis inversion.
    apply(
        &mut state,
        SessionCommand::SelectRectangle {
            x: 60,
            y: 5,
            width: 20,
            height: 30,
            feather: 0.0,
            mode: "Ajouter".to_string(),
            antialias: false,
        },
    );
    assert_eq!(
        state.snapshot().selection.unwrap().bounds,
        Rect::new(10, 5, 70, 30)
    );
    apply(
        &mut state,
        SessionCommand::SelectRectangle {
            x: 10,
            y: 5,
            width: 40,
            height: 30,
            feather: 0.0,
            mode: "Soustraire".to_string(),
            antialias: false,
        },
    );
    assert_eq!(
        state.snapshot().selection.unwrap().bounds,
        Rect::new(60, 5, 20, 30)
    );
    apply(&mut state, SessionCommand::InvertSelection);
    let inverted = state.snapshot().selection.expect("inversion");
    assert_eq!(inverted.bounds, Rect::new(0, 0, 128, 64));
    let expected = 1.0 - (20.0 * 30.0) / (128.0 * 64.0);
    assert!((inverted.coverage - expected).abs() < 0.002);
    assert!(inverted.coverage > 0.9);

    apply(&mut state, SessionCommand::ClearSelection);
    assert!(state.snapshot().selection.is_none());
    // Annulation : la sélection inversée revient.
    apply(&mut state, SessionCommand::Undo);
    assert!(state.snapshot().selection.is_some());
}

#[test]
fn selection_ellipse_lasso_polygone_et_modifications() {
    let mut state = new_state(64, 64);
    apply(
        &mut state,
        SessionCommand::SelectEllipse {
            x: 8,
            y: 8,
            width: 32,
            height: 32,
            feather: 0.0,
            mode: "Nouveau".to_string(),
            antialias: true,
        },
    );
    let summary = state.snapshot().selection.expect("ellipse");
    assert!(summary.bounds.x >= 8 && summary.bounds.right() <= 40);
    assert!(summary.coverage > 0.15 && summary.coverage < 0.25);

    apply(&mut state, SessionCommand::GrowSelection { radius: 2 });
    let grown = state.snapshot().selection.unwrap();
    assert!(grown.coverage > summary.coverage);
    apply(&mut state, SessionCommand::ShrinkSelection { radius: 2 });
    let shrunk = state.snapshot().selection.unwrap();
    assert!((shrunk.coverage - summary.coverage).abs() < 0.01);
    apply(&mut state, SessionCommand::FeatherSelection { radius: 4.0 });
    assert!(state.snapshot().selection.is_some());

    apply(&mut state, SessionCommand::ClearSelection);
    let lasso = vec![
        PointF::new(4.0, 4.0),
        PointF::new(60.0, 4.0),
        PointF::new(60.0, 60.0),
        PointF::new(4.0, 60.0),
    ];
    apply(
        &mut state,
        SessionCommand::SelectLasso {
            points: lasso,
            smooth: 0.0,
            feather: 0.0,
            mode: "Nouveau".to_string(),
            antialias: true,
        },
    );
    assert!(state.snapshot().selection.unwrap().coverage > 0.7);

    let triangle = vec![
        PointF::new(0.0, 0.0),
        PointF::new(64.0, 0.0),
        PointF::new(0.0, 64.0),
    ];
    apply(
        &mut state,
        SessionCommand::SelectPolygon {
            points: triangle,
            feather: 0.0,
            mode: "Nouveau".to_string(),
            antialias: false,
        },
    );
    let tri = state.snapshot().selection.unwrap();
    assert!(tri.coverage > 0.45 && tri.coverage < 0.55);
}

#[test]
fn baguette_magique_et_plage_de_couleurs() {
    let mut state = new_state(64, 64);
    // Peinture d'un aplat rouge opaque sur tout le calque.
    set_number(&mut state, "tool:draw", "color", 0xFFFF0000u32 as f64);
    paint_full(&mut state, 64, 64);
    set_number(&mut state, "tool:draw", "color", 0xFF00FF00u32 as f64);
    set_number(&mut state, "tool:draw", "size", 12.0);
    paint_dab(&mut state, 32.0, 32.0);

    apply(
        &mut state,
        SessionCommand::MagicWand {
            x: 2,
            y: 2,
            tolerance: 10.0,
            contiguous: true,
            sample_all: false,
            feather: 0.0,
            mode: "Nouveau".to_string(),
        },
    );
    let wand = state.snapshot().selection.expect("baguette");
    assert!(wand.coverage > 0.8);

    // Plage non contiguë sur le même calque.
    apply(
        &mut state,
        SessionCommand::ColorRangeSelect {
            x: 32,
            y: 32,
            range: 10.0,
            smoothness: 10.0,
            sample_all: false,
            mode: "Nouveau".to_string(),
        },
    );
    let range = state.snapshot().selection.expect("plage");
    assert!(range.coverage > 0.01 && range.coverage < 0.3);
}

#[test]
fn selection_couleur_interactive_apercu_puis_validation_et_annulation() {
    let mut state = new_state(64, 64);
    set_number(&mut state, "tool:draw", "color", 0xFFFF0000u32 as f64);
    paint_full(&mut state, 64, 64);
    set_number(&mut state, "tool:draw", "color", 0xFF00FF00u32 as f64);
    set_number(&mut state, "tool:draw", "size", 12.0);
    paint_dab(&mut state, 32.0, 32.0);
    let history_before = state.snapshot().history.len();

    apply(
        &mut state,
        SessionCommand::BeginColorSelection {
            x: 2,
            y: 2,
            tolerance: 0.0,
            mode: "Nouveau".to_string(),
        },
    );
    let preview_small = state.snapshot().selection.expect("aperçu initial");
    assert_eq!(state.snapshot().history.len(), history_before);

    apply(
        &mut state,
        SessionCommand::UpdateColorSelection { tolerance: 100.0 },
    );
    let preview_large = state.snapshot().selection.expect("aperçu élargi");
    assert!(
        preview_large.coverage > preview_small.coverage,
        "la tolérance pilotée par le glissement doit élargir l'aperçu"
    );
    assert_eq!(
        state.snapshot().history.len(),
        history_before,
        "aucune entrée d'historique pendant l'aperçu"
    );

    apply(
        &mut state,
        SessionCommand::EndColorSelection { tolerance: 100.0 },
    );
    let final_selection = state.snapshot().selection.expect("sélection validée");
    assert!((final_selection.coverage - preview_large.coverage).abs() < 0.002);
    assert_eq!(state.snapshot().history.len(), history_before + 1);
    let entry = state.snapshot().history.last().expect("entrée").clone();
    assert_eq!(entry.label, "Sélection — Baguette magique");
    assert_eq!(entry.icon, "auto_fix_high");

    // Annulation : restaure exactement la sélection de base et l'historique.
    apply(
        &mut state,
        SessionCommand::SelectRectangle {
            x: 4,
            y: 4,
            width: 12,
            height: 10,
            feather: 0.0,
            mode: "Nouveau".to_string(),
            antialias: false,
        },
    );
    let base = state.snapshot().selection.expect("base");
    let before_cancel_history = state.snapshot().history.len();
    apply(
        &mut state,
        SessionCommand::BeginColorSelection {
            x: 32,
            y: 32,
            tolerance: 20.0,
            mode: "Nouveau".to_string(),
        },
    );
    apply(
        &mut state,
        SessionCommand::UpdateColorSelection { tolerance: 80.0 },
    );
    apply(&mut state, SessionCommand::CancelColorSelection);
    let restored = state.snapshot().selection.expect("base restaurée");
    assert_eq!(restored.bounds.x, base.bounds.x);
    assert_eq!(restored.bounds.y, base.bounds.y);
    assert_eq!(restored.bounds.width, base.bounds.width);
    assert_eq!(restored.bounds.height, base.bounds.height);
    assert!((restored.coverage - base.coverage).abs() < 0.002);
    assert_eq!(state.snapshot().history.len(), before_cancel_history);
}

#[test]
fn trait_annule_restaure_contenu_et_branche_future() {
    let mut state = new_state(64, 64);
    set_number(&mut state, "tool:draw", "color", 0xFFFF0000u32 as f64);
    paint_full(&mut state, 64, 64);
    // Annule le premier trait : une branche future (rouge) existe.
    apply(&mut state, SessionCommand::Undo);
    let before = state.snapshot();
    assert_eq!(before.history.len(), 2);
    assert_eq!(before.history_index, 0);
    assert!(before.can_redo);

    set_number(&mut state, "tool:draw", "size", 10.0);
    set_number(&mut state, "tool:draw", "hardness", 1.0);
    set_number(&mut state, "tool:draw", "opacity", 1.0);
    set_number(&mut state, "tool:draw", "flow", 1.0);
    set_number(&mut state, "tool:draw", "smoothing", 0.0);
    set_number(&mut state, "tool:draw", "color", 0xFF00FF00u32 as f64);
    apply(
        &mut state,
        SessionCommand::BeginStroke {
            x: 10.0,
            y: 10.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    apply(
        &mut state,
        SessionCommand::UpdateStroke {
            x: 40.0,
            y: 10.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    apply(&mut state, SessionCommand::CancelStroke);

    let cancelled = state.snapshot();
    assert_eq!(cancelled.history.len(), before.history.len());
    assert_eq!(cancelled.history_index, before.history_index);
    assert!(cancelled.can_redo);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 20, 10), Rgba8::TRANSPARENT);
    // La branche future est intacte : rétablir restaure le premier trait rouge.
    apply(&mut state, SessionCommand::Redo);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 55, 55), Rgba8::rgb(255, 0, 0));
}

#[test]
fn peinture_ignore_calque_non_raster_verrouille_ou_invisible() {
    let mut state = new_state(64, 64);
    let raster = state.snapshot().layers[0].id.clone();
    set_number(&mut state, "tool:draw", "size", 20.0);
    set_number(&mut state, "tool:draw", "opacity", 1.0);
    set_number(&mut state, "tool:draw", "flow", 1.0);
    set_number(&mut state, "tool:draw", "hardness", 1.0);
    set_number(&mut state, "tool:draw", "smoothing", 0.0);

    // Calque actif non raster : aucun pixel ni entrée d'historique.
    apply(
        &mut state,
        SessionCommand::AddLayer {
            kind: LayerKind::Text,
            name: "Texte".to_string(),
        },
    );
    let history_before = state.snapshot().history.len();
    paint_dab(&mut state, 20.0, 20.0);
    assert_eq!(state.snapshot().history.len(), history_before);

    // Verrouillé puis invisible : la peinture est ignorée.
    apply(&mut state, SessionCommand::SelectLayer(raster.clone()));
    apply(&mut state, SessionCommand::ToggleLayerLock(raster.clone()));
    paint_dab(&mut state, 20.0, 20.0);
    assert_eq!(state.snapshot().history.len(), history_before);
    apply(&mut state, SessionCommand::ToggleLayerLock(raster.clone()));
    apply(&mut state, SessionCommand::ToggleLayerVisibility(raster));
    let history_visible = state.snapshot().history.len();
    paint_dab(&mut state, 20.0, 20.0);
    assert_eq!(state.snapshot().history.len(), history_visible);
    assert_eq!(
        state.snapshot().history.last().unwrap().label,
        "Masquer — Calque 1"
    );
    assert!(state.document_model().source_bytes() == 0);
}

#[test]
fn masquer_le_fond_selectionne_bascule_sur_le_calque_peignable() {
    use pixelity_core::{compose_document, RecentDocument};

    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::OpenRecent(RecentDocument::new("Mockup", "667 × 737 px", "lundi", 11)),
    );
    let background = state.snapshot().layers[1].id.clone();
    apply(&mut state, SessionCommand::SelectLayer(background.clone()));
    apply(
        &mut state,
        SessionCommand::ToggleLayerVisibility(background.clone()),
    );
    assert_eq!(
        state.snapshot().selected_layer.as_deref(),
        Some(state.snapshot().layers[0].id.as_str()),
        "le calque caché ne doit pas rester la cible de peinture"
    );
    set_number(&mut state, "tool:draw", "color", 0xFFFFFF00u32 as f64);
    set_number(&mut state, "tool:draw", "size", 10.0);
    set_number(&mut state, "tool:draw", "opacity", 1.0);
    set_number(&mut state, "tool:draw", "flow", 1.0);
    set_number(&mut state, "tool:draw", "hardness", 1.0);
    set_number(&mut state, "tool:draw", "smoothing", 0.0);
    paint_dab(&mut state, 20.0, 20.0);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 20, 20), Rgba8::rgb(255, 255, 0));
}

#[test]
fn magie_sur_calque_vide_donne_selection_vide() {
    let mut state = new_state(64, 64);
    apply(
        &mut state,
        SessionCommand::MagicWand {
            x: 10,
            y: 10,
            tolerance: 100.0,
            contiguous: true,
            sample_all: false,
            feather: 0.0,
            mode: "Nouveau".to_string(),
        },
    );
    assert!(state.snapshot().selection.is_none());
}

#[test]
fn transformations_sans_effet_n_ajoutent_pas_d_historique() {
    let mut state = new_state(64, 64);
    let layer_id = state.snapshot().layers[0].id.clone();
    let before = state.snapshot().history.len();
    apply(
        &mut state,
        SessionCommand::TranslateLayer {
            id: layer_id.clone(),
            dx: 0.0,
            dy: 0.0,
        },
    );
    apply(
        &mut state,
        SessionCommand::RotateLayer {
            id: layer_id.clone(),
            degrees: 0.0,
        },
    );
    apply(
        &mut state,
        SessionCommand::SetLayerTransform {
            id: layer_id.clone(),
            transform: Affine::IDENTITY,
        },
    );
    apply(
        &mut state,
        SessionCommand::ResetLayerTransform {
            id: layer_id.clone(),
        },
    );
    assert_eq!(state.snapshot().history.len(), before);
}

#[test]
fn modifications_de_selection_sans_effet_ignorees() {
    let mut state = new_state(64, 64);
    apply(
        &mut state,
        SessionCommand::SelectRectangle {
            x: 0,
            y: 0,
            width: 32,
            height: 32,
            feather: 0.0,
            mode: "Nouveau".to_string(),
            antialias: false,
        },
    );
    let before = state.snapshot().history.len();
    apply(&mut state, SessionCommand::FeatherSelection { radius: 0.0 });
    apply(&mut state, SessionCommand::GrowSelection { radius: 0 });
    apply(&mut state, SessionCommand::ShrinkSelection { radius: 0 });
    assert_eq!(state.snapshot().history.len(), before);
}

#[test]
fn pinceau_geste_unique_et_annulation() {
    let mut state = new_state(64, 64);
    set_number(&mut state, "tool:draw", "color", 0xFF204080u32 as f64);
    set_number(&mut state, "tool:draw", "size", 10.0);
    set_number(&mut state, "tool:draw", "hardness", 1.0);
    set_number(&mut state, "tool:draw", "opacity", 1.0);
    set_number(&mut state, "tool:draw", "flow", 1.0);
    set_number(&mut state, "tool:draw", "smoothing", 0.0);
    set_number(&mut state, "tool:draw", "spacing", 0.1);

    let before_history = state.snapshot().history.len();
    apply(
        &mut state,
        SessionCommand::BeginStroke {
            x: 10.0,
            y: 20.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    for x in [16.0, 24.0, 32.0, 40.0] {
        apply(
            &mut state,
            SessionCommand::UpdateStroke {
                x,
                y: 20.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            },
        );
    }
    apply(&mut state, SessionCommand::EndStroke);

    let snapshot = state.snapshot();
    assert_eq!(snapshot.history.len(), before_history + 1);
    assert_eq!(snapshot.history.last().unwrap().label, "Pinceau");
    assert!(snapshot.document.unwrap().dirty);

    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 10, 20), Rgba8::rgb(0x20, 0x40, 0x80));
    assert_eq!(pixel(&frame, 24, 20), Rgba8::rgb(0x20, 0x40, 0x80));
    assert_eq!(pixel(&frame, 40, 20), Rgba8::rgb(0x20, 0x40, 0x80));
    assert_eq!(pixel(&frame, 60, 60), Rgba8::TRANSPARENT);

    // Un seul pas d'annulation suffit pour tout le trait.
    apply(&mut state, SessionCommand::Undo);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 24, 20), Rgba8::TRANSPARENT);
    let undone = state.snapshot();
    assert_eq!(undone.history_index, before_history as i64 - 1);
    assert!(undone.can_redo);
    apply(&mut state, SessionCommand::Redo);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 24, 20), Rgba8::rgb(0x20, 0x40, 0x80));
}

#[test]
fn gomme_reduit_alpha_et_la_selection_clippe() {
    let mut state = new_state(64, 64);
    set_number(&mut state, "tool:draw", "color", 0xFFFFFFFFu32 as f64);
    paint_full(&mut state, 64, 64);

    // La sélection limite la gomme au quart gauche.
    apply(
        &mut state,
        SessionCommand::SelectRectangle {
            x: 0,
            y: 0,
            width: 32,
            height: 64,
            feather: 0.0,
            mode: "Nouveau".to_string(),
            antialias: false,
        },
    );
    apply(&mut state, SessionCommand::SelectTool("draw".to_string()));
    apply(
        &mut state,
        SessionCommand::SetChoice {
            owner_id: "tool:draw".to_string(),
            control_id: "mode".to_string(),
            value: "Gomme".to_string(),
        },
    );
    set_number(&mut state, "tool:draw", "size", 200.0);
    set_number(&mut state, "tool:draw", "hardness", 1.0);
    set_number(&mut state, "tool:draw", "opacity", 1.0);
    set_number(&mut state, "tool:draw", "flow", 1.0);
    set_number(&mut state, "tool:draw", "smoothing", 0.0);
    apply(
        &mut state,
        SessionCommand::BeginStroke {
            x: 16.0,
            y: 32.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    apply(&mut state, SessionCommand::EndStroke);

    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 4, 32).a, 0);
    assert_eq!(pixel(&frame, 50, 32).a, 255);
    assert_eq!(state.snapshot().history.last().unwrap().label, "Gomme");
}

#[test]
fn selection_convertie_en_masque() {
    let mut state = new_state(64, 64);
    set_number(&mut state, "tool:draw", "color", 0xFFFFFFFFu32 as f64);
    paint_full(&mut state, 64, 64);
    apply(
        &mut state,
        SessionCommand::SelectRectangle {
            x: 0,
            y: 0,
            width: 16,
            height: 64,
            feather: 0.0,
            mode: "Nouveau".to_string(),
            antialias: false,
        },
    );
    let layer_id = state.snapshot().layers[0].id.clone();
    apply(
        &mut state,
        SessionCommand::MaskFromSelection {
            layer_id: layer_id.clone(),
        },
    );
    let snapshot = state.snapshot();
    assert!(snapshot.layers[0].has_mask);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 4, 10).a, 255);
    assert_eq!(pixel(&frame, 40, 10).a, 0);

    // AddMask sur un calque neuf matérialise un masque blanc complet.
    apply(
        &mut state,
        SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Calque".to_string(),
        },
    );
    let new_id = state
        .snapshot()
        .selected_layer
        .clone()
        .expect("nouveau calque");
    assert_ne!(new_id, layer_id);
    apply(&mut state, SessionCommand::AddMask(new_id.clone()));
    let masked = state
        .snapshot()
        .layers
        .into_iter()
        .find(|layer| layer.id == new_id)
        .unwrap();
    assert!(masked.has_mask);
}

#[test]
fn recadrage_non_destructif_et_reversible() {
    let mut state = new_state(128, 96);
    set_number(&mut state, "tool:draw", "color", 0xFFFF0000u32 as f64);
    paint_full(&mut state, 128, 96);
    let full = state.snapshot();
    let revision_before = full.render_revision;
    let full_doc = full.document.unwrap();
    assert_eq!((full_doc.width, full_doc.height), (128, 96));

    apply(
        &mut state,
        SessionCommand::ApplyCrop {
            x: 16.0,
            y: 8.0,
            width: 64,
            height: 48,
            angle_degrees: 0.0,
        },
    );
    let cropped = state.snapshot();
    let doc = cropped.document.unwrap();
    assert_eq!((doc.width, doc.height), (64, 48));
    let crop = cropped.crop.expect("recadrage");
    assert_eq!(
        (crop.x, crop.y, crop.width, crop.height),
        (16.0, 8.0, 64, 48)
    );
    assert!(state.render_revision() > revision_before);
    let frame = compose_document(&state.document_model());
    assert_eq!((frame.width, frame.height), (64, 48));
    assert_eq!(pixel(&frame, 0, 0), Rgba8::rgb(255, 0, 0));
    assert_eq!(pixel(&frame, 63, 47), Rgba8::rgb(255, 0, 0));

    // Annulation : dimensions et canevas source restaurés.
    apply(&mut state, SessionCommand::Undo);
    let restored = state.snapshot();
    assert!(restored.crop.is_none());
    let doc = restored.document.unwrap();
    assert_eq!((doc.width, doc.height), (128, 96));
    let frame = compose_document(&state.document_model());
    assert_eq!((frame.width, frame.height), (128, 96));
    assert_eq!(pixel(&frame, 127, 95), Rgba8::rgb(255, 0, 0));

    // Rétablissement puis effacement explicite du recadrage.
    apply(&mut state, SessionCommand::Redo);
    assert!(state.snapshot().crop.is_some());
    apply(&mut state, SessionCommand::ClearCrop);
    assert!(state.snapshot().crop.is_none());
    assert_eq!(state.snapshot().document.unwrap().width, 128);
}

#[test]
fn redressement_rotation_et_masque_suivent_la_vue() {
    let mut state = new_state(64, 64);
    set_number(&mut state, "tool:draw", "color", 0xFF00FF00u32 as f64);
    paint_full(&mut state, 64, 64);
    apply(
        &mut state,
        SessionCommand::ApplyCrop {
            x: 8.0,
            y: 8.0,
            width: 48,
            height: 48,
            angle_degrees: 10.0,
        },
    );
    let frame = compose_document(&state.document_model());
    assert_eq!((frame.width, frame.height), (48, 48));
    // Le centre reste couvert après redressement.
    assert_eq!(pixel(&frame, 24, 24).a, 255);
    assert_eq!(state.snapshot().crop.unwrap().angle_degrees, 10.0);
}

#[test]
fn transformations_de_calque_et_historique() {
    let mut state = new_state(64, 64);
    set_number(&mut state, "tool:draw", "color", 0xFFFFFFFFu32 as f64);
    paint_full(&mut state, 64, 64);
    let layer_id = state.snapshot().layers[0].id.clone();

    apply(
        &mut state,
        SessionCommand::TranslateLayer {
            id: layer_id.clone(),
            dx: 5.0,
            dy: 3.0,
        },
    );
    let transform = state.snapshot().layers[0].transform;
    assert!((transform.e - 5.0).abs() < 1e-5 && (transform.f - 3.0).abs() < 1e-5);

    apply(
        &mut state,
        SessionCommand::FlipLayer {
            id: layer_id.clone(),
            horizontal: true,
        },
    );
    let flipped = state.snapshot().layers[0].transform;
    assert!((flipped.a + 1.0).abs() < 1e-5);
    assert!((flipped.b).abs() < 1e-5);

    apply(
        &mut state,
        SessionCommand::RotateLayer {
            id: layer_id.clone(),
            degrees: 90.0,
        },
    );
    let rotated = state.snapshot().layers[0].transform;
    assert!((rotated.c.abs() - 1.0).abs() < 1e-4);

    apply(
        &mut state,
        SessionCommand::SetLayerTransform {
            id: layer_id.clone(),
            transform: Affine::translation(12.0, 7.0),
        },
    );
    assert_eq!(
        state.snapshot().layers[0].transform,
        Affine::translation(12.0, 7.0)
    );
    apply(
        &mut state,
        SessionCommand::ResetLayerTransform {
            id: layer_id.clone(),
        },
    );
    assert_eq!(state.snapshot().layers[0].transform, Affine::IDENTITY);
    apply(&mut state, SessionCommand::Undo);
    assert_eq!(
        state.snapshot().layers[0].transform,
        Affine::translation(12.0, 7.0)
    );
}

#[test]
fn duplication_copie_le_contenu_et_suppression_liber_les_tuiles() {
    let mut state = new_state(64, 64);
    set_number(&mut state, "tool:draw", "color", 0xFF112233u32 as f64);
    paint_full(&mut state, 64, 64);
    let layer_id = state.snapshot().layers[0].id.clone();
    let bytes_before = state.content_bytes();
    assert!(bytes_before > 0);

    apply(&mut state, SessionCommand::DuplicateLayer(layer_id.clone()));
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers.len(), 2);
    assert_eq!(state.content_bytes(), bytes_before * 2);
    let frame = compose_document(&state.document_model());
    assert_eq!(pixel(&frame, 20, 20), Rgba8::rgb(0x11, 0x22, 0x33));

    // Supprimer la copie (sélectionnée) libère le contenu du calque courant.
    let copy_id = snapshot.selected_layer.clone().unwrap();
    apply(&mut state, SessionCommand::DeleteLayer(copy_id));
    assert_eq!(state.content_bytes(), bytes_before);
    apply(&mut state, SessionCommand::Undo);
    assert_eq!(state.snapshot().layers.len(), 2);
}

#[test]
fn couche_sans_contenu_peinte_par_tuiles_cow() {
    // Vérifie que le contenu d'un calque vide est créé à la demande et que
    // deux calques distincts ne partagent pas leurs tuiles après peinture.
    let mut state = new_state(32, 32);
    let first = state.snapshot().layers[0].id.clone();
    apply(
        &mut state,
        SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Haut".to_string(),
        },
    );
    let second = state
        .snapshot()
        .selected_layer
        .clone()
        .expect("nouveau calque");
    assert_ne!(first, second);
    set_number(&mut state, "tool:draw", "color", 0xFFFF0000u32 as f64);
    paint_full(&mut state, 32, 32);
    let content: Arc<TileGrid> = state
        .document_model()
        .find(&second)
        .and_then(|node| node.content.tiles().cloned())
        .expect("tuiles du calque peint");
    assert_eq!(content.get(10, 10), Rgba8::rgb(255, 0, 0));
    assert!(state
        .document_model()
        .find(&first)
        .and_then(|node| node.content.tiles().cloned())
        .is_none());
}
