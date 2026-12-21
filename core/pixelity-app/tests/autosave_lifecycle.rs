//! Pilotage de l'autosave par les préférences et cycle de vie du journal :
//! désactivation, intervalle, flush explicite, vidage et arrêt.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use pixelity_app::ports::{DocumentJournal, PortResult};
use pixelity_app::{SessionActor, SessionArchive, SessionCommand, SessionEvent};
use pixelity_core::LayerKind;

type Records = Arc<Mutex<Vec<(u64, SessionArchive)>>>;

struct RecordingJournal {
    records: Records,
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

fn actor_with_journal() -> (SessionActor, mpsc::Receiver<SessionEvent>, Records) {
    let (tx, rx) = mpsc::channel();
    let actor = SessionActor::spawn(move |event| {
        let _ = tx.send(event);
    })
    .expect("acteur de test");
    let records = Arc::new(Mutex::new(Vec::new()));
    actor
        .set_journal(Some(Box::new(RecordingJournal {
            records: Arc::clone(&records),
        })))
        .expect("journal configuré");
    (actor, rx, records)
}

fn add_layer(actor: &SessionActor, name: &str) {
    actor
        .dispatch(SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: name.to_string(),
        })
        .expect("calque ajouté");
}

#[test]
fn autosave_desactive_puis_intervalle_configure() {
    let (mut actor, _events, records) = actor_with_journal();
    actor
        .dispatch(SessionCommand::SetAutosave(false))
        .expect("autosave coupé");
    actor
        .dispatch(SessionCommand::SetAutosaveSeconds(1))
        .expect("période 1 s");

    add_layer(&actor, "Calque désactivé");
    // Laisse passer l'ancien délai de coalescence (400 ms) : avec l'autosave
    // coupé, aucune écriture automatique ne doit avoir lieu.
    thread::sleep(Duration::from_millis(650));
    assert!(records.lock().expect("journal").is_empty());

    // Un flush explicite reste possible et écrit l'instantané en attente.
    actor.flush_journal().expect("flush explicite");
    assert_eq!(records.lock().expect("journal").len(), 1);

    // Réactivation : l'écriture automatique suit la période configurée (1 s).
    actor
        .dispatch(SessionCommand::SetAutosave(true))
        .expect("autosave réactivé");
    let started = Instant::now();
    add_layer(&actor, "Calque actif");
    let deadline = Instant::now() + Duration::from_secs(3);
    while records.lock().expect("journal").len() < 2 {
        assert!(
            Instant::now() < deadline,
            "autosave automatique non déclenché dans le délai"
        );
        thread::sleep(Duration::from_millis(25));
    }
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(800),
        "l'intervalle configuré n'est pas respecté : {elapsed:?}"
    );
    let records_guard = records.lock().expect("journal");
    let last = records_guard.last().expect("dernier enregistrement");
    assert_eq!(last.0, actor.snapshot().generation);
    drop(records_guard);

    // Vidage sur cycle de vie : `reset_journal` jette l'instantané en attente.
    actor
        .dispatch(SessionCommand::SetAutosaveSeconds(3600))
        .expect("période longue");
    add_layer(&actor, "Calque jeté");
    actor.reset_journal().expect("journal retiré");
    thread::sleep(Duration::from_millis(50));
    assert_eq!(records.lock().expect("journal").len(), 2);

    // Réattachement puis arrêt : l'instantané en attente est vidé (flush).
    actor
        .set_journal(Some(Box::new(RecordingJournal {
            records: Arc::clone(&records),
        })))
        .expect("journal réattaché");
    add_layer(&actor, "Calque vidé à l'arrêt");
    let expected_generation = actor.snapshot().generation;
    actor.shutdown();
    let records_guard = records.lock().expect("journal");
    assert_eq!(records_guard.len(), 3);
    assert_eq!(records_guard[2].0, expected_generation);
    assert_eq!(records_guard[2].1.layers.len(), 9);
}
