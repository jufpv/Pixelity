//! Acteur de session : un thread dédié possède l'état, les commandes arrivent
//! par canal FIFO et les instantanés sont coalescés avant diffusion.
//!
//! Le coalescing borne la fréquence des événements (utile pour les curseurs qui
//! émettent à 60 Hz et plus) tout en garantissant l'ordre des commandes.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use pixelity_core::{CoreError, Histogram, Rect};

use crate::archive::SessionArchive;
use crate::command::{EventKind, SessionCommand};
use crate::ports::{
    DocumentJournal, Frame, NullRenderer, RenderRequest, Renderer, RendererDiagnostics,
    ViewportPresent, ViewportSurfaceTarget,
};
use crate::session::{SessionError, SessionEvent, SessionSnapshot, SessionState};

enum ActorRequest {
    Apply {
        command: Box<SessionCommand>,
        reply: Sender<Result<(), SessionError>>,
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
    LayerPreviewModel {
        layer_id: String,
        size: u32,
        reply: Sender<Result<Option<pixelity_core::DocModel>, SessionError>>,
    },
    LayerProxyModel {
        layer_id: String,
        reply: Sender<Result<Option<pixelity_core::DocModel>, SessionError>>,
    },
    AdjustmentProxyModel {
        layer_id: String,
        reply: Sender<Result<Option<pixelity_core::DocModel>, SessionError>>,
    },
    Archive {
        reply: Sender<Result<SessionArchive, SessionError>>,
    },
    RecentArchive {
        name: String,
        reply: Sender<Result<Option<SessionArchive>, SessionError>>,
    },
    RecentEntries {
        reply: Sender<Result<Vec<crate::session::RecentEntry>, SessionError>>,
    },
    SetJournal {
        journal: Option<Box<dyn DocumentJournal>>,
        reply: Sender<Result<(), SessionError>>,
    },
    ResetJournal {
        reply: Sender<Result<(), SessionError>>,
    },
    FlushJournal {
        reply: Sender<Result<(), SessionError>>,
    },
    RendererDiagnostics {
        reply: Sender<RendererDiagnostics>,
    },
    AttachSurface {
        target: Box<dyn ViewportSurfaceTarget>,
        width: u32,
        height: u32,
        reply: Sender<Result<bool, SessionError>>,
    },
    ResizeSurface {
        width: u32,
        height: u32,
        reply: Sender<Result<bool, SessionError>>,
    },
    DetachSurface {
        reply: Sender<()>,
    },
    PresentViewport {
        request: RenderRequest,
        reply: Sender<Result<ViewportPresent, SessionError>>,
    },
    Shutdown,
}

/// Bornes de sécurité de la période d'autosave exprimée en secondes.
const MIN_AUTOSAVE_SECONDS: u32 = 1;
const MAX_AUTOSAVE_SECONDS: u32 = 24 * 60 * 60;

/// Convertit `autosave_seconds` en intervalle sûr (jamais nul, borné à 24 h).
fn autosave_interval(seconds: u32) -> Duration {
    Duration::from_secs(u64::from(
        seconds.clamp(MIN_AUTOSAVE_SECONDS, MAX_AUTOSAVE_SECONDS),
    ))
}

struct JournalState {
    pending: Option<(u64, SessionArchive)>,
    deadline: Option<Instant>,
    flushing: Option<Sender<()>>,
    stop: Option<bool>,
    exited: bool,
    /// Autosave activé (`Preferences::autosave`).
    enabled: bool,
    /// Période entre l'apparition d'un instantané sale et son écriture.
    interval: Duration,
}

/// Écrivain WAL asynchrone : les commandes ne paient jamais l'encodage ZIP
/// complet ni `fsync`. Les instantanés successifs sont coalescés (seul le plus
/// récent est conservé) et écrits après l'intervalle configuré.
///
/// Quand l'autosave est désactivé, aucun instantané n'est écrit
/// automatiquement ; un `flush` explicite ou l'arrêt avec vidage (`stop(true)`)
/// peut encore écrire l'instantané en attente, tandis que `stop(false)` le
/// jette.
struct JournalWorker {
    shared: Arc<(Mutex<JournalState>, Condvar)>,
    join: Option<JoinHandle<()>>,
}

impl JournalWorker {
    fn new(mut journal: Box<dyn DocumentJournal>, enabled: bool, interval: Duration) -> Self {
        let interval = if interval.is_zero() {
            Duration::from_millis(1)
        } else {
            interval
        };
        let shared = Arc::new((
            Mutex::new(JournalState {
                pending: None,
                deadline: None,
                flushing: None,
                stop: None,
                exited: false,
                enabled,
                interval,
            }),
            Condvar::new(),
        ));
        let worker_shared = Arc::clone(&shared);
        let join = thread::Builder::new()
            .name("pixelity-autosave".to_string())
            .spawn(move || {
                let (lock, condvar) = &*worker_shared;
                let mut state = lock.lock().unwrap_or_else(|p| p.into_inner());
                loop {
                    if let Some(flush) = state.stop {
                        let pending = state.pending.take();
                        if flush {
                            drop(state);
                            if let Some((generation, archive)) = pending {
                                let _ = journal.record(generation, &archive);
                            }
                            state = lock.lock().unwrap_or_else(|p| p.into_inner());
                        }
                        state.exited = true;
                        condvar.notify_all();
                        return;
                    }
                    if let Some(reply) = state.flushing.take() {
                        let pending = state.pending.take();
                        state.deadline = None;
                        if let Some((generation, archive)) = pending {
                            drop(state);
                            let _ = journal.record(generation, &archive);
                            state = lock.lock().unwrap_or_else(|p| p.into_inner());
                        }
                        let _ = reply.send(());
                        condvar.notify_all();
                        continue;
                    }
                    if !state.enabled {
                        // Autosave coupé : on oublie l'échéance mais on conserve
                        // l'instantané pour un flush explicite ou l'arrêt.
                        state.deadline = None;
                        state = condvar.wait(state).unwrap_or_else(|p| p.into_inner());
                        continue;
                    }
                    if state.pending.is_some() && state.deadline.is_none() {
                        state.deadline = Some(Instant::now() + state.interval);
                        continue;
                    }
                    if let Some(deadline) = state.deadline {
                        let now = Instant::now();
                        if now >= deadline {
                            let pending = state.pending.take();
                            state.deadline = None;
                            if let Some((generation, archive)) = pending {
                                drop(state);
                                let _ = journal.record(generation, &archive);
                                state = lock.lock().unwrap_or_else(|p| p.into_inner());
                            }
                            condvar.notify_all();
                            continue;
                        }
                        let wait = deadline.saturating_duration_since(now);
                        let (next, _) = condvar
                            .wait_timeout(state, wait)
                            .unwrap_or_else(|p| p.into_inner());
                        state = next;
                        continue;
                    }
                    state = condvar.wait(state).unwrap_or_else(|p| p.into_inner());
                }
            })
            .ok();
        Self { shared, join }
    }

