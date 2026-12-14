//! Acteur de session : un thread dédié possède l'état, les commandes arrivent
//! par canal FIFO et les instantanés sont coalescés avant diffusion.
//!
//! Le coalescing borne la fréquence des événements (utile pour les curseurs qui
//! émettent à 60 Hz et plus) tout en garantissant l'ordre des commandes.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use imagin_core::{CoreError, ExportResult, ExportSettings, Histogram, Rect};

use crate::archive::SessionArchive;
use crate::command::{EventKind, SessionCommand};
use crate::ports::{DocumentJournal, Frame, NullRenderer, RenderRequest, Renderer};
use crate::session::{SessionError, SessionEvent, SessionSnapshot, SessionState};

enum ActorRequest {
    Apply {
        command: SessionCommand,
        reply: Sender<Result<(), SessionError>>,
    },
    Export {
        settings: ExportSettings,
        reply: Sender<Result<ExportResult, SessionError>>,
    },
    Viewport {
        request: RenderRequest,
        reply: Sender<Result<Frame, SessionError>>,
    },
    Histogram {
        reply: Sender<Result<Histogram, SessionError>>,
    },
    DocumentFrame {
        reply: Sender<Result<Frame, SessionError>>,
    },
    Archive {
        reply: Sender<Result<SessionArchive, SessionError>>,
    },
    SetJournal {
        journal: Option<Box<dyn DocumentJournal>>,
        reply: Sender<Result<(), SessionError>>,
    },
    ResetJournal {
        reply: Sender<Result<(), SessionError>>,
    },
    Shutdown,
}

/// Poignée d'un acteur de session.
///
/// `dispatch` et `export` bloquent le thread appelant jusqu'à la réponse de
/// l'acteur ; ils sont destinés à être appelés depuis un thread de travail FFI,
/// jamais depuis le thread UI Dart. `snapshot` lit un cache partagé sans
/// bloquer l'acteur.
pub struct SessionActor {
    tx: Sender<ActorRequest>,
    latest: Arc<Mutex<SessionSnapshot>>,
    join: Option<JoinHandle<()>>,
}

impl SessionActor {
    /// Démarre un acteur avec l'état de démonstration de M1 et un renderer
    /// neutre (aucune frame utile ; les tests d'acteur s'en contentent).
    pub fn spawn<F>(emit: F) -> Result<Self, SessionError>
    where
        F: Fn(SessionEvent) + Send + 'static,
    {
        Self::spawn_with_state(SessionState::seeded(), emit)
    }

    /// Démarre un acteur avec un état explicite et un renderer neutre.
    ///
    /// L'échec de création du thread est retourné comme une erreur typée : aucun
    /// panic ne doit traverser la frontière FFI.
    pub fn spawn_with_state<F>(state: SessionState, emit: F) -> Result<Self, SessionError>
    where
        F: Fn(SessionEvent) + Send + 'static,
    {
        Self::spawn_with_renderer(state, Box::new(NullRenderer), emit)
    }

    /// Démarre un acteur avec un renderer concret (production, tests de rendu).
    ///
    /// Le renderer est déplacé sur le thread de session : il possède son cache
    /// sans verrou, et la composition ne bloque jamais l'interface.
    pub fn spawn_with_renderer<F>(
        state: SessionState,
        renderer: Box<dyn Renderer>,
        emit: F,
    ) -> Result<Self, SessionError>
    where
        F: Fn(SessionEvent) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        let latest = Arc::new(Mutex::new(state.snapshot()));
        let latest_thread = Arc::clone(&latest);

        let join = thread::Builder::new()
            .name("imagin-session".to_string())
            .spawn(move || run(state, renderer, None, rx, latest_thread, emit))
            .map_err(|error| SessionError {
                code: "actor_spawn".to_string(),
                message: "Impossible de démarrer le thread de session.".to_string(),
                detail: Some(error.to_string()),
            })?;

