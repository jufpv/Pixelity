//! Poignée opaque exposée à Dart et commandes de session.
//!
//! Chaque méthode de commande bloque le thread de travail FFI jusqu'à ce que
//! l'acteur ait appliqué la commande : Dart les enchaîne donc dans l'ordre via
//! une file de `Future`s. Les instantanés arrivent ensuite par le flux.

use std::sync::{Arc, Mutex};

use imagin_app::ports::RenderRequest;
use imagin_app::{SessionActor, SessionCommand, SessionState};
use imagin_core::ExportSettings;
use imagin_render_cpu::CpuRenderer;

use crate::frb_generated::StreamSink;

#[cfg(test)]
use super::dto::EventKindDto;
use super::dto::{
    AdjustmentInfoDto, ExportResultDto, ExportSettingsDto, FrameDto, ImaginError, LayerKindDto,
    NewDocumentSpecDto, RecentDocumentDto, SessionEventDto, SessionSnapshotDto, ViewportRequestDto,
};

type SharedSink = Arc<Mutex<Option<StreamSink<SessionEventDto>>>>;

/// Session Rust possédée par Dart.
///
/// Le type est opaque côté Dart : le handle garde l'acteur (thread dédié) et
/// le puits d'événements partagé. `shutdown` arrête proprement le thread ; le
/// `Drop` de l'acteur fait de même si Dart oublie de l'appeler.
#[flutter_rust_bridge::frb(opaque)]
pub struct SessionHandle {
    actor: Mutex<Option<SessionActor>>,
    sink: SharedSink,
}

impl SessionHandle {
    fn dispatch(&self, command: SessionCommand) -> Result<(), ImaginError> {
        let guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match guard.as_ref() {
            Some(actor) => actor.dispatch(command).map_err(Into::into),
            None => Err(ImaginError {
                code: "session_closed".to_string(),
                message: "La session est fermée.".to_string(),
                detail: None,
            }),
        }
    }
}

/// Crée une session Rust à l'état de démonstration de M1.
///
/// L'acteur possède un [`CpuRenderer`] réel : le viewport est composé sur le
/// thread de session, jamais sur le thread UI. Le puits d'événements est vide
/// tant que Dart n'a pas créé le flux avec [`SessionHandle::listen`] ; les
/// commandes restent applicables entre-temps.
pub fn create_session() -> Result<SessionHandle, ImaginError> {
    let sink: SharedSink = Arc::new(Mutex::new(None));
    let actor_sink = Arc::clone(&sink);
    let actor = SessionActor::spawn_with_renderer(
        SessionState::seeded(),
        Box::new(CpuRenderer::new()),
        move |event| {
            if let Ok(guard) = actor_sink.lock() {
                if let Some(sink) = guard.as_ref() {
                    let _ = sink.add(event.into());
                }
            }
        },
    )
    .map_err(ImaginError::from)?;
    Ok(SessionHandle {
        actor: Mutex::new(Some(actor)),
        sink,
    })
}

impl SessionHandle {
    /// Enregistre le puits du flux d'événements.
    ///
    /// `flutter_rust_bridge` transforme cette méthode en
    /// `Stream<SessionEventDto> listen()` côté Dart. Le mode synchrone garantit
    /// que le puits est enregistré avant le retour de `listen()` : aucune
    /// commande émise ensuite ne peut perdre son événement.
    #[flutter_rust_bridge::frb(sync)]
    pub fn listen(&self, sink: StreamSink<SessionEventDto>) {
        let mut guard = self
            .sink
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(sink);
    }

    /// Dernier instantané publié par l'acteur.
    #[flutter_rust_bridge::frb(sync)]
    pub fn snapshot(&self) -> SessionSnapshotDto {
        let guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match guard.as_ref() {
            Some(actor) => actor.snapshot().into(),
            None => synthese_vide(),
        }
    }

    /// Demande un export (simulé en M2).
    pub fn export(&self, settings: ExportSettingsDto) -> Result<ExportResultDto, ImaginError> {
        let settings: ExportSettings = settings.into();
        let guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match guard.as_ref() {
            Some(actor) => actor.export(settings).map(Into::into).map_err(Into::into),
            None => Err(session_closed()),
        }
    }