    /// Dépose un instantané sans bloquer l'acteur ; remplace le précédent.
    fn submit(&self, generation: u64, archive: SessionArchive) {
        let (lock, condvar) = &*self.shared;
        let mut state = lock.lock().unwrap_or_else(|p| p.into_inner());
        if state.stop.is_some() || state.exited {
            return;
        }
        state.pending = Some((generation, archive));
        if state.enabled {
            // L'échéance part du premier changement sale de la période : des
            // commandes rapprochées ne repoussent pas indéfiniment l'écriture.
            if state.deadline.is_none() {
                state.deadline = Some(Instant::now() + state.interval);
            }
        } else {
            state.deadline = None;
        }
        condvar.notify_all();
    }

    /// Met à jour l'activation et la période d'autosave à chaud.
    fn configure(&self, enabled: bool, interval: Duration) {
        let interval = if interval.is_zero() {
            Duration::from_millis(1)
        } else {
            interval
        };
        let (lock, condvar) = &*self.shared;
        let mut state = lock.lock().unwrap_or_else(|p| p.into_inner());
        if state.stop.is_some() || state.exited {
            return;
        }
        let was_enabled = state.enabled;
        let interval_changed = state.interval != interval;
        state.enabled = enabled;
        state.interval = interval;
        if !enabled {
            state.deadline = None;
        } else if state.pending.is_some()
            && (!was_enabled || interval_changed || state.deadline.is_none())
        {
            state.deadline = Some(Instant::now() + interval);
        }
        condvar.notify_all();
    }

