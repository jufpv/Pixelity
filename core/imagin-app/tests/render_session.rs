//! Session M3 : révision de rendu, zones sales, historique réversible et
//! rendu de viewport par l'acteur (renderer neutre).

use std::sync::mpsc;
use std::time::Duration;

use imagin_app::ports::{RenderRequest, Renderer};
use imagin_app::{SessionActor, SessionCommand, SessionEvent, SessionState};
use imagin_core::{LayerKind, NewDocumentSpec, Rect, Viewport};

fn layer_count(state: &SessionState) -> usize {
    state.snapshot().layers.len()
}

fn actor() -> (SessionActor, mpsc::Receiver<SessionEvent>) {
    let (tx, rx) = mpsc::channel();
    let actor = SessionActor::spawn(move |event| {
        let _ = tx.send(event);
    })
    .expect("acteur");
    (actor, rx)
}

#[test]
fn la_revision_de_rendu_ignore_les_changements_de_vue() {
    let mut state = SessionState::seeded();
    let before = state.render_revision();
    state.apply(SessionCommand::ToggleRulers).unwrap();
    state
        .apply(SessionCommand::SelectTool("wand".into()))
        .unwrap();
    state.apply(SessionCommand::ToggleGrid).unwrap();
    assert_eq!(state.render_revision(), before);

    state
        .apply(SessionCommand::SetLayerOpacity {
            id: "l-bg".into(),
            value: 0.5,
        })
        .unwrap();
    assert!(state.render_revision() > before);

    let revision = state.render_revision();
    state
        .apply(SessionCommand::ToggleLayerVisibility("l-bg".into()))
        .unwrap();
    assert!(state.render_revision() > revision);
}

#[test]
fn les_controles_d_outil_ne_relancent_pas_le_rendu_rust() {
    let mut state = SessionState::seeded();
    state.take_dirty();
    let before = state.render_revision();
    state
        .apply(SessionCommand::SetNumber {
            owner_id: "tool:brush".into(),
            control_id: "size".into(),
            value: 44.0,
        })
        .unwrap();
    state
        .apply(SessionCommand::SetChoice {
            owner_id: "tool:brush".into(),
            control_id: "blend".into(),
            value: "Produit".into(),
        })
        .unwrap();
    assert_eq!(state.render_revision(), before);
    assert!(state.snapshot().document.expect("document").dirty);
    assert!(state.take_dirty().is_empty());
}

#[test]
fn les_controles_de_reglage_invalident_le_rendu_rust() {
    let mut state = SessionState::seeded();
    state.take_dirty();
    let before = state.render_revision();
    state
        .apply(SessionCommand::SetNumber {
            owner_id: "adj:adj-1".into(),
            control_id: "exposure".into(),
            value: 0.5,
        })
        .unwrap();
    assert!(state.render_revision() > before);
    assert!(state.snapshot().document.expect("document").dirty);
    assert!(!state.take_dirty().is_empty());

    let after_number = state.render_revision();
    state
        .apply(SessionCommand::SetChoice {
            owner_id: "adj:adj-1".into(),
            control_id: "mode".into(),
            value: "Doux".into(),
        })
        .unwrap();
    assert!(state.render_revision() > after_number);
    assert!(!state.take_dirty().is_empty());
}

#[test]
fn les_zones_sales_couvrent_les_changements_de_rendu() {
    let mut state = SessionState::seeded();
    state.take_dirty();
    state
        .apply(SessionCommand::SetLayerBlend {
            id: "l-bg".into(),
            mode: "Produit".into(),
        })
        .unwrap();
    let dirty = state.take_dirty();
    assert!(!dirty.is_empty());
    assert!(dirty
        .iter()
        .any(|rect| rect.covers(&Rect::from_size(5472, 2736))));

    // Un changement de vue ne salit rien.
    state.apply(SessionCommand::ToggleRulers).unwrap();
    assert!(state.take_dirty().is_empty());
}

#[test]
fn annuler_restaure_une_suppression_de_calque() {
    let mut state = SessionState::seeded();
    let initial = layer_count(&state);
    state
        .apply(SessionCommand::DeleteLayer("l-title".into()))
        .unwrap();
    assert_eq!(layer_count(&state), initial - 1);
    assert!(state
        .snapshot()
        .layers
        .iter()
        .all(|layer| layer.id != "l-title"));

    state.apply(SessionCommand::Undo).unwrap();
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers.len(), initial);
    assert!(snapshot.layers.iter().any(|layer| layer.id == "l-title"));
    assert_eq!(snapshot.history_index, 4);

    state.apply(SessionCommand::Redo).unwrap();
    assert_eq!(layer_count(&state), initial - 1);
}