    /// Compose une frame du viewport demandé.
    ///
    /// La commande est sérialisée avec les autres : la frame reflète donc
    /// toujours l'état laissé par les commandes précédentes. La génération de
    /// session est lue après le rendu et reportée dans la frame.
    pub fn request_viewport(&self, request: ViewportRequestDto) -> Result<FrameDto, ImaginError> {
        let render_request = RenderRequest {
            viewport: request.into(),
            dirty: Vec::new(),
        };
        let guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(actor) = guard.as_ref() else {
            return Err(session_closed());
        };
        let frame = actor
            .render_viewport(render_request)
            .map_err(ImaginError::from)?;
        let generation = actor.snapshot().generation;
        let mut dto = FrameDto::from(frame);
        dto.generation = generation;
        Ok(dto)
    }

    /// Arrête le thread de session.
    #[flutter_rust_bridge::frb(sync)]
    pub fn shutdown(&self) {
        let mut guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(mut actor) = guard.take() {
            actor.shutdown();
        }
    }

    // --- document ---------------------------------------------------------

    /// Crée un document et réinitialise la session.
    pub fn create_document(&self, spec: NewDocumentSpecDto) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::CreateDocument(spec.into()))
    }

    /// Ouvre un document récent.
    pub fn open_recent(&self, recent: RecentDocumentDto) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::OpenRecent(recent.into()))
    }

    /// Ferme le document courant.
    pub fn close_document(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::CloseDocument)
    }

    // --- outils et vue ----------------------------------------------------

    /// Sélectionne un outil.
    pub fn select_tool(&self, id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SelectTool(id))
    }

    /// Affiche ou masque les règles.
    pub fn toggle_rulers(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ToggleRulers)
    }

    /// Affiche ou masque la grille.
    pub fn toggle_grid(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ToggleGrid)
    }

    /// Affiche ou masque les repères.
    pub fn toggle_guides(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ToggleGuides)
    }

    /// Active ou désactive le magnétisme.
    pub fn toggle_snap(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ToggleSnap)
    }

    /// Change d'espace de travail.
    pub fn set_workspace(&self, name: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetWorkspace(name))
    }

    // --- calques ----------------------------------------------------------

    /// Sélectionne un calque.
    pub fn select_layer(&self, id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SelectLayer(id))
    }

    /// Inverse la visibilité d'un calque.
    pub fn toggle_layer_visibility(&self, id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ToggleLayerVisibility(id))
    }

    /// Inverse le verrouillage d'un calque.
    pub fn toggle_layer_lock(&self, id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ToggleLayerLock(id))
    }

    /// Inverse l'état déplié d'un groupe.
    pub fn toggle_layer_expanded(&self, id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ToggleLayerExpanded(id))
    }

    /// Change l'opacité d'un calque.
    pub fn set_layer_opacity(&self, id: String, value: f64) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetLayerOpacity {
            id,
            value: value as f32,
        })
    }

    /// Change le mode de fusion d'un calque.
    pub fn set_layer_blend(&self, id: String, mode: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetLayerBlend { id, mode })
    }

    /// Renomme un calque.
    pub fn rename_layer(&self, id: String, name: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::RenameLayer { id, name })
    }

    /// Ajoute un calque après le calque sélectionné.
    pub fn add_layer(&self, kind: LayerKindDto, name: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::AddLayer {
            kind: kind.into(),
            name,
        })
    }

    /// Duplique un calque.
    pub fn duplicate_layer(&self, id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::DuplicateLayer(id))
    }

    /// Supprime un calque.
    pub fn delete_layer(&self, id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::DeleteLayer(id))
    }

    /// Ajoute un groupe en tête de pile.
    pub fn add_group(&self, name: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::AddGroup(name))
    }

    /// Ajoute un masque à un calque.
    pub fn add_mask(&self, id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::AddMask(id))
    }

    /// Déplace un calque dans la pile.
    pub fn move_layer(&self, id: String, delta: i32) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::MoveLayer { id, delta })
    }

    // --- descripteurs -----------------------------------------------------

    /// Enregistre une valeur numérique de contrôle.
    pub fn set_number(
        &self,
        owner_id: String,
        control_id: String,
        value: f64,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetNumber {
            owner_id,
            control_id,
            value,
        })
    }

    /// Enregistre une valeur de choix de contrôle.
    pub fn set_choice(
        &self,
        owner_id: String,
        control_id: String,
        value: String,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetChoice {
            owner_id,
            control_id,
            value,
        })
    }

    /// Réinitialise les contrôles d'un propriétaire.
    pub fn reset_owner(&self, owner_id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ResetOwner(owner_id))
    }

    // --- réglages ---------------------------------------------------------

    /// Applique un réglage.
    pub fn apply_adjustment(&self, info: AdjustmentInfoDto) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ApplyAdjustment(info.into()))
    }

    /// Retire un réglage.
    pub fn remove_adjustment(&self, instance_id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::RemoveAdjustment(instance_id))
    }

    /// Active ou désactive un réglage.
    pub fn toggle_adjustment(&self, instance_id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ToggleAdjustment(instance_id))
    }

    // --- historique -------------------------------------------------------

    /// Annule la dernière commande.
    pub fn undo(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::Undo)
    }

    /// Rétablit la commande annulée.
    pub fn redo(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::Redo)
    }

    /// Saute à un état d'historique.
    pub fn jump_history(&self, index: i64) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::JumpHistory(index))
    }

    /// Journalise une action déclenchée par l'interface.
    pub fn push_history(&self, label: String, icon: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::PushHistory { label, icon })
    }

    // --- préférences ------------------------------------------------------

    /// Active ou désactive l'enregistrement automatique.
    pub fn set_autosave(&self, value: bool) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetAutosave(value))
    }

    /// Change la période d'enregistrement automatique.
    pub fn set_autosave_seconds(&self, seconds: u32) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetAutosaveSeconds(seconds))
    }

    /// Change la profondeur d'historique.
    pub fn set_undo_depth(&self, depth: u32) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetUndoDepth(depth))
    }

    /// Change la langue.
    pub fn set_language(&self, value: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetLanguage(value))
    }

    /// Change le thème.
    pub fn set_theme_name(&self, value: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetThemeName(value))
    }

    /// Change l'interpolation d'affichage.
    pub fn set_interpolation(&self, value: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetInterpolation(value))
    }

    /// Affiche ou masque le curseur de pinceau.
    pub fn set_brush_cursor(&self, value: bool) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetBrushCursor(value))
    }

    /// Change le côté du rail d'outils.
    pub fn set_tool_rail_side(&self, value: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetToolRailSide(value))
    }

    /// Active ou désactive les panneaux compacts.
    pub fn set_compact_panels(&self, value: bool) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetCompactPanels(value))
    }
}

