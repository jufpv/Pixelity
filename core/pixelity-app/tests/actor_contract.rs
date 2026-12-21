//! Contrat de l'acteur de session : ordre, réponses typées, coalescence des
//! événements, cohérence de l'instantané partagé et arrêt propre.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use pixelity_app::ports::{DocumentJournal, PortResult};
use pixelity_app::{
    EventKind, SessionActor, SessionArchive, SessionCommand, SessionError, SessionEvent,
};
use pixelity_core::{ExportSettings, LayerKind, NewDocumentSpec};

// --- helpers --------------------------------------------------------------

fn actor() -> (SessionActor, Receiver<SessionEvent>) {
    let (tx, rx) = mpsc::channel();
    let actor = SessionActor::spawn(move |event| {
        let _ = tx.send(event);
    })
    .expect("acteur de test");
    (actor, rx)
}

fn next_event(events: &Receiver<SessionEvent>) -> SessionEvent {
    events
        .recv_timeout(Duration::from_secs(2))
        .expect("événement attendu")
}

// --- ordre et réponses ----------------------------------------------------

#[test]
fn ordre_des_commandes_est_conserve() {
    let (mut actor, _events) = actor();
    for index in 0..10 {
        actor
            .dispatch(SessionCommand::PushHistory {
                label: format!("Étape {index}"),
                icon: "circle".to_string(),
            })
            .expect("commande acceptée");
    }
    actor
        .dispatch(SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Calque".to_string(),
        })
        .expect("calque ajouté");
    actor
        .dispatch(SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Calque".to_string(),
        })
        .expect("second calque ajouté");

    let snapshot = actor.snapshot();
    let labels: Vec<_> = snapshot.history[5..15]
        .iter()
        .map(|entry| entry.label.as_str())
        .collect();
    assert_eq!(
        labels,
        [
            "Étape 0", "Étape 1", "Étape 2", "Étape 3", "Étape 4", "Étape 5", "Étape 6", "Étape 7",
            "Étape 8", "Étape 9",
        ]
    );
    // Les nouveaux calques s'empilent au premier plan, du plus récent au plus ancien.
    assert_eq!(snapshot.layers[0].id, "l-2");
    assert_eq!(snapshot.layers[0].name, "Calque 7");
    assert_eq!(snapshot.layers[1].id, "l-1");
    assert_eq!(snapshot.layers[1].name, "Calque 6");
    assert_eq!(snapshot.history_index, 16);
    actor.shutdown();
}

#[test]
fn reponse_typee_pour_commande_invalide() {
    let (mut actor, _events) = actor();
    let error = actor
        .dispatch(SessionCommand::JumpHistory(42))
        .expect_err("index hors bornes");
    assert_eq!(error.code, "invalid_history_index");
    assert!(error.message.contains("42"));

    // Les commandes suivantes restent acceptées.
    actor
        .dispatch(SessionCommand::JumpHistory(0))
        .expect("index valide");
    assert_eq!(actor.snapshot().history_index, 0);

    // Un calque inconnu n'est pas une erreur de contrat (M1 l'ignore).
    actor
        .dispatch(SessionCommand::RenameLayer {
            id: "l-404".to_string(),
            name: "Fantôme".to_string(),
        })
        .expect("calque inconnu ignoré");
    actor.shutdown();
}

#[test]
fn instantane_coherent_juste_apres_dispatch() {
    let (mut actor, _events) = actor();
    assert_eq!(actor.snapshot().generation, 0);
    assert_eq!(actor.snapshot().layers.len(), 5);

    actor
        .dispatch(SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Calque".to_string(),
        })
        .expect("calque ajouté");
    let snapshot = actor.snapshot();
    assert_eq!(snapshot.generation, 1);
    assert_eq!(snapshot.layers.len(), 6);
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-1"));

    actor
        .dispatch(SessionCommand::SetLayerOpacity {
            id: "l-1".to_string(),
            value: 0.25,
        })
        .expect("opacité changée");
    assert_eq!(actor.snapshot().layers[0].opacity, 0.25);

    actor
        .dispatch(SessionCommand::CloseDocument)
        .expect("document fermé");
    let snapshot = actor.snapshot();
    assert!(snapshot.document.is_none());
    assert!(snapshot.layers.is_empty());
    assert_eq!(snapshot.generation, 3);
    actor.shutdown();
}

