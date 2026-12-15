//! Poignée opaque exposée à Dart et commandes de session.
//!
//! Chaque méthode de commande bloque le thread de travail FFI jusqu'à ce que
//! l'acteur ait appliqué la commande : Dart les enchaîne donc dans l'ordre via
//! une file de `Future`s. Les instantanés arrivent ensuite par le flux.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use imagin_app::ports::{DocumentJournal, RenderRequest};
use imagin_app::{SessionActor, SessionArchive, SessionCommand, SessionSnapshot, SessionState};
use imagin_core::{
    ColorProfile, ContentMap, ControlStore, Document, ExportSettings, Layer, LayerKind, Rgba8,
    TileGrid,
};
use imagin_io::{DecodedImage, EncodeOptions, ImageFormat, WalJournal};
use imagin_render_cpu::CpuRenderer;

use crate::frb_generated::StreamSink;

#[cfg(test)]
use super::dto::EventKindDto;
use super::dto::{
    AdjustmentInfoDto, ControlChoiceDto, ControlNumberDto, ExportFileDto, ExportResultDto,
    ExportSettingsDto, FrameDto, HistogramDto, ImaginError, LayerKindDto, NewDocumentSpecDto,
    PointDto, RecentDocumentDto, SessionEventDto, SessionSnapshotDto, StrokeSampleDto,
    TransformDto, ViewportRequestDto,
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
    /// Cache d'instantanés partagé avec l'acteur : `snapshot()` peut le lire
    /// sans attendre la fin d'une commande en cours.
    latest: Arc<Mutex<SessionSnapshot>>,
    /// Répertoire de stockage et d'autosave configuré par Dart (M6).
    storage_dir: Mutex<Option<PathBuf>>,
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
    let latest = actor.snapshot_cache();
    Ok(SessionHandle {
        actor: Mutex::new(Some(actor)),
        sink,
        latest,
        storage_dir: Mutex::new(None),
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
        self.latest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
            .into()
    }

    /// Demande un export réel et retourne uniquement le libellé et les
    /// dimensions (compatibilité avec le contrat 0.5.0).
    pub fn export(&self, settings: ExportSettingsDto) -> Result<ExportResultDto, ImaginError> {
        self.export_document_bytes(settings).map(Into::into)
    }

    /// Encode réellement le document courant dans le format demandé (M6).
    ///
    /// Compose le document à l'échelle 1:1 via l'acteur, rééchantillonne à
    /// l'échelle demandée, convertit le profil colorimétrique puis encode avec
    /// `imagin-io`. Les formats non pris en charge (`pdf`, `psd`, `svg`,
    /// `heic`…) et les profils inconnus renvoient une erreur typée.
    pub fn export_document_bytes(
        &self,
        settings: ExportSettingsDto,
    ) -> Result<ExportFileDto, ImaginError> {
        let core_settings: ExportSettings = settings.clone().into();
        let format = ImageFormat::parse(&settings.format)
            .filter(|format| !matches!(format, ImageFormat::Heic))
            .ok_or_else(|| ImaginError {
                code: "unsupported_format".to_string(),
                message: format!("Format d'export non pris en charge : {}", settings.format),
                detail: None,
            })?;
        let target_profile =
            ColorProfile::parse_label(&settings.profile).ok_or_else(|| ImaginError {
                code: "invalid_profile".to_string(),
                message: format!("Profil colorimétrique inconnu : {}", settings.profile),
                detail: None,
            })?;
        let quality = if settings.quality.is_finite() {
            settings.quality.clamp(0.0, 1.0) as f32
        } else {
            0.9
        };

        let (document_name, frame) = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            let archive = actor.archive().map_err(ImaginError::from)?;
            let Some(document) = archive.document else {
                return Err(no_document());
            };
            let frame = actor.render_document().map_err(ImaginError::from)?;
            (document.name, frame)
        };
        if frame.width == 0
            || frame.height == 0
            || frame.pixels.len() != frame.width as usize * frame.height as usize * 4
        {
            return Err(ImaginError {
                code: "invalid_render".to_string(),
                message: "Frame de document invalide.".to_string(),
                detail: None,
            });
        }

        let scale = if settings.scale.is_finite() {
            settings.scale.clamp(0.01, 4.0)
        } else {
            1.0
        };
        let width = ((frame.width as f64 * scale).round().max(1.0)) as u32;
        let height = ((frame.height as f64 * scale).round().max(1.0)) as u32;
        let mut pixels = if width == frame.width && height == frame.height {
            frame.pixels
        } else {
            imagin_core::resample_nearest(&frame.pixels, frame.width, frame.height, width, height)
        };
        if target_profile != ColorProfile::Srgb {
            pixels = imagin_color::convert_rgba8(&pixels, ColorProfile::Srgb, target_profile)
                .map_err(ImaginError::from)?;
        }

        let options = EncodeOptions {
            format,
            quality,
            keep_metadata: settings.keep_metadata,
            transparent: settings.transparent,
        };
        let bytes =
            imagin_io::encode_image(width, height, &pixels, &options).map_err(ImaginError::from)?;
        let file_name = format!("{document_name}.{}", format.extension());
        let message = format!(
            "Export — {file_name} ({width} px de large, {})",
            core_settings.summary()
        );
        Ok(ExportFileDto {
            bytes,
            file_name,
            mime_type: format.mime().to_string(),
            message,
            width,
            height,
        })
    }

    /// Sérialise le document courant au format natif `.imgn` (M6).
    pub fn save_native_document(&self) -> Result<Vec<u8>, ImaginError> {
        let archive = {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor.archive().map_err(ImaginError::from)?
        };
        imagin_io::write_archive(&archive).map_err(ImaginError::from)
    }

    /// Ouvre des octets bruts : archive `.imgn` (ZIP) ou image décodable (M6).
    pub fn open_document_bytes(
        &self,
        bytes: Vec<u8>,
        file_name: String,
    ) -> Result<(), ImaginError> {
        let lower_name = file_name.to_ascii_lowercase();
        let is_archive =
            bytes.starts_with(&[0x50, 0x4B, 0x03, 0x04]) || lower_name.ends_with(".imgn");
        let archive = if is_archive {
            imagin_io::read_archive(&bytes).map_err(ImaginError::from)?
        } else {
            let decoded = imagin_io::decode_image(&bytes).map_err(ImaginError::from)?;
            archive_from_decoded(decoded, &file_name)?
        };
        self.dispatch(SessionCommand::OpenArchive(archive))
    }

    /// Configure le répertoire de stockage et branche le journal WAL (M6).
    pub fn set_storage_dir(&self, directory: String) -> Result<(), ImaginError> {
        let directory = PathBuf::from(directory);
        std::fs::create_dir_all(&directory).map_err(|error| ImaginError {
            code: "storage_error".to_string(),
            message: format!("Impossible de créer le répertoire de stockage : {error}"),
            detail: Some(error.to_string()),
        })?;
        let wal_path = directory.join("autosave.imgn.wal");
        let journal = WalJournal::new(wal_path);
        {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor
                .set_journal(Some(Box::new(journal) as Box<dyn DocumentJournal>))
                .map_err(ImaginError::from)?;
        }
        *self
            .storage_dir
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(directory);
        Ok(())
    }

    /// Reprend la dernière archive valide du journal WAL, si elle existe (M6).
    pub fn recover_autosave(&self) -> Result<bool, ImaginError> {
        let directory = self
            .storage_dir
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let Some(directory) = directory else {
            return Ok(false);
        };
        let wal_path = directory.join("autosave.imgn.wal");
        if !wal_path.exists() {
            return Ok(false);
        }
        let archive = WalJournal::new(wal_path)
            .recover_archive()
            .map_err(ImaginError::from)?;
        match archive {
            Some(archive) => {
                self.dispatch(SessionCommand::OpenArchive(archive))?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Force l'écriture immédiate de l'instantané d'autosave en attente.
    pub fn flush_autosave(&self) -> Result<(), ImaginError> {
        let guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(actor) = guard.as_ref() else {
            return Err(session_closed());
        };
        actor.flush_journal().map_err(ImaginError::from)
    }

    /// Tronque le journal d'autosave puis le réattache (après sauvegarde).
    pub fn reset_autosave(&self) -> Result<(), ImaginError> {
        {
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor.reset_journal().map_err(ImaginError::from)?;
        }
        let directory = self
            .storage_dir
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(directory) = directory {
            let wal_path = directory.join("autosave.imgn.wal");
            if wal_path.exists() {
                let mut journal = WalJournal::new(wal_path.clone());
                journal.reset().map_err(ImaginError::from)?;
            }
            let guard = self
                .actor
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(actor) = guard.as_ref() else {
                return Err(session_closed());
            };
            actor
                .set_journal(Some(
                    Box::new(WalJournal::new(wal_path)) as Box<dyn DocumentJournal>
                ))
                .map_err(ImaginError::from)?;
        }
        Ok(())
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

    // --- sélections (M4) --------------------------------------------------

    /// Sélectionne un rectangle (coordonnées du document affiché).
    #[allow(clippy::too_many_arguments)]
    pub fn select_rectangle(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        feather: f32,
        mode: String,
        antialias: bool,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SelectRectangle {
            x,
            y,
            width,
            height,
            feather,
            mode,
            antialias,
        })
    }

    /// Sélectionne une ellipse inscrite dans un rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn select_ellipse(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        feather: f32,
        mode: String,
        antialias: bool,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SelectEllipse {
            x,
            y,
            width,
            height,
            feather,
            mode,
            antialias,
        })
    }

    /// Sélection au lasso libre.
    pub fn select_lasso(
        &self,
        points: Vec<PointDto>,
        smooth: f32,
        feather: f32,
        mode: String,
        antialias: bool,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SelectLasso {
            points: points.into_iter().map(Into::into).collect(),
            smooth,
            feather,
            mode,
            antialias,
        })
    }

    /// Sélection polygonale.
    pub fn select_polygon(
        &self,
        points: Vec<PointDto>,
        feather: f32,
        mode: String,
        antialias: bool,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SelectPolygon {
            points: points.into_iter().map(Into::into).collect(),
            feather,
            mode,
            antialias,
        })
    }

    /// Baguette magique.
    #[allow(clippy::too_many_arguments)]
    pub fn magic_wand(
        &self,
        x: i32,
        y: i32,
        tolerance: f32,
        contiguous: bool,
        sample_all: bool,
        feather: f32,
        mode: String,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::MagicWand {
            x,
            y,
            tolerance,
            contiguous,
            sample_all,
            feather,
            mode,
        })
    }

    /// Sélection par plage de couleurs.
    #[allow(clippy::too_many_arguments)]
    pub fn color_range_select(
        &self,
        x: i32,
        y: i32,
        range: f32,
        smoothness: f32,
        sample_all: bool,
        mode: String,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ColorRangeSelect {
            x,
            y,
            range,
            smoothness,
            sample_all,
            mode,
        })
    }

    /// Inverse la sélection active.
    pub fn invert_selection(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::InvertSelection)
    }

    /// Adoucit le contour de la sélection active.
    pub fn feather_selection(&self, radius: f32) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::FeatherSelection { radius })
    }

    /// Dilate la sélection active.
    pub fn grow_selection(&self, radius: i32) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::GrowSelection { radius })
    }

    /// Contracte la sélection active.
    pub fn shrink_selection(&self, radius: i32) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ShrinkSelection { radius })
    }

    /// Efface la sélection active.
    pub fn clear_selection(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ClearSelection)
    }

    /// Convertit la sélection active en masque du calque.
    pub fn mask_from_selection(&self, layer_id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::MaskFromSelection { layer_id })
    }

    // --- peinture (M4) ----------------------------------------------------

    /// Change la couleur d'avant-plan (ARGB 0xAARRGGBB).
    pub fn set_foreground_color(&self, color: u32) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetForegroundColor(color))
    }

    /// Démarre un trait avec l'outil actif.
    pub fn begin_stroke(
        &self,
        x: f32,
        y: f32,
        pressure: f32,
        tilt_x: f32,
        tilt_y: f32,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::BeginStroke {
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
        })
    }

    /// Poursuit le trait en cours.
    pub fn update_stroke(
        &self,
        x: f32,
        y: f32,
        pressure: f32,
        tilt_x: f32,
        tilt_y: f32,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::UpdateStroke {
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
        })
    }

    /// Termine le trait en cours.
    pub fn end_stroke(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::EndStroke)
    }

    /// Rejoue un trait complet (début, échantillons, fin) en un seul lot.
    ///
    /// Utilisé par l'aperçu local Dart : le geste est dessiné immédiatement
    /// côté interface puis appliqué au cœur en une seule transaction, sans
    /// bloquer le thread UI ni multiplier les événements de session.
    pub fn commit_stroke(&self, samples: Vec<StrokeSampleDto>) -> Result<(), ImaginError> {
        let mut iter = samples.into_iter();
        let Some(first) = iter.next() else {
            return Ok(());
        };
        let guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(actor) = guard.as_ref() else {
            return Err(ImaginError {
                code: "session_closed".to_string(),
                message: "La session est fermée.".to_string(),
                detail: None,
            });
        };
        let mut commands = Vec::new();
        commands.push(SessionCommand::BeginStroke {
            x: first.x,
            y: first.y,
            pressure: first.pressure,
            tilt_x: first.tilt_x,
            tilt_y: first.tilt_y,
        });
        for sample in iter {
            commands.push(SessionCommand::UpdateStroke {
                x: sample.x,
                y: sample.y,
                pressure: sample.pressure,
                tilt_x: sample.tilt_x,
                tilt_y: sample.tilt_y,
            });
        }
        commands.push(SessionCommand::EndStroke);
        actor.dispatch_batch(commands).map_err(Into::into)
    }

    /// Annule le trait en cours sans entrée d'historique.
    pub fn cancel_stroke(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::CancelStroke)
    }

    // --- recadrage et transformation (M4) ---------------------------------

    /// Applique un recadrage non destructif avec redressement.
    pub fn apply_crop(
        &self,
        x: f32,
        y: f32,
        width: u32,
        height: u32,
        angle_degrees: f32,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ApplyCrop {
            x,
            y,
            width,
            height,
            angle_degrees,
        })
    }

    /// Rétablit le canevas source entier.
    pub fn clear_crop(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ClearCrop)
    }

    /// Démarre un geste de déplacement interactif coalescé.
    pub fn begin_layer_transform(&self, id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::BeginLayerTransform { id })
    }

    /// Met à jour le déplacement cumulé du geste en cours.
    pub fn update_layer_transform(&self, id: String, dx: f32, dy: f32) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::UpdateLayerTransform { id, dx, dy })
    }

    /// Termine le geste de déplacement interactif.
    pub fn end_layer_transform(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::EndLayerTransform)
    }

    /// Annule le geste de déplacement interactif et restaure l'état initial.
    pub fn cancel_layer_transform(&self) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::CancelLayerTransform)
    }

    /// Définit la transformation affine d'un calque.
    pub fn set_layer_transform(
        &self,
        id: String,
        transform: TransformDto,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetLayerTransform {
            id,
            transform: transform.into(),
        })
    }

    /// Translate un calque.
    pub fn translate_layer(&self, id: String, dx: f32, dy: f32) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::TranslateLayer { id, dx, dy })
    }

    /// Retourne un calque horizontalement ou verticalement.
    pub fn flip_layer(&self, id: String, horizontal: bool) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::FlipLayer { id, horizontal })
    }

    /// Tourne un calque autour de son centre.
    pub fn rotate_layer(&self, id: String, degrees: f32) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::RotateLayer { id, degrees })
    }

    /// Remet la transformation d'un calque à l'identité.
    pub fn reset_layer_transform(&self, id: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ResetLayerTransform { id })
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

    /// Applique un réglage et fixe ses dérogations initiales en une commande.
    pub fn apply_adjustment_with_controls(
        &self,
        info: AdjustmentInfoDto,
        numbers: Vec<ControlNumberDto>,
        choices: Vec<ControlChoiceDto>,
    ) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::ApplyAdjustmentWithControls {
            info: info.into(),
            numbers: numbers.into_iter().map(Into::into).collect(),
            choices: choices.into_iter().map(Into::into).collect(),
        })
    }

    /// Active ou désactive le contournement des réglages (avant/après).
    pub fn set_preview_bypass(&self, enabled: bool) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetPreviewBypass(enabled))
    }

    /// Change le profil colorimétrique du document.
    pub fn set_document_profile(&self, profile: String) -> Result<(), ImaginError> {
        self.dispatch(SessionCommand::SetDocumentProfile(profile))
    }

    /// Calcule l'histogramme de l'image composée courante.
    ///
    /// Bloquant sur le thread de travail FFI comme l'export ; les commandes
    /// précédentes sont appliquées avant que la requête ne soit traitée.
    pub fn request_histogram(&self) -> Result<HistogramDto, ImaginError> {
        let guard = self
            .actor
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(actor) = guard.as_ref() else {
            return Err(session_closed());
        };
        actor
            .histogram()
            .map(HistogramDto::from)
            .map_err(Into::into)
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

fn no_document() -> ImaginError {
    ImaginError {
        code: "no_document".to_string(),
        message: "Aucun document ouvert.".to_string(),
        detail: None,
    }
}

/// Construit une archive de document depuis une image décodée (import M6).
fn archive_from_decoded(
    decoded: DecodedImage,
    file_name: &str,
) -> Result<SessionArchive, ImaginError> {
    let DecodedImage {
        width,
        height,
        pixels,
        metadata,
    } = decoded;
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels_count| pixels_count.checked_mul(4))
        .ok_or_else(|| ImaginError {
            code: "invalid_image".to_string(),
            message: "Dimensions d'image décodée invalides.".to_string(),
            detail: None,
        })?;
    if width == 0 || height == 0 || pixels.len() != expected {
        return Err(ImaginError {
            code: "invalid_image".to_string(),
            message: "Dimensions ou pixels décodés incohérents.".to_string(),
            detail: None,
        });
    }
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(str::trim)
        .filter(|stem| !stem.is_empty())
        .unwrap_or("document")
        .to_string();
    let resolution = metadata
        .resolution_dpi
        .filter(|dpi| dpi.is_finite() && *dpi > 0.0)
        .unwrap_or(72.0);
    let color_space = metadata
        .color_space
        .filter(|profile| !profile.trim().is_empty())
        .unwrap_or_else(|| "sRGB".to_string());
    let document = Document {
        name: stem,
        width,
        height,
        resolution,
        color_space,
        bit_depth: 8,
        dirty: false,
        seed: 1,
    };
    let layer = Layer::new("l-1", "Image", LayerKind::Raster)
        .with_subtitle(format!("{width} × {height} px"));
    let grid = TileGrid::from_fn(width, height, |x, y| {
        let offset = ((y as usize) * width as usize + x as usize) * 4;
        Rgba8::new(
            pixels[offset],
            pixels[offset + 1],
            pixels[offset + 2],
            pixels[offset + 3],
        )
    });
    let mut content = ContentMap::new();
    content.set_raster("l-1", Arc::new(grid));
    Ok(SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers: vec![layer],
        selected_layer: Some("l-1".to_string()),
        content,
        applied_adjustments: Vec::new(),
        controls: ControlStore::new(),
        source_width: width,
        source_height: height,
        crop: None,
        selection: None,
        foreground_color: Rgba8::from_hex(0xF2_E6_D8_FF),
        preview_bypass: false,
    })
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
        let latest = actor.snapshot_cache();
        (
            SessionHandle {
                actor: Mutex::new(Some(actor)),
                sink: Arc::new(Mutex::new(None)),
                latest,
                storage_dir: Mutex::new(None),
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

    fn small_document(handle: &SessionHandle, name: &str, width: u32, height: u32) {
        handle
            .create_document(NewDocumentSpecDto {
                name: name.to_string(),
                width,
                height,
                resolution: 72.0,
                color_space: "sRGB".to_string(),
                bit_depth: 8,
                background: "Transparent".to_string(),
            })
            .expect("document");
    }

    fn paint_red(handle: &SessionHandle) {
        handle.set_foreground_color(0xFFFF0000).expect("couleur");
        handle
            .set_number("tool:brush".to_string(), "size".to_string(), 8.0)
            .expect("taille");
        handle
            .set_number("tool:brush".to_string(), "hardness".to_string(), 1.0)
            .expect("dureté");
        handle
            .set_number("tool:brush".to_string(), "opacity".to_string(), 1.0)
            .expect("opacité");
        handle
            .set_number("tool:brush".to_string(), "flow".to_string(), 1.0)
            .expect("flux");
        handle.begin_stroke(8.0, 8.0, 1.0, 0.0, 0.0).expect("début");
        handle.end_stroke().expect("fin");
    }

    fn export_settings(format: &str, scale: f64, profile: &str) -> ExportSettingsDto {
        ExportSettingsDto {
            format: format.to_string(),
            quality: 0.9,
            scale,
            profile: profile.to_string(),
            keep_metadata: true,
            transparent: true,
        }
    }

    #[test]
    fn export_reel_et_session_fermee() {
        let handle = create_session().expect("session");
        small_document(&handle, "Petit", 16, 16);
        paint_red(&handle);
        let result = handle
            .export(export_settings("png", 1.0, "sRGB"))
            .expect("export réel");
        assert!(result.message.starts_with("Export — Petit.png "));
        assert!(!result.message.contains("simulé"));
        assert_eq!((result.width, result.height), (16, 16));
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
    fn outils_m4_via_le_pont() {
        let handle = create_session().expect("session");
        handle
            .create_document(NewDocumentSpecDto {
                name: "M4".to_string(),
                width: 64,
                height: 64,
                resolution: 72.0,
                color_space: "sRGB".to_string(),
                bit_depth: 8,
                background: "Transparent".to_string(),
            })
            .expect("document");
        handle.set_foreground_color(0xFFFF0000).expect("couleur");
        assert_eq!(handle.snapshot().foreground_color, 0xFFFF0000);

        handle
            .select_rectangle(0, 0, 32, 64, 0.0, "Nouveau".to_string(), false)
            .expect("sélection");
        let selection = handle.snapshot().selection.expect("sélection active");
        assert_eq!(selection.bounds.width, 32);
        assert!(selection.coverage > 0.49 && selection.coverage < 0.51);

        handle.select_tool("brush".to_string()).expect("outil");
        handle
            .set_number("tool:brush".to_string(), "size".to_string(), 10.0)
            .expect("taille");
        handle
            .set_number("tool:brush".to_string(), "opacity".to_string(), 1.0)
            .expect("opacité");
        handle
            .set_number("tool:brush".to_string(), "flow".to_string(), 1.0)
            .expect("flux");
        handle
            .set_number("tool:brush".to_string(), "hardness".to_string(), 1.0)
            .expect("dureté");
        handle
            .set_number("tool:brush".to_string(), "smoothing".to_string(), 0.0)
            .expect("lissage");
        handle
            .begin_stroke(5.0, 30.0, 1.0, 0.0, 0.0)
            .expect("début");
        handle
            .update_stroke(25.0, 30.0, 1.0, 0.0, 0.0)
            .expect("suite");
        handle.end_stroke().expect("fin");
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.history.last().unwrap().label, "Pinceau");
        assert!(snapshot.render_revision > 0);

        let frame = handle
            .request_viewport(ViewportRequestDto {
                x: 0.0,
                y: 0.0,
                width: 64.0,
                height: 64.0,
                out_width: 64,
                out_height: 64,
            })
            .expect("frame");
        let pixel = |x: usize, y: usize| -> (u8, u8, u8, u8) {
            let offset = (y * 64 + x) * 4;
            (
                frame.pixels[offset],
                frame.pixels[offset + 1],
                frame.pixels[offset + 2],
                frame.pixels[offset + 3],
            )
        };
        assert_eq!(pixel(10, 30), (255, 0, 0, 255));
        assert_eq!(pixel(50, 30), (0, 0, 0, 0));

        handle.apply_crop(0.0, 0.0, 32, 64, 0.0).expect("recadrage");
        let cropped = handle.snapshot();
        assert_eq!(cropped.document.unwrap().width, 32);
        assert!(cropped.crop.is_some());
        handle.undo().expect("annuler recadrage");
        assert_eq!(handle.snapshot().document.unwrap().width, 64);

        handle
            .translate_layer("l-1".to_string(), 2.0, 3.0)
            .expect("déplacer");
        let layer = handle
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == "l-1")
            .expect("calque");
        assert!((layer.transform.e - 2.0).abs() < 1e-5);
        handle
            .reset_layer_transform("l-1".to_string())
            .expect("réinitialiser");
        handle.flip_layer("l-1".to_string(), true).expect("miroir");
        handle
            .rotate_layer("l-1".to_string(), 90.0)
            .expect("rotation");
        handle
            .set_layer_transform(
                "l-1".to_string(),
                TransformDto {
                    a: 1.0,
                    b: 0.0,
                    c: 0.0,
                    d: 1.0,
                    e: 0.0,
                    f: 0.0,
                },
            )
            .expect("transformation");
        handle.shutdown();
    }

    #[test]
    fn ajustements_m5_via_le_pont() {
        let handle = create_session().expect("session");
        assert!(!handle.snapshot().preview_bypass);

        handle
            .apply_adjustment_with_controls(
                AdjustmentInfoDto {
                    id: "exposure".to_string(),
                    name: "Exposition".to_string(),
                    category: "Lumière".to_string(),
                    summary: "Luminosité globale".to_string(),
                },
                vec![ControlNumberDto {
                    control_id: "exposure".to_string(),
                    value: 0.5,
                }],
                vec![ControlChoiceDto {
                    control_id: "mode".to_string(),
                    value: "Doux".to_string(),
                }],
            )
            .expect("réglage avec contrôles");
        let snapshot = handle.snapshot();
        assert_eq!(snapshot.applied_adjustments.len(), 2);
        assert_eq!(
            snapshot.history.last().expect("historique").label,
            "Réglage — Exposition"
        );
        assert_eq!(snapshot.controls.len(), 2);

        handle.set_preview_bypass(true).expect("contournement");
        assert!(handle.snapshot().preview_bypass);
        handle.set_preview_bypass(false).expect("rétablissement");
        assert!(!handle.snapshot().preview_bypass);

        handle
            .set_document_profile("Display P3".to_string())
            .expect("profil");
        let snapshot = handle.snapshot();
        assert_eq!(
            snapshot.document.as_ref().expect("document").color_space,
            "Display P3"
        );
        assert_eq!(
            snapshot.history.last().expect("historique").label,
            "Profil — Display P3"
        );
        assert_eq!(
            snapshot.history.last().expect("historique").icon,
            "color_lens"
        );

        let error = handle
            .set_document_profile("Inconnu".to_string())
            .expect_err("profil inconnu");
        assert_eq!(error.code, "invalid_profile");
        assert!(error.message.contains("Profil colorimétrique inconnu"));

        handle.undo().expect("annuler profil");
        assert_eq!(
            handle
                .snapshot()
                .document
                .as_ref()
                .expect("document")
                .color_space,
            "sRGB"
        );
        handle.shutdown();
    }

    #[test]
    fn histogramme_m5_via_le_pont() {
        let handle = create_session().expect("session");
        handle
            .create_document(NewDocumentSpecDto {
                name: "Histogramme".to_string(),
                width: 32,
                height: 32,
                resolution: 72.0,
                color_space: "sRGB".to_string(),
                bit_depth: 8,
                background: "Transparent".to_string(),
            })
            .expect("document");
        let empty = handle.request_histogram().expect("histogramme vide");
        assert_eq!(empty.red.len(), 256);
        assert_eq!(empty.green.len(), 256);
        assert_eq!(empty.blue.len(), 256);
        assert_eq!(empty.luma.len(), 256);
        assert_eq!(empty.red.iter().sum::<u32>(), 0);

        handle.set_foreground_color(0xFFFF0000).expect("couleur");
        handle
            .set_number("tool:brush".to_string(), "size".to_string(), 20.0)
            .expect("taille");
        handle
            .set_number("tool:brush".to_string(), "hardness".to_string(), 1.0)
            .expect("dureté");
        handle
            .set_number("tool:brush".to_string(), "opacity".to_string(), 1.0)
            .expect("opacité");
        handle
            .set_number("tool:brush".to_string(), "flow".to_string(), 1.0)
            .expect("flux");
        handle
            .begin_stroke(16.0, 16.0, 1.0, 0.0, 0.0)
            .expect("début");
        handle.end_stroke().expect("fin");

        let filled = handle.request_histogram().expect("histogramme");
        let red_total: u32 = filled.red.iter().sum();
        let green_total: u32 = filled.green.iter().sum();
        let blue_total: u32 = filled.blue.iter().sum();
        let luma_total: u32 = filled.luma.iter().sum();
        assert!(red_total > 0);
        assert_eq!(red_total, green_total);
        assert_eq!(green_total, blue_total);
        assert_eq!(blue_total, luma_total);
        assert!(filled.red[255] > 0);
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

    #[test]
    fn version_du_contrat_est_0_6_0() {
        assert_eq!(crate::api::API_VERSION, "0.6.0");
        assert_eq!(crate::api::api_version(), "0.6.0");
    }

    #[test]
    fn export_png_reel_sur_petit_document() {
        let handle = create_session().expect("session");
        small_document(&handle, "Petit", 32, 32);
        paint_red(&handle);
        let file = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect("export PNG");
        assert!(file
            .bytes
            .starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]));
        assert_eq!(file.file_name, "Petit.png");
        assert_eq!(file.mime_type, "image/png");
        assert_eq!((file.width, file.height), (32, 32));
        assert!(file
            .message
            .starts_with("Export — Petit.png (32 px de large, PNG"));
        assert!(!file.message.contains("simulé"));
        handle.shutdown();
    }

    #[test]
    fn export_jpeg_webp_tiff_signatures() {
        let handle = create_session().expect("session");
        small_document(&handle, "Formats", 16, 16);
        paint_red(&handle);

        let jpeg = handle
            .export_document_bytes(export_settings("jpeg", 1.0, "sRGB"))
            .expect("export JPEG");
        assert!(jpeg.bytes.starts_with(&[0xFF, 0xD8]));
        assert_eq!(jpeg.file_name, "Formats.jpg");
        assert_eq!(jpeg.mime_type, "image/jpeg");

        let webp = handle
            .export_document_bytes(export_settings("webp", 1.0, "sRGB"))
            .expect("export WebP");
        assert!(webp.bytes.starts_with(b"RIFF"));
        assert_eq!(&webp.bytes[8..12], b"WEBP");
        assert_eq!(webp.file_name, "Formats.webp");
        assert_eq!(webp.mime_type, "image/webp");

        let tiff = handle
            .export_document_bytes(export_settings("tiff", 1.0, "sRGB"))
            .expect("export TIFF");
        assert!(
            tiff.bytes.starts_with(&[0x49, 0x49, 0x2A, 0x00])
                || tiff.bytes.starts_with(&[0x4D, 0x4D, 0x00, 0x2A])
        );
        assert_eq!(tiff.file_name, "Formats.tif");
        assert_eq!(tiff.mime_type, "image/tiff");
        handle.shutdown();
    }

    #[test]
    fn export_formats_experimentaux_rejetes() {
        let handle = create_session().expect("session");
        small_document(&handle, "Petit", 8, 8);
        for format in ["pdf", "psd", "svg", "heic", "inconnu"] {
            let error = handle
                .export_document_bytes(export_settings(format, 1.0, "sRGB"))
                .expect_err("format refusé");
            assert_eq!(error.code, "unsupported_format", "format {format}");
        }
        handle.shutdown();
    }

    #[test]
    fn export_echelle_demi_dimensions() {
        let handle = create_session().expect("session");
        small_document(&handle, "Echelle", 32, 16);
        paint_red(&handle);
        let file = handle
            .export_document_bytes(export_settings("png", 0.5, "sRGB"))
            .expect("export 50 %");
        assert_eq!((file.width, file.height), (16, 8));
        assert!(file.message.contains("16 px de large"));
        handle.shutdown();
    }

    #[test]
    fn export_profil_inconnu_refuse() {
        let handle = create_session().expect("session");
        small_document(&handle, "Profil", 8, 8);
        let error = handle
            .export_document_bytes(export_settings("png", 1.0, "Profil imaginaire"))
            .expect_err("profil refusé");
        assert_eq!(error.code, "invalid_profile");
        handle.shutdown();
    }

    #[test]
    fn export_profil_display_p3_accepte() {
        let handle = create_session().expect("session");
        small_document(&handle, "P3", 8, 8);
        paint_red(&handle);
        let file = handle
            .export_document_bytes(export_settings("png", 1.0, "Display P3"))
            .expect("profil Display P3");
        assert!(file.bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]));
        handle.shutdown();
    }

    #[test]
    fn export_sans_document_refuse() {
        let handle = create_session().expect("session");
        handle.close_document().expect("fermeture");
        let error = handle
            .export_document_bytes(export_settings("png", 1.0, "sRGB"))
            .expect_err("aucun document");
        assert_eq!(error.code, "no_document");
        assert_eq!(error.message, "Aucun document ouvert.");
        handle.shutdown();
    }

    #[test]
    fn sauvegarde_native_et_reouverture() {
        let handle = create_session().expect("session");
        small_document(&handle, "Sauvegarde", 16, 16);
        paint_red(&handle);
        handle
            .add_layer(LayerKindDto::Raster, "Calque".to_string())
            .expect("calque");
        handle
            .set_number("tool:brush".to_string(), "size".to_string(), 12.0)
            .expect("contrôle");
        let bytes = handle.save_native_document().expect("archive .imgn");
        assert!(bytes.starts_with(&[0x50, 0x4B, 0x03, 0x04]));

        let imported = create_session().expect("session");
        imported
            .open_document_bytes(bytes, "sauvegarde.imgn".to_string())
            .expect("ouverture .imgn");
        let snapshot = imported.snapshot();
        let document = snapshot.document.expect("document");
        assert_eq!(document.name, "Sauvegarde");
        assert_eq!((document.width, document.height), (16, 16));
        assert_eq!(snapshot.layers.len(), 2);
        assert!(snapshot
            .controls
            .iter()
            .any(|control| control.owner_id == "tool:brush" && control.control_id == "size"));
        handle.shutdown();
        imported.shutdown();
    }

    #[test]
    fn import_png_construit_document_et_calque() {
        let pixels = vec![255u8; 8 * 6 * 4];
        let png = imagin_io::encode_image(
            8,
            6,
            &pixels,
            &EncodeOptions {
                format: ImageFormat::Png,
                ..EncodeOptions::default()
            },
        )
        .expect("PNG encodé");
        let handle = create_session().expect("session");
        handle
            .open_document_bytes(png, "photo.png".to_string())
            .expect("import PNG");
        let snapshot = handle.snapshot();
        let document = snapshot.document.expect("document");
        assert_eq!(document.name, "photo");
        assert_eq!((document.width, document.height), (8, 6));
        assert_eq!(snapshot.layers.len(), 1);
        assert_eq!(snapshot.layers[0].name, "Image");
        assert_eq!(snapshot.layers[0].subtitle.as_deref(), Some("8 × 6 px"));
        assert_eq!(snapshot.selected_layer.as_deref(), Some("l-1"));
        assert_eq!(
            snapshot.history.last().expect("historique").label,
            "Ouverture — photo"
        );
        handle.shutdown();
    }

    #[test]
    fn import_octets_invalides_erreur_typee() {
        let handle = create_session().expect("session");
        let error = handle
            .open_document_bytes(vec![0, 1, 2, 3], "mystere.bin".to_string())
            .expect_err("octets invalides");
        assert!(
            error.code == "unsupported_format" || error.code == "invalid_image",
            "code inattendu : {}",
            error.code
        );
        assert!(!error.message.is_empty());
        handle.shutdown();
    }

    fn unique_temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("imagin-m6-{tag}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn autosave_wal_reprise_et_reset() {
        let directory = unique_temp_dir("wal");
        let handle = create_session().expect("session");
        handle
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        small_document(&handle, "WAL", 12, 12);
        handle
            .add_layer(LayerKindDto::Raster, "Calque".to_string())
            .expect("modification");
        handle.flush_autosave().expect("flush autosave");

        let recovered = create_session().expect("session");
        recovered
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        assert!(recovered.recover_autosave().expect("reprise"));
        let snapshot = recovered.snapshot();
        assert_eq!(snapshot.document.as_ref().expect("document").name, "WAL");
        assert_eq!(snapshot.layers.len(), 2);

        recovered.reset_autosave().expect("reset journal");
        let after_reset = create_session().expect("session");
        after_reset
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        assert!(!after_reset.recover_autosave().expect("reprise vide"));

        handle.shutdown();
        recovered.shutdown();
        after_reset.shutdown();
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn autosave_sans_wal_renvoie_false() {
        let directory = unique_temp_dir("vide");
        let handle = create_session().expect("session");
        assert!(!handle.recover_autosave().expect("aucun stockage"));
        handle
            .set_storage_dir(directory.to_string_lossy().to_string())
            .expect("stockage");
        assert!(!handle.recover_autosave().expect("aucun WAL"));
        handle.reset_autosave().expect("reset sans WAL");
        handle.shutdown();
        let _ = std::fs::remove_dir_all(&directory);
    }
}