fn session_closed() -> ImaginError {
    ImaginError {
        code: "session_closed".to_string(),
        message: "La session est fermée.".to_string(),
        detail: None,
    }
}

/// Instantané neutre utilisé si le handle a déjà été arrêté.
fn synthese_vide() -> SessionSnapshotDto {
    SessionSnapshotDto {
        generation: 0,
        document: None,
        layers: Vec::new(),
        selected_layer: None,
        recents: Vec::new(),
        active_tool: String::new(),
        show_rulers: false,
        show_grid: false,
        show_guides: false,
        snap_enabled: false,
        workspace: String::new(),
        applied_adjustments: Vec::new(),
        history: Vec::new(),
        history_index: -1,
        can_undo: false,
        can_redo: false,
        preview: Default::default(),
        preferences: super::dto::PreferencesDto {
            autosave: false,
            autosave_seconds: 0,
            language: String::new(),
            theme_name: String::new(),
            interpolation: String::new(),
            brush_cursor: false,
            tool_rail_side: String::new(),
            compact_panels: false,
        },
        undo_depth: 0,
        controls: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn handle_with_events() -> (SessionHandle, mpsc::Receiver<SessionEventDto>) {
        let (tx, rx) = mpsc::channel();
        let actor = SessionActor::spawn(move |event| {
            let _ = tx.send(event.into());
        })
        .expect("acteur de test");
        (
            SessionHandle {
                actor: Mutex::new(Some(actor)),
                sink: Arc::new(Mutex::new(None)),
            },
            rx,
        )
    }

    #[test]
    fn graine_identique_a_m1() {
        let handle = create_session().expect("session");
        let snapshot = handle.snapshot();
        let document = snapshot.document.expect("document");
        assert_eq!(document.name, "Painted Hills");
        assert_eq!(snapshot.layers.len(), 5);
        assert_eq!(snapshot.history.len(), 5);
        assert_eq!(snapshot.history_index, 4);
        assert!(snapshot.can_undo);
        assert_eq!(snapshot.applied_adjustments.len(), 1);
        assert_eq!(snapshot.recents.len(), 4);
        assert_eq!(snapshot.active_tool, "brush");
        assert_eq!(snapshot.workspace, "Édition photo");
        handle.shutdown();
    }

    #[test]
    fn commande_produit_evenement_et_instantane() {
        let (handle, events) = handle_with_events();
        handle
            .dispatch(SessionCommand::ToggleRulers)
            .expect("dispatch");
        let event = events.recv_timeout(Duration::from_secs(1)).expect("event");
        assert_eq!(event.kind, EventKindDto::View);
        assert!(event.snapshot.show_rulers);
        assert_eq!(event.generation, 1);
        assert!(handle.snapshot().show_rulers);
        handle.shutdown();
    }

    #[test]
    fn erreur_typee_remontee() {
        let handle = create_session().expect("session");
        let error = handle.jump_history(99).expect_err("index invalide");
        assert_eq!(error.code, "invalid_history_index");
        handle.shutdown();
    }

    #[test]
    fn commandes_de_calque_et_de_reglage() {
        let handle = create_session().expect("session");
        handle
            .set_layer_opacity("l-bg".to_string(), 0.4)
            .expect("opacité");
        let layer = handle
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == "l-bg")
            .expect("calque");
        assert!((layer.opacity - 0.4).abs() < f32::EPSILON);

        handle
            .add_layer(LayerKindDto::Raster, "Calque".to_string())
            .expect("ajout");
        assert_eq!(handle.snapshot().layers.len(), 6);

        handle
            .apply_adjustment(AdjustmentInfoDto {
                id: "exposure".to_string(),
                name: "Exposition".to_string(),
                category: "Lumière".to_string(),
                summary: "Luminosité globale".to_string(),
            })
            .expect("réglage");
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.applied_adjustments.len(), 2);
        assert_eq!(snapshot.layers[0].name, "Réglage — Exposition");

        handle
            .set_number("adj:adj-1".to_string(), "exposure".to_string(), 0.75)
            .expect("valeur");
        assert!((handle.snapshot().preview.exposure - 0.75).abs() < 1e-9);
        handle.shutdown();
    }

    #[test]
    fn historique_annule_retablit_et_saute() {
        let handle = create_session().expect("session");
        handle
            .push_history("Test".to_string(), "circle".to_string())
            .expect("push");
        assert_eq!(handle.snapshot().history_index, 5);
        handle.undo().expect("undo");
        assert_eq!(handle.snapshot().history_index, 4);
        handle.redo().expect("redo");
        assert_eq!(handle.snapshot().history_index, 5);
        handle.jump_history(0).expect("jump");
        assert_eq!(handle.snapshot().history_index, 0);
        handle.shutdown();
    }

    #[test]
    fn export_et_session_fermee() {
        let handle = create_session().expect("session");
        let result = handle
            .export(ExportSettingsDto {
                format: "png".to_string(),
                quality: 0.9,
                scale: 1.0,
                profile: "sRGB".to_string(),
                keep_metadata: true,
                transparent: true,
            })
            .expect("export");
        assert!(result
            .message
            .starts_with("Export simulé — Painted Hills.png"));
        assert_eq!(result.width, 5472);
        handle.shutdown();
        let error = handle.undo().expect_err("session fermée");
        assert_eq!(error.code, "session_closed");
    }

    #[test]
    fn preferences_et_controles() {
        let handle = create_session().expect("session");
        handle
            .set_choice(
                "adj:adj-1".to_string(),
                "mode".to_string(),
                "Doux".to_string(),
            )
            .expect("choix");
        handle.set_autosave(false).expect("autosave");
        handle.set_autosave_seconds(30).expect("secondes");
        handle.set_undo_depth(10).expect("profondeur");
        handle.set_language("English".to_string()).expect("langue");
        handle.set_theme_name("Clair".to_string()).expect("thème");
        handle
            .set_interpolation("Bilinéaire".to_string())
            .expect("interpolation");
        handle.set_brush_cursor(false).expect("curseur");
        handle
            .set_tool_rail_side("Droite".to_string())
            .expect("rail");
        handle.set_compact_panels(true).expect("panneaux");
        let snapshot = handle.snapshot();
        assert!(!snapshot.preferences.autosave);
        assert_eq!(snapshot.preferences.autosave_seconds, 30);
        assert_eq!(snapshot.undo_depth, 10);
        assert_eq!(snapshot.preferences.language, "English");
        assert_eq!(snapshot.preferences.theme_name, "Clair");
        assert_eq!(snapshot.preferences.interpolation, "Bilinéaire");
        assert!(!snapshot.preferences.brush_cursor);
        assert_eq!(snapshot.preferences.tool_rail_side, "Droite");
        assert!(snapshot.preferences.compact_panels);
        assert_eq!(snapshot.controls.len(), 1);
        handle.shutdown();
    }

    #[test]
    fn fermeture_document_puis_export_type() {
        let handle = create_session().expect("session");
        handle.close_document().expect("fermeture");
        assert!(handle.snapshot().document.is_none());
        let error = handle
            .export(ExportSettingsDto {
                format: "png".to_string(),
                quality: 1.0,
                scale: 1.0,
                profile: "sRGB".to_string(),
                keep_metadata: true,
                transparent: true,
            })
            .expect_err("aucun document");
        assert_eq!(error.code, "no_document");
        handle.shutdown();
    }

    fn viewport_32() -> ViewportRequestDto {
        ViewportRequestDto {
            x: 0.0,
            y: 0.0,
            width: 512.0,
            height: 512.0,
            out_width: 32,
            out_height: 32,
        }
    }

    #[test]
    fn frame_de_viewport_non_nulle() {
        let handle = create_session().expect("session");
        let frame = handle.request_viewport(viewport_32()).expect("frame");
        assert_eq!((frame.width, frame.height), (32, 32));
        assert_eq!(frame.pixels.len(), 32 * 32 * 4);
        assert!(
            frame.pixels.iter().any(|value| *value != 0),
            "la frame de démonstration ne doit pas être vide"
        );
        assert!(frame.revision > 0);
        assert!(!frame.dirty.is_empty());
        handle.shutdown();
    }

    #[test]
    fn frame_apres_creation_de_document_reste_coherente() {
        let handle = create_session().expect("session");
        handle
            .create_document(NewDocumentSpecDto {
                name: "Rendu".to_string(),
                width: 512,
                height: 512,
                resolution: 72.0,
                color_space: "sRGB".to_string(),
                bit_depth: 8,
                background: "Blanc".to_string(),
            })
            .expect("document");
        let frame = handle.request_viewport(viewport_32()).expect("frame");
        assert_eq!((frame.width, frame.height), (32, 32));
        assert_eq!(frame.pixels.len(), 32 * 32 * 4);
        assert_eq!(frame.generation, handle.snapshot().generation);
        assert!(frame.revision > 0);
        handle.shutdown();
    }

    #[test]
    fn viewport_apres_arret_est_type() {
        let handle = create_session().expect("session");
        handle.shutdown();
        let error = handle
            .request_viewport(viewport_32())
            .expect_err("session fermée");
        assert_eq!(error.code, "session_closed");
    }
}