    /// Écrit l'instantané en attente et attend la fin de l'écriture.
    fn flush(&self) {
        let (lock, condvar) = &*self.shared;
        let (reply, response) = mpsc::channel();
        {
            let mut state = lock.lock().unwrap_or_else(|p| p.into_inner());
            if state.exited || state.stop.is_some() {
                return;
            }
            if state.pending.is_none() && state.flushing.is_none() {
                return;
            }
            state.flushing = Some(reply);
            condvar.notify_all();
        }
        let _ = response.recv();
    }

    /// Arrête le thread ; `flush` écrit l'instantané en attente avant de sortir.
    fn stop(&mut self, flush: bool) {
        let (lock, condvar) = &*self.shared;
        {
            let mut state = lock.lock().unwrap_or_else(|p| p.into_inner());
            if state.exited || state.stop.is_some() {
                // un autre arrêt est déjà programmé
            } else {
                state.stop = Some(flush);
                if !flush {
                    state.pending = None;
                }
                condvar.notify_all();
            }
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for JournalWorker {
    fn drop(&mut self) {
        if self.join.is_some() {
            self.stop(true);
        }
    }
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
            .name("pixelity-session".to_string())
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
            .send(ActorRequest::Apply {
                command: Box::new(command),
                reply,
            })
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
                .send(ActorRequest::Apply {
                    command: Box::new(command),
                    reply,
                })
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

    /// Modèle de rendu isolé d'un calque pour une vignette différée.
    pub fn layer_preview_model(
        &self,
        layer_id: &str,
        size: u32,
    ) -> Result<Option<pixelity_core::DocModel>, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::LayerPreviewModel {
                layer_id: layer_id.to_string(),
                size,
                reply,
            })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Modèle de rendu plein format d'un calque isolé pour un proxy PSD.
    pub fn layer_proxy_model(
        &self,
        layer_id: &str,
    ) -> Result<Option<pixelity_core::DocModel>, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::LayerProxyModel {
                layer_id: layer_id.to_string(),
                reply,
            })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Modèle de rendu plein cadre d'un calque de réglage et des calques
    /// inférieurs qu'il affecte, pour un proxy PSD aplati.
    pub fn adjustment_proxy_model(
        &self,
        layer_id: &str,
    ) -> Result<Option<pixelity_core::DocModel>, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::AdjustmentProxyModel {
                layer_id: layer_id.to_string(),
                reply,
            })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Archive documentaire complète de l'état courant (`.pixelity`, legacy `.imgn`, WAL, M6).
    pub fn archive(&self) -> Result<SessionArchive, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::Archive { reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Archive d'un projet récent (pour générer sa miniature).
    pub fn recent_archive(&self, name: &str) -> Result<Option<SessionArchive>, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::RecentArchive {
                name: name.to_string(),
                reply,
            })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Projets récents avec leurs archives (persistance disque).
    pub fn recent_entries(&self) -> Result<Vec<crate::session::RecentEntry>, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::RecentEntries { reply })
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