#[test]
fn generation_et_evenement_coherents() {
    let (mut actor, events) = actor();
    actor
        .dispatch(SessionCommand::ToggleGrid)
        .expect("grille basculée");
    let event = next_event(&events);
    assert_eq!(event.kind, EventKind::View);
    assert_eq!(event.generation, 1);
    assert_eq!(event.generation, event.snapshot.generation);
    assert!(event.snapshot.show_grid);
    assert_eq!(event.snapshot, actor.snapshot());
    actor.shutdown();
}

// --- coalescence ----------------------------------------------------------

#[test]
fn coalescing_borne_le_nombre_d_evenements() {
    let (gate_tx, gate_rx) = mpsc::channel::<()>();
    let (events_tx, events_rx) = mpsc::channel::<SessionEvent>();
    let actor = SessionActor::spawn(move |event| {
        let _ = events_tx.send(event);
        // Fige l'acteur après chaque publication tant que le test ne l'a pas
        // libéré : les commandes suivantes s'accumulent dans la file.
        let _ = gate_rx.recv();
    })
    .expect("acteur de test");

    // 50 bascules envoyées d'un bloc : le magnétisme revient à son état initial.
    let commands: Vec<_> = (0..50).map(|_| SessionCommand::ToggleSnap).collect();
    let handle = thread::spawn(move || {
        let result = actor.dispatch_batch(commands);
        (actor, result)
    });

    let first = events_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("premier événement");
    assert!(first.snapshot.generation >= 1);
    // Laisse les commandes restantes entrer dans la file pendant que l'acteur
    // est figé, puis libère le lot suivant.
    thread::sleep(Duration::from_millis(150));
    gate_tx.send(()).expect("libère le lot suivant");

    let (mut actor, result) = handle.join().expect("thread de commandes");
    result.expect("lot appliqué");
    drop(gate_tx);
    actor.shutdown();

    let events: Vec<_> = events_rx.try_iter().collect();
    assert!(
        events.len() <= 5,
        "coalescence insuffisante : {} événements",
        events.len()
    );
    assert!(events.len() < 50);

    // L'état final est exact, indépendamment du découpage en lots.
    let snapshot = actor.snapshot();
    assert!(snapshot.snap_enabled);
    assert_eq!(snapshot.generation, 50);
}

#[test]
fn dispatch_batch_retourne_la_premiere_erreur_et_applique_le_reste() {
    let (mut actor, _events) = actor();
    let result = actor.dispatch_batch([
        SessionCommand::JumpHistory(99),
        SessionCommand::ToggleRulers,
        SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Calque".to_string(),
        },
    ]);
    let error = result.expect_err("index invalide");
    assert_eq!(error.code, "invalid_history_index");

    // Les commandes suivantes du lot ont bien été appliquées.
    let snapshot = actor.snapshot();
    assert!(snapshot.show_rulers);
    assert_eq!(snapshot.layers.len(), 6);
    assert_eq!(snapshot.generation, 2);
    actor.shutdown();
}

// --- export et arrêt ------------------------------------------------------

#[test]
fn export_traverse_la_file_de_commandes() {
    let (mut actor, _events) = actor();
    actor
        .dispatch(SessionCommand::CreateDocument(NewDocumentSpec::square(
            "Après", 128,
        )))
        .expect("document créé");
    let result = actor
        .export(ExportSettings::default())
        .expect("export simulé");
    assert_eq!(result.width, 128);
    assert!(result.message.starts_with("Export simulé — Après.png"));

    actor
        .dispatch(SessionCommand::CloseDocument)
        .expect("document fermé");
    let error = actor
        .export(ExportSettings::default())
        .expect_err("aucun document");
    assert_eq!(error.code, "no_document");
    assert_eq!(error.message, "Aucun document ouvert.");
    actor.shutdown();
}

