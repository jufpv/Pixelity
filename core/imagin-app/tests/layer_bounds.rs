//! Taille des calques : nulle par défaut, dérivée du contenu (bounding box).

use imagin_app::{SessionCommand, SessionState};
use imagin_core::{
    compose_document, Fill, LayerKind, NewDocumentSpec, Rect, Rgba8, ShapeGeometry, ShapeKind,
    TextData, Vec2, VectorData,
};

fn new_state(width: u32, height: u32) -> SessionState {
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::CreateDocument(NewDocumentSpec {
            name: "Bounds".to_string(),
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

fn paint_stroke(state: &mut SessionState, x: f32, y: f32) {
    set_number(state, "tool:brush", "size", 12.0);
    set_number(state, "tool:brush", "hardness", 1.0);
    set_number(state, "tool:brush", "opacity", 1.0);
    set_number(state, "tool:brush", "flow", 1.0);
    set_number(state, "tool:brush", "smoothing", 0.0);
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
            x: x + 8.0,
            y: y + 4.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    apply(state, SessionCommand::EndStroke);
}

#[test]
fn calque_vide_a_une_taille_nulle_et_le_pinceau_le_remplit() {
    let mut state = new_state(512, 512);
    let snapshot = state.snapshot();
    let layer = &snapshot.layers[0];
    assert_eq!(layer.kind, LayerKind::Raster);
    assert_eq!(layer.width(), 0);
    assert_eq!(layer.height(), 0);
    assert!(layer.bounds.is_empty());

    // Le pinceau doit continuer à peindre sur un calque néanmoins vide.
    paint_stroke(&mut state, 300.0, 300.0);
    let painted = state.snapshot();
    let bounds = painted.layers[0].bounds;
    assert!(
        !bounds.is_empty(),
        "le trait doit définir la taille du calque"
    );
    assert!(bounds.width > 0 && bounds.height > 0);
    assert!(bounds.width < 512 && bounds.height < 512);
    assert_eq!(painted.layers[0].width(), bounds.width as u32);
    assert_eq!(painted.layers[0].height(), bounds.height as u32);

    // Annuler le trait restaure un calque de taille nulle.
    apply(&mut state, SessionCommand::Undo);
    let undone = state.snapshot();
    let first = &undone.layers[0];
    assert_eq!(first.id, "l-1");
    assert_eq!(first.width(), 0);
    assert_eq!(first.height(), 0);
    assert!(first.bounds.is_empty());

    // Un nouveau calque reste vide (taille nulle).
    apply(
        &mut state,
        SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Vide".to_string(),
        },
    );
    let added = state.snapshot();
    let empty = added
        .layers
        .iter()
        .find(|l| l.name.starts_with("Vide"))
        .expect("nouveau calque");
    assert_eq!(empty.width(), 0);
    assert_eq!(empty.height(), 0);
    assert!(empty.bounds.is_empty());
}

#[test]
fn vecteur_texte_et_groupe_derivent_leur_taille_du_contenu() {
    let mut state = new_state(512, 512);
    let shape = ShapeGeometry::new(ShapeKind::Rectangle, Rect::new(10, 20, 50, 30));
    let vector = VectorData {
        shape: Some(shape),
        path: shape.to_path(),
        fill: Some(Fill::Solid(imagin_core::Rgba8::rgb(255, 0, 0))),
        stroke: None,
        fill_rule: Default::default(),
    };
    apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: vector,
            name: None,
        },
    );
    let snapshot = state.snapshot();
    let vector_layer = snapshot
        .layers
        .iter()
        .find(|l| l.kind == LayerKind::Vector)
        .expect("calque vectoriel");
    assert_eq!(vector_layer.bounds.x, 10);
    assert_eq!(vector_layer.bounds.y, 20);
    assert_eq!(vector_layer.width(), 50);
    assert_eq!(vector_layer.height(), 30);

    apply(
        &mut state,
        SessionCommand::AddTextLayer(TextData {
            content: "Titre".to_string(),
            font_size: 24.0,
            position: Vec2::new(40.0, 60.0),
            ..TextData::default()
        }),
    );
    let snapshot = state.snapshot();
    let text = snapshot
        .layers
        .iter()
        .find(|l| l.kind == LayerKind::Text)
        .expect("calque texte");
    assert!(text.width() > 0 && text.height() > 0);
    assert!(text.bounds.x >= 40 && text.bounds.y >= 60);
}

#[test]
fn pinceau_sur_un_calque_deplace_ecrit_sous_le_doigt() {
    let mut state = new_state(128, 128);
    set_number(&mut state, "tool:brush", "size", 10.0);
    set_number(&mut state, "tool:brush", "hardness", 1.0);
    set_number(&mut state, "tool:brush", "opacity", 1.0);
    set_number(&mut state, "tool:brush", "flow", 1.0);
    set_number(&mut state, "tool:brush", "smoothing", 0.0);
    set_number(&mut state, "tool:brush", "color", 0xFFFF0000u32 as f64);
    // Déplace le calque de +30, +20 dans le document.
    apply(
        &mut state,
        SessionCommand::TranslateLayer {
            id: "l-1".to_string(),
            dx: 30.0,
            dy: 20.0,
        },
    );
    // Un trait autour du point document (80, 60) doit apparaître à cet endroit
    // dans le rendu, et non décalé par la transformation du calque.
    apply(
        &mut state,
        SessionCommand::BeginStroke {
            x: 80.0,
            y: 60.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    apply(
        &mut state,
        SessionCommand::UpdateStroke {
            x: 84.0,
            y: 60.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
    );
    apply(&mut state, SessionCommand::EndStroke);
    let frame = compose_document(&state.document_model());
    let offset = (60usize * 128 + 80) * 4;
    assert_eq!(
        Rgba8::new(
            frame.pixels[offset],
            frame.pixels[offset + 1],
            frame.pixels[offset + 2],
            frame.pixels[offset + 3],
        )
        .a,
        255,
        "le pixel sous le doigt doit être peint"
    );
    // Le point source local (50, 40) ne doit pas être peint dans le rendu :
    // le trait est rendu à la position transformée sous le doigt.
    let local_offset = (40usize * 128 + 50) * 4;
    assert_eq!(frame.pixels[local_offset + 3], 0);
}