    /// Force l'écriture de l'instantané d'autosave en attente (M6, tests et
    /// arrêt explicite). Ne bloque pas les commandes en cours d'application.
    pub fn flush_journal(&self) -> Result<(), SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::FlushJournal { reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Lit le diagnostic du renderer de session (backend actif, repli GPU/CPU,
    /// capacités) sans bloquer le thread de rendu au-delà de l'aller-retour de
    /// canal. Utilisé par le pont FFI pour renseigner `SessionSnapshotDto`.
    pub fn renderer_diagnostics(&self) -> Result<RendererDiagnostics, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::RendererDiagnostics { reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())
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

    /// Attache une surface de présentation directe au renderer (thread acteur).
    pub fn attach_viewport_surface(
        &self,
        target: Box<dyn ViewportSurfaceTarget>,
        width: u32,
        height: u32,
    ) -> Result<bool, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::AttachSurface {
                target,
                width,
                height,
                reply,
            })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Reconfigure la surface de présentation directe (thread acteur).
    pub fn resize_viewport_surface(&self, width: u32, height: u32) -> Result<bool, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::ResizeSurface {
                width,
                height,
                reply,
            })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?
    }

    /// Détache la surface de présentation directe (thread acteur).
    pub fn detach_viewport_surface(&self) -> Result<(), SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::DetachSurface { reply })
            .map_err(|_| session_closed())?;
        response.recv().map_err(|_| session_closed())?;
        Ok(())
    }

    /// Compose et présente directement le viewport sur la surface attachée.
    pub fn present_viewport(
        &self,
        request: RenderRequest,
    ) -> Result<ViewportPresent, SessionError> {
        let (reply, response) = mpsc::channel();
        self.tx
            .send(ActorRequest::PresentViewport { request, reply })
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

/// Vrai si la commande peut modifier l'archive documentaire (les réglages
/// d'outil, la vue et les préférences d'interface ne sont pas journalisés).
fn command_needs_journal(command: &SessionCommand) -> bool {
    use SessionCommand as C;
    !matches!(
        command,
        C::SelectTool(_)
            | C::ToggleRulers
            | C::ToggleGrid
            | C::ToggleGuides
            | C::ToggleSnap
            | C::SetWorkspace(_)
            | C::SelectLayer(_)
            | C::ToggleLayerExpanded(_)
            | C::PushHistory { .. }
            | C::SetDocumentLocation { .. }
            | C::RestorePreferences(_)
            | C::SetAutosave(_)
            | C::SetAutosaveSeconds(_)
            | C::SetUndoDepth(_)
            | C::SetLanguage(_)
            | C::SetThemeName(_)
            | C::SetInterpolation(_)
            | C::SetBrushCursor(_)
            | C::SetToolRailSide(_)
            | C::SetCompactPanels(_)
            | C::BeginNodeEdit { .. }
            | C::UpdateNodeDrag { .. }
    )
}

fn run<F>(
    mut state: SessionState,
    mut renderer: Box<dyn Renderer>,
    mut journal: Option<JournalWorker>,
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
        let mut journal_dirty = false;
        let mut autosave_changed = false;
        // `true` quand le cache `latest` contient déjà l'instantané exact de
        // l'état courant (dernier Apply réussi, sans mutation d'état depuis).
        let mut snapshot_fresh = false;
        for request in batch {
            match request {
                ActorRequest::Apply { command, reply } => {
                    let relevant = command_needs_journal(&command);
                    // Les mises à jour transitoires d'un glissement de nœud
                    // ou d'un trait pixel modifient l'état pour le rendu mais
                    // ne publient ni instantané, ni événement, ni journal :
                    // seule la fin du geste (End/Cancel) devient observable.
                    let transient_node = matches!(
                        &*command,
                        SessionCommand::BeginNodeEdit { .. }
                            | SessionCommand::UpdateNodeDrag { .. }
                            | SessionCommand::BeginStroke { .. }
                            | SessionCommand::UpdateStroke { .. }
                    );
                    let affects_autosave = matches!(
                        &*command,
                        SessionCommand::SetAutosave(_) | SessionCommand::SetAutosaveSeconds(_)
                    );
                    let result = state.apply(*command);
                    if affects_autosave && result.is_ok() {
                        autosave_changed = true;
                    }
                    let kind = result.as_ref().ok().copied();
                    if kind.is_some() {
                        if relevant && !transient_node {
                            journal_dirty = true;
                        }
                        if !transient_node {
                            let snapshot = state.snapshot();
                            {
                                let mut guard = latest
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                                *guard = snapshot;
                            }
                            snapshot_fresh = true;
                        } else {
                            snapshot_fresh = false;
                        }
                    } else {
                        snapshot_fresh = false;
                    }
                    let _ = reply.send(result.map(|_| ()));
                    if let Some(kind) = kind {
                        if !transient_node {
                            last_kind = Some(kind);
                        }
                    }
                }
                ActorRequest::Viewport { request, reply } => {
                    // `render_frame` peut générer les tuiles de démonstration
                    // à la demande (donc modifier l'état).
                    snapshot_fresh = false;
                    let _ = reply.send(render_frame(&mut state, &mut *renderer, request));
                }
                ActorRequest::Histogram { reply } => {
                    let document = state.document_model();
                    let result = renderer
                        .render_document(&document)
                        .map(|frame| pixelity_core::histogram::compute(&frame.pixels));
                    let _ = reply.send(result);
                }
                ActorRequest::DocumentFrame { reply } => {
                    snapshot_fresh = false;
                    let result = render_document(&mut state, &mut *renderer);
                    let _ = reply.send(result);
                }
                ActorRequest::LayerPreviewModel {
                    layer_id,
                    size,
                    reply,
                } => {
                    // Peut matérialiser le contenu de démonstration à la
                    // demande ; l'instantané sera rafraîchi au prochain lot.
                    let model = state.layer_preview_model(&layer_id, size);
                    let _ = reply.send(Ok(model));
                }
                ActorRequest::LayerProxyModel { layer_id, reply } => {
                    let model = state.layer_proxy_model(&layer_id);
                    let _ = reply.send(Ok(model));
                }
                ActorRequest::AdjustmentProxyModel { layer_id, reply } => {
                    let model = state.adjustment_proxy_model(&layer_id);
                    let _ = reply.send(Ok(model));
                }
                ActorRequest::Archive { reply } => {
                    let _ = reply.send(Ok(state.to_archive()));
                }
                ActorRequest::RecentArchive { name, reply } => {
                    let _ = reply.send(Ok(state.recent_archive(&name)));
                }
                ActorRequest::RecentEntries { reply } => {
                    let _ = reply.send(Ok(state.recent_entries()));
                }
                ActorRequest::SetJournal {
                    journal: next,
                    reply,
                } => {
                    if let Some(mut old) = journal.take() {
                        old.stop(true);
                    }
                    journal = next.map(|item| {
                        let preferences = state.preferences();
                        JournalWorker::new(
                            item,
                            preferences.autosave,
                            autosave_interval(preferences.autosave_seconds),
                        )
                    });
                    let _ = reply.send(Ok(()));
                }
                ActorRequest::ResetJournal { reply } => {
                    if let Some(mut old) = journal.take() {
                        old.stop(false);
                    }
                    let _ = reply.send(Ok(()));
                }
                ActorRequest::FlushJournal { reply } => {
                    if let Some(worker) = journal.as_ref() {
                        worker.flush();
                    }
                    let _ = reply.send(Ok(()));
                }
                ActorRequest::RendererDiagnostics { reply } => {
                    let _ = reply.send(renderer.diagnostics());
                }
                ActorRequest::AttachSurface {
                    target,
                    width,
                    height,
                    reply,
                } => {
                    let _ = reply.send(renderer.attach_viewport_surface(target, width, height));
                }
                ActorRequest::ResizeSurface {
                    width,
                    height,
                    reply,
                } => {
                    let _ = reply.send(renderer.resize_viewport_surface(width, height));
                }
                ActorRequest::DetachSurface { reply } => {
                    renderer.detach_viewport_surface();
                    let _ = reply.send(());
                }
                ActorRequest::PresentViewport { request, reply } => {
                    snapshot_fresh = false;
                    let _ = reply.send(present_frame(&mut state, &mut *renderer, request));
                }
                ActorRequest::Shutdown => {
                    if let Some(mut worker) = journal.take() {
                        worker.stop(true);
                    }
                    return;
                }
            }
        }

        if autosave_changed {
            if let Some(worker) = journal.as_ref() {
                let preferences = state.preferences();
                worker.configure(
                    preferences.autosave,
                    autosave_interval(preferences.autosave_seconds),
                );
            }
        }

        if journal_dirty && state.document_size().is_some() {
            if let Some(worker) = journal.as_ref() {
                worker.submit(state.generation(), state.to_archive());
            }
        }

        if let Some(kind) = last_kind {
            // Réutilise l'instantané publié par le dernier Apply réussi au lieu
            // de reconstruire entièrement l'état ; seule la copie nécessaire à
            // l'événement est clonée. Si un rendu ou un Apply en échec a pu
            // modifier l'état depuis, on reconstruit une fois pour que `latest`
            // et l'événement restent exacts.
            let snapshot = if snapshot_fresh {
                latest
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .clone()
            } else {
                let snapshot = state.snapshot();
                {
                    let mut guard = latest
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    *guard = snapshot.clone();
                }
                snapshot
            };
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

/// Compose et présente directement une frame sur la surface attachée.
///
/// Même préparation d'état que [`render_frame`] (démo à la demande, zones
/// sales, calque déplacé), mais sans readback de pixels.
fn present_frame(
    state: &mut SessionState,
    renderer: &mut dyn Renderer,
    request: RenderRequest,
) -> Result<ViewportPresent, SessionError> {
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
    renderer.set_moving_layer(state.active_transform_layer());
    renderer.present_viewport(&document, &request)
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
    renderer.set_moving_layer(state.active_transform_layer());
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
                pixelity_core::NewDocumentSpec::square("H", 8),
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
    fn diagnostic_du_renderer_lisible_via_l_acteur() {
        let (mut actor, _events) = actor();
        let diagnostics = actor.renderer_diagnostics().expect("diagnostic");
        assert_eq!(
            diagnostics.active_backend,
            crate::ports::RendererBackend::Null
        );
        assert!(!diagnostics.gpu_available);
        assert!(!diagnostics.fallback_active);
        actor.shutdown();
    }

    struct MemoryJournal(Arc<Mutex<Vec<u64>>>);

    impl DocumentJournal for MemoryJournal {
        fn record(
            &mut self,
            generation: u64,
            _archive: &SessionArchive,
        ) -> Result<(), SessionError> {
            self.0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(generation);
            Ok(())
        }
    }

    fn wait_for_records(records: &Arc<Mutex<Vec<u64>>>, expected: usize) {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let count = records
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .len();
            if count >= expected {
                return;
            }
            assert!(Instant::now() < deadline, "enregistrements absents");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn journal_worker_respecte_activation_et_intervalle() {
        let records = Arc::new(Mutex::new(Vec::new()));
        let mut worker = JournalWorker::new(
            Box::new(MemoryJournal(Arc::clone(&records))),
            true,
            Duration::from_millis(120),
        );

        // Actif : écrit après l'intervalle, pas avant.
        worker.submit(1, SessionArchive::default());
        thread::sleep(Duration::from_millis(30));
        assert!(records.lock().unwrap().is_empty());
        wait_for_records(&records, 1);
        assert_eq!(*records.lock().unwrap(), vec![1]);

        // Désactivé à chaud : soumission conservée pour flush, sans écriture.
        worker.configure(false, Duration::from_millis(30));
        worker.submit(2, SessionArchive::default());
        thread::sleep(Duration::from_millis(120));
        assert_eq!(*records.lock().unwrap(), vec![1]);
        worker.flush();
        assert_eq!(*records.lock().unwrap(), vec![1, 2]);

        // Réactivation avec période courte : l'instantané suivant part seul.
        worker.configure(true, Duration::from_millis(40));
        worker.submit(3, SessionArchive::default());
        wait_for_records(&records, 3);
        assert_eq!(*records.lock().unwrap(), vec![1, 2, 3]);

        // Arrêt sans flush : l'instantané en attente est jeté.
        worker.configure(false, Duration::from_millis(40));
        worker.submit(4, SessionArchive::default());
        worker.stop(false);
        assert_eq!(*records.lock().unwrap(), vec![1, 2, 3]);

        // Un nouvel worker arrêté avec flush écrit l'instantané en attente.
        let records_flush = Arc::new(Mutex::new(Vec::new()));
        let mut worker = JournalWorker::new(
            Box::new(MemoryJournal(Arc::clone(&records_flush))),
            false,
            Duration::from_secs(60),
        );
        worker.submit(5, SessionArchive::default());
        worker.stop(true);
        assert_eq!(*records_flush.lock().unwrap(), vec![5]);
    }

    #[test]
    fn plusieurs_abonnes_ne_bloquent_pas() {
        // Le cache d'instantané est lisible sans passer par le canal.
        let (mut actor, _events) = actor();
        let snapshot = Arc::new(actor.snapshot());
        assert_eq!(snapshot.layers.len(), 5);
        actor.shutdown();
    }

    #[test]
    fn lot_coalesce_un_seul_evenement_et_instantane_final() {
        let (gate_tx, gate_rx) = mpsc::channel::<()>();
        let gate = Arc::new(Mutex::new(Some(gate_rx)));
        let (events_tx, events_rx) = mpsc::channel::<SessionEvent>();
        let mut actor = SessionActor::spawn(move |event| {
            let _ = events_tx.send(event);
            // Fige l'acteur dans la diffusion du premier événement.
            let gate = {
                let mut guard = gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.take()
            };
            if let Some(gate) = gate {
                let _ = gate.recv();
            }
        })
        .expect("acteur de test");

        thread::scope(|scope| {
            let first = scope.spawn(|| {
                actor
                    .dispatch(SessionCommand::ToggleRulers)
                    .expect("première commande")
            });
            let first_event = events_rx
                .recv_timeout(Duration::from_secs(2))
                .expect("premier événement");
            assert_eq!(first_event.generation, 1);
            assert!(first_event.snapshot.show_rulers);

            let batch = scope.spawn(|| {
                actor
                    .dispatch_batch([
                        SessionCommand::ToggleGrid,
                        SessionCommand::AddLayer {
                            kind: pixelity_core::LayerKind::Raster,
                            name: "Calque".to_string(),
                        },
                        SessionCommand::ToggleGuides,
                    ])
                    .expect("lot appliqué")
            });

            // Laisse les trois commandes s'accumuler dans la file pendant que
            // l'acteur est figé, puis libère le lot.
            thread::sleep(Duration::from_millis(100));
            gate_tx.send(()).expect("libère le premier événement");
            first.join().expect("thread première commande");
            batch.join().expect("thread lot");

            let event = events_rx
                .recv_timeout(Duration::from_secs(2))
                .expect("événement du lot");
            assert_eq!(event.generation, 4);
            assert_eq!(event.kind, EventKind::View);
            assert!(event.snapshot.show_rulers);
            assert!(event.snapshot.show_grid);
            assert!(event.snapshot.show_guides);
            assert_eq!(event.snapshot.layers.len(), 6);
            assert_eq!(event.snapshot, actor.snapshot());
            assert!(
                events_rx.try_recv().is_err(),
                "un seul événement doit être diffusé pour le lot"
            );
        });
        actor.shutdown();
    }
}