#[test]
fn shutdown_puis_dispatch_renvoie_session_closed() {
    let (mut actor, _events) = actor();
    actor.shutdown();

    let error = actor
        .dispatch(SessionCommand::Undo)
        .expect_err("session fermée");
    assert_eq!(error.code, "session_closed");

    let batch_error = actor
        .dispatch_batch([SessionCommand::Redo])
        .expect_err("session fermée");
    assert_eq!(batch_error.code, "session_closed");

    let export_error = actor
        .export(ExportSettings::default())
        .expect_err("session fermée");
    assert_eq!(export_error.code, "session_closed");

    // L'instantané reste lisible après l'arrêt.
    assert_eq!(actor.snapshot().layers.len(), 5);
}

#[test]
fn l_acteur_supporte_plusieurs_lots_consecutifs() {
    let (mut actor, events) = actor();
    actor
        .dispatch(SessionCommand::SetWorkspace("Peinture".to_string()))
        .expect("espace changé");
    actor
        .dispatch_batch([
            SessionCommand::ToggleRulers,
            SessionCommand::ToggleGrid,
            SessionCommand::ToggleGuides,
        ])
        .expect("lot appliqué");

    let snapshot = actor.snapshot();
    assert_eq!(snapshot.workspace, "Peinture");
    assert!(snapshot.show_rulers);
    assert!(snapshot.show_grid);
    assert!(snapshot.show_guides);
    assert_eq!(snapshot.generation, 4);

    // L'acteur peut coalescer les commandes en un ou plusieurs lots selon le
    // moment où elles arrivent : on lit jusqu'à la génération finale, sans
    // supposer une frontière d'événement précise (le coalescing est temporel).
    let mut event = next_event(&events);
    while event.generation < 4 {
        event = next_event(&events);
    }
    assert_eq!(event.kind, EventKind::View);
    assert_eq!(event.snapshot.workspace, "Peinture");
    assert!(event.snapshot.show_rulers);
    assert!(event.snapshot.show_grid);
    assert!(event.snapshot.show_guides);
    actor.shutdown();
}

// --- M6 : archive, rendu document, journal WAL -----------------------------

struct RecordingJournal {
    records: Arc<Mutex<Vec<(u64, SessionArchive)>>>,
}

impl DocumentJournal for RecordingJournal {
    fn record(&mut self, generation: u64, archive: &SessionArchive) -> PortResult<()> {
        self.records
            .lock()
            .expect("journal")
            .push((generation, archive.clone()));
        Ok(())
    }
}

struct FailingJournal;

impl DocumentJournal for FailingJournal {
    fn record(&mut self, _generation: u64, _archive: &SessionArchive) -> PortResult<()> {
        Err(SessionError::new(
            "journal_error",
            "Échec simulé du journal.",
        ))
    }
}

#[test]
fn journal_enregistre_generation_et_archive() {
    let (mut actor, _events) = actor();
    let records = Arc::new(Mutex::new(Vec::new()));
    actor
        .set_journal(Some(Box::new(RecordingJournal {
            records: Arc::clone(&records),
        })))
        .expect("journal configuré");

    actor
        .dispatch(SessionCommand::SetNumber {
            owner_id: "adj:adj-1".to_string(),
            control_id: "exposure".to_string(),
            value: 0.5,
        })
        .expect("contrôle");
    actor.flush_journal().expect("flush journal");
    {
        let records = records.lock().expect("journal");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].0, 1);
        assert!(records[0]
            .1
            .controls
            .entries()
            .any(|(key, _)| key == "adj:adj-1/exposure"));
    }

    actor
        .dispatch(SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Calque".to_string(),
        })
        .expect("calque");
    actor.flush_journal().expect("flush journal");
    {
        let records = records.lock().expect("journal");
        assert!(records.len() >= 2);
        let last = records.last().expect("dernier enregistrement");
        assert_eq!(last.0, 2);
        assert_eq!(last.1.layers.len(), 6);
    }

    actor.reset_journal().expect("journal retiré");
    actor
        .dispatch(SessionCommand::ToggleGrid)
        .expect("commande après reset");
    assert_eq!(records.lock().expect("journal").len(), 2);
    actor.shutdown();
}