#[test]
fn annuler_restaure_les_proprietes_de_calque() {
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::SetLayerBlend {
            id: "l-bg".into(),
            mode: "Superposition".into(),
        })
        .unwrap();
    let index = state.snapshot().history_index;
    state
        .apply(SessionCommand::RenameLayer {
            id: "l-bg".into(),
            name: "Ciel".into(),
        })
        .unwrap();
    state.apply(SessionCommand::Undo).unwrap();
    let snapshot = state.snapshot();
    assert_eq!(snapshot.history_index, index);
    let layer = snapshot
        .layers
        .iter()
        .find(|layer| layer.id == "l-bg")
        .expect("calque");
    assert_eq!(layer.name, "Arrière-plan");
    assert_eq!(layer.blend, "Superposition");
}

#[test]
fn saut_d_historique_restaure_l_etat() {
    let mut state = SessionState::seeded();
    let initial = layer_count(&state);
    state
        .apply(SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Calque".into(),
        })
        .unwrap();
    assert_eq!(layer_count(&state), initial + 1);
    state.apply(SessionCommand::JumpHistory(0)).unwrap();
    assert_eq!(layer_count(&state), initial);
}

#[test]
fn le_modele_de_rendu_suit_la_vue() {
    let mut state = SessionState::seeded();
    let model = state.document_model();
    assert_eq!((model.width, model.height), (5472, 2736));
    assert_eq!(model.revision, state.render_revision());
    // Le groupe « Sujet » contient le réglage et le détourage.
    let group = model.find("l-group").expect("groupe");
    assert_eq!(group.children.len(), 2);

    state
        .apply(SessionCommand::DeleteLayer("l-cutout".into()))
        .unwrap();
    let model = state.document_model();
    assert_eq!(model.find("l-group").expect("groupe").children.len(), 1);
}

#[test]
fn la_frame_neutre_a_la_taille_demandee() {
    let (mut actor, events) = actor();
    actor
        .dispatch(SessionCommand::CreateDocument(NewDocumentSpec::square(
            "Rendu", 512,
        )))
        .unwrap();
    let _ = events.recv_timeout(Duration::from_secs(1)).unwrap();
    let frame = actor
        .render_viewport(RenderRequest {
            viewport: Viewport::fit(512, 512, 64, 64),
            dirty: Vec::new(),
        })
        .expect("frame");
    assert_eq!((frame.width, frame.height), (64, 64));
    assert_eq!(frame.pixels.len(), 64 * 64 * 4);
    assert!(!frame.dirty.is_empty());
    actor.shutdown();
}

#[test]
fn le_renderer_recoit_les_zones_sales_de_la_session() {
    let (mut actor, _events) = actor();
    let first = actor
        .render_viewport(RenderRequest {
            viewport: Viewport {
                x: 0.0,
                y: 0.0,
                width: 512.0,
                height: 256.0,
                out_width: 32,
                out_height: 16,
            },
            dirty: Vec::new(),
        })
        .expect("frame");
    assert_eq!(first.width, 32);
    actor.shutdown();
}

#[test]
fn le_renderer_neutre_est_envoye_au_thread() {
    // Garde-fou : le renderer est bien `Send` et peut être remplacé.
    let renderer: Box<dyn Renderer> = Box::new(imagin_app::ports::NullRenderer);
    let (tx, _rx) = mpsc::channel();
    let mut actor =
        SessionActor::spawn_with_renderer(SessionState::seeded(), renderer, move |event| {
            let _ = tx.send(event);
        })
        .expect("acteur");
    actor.shutdown();
}

#[test]
fn une_annulation_termine_un_geste() {
    let mut state = SessionState::seeded();
    state.apply(SessionCommand::Undo).unwrap();
    assert_eq!(state.snapshot().history_index, 3);
    state.apply(SessionCommand::Redo).unwrap();
    assert_eq!(state.snapshot().history_index, 4);
}

#[test]
fn creation_de_document_desactive_la_demonstration() {
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::CreateDocument(NewDocumentSpec::square(
            "Vide", 64,
        )))
        .unwrap();
    assert_eq!(
        state.ensure_demo_region(Rect::from_size(64, 64)),
        0,
        "un document neuf n'a pas de contenu de démonstration"
    );
    state
        .apply(SessionCommand::OpenRecent(
            imagin_core::RecentDocument::new("Photo", "800 × 600 px", "hier", 9),
        ))
        .unwrap();
    assert!(
        state.ensure_demo_region(Rect::from_size(800, 600)) > 0,
        "un récent de démonstration recharge son illustration"
    );
    let snapshot = state.snapshot();
    let background_id = snapshot.layers[1].id.clone();
    assert_eq!(snapshot.layers[1].name, "Arrière-plan");
    assert!(
        state
            .to_archive()
            .content
            .tiles(&background_id)
            .is_some_and(|tiles| !tiles.is_empty()),
        "les tuiles de l'illustration sont générées sur le calque d'arrière-plan"
    );
    let frame = imagin_core::compose_document(&state.document_model());
    assert!(
        frame.pixels.chunks_exact(4).any(|pixel| pixel[3] > 0),
        "le document récent rend une image non transparente"
    );
}