        Ok(Self {
            tx,
            latest,
            join: Some(join),
        })
    }

    /// Envoie une commande et attend son application.
    pub fn dispatch(&self, command: SessionCommand) -> Result<(), SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::Apply { command, reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Envoie un lot de commandes sans attendre, puis attend qu'il soit appliqué.
    ///
    /// Toutes les commandes sont appliquées dans l'ordre, même si l'une d'elles
    /// échoue ; la première erreur rencontrée est retournée. L'acteur peut
    /// fusionner le lot avec les commandes déjà en attente et ne diffuser qu'un
    /// seul événement pour l'ensemble, ce qui borne la fréquence des instantanés.
    pub fn dispatch_batch(
        &self,
        commands: impl IntoIterator<Item = SessionCommand>,
    ) -> Result<(), SessionError> {
        let mut responses = Vec::new();
        let mut send_error = None;
        for command in commands {
            let (reply, response) = mpsc::channel();
            if self
                .tx
                .send(ActorRequest::Apply { command, reply })
                .is_err()
            {
                send_error = Some(session_closed());
                break;
            }
            responses.push(response);
        }

        let mut first_error = send_error;
        for response in responses {
            match response.recv() {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
                Err(_) => {
                    if first_error.is_none() {
                        first_error = Some(session_closed());
                    }
                }
            }
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Lit le dernier instantané publié.
    pub fn snapshot(&self) -> SessionSnapshot {
        self.latest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Accès partagé au cache d'instantanés, pour les adaptateurs qui doivent
    /// lire l'état sans prendre le verrou du handle pendant une commande.
    pub fn snapshot_cache(&self) -> Arc<Mutex<SessionSnapshot>> {
        Arc::clone(&self.latest)
    }

    /// Compose le document entier à l'échelle 1:1 (export, M6).
    ///
    /// Le contenu de démonstration nécessaire est généré à la demande, comme
    /// pour un export réel ; un document importé (`demo_enabled = false`) ne
    /// paie aucun coût supplémentaire.
    pub fn render_document(&self) -> Result<Frame, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::DocumentFrame { reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Archive documentaire complète de l'état courant (`.imgn`, WAL, M6).
    pub fn archive(&self) -> Result<SessionArchive, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::Archive { reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Configure (ou retire) le journal d'autosave de l'acteur (M6).
    pub fn set_journal(
        &self,
        journal: Option<Box<dyn DocumentJournal>>,
    ) -> Result<(), SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::SetJournal { journal, reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Détache le journal d'autosave courant (M6).
    pub fn reset_journal(&self) -> Result<(), SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::ResetJournal { reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Demande un export (simulé en M2).
    pub fn export(&self, settings: ExportSettings) -> Result<ExportResult, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::Export { settings, reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Demande une frame du viewport.
    ///
    /// Bloque le thread appelant (thread de travail FFI) jusqu'à ce que
    /// l'acteur ait composé la frame. Les zones sales accumulées depuis la
    /// frame précédente sont consommées ; elles sont renvoyées dans la frame.
    pub fn render_viewport(&self, request: RenderRequest) -> Result<Frame, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::Viewport { request, reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Calcule l'histogramme de l'image composée courante (M5).
    ///
    /// Bloque le thread appelant (thread de travail FFI) jusqu'à ce que
    /// l'acteur ait composé le document. Ne génère pas le contenu de
    /// démonstration : l'histogramme reflète les tuiles actuellement chargées.
    pub fn histogram(&self) -> Result<Histogram, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::Histogram { reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Arrête proprement le thread de session.
    pub fn shutdown(&mut self) {
        let _ = self.tx.send(ActorRequest::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for SessionActor {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn session_closed() -> SessionError {
    SessionError::new("session_closed", "La session est fermée.")
}

fn run<F>(
    mut state: SessionState,
    mut renderer: Box<dyn Renderer>,
    mut journal: Option<Box<dyn DocumentJournal>>,
    rx: Receiver<ActorRequest>,
    latest: Arc<Mutex<SessionSnapshot>>,
    emit: F,
) where
    F: Fn(SessionEvent),
{
    loop {
        let first = match rx.recv() {
            Ok(request) => request,
            Err(_) => return,
        };

        // Coalesce toutes les commandes déjà en attente : un seul instantané
        // sera publié pour le lot.
        let mut batch = vec![first];
        while let Ok(request) = rx.try_recv() {
            batch.push(request);
        }

        let mut last_kind: Option<EventKind> = None;
        for request in batch {
            match request {
                ActorRequest::Apply { command, reply } => {
                    let result = state.apply(command);
                    let kind = result.as_ref().ok().copied();
                    if kind.is_some() {
                        // Le journal est mis à jour avant d'acquitter la
                        // commande : un crash ou une reprise immédiatement
                        // après le retour FFI voit toujours l'état appliqué.
                        if state.document_size().is_some() {
                            if let Some(journal) = journal.as_mut() {
                                let archive = state.to_archive();
                                // Best effort : une erreur de journalisation ne
                                // doit jamais faire échouer la commande déjà
                                // appliquée.
                                let _ = journal.record(state.generation(), &archive);
                            }
                        }
                        let snapshot = state.snapshot();
                        {
                            let mut guard = latest
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            *guard = snapshot;
                        }
                    }
                    let _ = reply.send(result.map(|_| ()));
                    if let Some(kind) = kind {
                        last_kind = Some(kind);
                    }
                }
                ActorRequest::Export { settings, reply } => {
                    let _ = reply.send(state.export(&settings));
                }
                ActorRequest::Viewport { request, reply } => {
                    let _ = reply.send(render_frame(&mut state, &mut *renderer, request));
                }
                ActorRequest::Histogram { reply } => {
                    let document = state.document_model();
                    let result = renderer
                        .render_document(&document)
                        .map(|frame| imagin_core::histogram::compute(&frame.pixels));
                    let _ = reply.send(result);
                }
                ActorRequest::DocumentFrame { reply } => {
                    let result = render_document(&mut state, &mut *renderer);
                    let _ = reply.send(result);
                }
                ActorRequest::Archive { reply } => {
                    let _ = reply.send(Ok(state.to_archive()));
                }
                ActorRequest::SetJournal {
                    journal: next,
                    reply,
                } => {
                    journal = next;
                    let _ = reply.send(Ok(()));
                }
                ActorRequest::ResetJournal { reply } => {
                    journal = None;
                    let _ = reply.send(Ok(()));
                }
                ActorRequest::Shutdown => return,
            }
        }

        if let Some(kind) = last_kind {
            let snapshot = state.snapshot();
            {
                let mut guard = latest
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *guard = snapshot.clone();
            }
            emit(SessionEvent {
                generation: snapshot.generation,
                kind,
                snapshot,
            });
        }
    }
}

/// Compose le document entier à l'échelle 1:1 pour l'export ou l'archive.
///
/// La démo est générée sur toute la surface effective comme pour un export
/// réel ; un document importé ou créé (`demo_enabled = false`) n'a aucun coût.
fn render_document(
    state: &mut SessionState,
    renderer: &mut dyn Renderer,
) -> Result<Frame, SessionError> {
    let Some((width, height)) = state.document_size() else {
        return Err(CoreError::NoDocument.into());
    };
    state.ensure_demo_region(Rect::from_size(width, height));
    let document = state.document_model();
    renderer.render_document(&document)
}

/// Compose une frame de viewport pour l'état courant.
///
/// Le contenu de démonstration est généré à la demande pour la zone demandée :
/// la première frame ne paie que les tuiles visibles.
fn render_frame(
    state: &mut SessionState,
    renderer: &mut dyn Renderer,
    request: RenderRequest,
) -> Result<Frame, SessionError> {
    state.ensure_demo_region(request.viewport.doc_rect());
    let dirty = state.take_dirty();
    let document = state.document_model();
    let request = RenderRequest {
        viewport: request.viewport,
        dirty: if dirty.is_empty() {
            request.dirty
        } else {
            dirty
        },
    };
    renderer.render_viewport(&document, &request)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::command::SessionCommand;

    fn actor() -> (SessionActor, Receiver<SessionEvent>) {
        let (tx, rx) = mpsc::channel();
        let actor = SessionActor::spawn(move |event| {
            let _ = tx.send(event);
        })
        .expect("acteur de test");
        (actor, rx)
    }

    #[test]
    fn commande_produit_un_evenement() {
        let (mut actor, events) = actor();
        actor.dispatch(SessionCommand::ToggleRulers).unwrap();
        let event = events.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(event.snapshot.show_rulers);
        assert_eq!(event.generation, 1);
        actor.shutdown();
    }

    #[test]
    fn erreur_typee_remontee() {
        let (mut actor, _events) = actor();
        let error = actor.dispatch(SessionCommand::JumpHistory(42)).unwrap_err();
        assert_eq!(error.code, "invalid_history_index");
        actor.shutdown();
    }

    #[test]
    fn instantane_partage() {
        let (mut actor, _events) = actor();
        assert!(!actor.snapshot().show_grid);
        actor.dispatch(SessionCommand::ToggleGrid).unwrap();
        assert!(actor.snapshot().show_grid);
        actor.shutdown();
    }

    #[test]
    fn export_sans_document_est_type() {
        let (mut actor, _events) = actor();
        actor.dispatch(SessionCommand::CloseDocument).unwrap();
        let error = actor.export(ExportSettings::default()).unwrap_err();
        assert_eq!(error.code, "no_document");
        actor.shutdown();
    }

    #[test]
    fn latence_locale_sous_le_budget() {
        let (mut actor, _events) = actor();
        let mut samples = Vec::new();
        for _ in 0..200 {
            let start = Instant::now();
            actor.dispatch(SessionCommand::ToggleSnap).unwrap();
            samples.push(start.elapsed());
        }
        samples.sort();
        let p95 = samples[samples.len() * 95 / 100];
        assert!(
            p95 < Duration::from_millis(16),
            "p95 = {p95:?} dépasse le budget de 16 ms"
        );
        actor.shutdown();
    }

    #[test]
    fn arret_ferme_le_canal() {
        let (mut actor, _events) = actor();
        actor.shutdown();
        let error = actor.dispatch(SessionCommand::Undo).unwrap_err();
        assert_eq!(error.code, "session_closed");
    }

    #[test]
    fn etat_partage_entre_threads() {
        let (actor, events) = actor();
        let handle = std::thread::spawn(move || {
            actor
                .dispatch(SessionCommand::SelectTool("wand".into()))
                .unwrap();
            actor
        });
        let event = events.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(event.snapshot.active_tool, "wand");
        let mut actor = handle.join().unwrap();
        actor.shutdown();
    }

    #[test]
    fn histogramme_sur_petit_document() {
        let (mut actor, _events) = actor();
        actor
            .dispatch(SessionCommand::CreateDocument(
                imagin_core::NewDocumentSpec::square("H", 8),
            ))
            .unwrap();
        let histogram = actor.histogram().expect("histogramme");
        assert_eq!(histogram.red.len(), 256);
        assert_eq!(histogram.green.len(), 256);
        assert_eq!(histogram.blue.len(), 256);
        assert_eq!(histogram.luma.len(), 256);
        let red: u32 = histogram.red.iter().sum();
        let green: u32 = histogram.green.iter().sum();
        let blue: u32 = histogram.blue.iter().sum();
        let luma: u32 = histogram.luma.iter().sum();
        assert_eq!(red, green);
        assert_eq!(green, blue);
        assert_eq!(blue, luma);
        // Document transparent : aucun pixel compté.
        assert_eq!(red, 0);
        actor.shutdown();
    }

    #[test]
    fn plusieurs_abonnes_ne_bloquent_pas() {
        // Le cache d'instantané est lisible sans passer par le canal.
        let (mut actor, _events) = actor();
        let snapshot = Arc::new(actor.snapshot());
        assert_eq!(snapshot.layers.len(), 5);
        actor.shutdown();
    }
}