#[test]
fn erreur_de_journal_ne_casse_pas_la_commande() {
    let (mut actor, _events) = actor();
    actor
        .set_journal(Some(Box::new(FailingJournal)))
        .expect("journal configuré");
    actor
        .dispatch(SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Calque".to_string(),
        })
        .expect("commande appliquée malgré le journal");
    actor.flush_journal().expect("flush best effort");
    assert_eq!(actor.snapshot().layers.len(), 6);
    actor.shutdown();
}

#[test]
fn rendu_document_et_archive_sur_petit_document() {
    let (mut actor, _events) = actor();
    actor
        .dispatch(SessionCommand::CloseDocument)
        .expect("fermeture");
    let error = actor.render_document().expect_err("aucun document ouvert");
    assert_eq!(error.code, "no_document");

    actor
        .dispatch(SessionCommand::CreateDocument(NewDocumentSpec::square(
            "Petit", 16,
        )))
        .expect("document");
    let frame = actor.render_document().expect("frame du document");
    assert_eq!((frame.width, frame.height), (16, 16));
    assert_eq!(frame.pixels.len(), 16 * 16 * 4);
    assert!(frame.revision > 0);

    let archive = actor.archive().expect("archive");
    assert_eq!(archive.schema_version, 1);
    let document = archive.document.expect("document dans l'archive");
    assert_eq!(document.name, "Petit");
    assert_eq!((archive.source_width, archive.source_height), (16, 16));
    assert_eq!(archive.layers.len(), 1);

    actor
        .dispatch(SessionCommand::CloseDocument)
        .expect("fermeture");
    let archive = actor.archive().expect("archive vide");
    assert!(archive.document.is_none());
    actor.shutdown();
}

struct SlowJournal {
    records: Arc<Mutex<Vec<u64>>>,
    delay: Duration,
}

impl DocumentJournal for SlowJournal {
    fn record(&mut self, generation: u64, _archive: &SessionArchive) -> PortResult<()> {
        thread::sleep(self.delay);
        self.records.lock().expect("journal").push(generation);
        Ok(())
    }
}

#[test]
fn journal_asynchrone_ne_bloque_pas_les_commandes() {
    let (mut actor, _events) = actor();
    let records = Arc::new(Mutex::new(Vec::new()));
    actor
        .set_journal(Some(Box::new(SlowJournal {
            records: Arc::clone(&records),
            delay: Duration::from_millis(200),
        })))
        .expect("journal configuré");
    let started = Instant::now();
    for index in 0..20 {
        actor
            .dispatch(SessionCommand::SetNumber {
                owner_id: "adj:adj-1".to_string(),
                control_id: "exposure".to_string(),
                value: index as f64 * 0.01,
            })
            .expect("contrôle");
    }
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(1500),
        "les commandes ont attendu le journal : {elapsed:?}"
    );
    actor.flush_journal().expect("flush");
    let records = records.lock().expect("journal");
    let last = *records.last().expect("au moins un enregistrement");
    assert_eq!(last, 20);
    // Les écritures sont coalescées : pas 20 encodages complets.
    assert!(records.len() <= 3, "trop d'écritures : {}", records.len());
    drop(records);
    actor.reset_journal().expect("journal retiré");
    actor.shutdown();
}
