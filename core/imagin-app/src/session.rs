//! État de session : le document, ses calques, l'historique et les préférences.
//!
//! Cet état est pur (aucune E/S, aucune horloge) et reproduit exactement les
//! règles observables de la session locale de M1. L'acteur l'enferme dans un
//! thread dédié et diffuse un instantané après chaque lot de commandes.

use std::collections::BTreeSet;
use std::fmt;

use imagin_core::{
    AdjustmentInfo, AppliedAdjustment, ContentMap, ControlStore, ControlValue, CoreError,
    DirtyRegion, DocHistory, DocModel, Document, ExportResult, ExportSettings, HistoryEntry, Layer,
    LayerKind, NewDocumentSpec, Preview, RecentDocument, Rect, TileId,
};

use crate::command::{EventKind, SessionCommand};

/// Erreur typée exposée au pont FFI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionError {
    /// Code stable (`no_document`, `layer_not_found`…).
    pub code: String,
    /// Message affichable à l'utilisateur.
    pub message: String,
    /// Détail technique optionnel (journal, tests).
    pub detail: Option<String>,
}

impl SessionError {
    /// Construit une erreur.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            detail: None,
        }
    }
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.code)
    }
}

impl std::error::Error for SessionError {}

impl From<CoreError> for SessionError {
    fn from(error: CoreError) -> Self {
        let message = match &error {
            CoreError::NoDocument => "Aucun document ouvert.".to_string(),
            _ => error.to_string(),
        };
        Self {
            code: error.code().to_string(),
            message,
            detail: Some(error.to_string()),
        }
    }
}

/// Préférences persistantes de l'application.
#[derive(Clone, Debug, PartialEq)]
pub struct Preferences {
    /// Enregistrement automatique.
    pub autosave: bool,
    /// Période d'enregistrement automatique, en secondes.
    pub autosave_seconds: u32,
    /// Langue de l'interface.
    pub language: String,
    /// Nom du thème.
    pub theme_name: String,
    /// Interpolation d'affichage.
    pub interpolation: String,
    /// Curseur de pinceau.
    pub brush_cursor: bool,
    /// Côté du rail d'outils.
    pub tool_rail_side: String,
    /// Panneaux compacts.
    pub compact_panels: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            autosave: true,
            autosave_seconds: 60,
            language: "Français".to_string(),
            theme_name: "Sombre".to_string(),
            interpolation: "Bicubique".to_string(),
            brush_cursor: true,
            tool_rail_side: "Gauche".to_string(),
            compact_panels: false,
        }
    }
}

/// Dérogation de contrôle exposée dans l'instantané.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlEntry {
    /// Propriétaire (`adj:<id>`, `tool:<id>`…).
    pub owner_id: String,
    /// Identifiant du contrôle dans le descripteur.
    pub control_id: String,
    /// Valeur explicite.
    pub value: ControlValue,
}

/// Instantané complet et immuable de la session.
///
/// C'est l'unité échangée avec Flutter : les commandes sont des intentions,
/// l'instantané est la vérité. Un instantané pèse quelques kilo-octets, sa
/// sérialisation reste très en deçà du budget de 16 ms.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionSnapshot {
    /// Numéro de génération, strictement croissant.
    pub generation: u64,
    /// Document ouvert, s'il y en a un.
    pub document: Option<Document>,
    /// Calques, dans l'ordre d'affichage du panneau.
    pub layers: Vec<Layer>,
    /// Calque sélectionné : pointeur explicite, éventuellement absent ou
    /// obsolète (voir [`SessionSnapshot::effective_selected_layer`]).
    pub selected_layer: Option<String>,
    /// Documents récents.
    pub recents: Vec<RecentDocument>,
    /// Outil actif.
    pub active_tool: String,
    /// Règles affichées.
    pub show_rulers: bool,
    /// Grille affichée.
    pub show_grid: bool,
    /// Repères affichés.
    pub show_guides: bool,
    /// Magnétisme actif.
    pub snap_enabled: bool,
    /// Espace de travail.
    pub workspace: String,
    /// Réglages appliqués.
    pub applied_adjustments: Vec<AppliedAdjustment>,
    /// Entrées d'historique.
    pub history: Vec<HistoryEntry>,
    /// Index courant de l'historique (`-1` si vide).
    pub history_index: i64,
    /// Annulation possible.
    pub can_undo: bool,
    /// Rétablissement possible.
    pub can_redo: bool,
    /// Aperçu provisoire du canevas.
    pub preview: Preview,
    /// Préférences.
    pub preferences: Preferences,
    /// Profondeur d'historique.
    pub undo_depth: u32,
    /// Dérogations de contrôles.
    pub controls: Vec<ControlEntry>,
}

/// Événement diffusé après application d'un lot de commandes.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionEvent {
    /// Génération de l'instantané.
    pub generation: u64,
    /// Nature du dernier changement du lot.
    pub kind: EventKind,
    /// Instantané complet.
    pub snapshot: SessionSnapshot,
}

impl SessionSnapshot {
    /// Calque réellement sélectionné.
    ///
    /// [`SessionSnapshot::selected_layer`] ne contient que le pointeur explicite.
    /// Comme `MockSession.selectedLayer` en M1, on retombe sur le premier calque
    /// lorsque ce pointeur est absent ou ne désigne plus un calque de la pile.
    pub fn effective_selected_layer(&self) -> Option<&Layer> {
        self.selected_layer
            .as_deref()
            .and_then(|id| self.layers.iter().find(|layer| layer.id == id))
            .or_else(|| self.layers.first())
    }
}

/// État documentaire restauré par l'historique.
///
/// Les tuiles sont partagées par `Arc` : cloner cet état ne duplique aucun
/// pixel. `content_version` distingue les générations de contenu (le contenu
/// de démonstration, qui n'est pas une édition, est propagé aux instantanés
/// antérieurs).
#[derive(Clone, Debug, PartialEq)]
struct HistoryState {
    layers: Vec<Layer>,
    applied: Vec<AppliedAdjustment>,
    controls: ControlStore,
    content: ContentMap,
    content_version: u64,
}

/// État de session pur.
#[derive(Clone, Debug)]
pub struct SessionState {
    document: Option<Document>,
    layers: Vec<Layer>,
    selected_layer: Option<String>,
    recents: Vec<RecentDocument>,
    active_tool: String,
    show_rulers: bool,
    show_grid: bool,
    show_guides: bool,
    snap_enabled: bool,
    workspace: String,
    applied: Vec<AppliedAdjustment>,
    controls: ControlStore,
    content: ContentMap,
    content_version: u64,
    demo_generated: BTreeSet<TileId>,
    demo_enabled: bool,
    history: DocHistory<HistoryState>,
    render_revision: u64,
    dirty: DirtyRegion,
    preferences: Preferences,
    seq: u32,
    generation: u64,
}

impl Default for SessionState {
    fn default() -> Self {
        Self::seeded()
    }
}

impl SessionState {
    /// Session neuve avec le document de démonstration de M1.
    ///
    /// La graine est identique à `MockSession` : mêmes calques, même historique
    /// et même réglage appliqué, afin que la bascule vers le cœur Rust ne
    /// change aucun pixel d'interface.
    pub fn seeded() -> Self {
        let document = Document {
            name: "Painted Hills".to_string(),
            width: 5472,
            height: 2736,
            resolution: 300.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            dirty: false,
            seed: 3,
        };

        let mut adjustment_layer =
            Layer::new("l-adjust", "Réglage — Étalonnage", LayerKind::Adjustment)
                .with_subtitle("Ombres · Hautes lumières")
                .with_depth(1);
        adjustment_layer.opacity = 0.85;

        let mut cutout = Layer::new("l-cutout", "Détourage", LayerKind::Raster)
            .with_subtitle("5472 × 2736 px")
            .with_depth(1);
        cutout.has_mask = true;

        let layers = vec![
            Layer::new("l-title", "Titre", LayerKind::Text).with_subtitle("Archivo · 96 px"),
            Layer::new("l-bg", "Arrière-plan", LayerKind::Raster).with_subtitle("5472 × 2736 px"),
            Layer::new("l-group", "Sujet", LayerKind::Group),
            adjustment_layer,
            cutout,
        ];

        let grade = AdjustmentInfo::new(
            "colorBalance",
            "Étalonnage",
            "Couleur",
            "Roues lift / gamma / gain",
        );

        let mut state = Self {
            document: Some(document),
            layers,
            selected_layer: None,
            recents: vec![
                RecentDocument::new("Painted Hills", "5472 × 2736 px", "il y a 12 min", 3),
                RecentDocument::new("Affiche Festival", "2480 × 3508 px", "hier", 7),
                RecentDocument::new("Mockup T-shirt", "3000 × 3000 px", "lundi", 11),
                RecentDocument::new(
                    "Portrait studio",
                    "4032 × 3024 px",
                    "la semaine dernière",
                    5,
                ),
            ],
            active_tool: "brush".to_string(),
            show_rulers: false,
            show_grid: false,
            show_guides: true,
            snap_enabled: true,
            workspace: "Édition photo".to_string(),
            applied: vec![AppliedAdjustment::new("adj-1", grade)],
            controls: ControlStore::new(),
            content: ContentMap::new(),
            content_version: 0,
            demo_generated: BTreeSet::new(),
            demo_enabled: true,
            history: DocHistory::default(),
            render_revision: 1,
            dirty: DirtyRegion::new(),
            preferences: Preferences::default(),
            seq: 0,
            generation: 0,
        };

        // Les cinq états de la graine M1 partagent le même état documentaire :
        // annuler jusqu'au début ne change donc aucun pixel, exactement comme
        // dans la session locale de M1.
        for (label, icon) in [
            ("Ouverture du document", "folder_open"),
            ("Recadrage 16:9", "crop"),
            ("Balance des blancs", "thermostat"),
            ("Étalonnage", "gradient"),
            ("Pinceau — 4 traits", "brush"),
        ] {
            state.push_history_entry(HistoryEntry::new(label, icon));
        }
        state.dirty.clear();
        state
    }

    /// Numéro de révision de rendu (change uniquement quand les pixels ou les
    /// propriétés composées changent).
    pub fn render_revision(&self) -> u64 {
        self.render_revision
    }

    /// Modèle de rendu immuable dérivé de l'état courant.
    pub fn document_model(&self) -> DocModel {
        match &self.document {
            Some(document) => DocModel::from_layers(
                document.width,
                document.height,
                &self.layers,
                &self.content,
                self.render_revision,
            ),
            None => DocModel::empty(1, 1, self.render_revision),
        }
    }

    /// Zones du document modifiées depuis le dernier rendu.
    pub fn take_dirty(&mut self) -> Vec<Rect> {
        let mut rects = self.dirty.take();
        rects.sort_by_key(|rect| (rect.y, rect.x));
        rects
    }

    /// Contenu de démonstration chargé (diagnostic).
    pub fn content_bytes(&self) -> usize {
        self.content.byte_len()
    }

    /// Génère à la demande les tuiles de démonstration qui recouvrent `region`.
    ///
    /// Le contenu de démonstration n'est pas une édition : il est propagé aux
    /// instantanés d'historique de la même génération de contenu, afin qu'une
    /// annulation ne fasse pas disparaître l'illustration. Retourne le nombre
    /// de tuiles générées.
    pub fn ensure_demo_region(&mut self, region: Rect) -> usize {
        let Some(document) = self.document.as_ref() else {
            return 0;
        };
        if !self.demo_enabled {
            return 0;
        }
        let width = document.width;
        let height = document.height;
        let region = region.clip(width, height);
        if region.is_empty() {
            return 0;
        }
        let mut content = self.content.clone();
        let generated = crate::demo::ensure_region(
            &mut content,
            &mut self.demo_generated,
            width,
            height,
            region,
        );
        if generated == 0 {
            return 0;
        }
        self.content = content;
        self.content_version += 1;
        let version = self.content_version;
        let content = self.content.clone();
        self.history.update_states(|state| {
            if state.content_version < version {
                state.content = content.clone();
                state.content_version = version;
            }
        });
        self.render_revision += 1;
        self.dirty.add(region);
        generated
    }

    /// Désactive le contenu de démonstration (tests, documents importés).
    pub fn set_demo_enabled(&mut self, enabled: bool) {
        self.demo_enabled = enabled;
        if !enabled {
            self.demo_generated.clear();
            self.content = ContentMap::new();
            self.render_revision += 1;
            self.dirty.clear();
        }
    }

    /// Numéro de génération courant.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Instantané de l'état courant.
    pub fn snapshot(&self) -> SessionSnapshot {
        SessionSnapshot {
            generation: self.generation,
            document: self.document.clone(),
            layers: self.layers.clone(),
            selected_layer: self.selected_layer.clone(),
            recents: self.recents.clone(),
            active_tool: self.active_tool.clone(),
            show_rulers: self.show_rulers,
            show_grid: self.show_grid,
            show_guides: self.show_guides,
            snap_enabled: self.snap_enabled,
            workspace: self.workspace.clone(),
            applied_adjustments: self.applied.clone(),
            history: self.history.labels(),
            history_index: self.history.index(),
            can_undo: self.history.can_undo(),
            can_redo: self.history.can_redo(),
            preview: Preview::derive(&self.applied, &self.controls),
            preferences: self.preferences.clone(),
            undo_depth: self.history.depth(),
            controls: self
                .controls
                .entries()
                .filter_map(|(key, value)| {
                    let (owner_id, control_id) = key.split_once('/')?;
                    Some(ControlEntry {
                        owner_id: owner_id.to_string(),
                        control_id: control_id.to_string(),
                        value: value.clone(),
                    })
                })
                .collect(),
        }
    }

    /// Applique une commande et retourne la nature du changement.
    pub fn apply(&mut self, command: SessionCommand) -> Result<EventKind, SessionError> {
        let kind = self.apply_inner(command)?;
        self.generation += 1;
        Ok(kind)
    }

    fn apply_inner(&mut self, command: SessionCommand) -> Result<EventKind, SessionError> {
        use SessionCommand as C;
        match command {
            C::CreateDocument(spec) => {
                self.create_document(spec);
                Ok(EventKind::Document)
            }
            C::OpenRecent(recent) => {
                self.open_recent(recent);
                Ok(EventKind::Document)
            }
            C::CloseDocument => {
                self.close_document();
                Ok(EventKind::Document)
            }
            C::SelectTool(id) => {
                self.active_tool = id;
                Ok(EventKind::Tool)
            }
            C::ToggleRulers => {
                self.show_rulers = !self.show_rulers;
                Ok(EventKind::View)
            }
            C::ToggleGrid => {
                self.show_grid = !self.show_grid;
                Ok(EventKind::View)
            }
            C::ToggleGuides => {
                self.show_guides = !self.show_guides;
                Ok(EventKind::View)
            }
            C::ToggleSnap => {
                self.snap_enabled = !self.snap_enabled;
                Ok(EventKind::View)
            }
            C::SetWorkspace(name) => {
                self.workspace = name;
                Ok(EventKind::View)
            }
            C::SelectLayer(id) => {
                self.selected_layer = Some(id);
                Ok(EventKind::Layers)
            }
            C::ToggleLayerVisibility(id) => {
                let Some(layer) = self.layer_mut(&id) else {
                    return Ok(EventKind::Layers);
                };
                layer.visible = !layer.visible;
                let label = format!(
                    "{} — {}",
                    if layer.visible { "Afficher" } else { "Masquer" },
                    layer.name
                );
                self.push_history(label, "visibility");
                Ok(EventKind::Layers)
            }
            C::ToggleLayerLock(id) => {
                if let Some(layer) = self.layer_mut(&id) {
                    layer.locked = !layer.locked;
                }
                Ok(EventKind::Layers)
            }
            C::ToggleLayerExpanded(id) => {
                if let Some(layer) = self.layer_mut(&id) {
                    layer.expanded = !layer.expanded;
                }
                Ok(EventKind::Layers)
            }
            C::SetLayerOpacity { id, value } => {
                if let Some(layer) = self.layer_mut(&id) {
                    layer.opacity = value.clamp(0.0, 1.0);
                    self.touch();
                }
                Ok(EventKind::Layers)
            }
            C::SetLayerBlend { id, mode } => {
                // Comme M1 : un calque inexistant n'écrit rien, pas même une
                // entrée d'historique.
                if let Some(layer) = self.layer_mut(&id) {
                    layer.blend = mode.clone();
                    self.push_history(format!("Mode de fusion — {mode}"), "layers_outlined");
                }
                Ok(EventKind::Layers)
            }
            C::RenameLayer { id, name } => {
                if let Some(layer) = self.layer_mut(&id) {
                    layer.name = name.clone();
                    self.push_history(format!("Renommer — {name}"), "edit_outlined");
                }
                Ok(EventKind::Layers)
            }
            C::AddLayer { kind, name } => {
                self.add_layer(kind, &name);
                Ok(EventKind::Layers)
            }
            C::DuplicateLayer(id) => {
                self.duplicate_layer(&id);
                Ok(EventKind::Layers)
            }
            C::DeleteLayer(id) => {
                self.delete_layer(&id);
                Ok(EventKind::Layers)
            }
            C::AddGroup(name) => {
                self.add_group(&name);
                Ok(EventKind::Layers)
            }
            C::AddMask(id) => {
                if let Some(layer) = self.layer_mut(&id) {
                    layer.has_mask = true;
                    let name = layer.name.clone();
                    self.push_history(format!("Ajouter un masque — {name}"), "masks_outlined");
                }
                Ok(EventKind::Layers)
            }
            C::MoveLayer { id, delta } => {
                self.move_layer(&id, delta);
                Ok(EventKind::Layers)
            }
            C::SetNumber {
                owner_id,
                control_id,
                value,
            } => {
                self.controls.set_number(&owner_id, &control_id, value);
                self.touch();
                Ok(EventKind::Controls)
            }
            C::SetChoice {
                owner_id,
                control_id,
                value,
            } => {
                self.controls.set_choice(&owner_id, &control_id, value);
                self.touch();
                Ok(EventKind::Controls)
            }
            C::ResetOwner(owner_id) => {
                self.controls.reset_owner(&owner_id);
                Ok(EventKind::Controls)
            }
            C::ApplyAdjustment(info) => {
                self.apply_adjustment(info);
                Ok(EventKind::Adjustments)
            }
            C::RemoveAdjustment(instance_id) => {
                self.remove_adjustment(&instance_id);
                Ok(EventKind::Adjustments)
            }
            C::ToggleAdjustment(instance_id) => {
                // M1 parcourt toute la pile : si deux instances partagent le
                // même identifiant (graine `adj-1` puis premier réglage), les
                // deux sont basculées.
                for applied in self
                    .applied
                    .iter_mut()
                    .filter(|item| item.instance_id == instance_id)
                {
                    applied.enabled = !applied.enabled;
                }
                Ok(EventKind::Adjustments)
            }
            C::Undo => {
                let state = self.history.undo().cloned();
                if let Some(state) = state {
                    self.restore(state);
                }
                Ok(EventKind::History)
            }
            C::Redo => {
                let state = self.history.redo().cloned();
                if let Some(state) = state {
                    self.restore(state);
                }
                Ok(EventKind::History)
            }
            C::JumpHistory(index) => {
                let state = self.history.jump(index)?.clone();
                self.restore(state);
                Ok(EventKind::History)
            }
            C::PushHistory { label, icon } => {
                self.push_history(label, &icon);
                Ok(EventKind::History)
            }
            C::SetAutosave(value) => {
                self.preferences.autosave = value;
                Ok(EventKind::Preferences)
            }
            C::SetAutosaveSeconds(seconds) => {
                self.preferences.autosave_seconds = seconds;
                Ok(EventKind::Preferences)
            }
            C::SetUndoDepth(depth) => {
                self.history.set_depth(depth);
                Ok(EventKind::Preferences)
            }
            C::SetLanguage(value) => {
                self.preferences.language = value;
                Ok(EventKind::Preferences)
            }
            C::SetThemeName(value) => {
                self.preferences.theme_name = value;
                Ok(EventKind::Preferences)
            }
            C::SetInterpolation(value) => {
                self.preferences.interpolation = value;
                Ok(EventKind::Preferences)
            }
            C::SetBrushCursor(value) => {
                self.preferences.brush_cursor = value;
                Ok(EventKind::Preferences)
            }
            C::SetToolRailSide(value) => {
                self.preferences.tool_rail_side = value;
                Ok(EventKind::Preferences)
            }
            C::SetCompactPanels(value) => {
                self.preferences.compact_panels = value;
                Ok(EventKind::Preferences)
            }
        }
    }

    /// Simule un export (encodage réel en M6).
    pub fn export(&self, settings: &ExportSettings) -> Result<ExportResult, SessionError> {
        let document = self.document.as_ref().ok_or(CoreError::NoDocument)?;
        Ok(ExportResult::simulate(document, settings))
    }

    // --- helpers ----------------------------------------------------------

    fn touch(&mut self) {
        if let Some(document) = self.document.as_mut() {
            document.dirty = true;
            let bounds = Rect::from_size(document.width, document.height);
            self.dirty.add(bounds);
        }
        self.render_revision += 1;
    }

    fn history_state(&self) -> HistoryState {
        HistoryState {
            layers: self.layers.clone(),
            applied: self.applied.clone(),
            controls: self.controls.clone(),
            content: self.content.clone(),
            content_version: self.content_version,
        }
    }

    fn restore(&mut self, state: HistoryState) {
        self.layers = state.layers;
        self.applied = state.applied;
        self.controls = state.controls;
        self.content = state.content;
        self.content_version = state.content_version;
        self.touch();
    }

    /// Calcule le surcoût mémoire d'un état par rapport au niveau précédent.
    fn delta_bytes(&self, state: &HistoryState) -> usize {
        let previous = self
            .history
            .entries()
            .get(self.history.index() as usize)
            .map(|entry| &entry.state.content);
        match previous {
            Some(previous) => state.content.diff_bytes(previous),
            None => state.content.byte_len(),
        }
    }

    fn push_history(&mut self, label: impl Into<String>, icon: &str) {
        self.touch();
        self.push_history_entry(HistoryEntry::new(label, icon));
    }

    fn push_history_entry(&mut self, entry: HistoryEntry) {
        let state = self.history_state();
        let delta = self.delta_bytes(&state);
        self.history.push(entry, state, delta);
    }

    fn layer_mut(&mut self, id: &str) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|layer| layer.id == id)
    }

    fn layer_index(&self, id: &str) -> Option<usize> {
        self.layers.iter().position(|layer| layer.id == id)
    }

    fn next_layer_id(&mut self) -> String {
        self.seq += 1;
        format!("l-{}", self.seq)
    }

    fn create_document(&mut self, spec: NewDocumentSpec) {
        // M1 calcule la graine avec la séquence *avant* l'incrément : sur une
        // session neuve le premier document créé reçoit la graine 2 et le
        // calque `l-1`.
        let seed = self.seq + 2;
        self.seq += 1;
        self.document = Some(Document {
            name: spec.name.clone(),
            width: spec.width,
            height: spec.height,
            resolution: spec.resolution,
            color_space: spec.color_space.clone(),
            bit_depth: spec.bit_depth,
            dirty: false,
            seed,
        });

        let first_id = format!("l-{}", self.seq);
        let name = if spec.background == "Transparent" {
            "Calque 1".to_string()
        } else {
            "Fond".to_string()
        };
        self.layers = vec![Layer::new(first_id.clone(), name, LayerKind::Raster)
            .with_subtitle(format!("{} × {} px", spec.width, spec.height))];

        self.applied.clear();
        self.controls.clear();
        self.content = ContentMap::new();
        self.content_version += 1;
        self.demo_generated.clear();
        self.demo_enabled = false;
        self.selected_layer = Some(first_id);
        self.history.clear();
        self.render_revision += 1;
        self.dirty.add(Rect::from_size(spec.width, spec.height));
        self.push_history_entry(HistoryEntry::new("Nouveau document", "add_box_outlined"));
        self.recents.insert(
            0,
            RecentDocument::new(
                spec.name,
                format!("{} × {} px", spec.width, spec.height),
                "à l'instant",
                4,
            ),
        );
    }

    fn open_recent(&mut self, recent: RecentDocument) {
        let (width, height) = recent.dimensions();
        self.document = Some(Document {
            name: recent.name.clone(),
            width,
            height,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            dirty: false,
            seed: recent.seed,
        });

        let first = self.next_layer_id();
        let second = self.next_layer_id();
        let subtitle = format!("{width} × {height} px");
        self.layers = vec![
            Layer::new(first.clone(), "Calque 1", LayerKind::Raster)
                .with_subtitle(subtitle.clone()),
            Layer::new(second, "Arrière-plan", LayerKind::Raster).with_subtitle(subtitle),
        ];
        self.selected_layer = Some(first);
        self.content = ContentMap::new();
        self.content_version += 1;
        self.demo_generated.clear();
        self.demo_enabled = false;
        self.history.clear();
        self.render_revision += 1;
        self.dirty.add(Rect::from_size(width, height));
        self.push_history_entry(HistoryEntry::new(
            format!("Ouverture — {}", recent.name),
            "folder_open",
        ));
    }

    fn close_document(&mut self) {
        self.document = None;
        self.layers.clear();
        self.applied.clear();
        self.controls.clear();
        self.content = ContentMap::new();
        self.content_version += 1;
        self.demo_generated.clear();
        self.demo_enabled = false;
        self.selected_layer = None;
        self.history.clear();
        self.render_revision += 1;
        self.dirty.clear();
    }

    fn add_layer(&mut self, kind: LayerKind, name: &str) {
        let insert_at = self
            .selected_layer
            .as_deref()
            .and_then(|id| self.layer_index(id))
            .map(|index| index + 1)
            .unwrap_or(0)
            .min(self.layers.len());
        let depth = self
            .selected_layer
            .as_deref()
            .and_then(|id| self.layers.iter().find(|layer| layer.id == id))
            .map(|layer| layer.depth)
            .unwrap_or(0);
        let id = self.next_layer_id();
        let label = format!("{name} {}", self.layers.len() + 1);
        self.layers.insert(
            insert_at,
            Layer::new(id.clone(), label, kind).with_depth(depth),
        );
        self.selected_layer = Some(id);
        self.push_history("Nouveau calque", "add");
    }

    fn duplicate_layer(&mut self, id: &str) {
        let Some(index) = self.layer_index(id) else {
            return;
        };
        let mut copy = self.layers[index].clone();
        let original_name = copy.name.clone();
        copy.id = self.next_layer_id();
        copy.name = format!("{original_name} copie");
        // M1 ne recopie ni le verrou ni l'état déplié : la copie naît
        // éditable et dépliée.
        copy.locked = false;
        copy.expanded = true;
        let copy_id = copy.id.clone();
        self.layers.insert(index, copy);
        self.selected_layer = Some(copy_id);
        self.push_history(format!("Dupliquer — {original_name}"), "copy");
    }

    fn delete_layer(&mut self, id: &str) {
        if self.layers.len() <= 1 {
            return;
        }
        let Some(index) = self.layer_index(id) else {
            return;
        };
        let removed = self.layers.remove(index);
        if self.selected_layer.as_deref() == Some(id) {
            self.selected_layer = self.layers.first().map(|layer| layer.id.clone());
        }
        self.push_history(format!("Supprimer — {}", removed.name), "delete_outline");
    }

    fn add_group(&mut self, name: &str) {
        let id = self.next_layer_id();
        self.layers
            .insert(0, Layer::new(id.clone(), name, LayerKind::Group));
        self.selected_layer = Some(id);
        self.push_history("Nouveau groupe", "create_new_folder_outlined");
    }

    fn move_layer(&mut self, id: &str, delta: i32) {
        let Some(index) = self.layer_index(id) else {
            return;
        };
        let target = (index as i32 + delta).clamp(0, self.layers.len() as i32 - 1) as usize;
        if target == index {
            return;
        }
        let layer = self.layers.remove(index);
        let name = layer.name.clone();
        self.layers.insert(target, layer);
        self.push_history(format!("Réorganiser — {name}"), "swap_vert");
    }

    fn apply_adjustment(&mut self, info: AdjustmentInfo) {
        self.seq += 1;
        let instance_id = format!("adj-{}", self.seq);
        self.seq += 1;
        let layer_id = format!("l-{}", self.seq);

        self.applied
            .insert(0, AppliedAdjustment::new(instance_id, info.clone()));
        self.layers.insert(
            0,
            Layer::new(
                layer_id.clone(),
                format!("Réglage — {}", info.name),
                LayerKind::Adjustment,
            )
            .with_subtitle(info.summary.clone()),
        );
        self.selected_layer = Some(layer_id);
        self.push_history(format!("Réglage — {}", info.name), "tune");
    }

    fn remove_adjustment(&mut self, instance_id: &str) {
        self.controls.reset_owner(&format!("adj:{instance_id}"));
        // M1 conserve le nom de la *dernière* instance trouvée : la boucle
        // Dart écrase `name` à chaque correspondance.
        let name = self
            .applied
            .iter()
            .rev()
            .find(|item| item.instance_id == instance_id)
            .map(|item| item.info.name.clone());
        self.applied.retain(|item| item.instance_id != instance_id);
        if let Some(name) = name {
            let layer_name = format!("Réglage — {name}");
            self.layers
                .retain(|layer| !(layer.kind == LayerKind::Adjustment && layer.name == layer_name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> SessionState {
        SessionState::seeded()
    }

    #[test]
    fn graine_identique_a_m1() {
        let snapshot = state().snapshot();
        let document = snapshot.document.expect("document");
        assert_eq!(document.name, "Painted Hills");
        assert_eq!((document.width, document.height), (5472, 2736));
        assert_eq!(document.resolution, 300.0);
        assert_eq!(snapshot.layers.len(), 5);
        assert_eq!(snapshot.history.len(), 5);
        assert_eq!(snapshot.history_index, 4);
        assert!(snapshot.can_undo);
        assert_eq!(snapshot.applied_adjustments.len(), 1);
        assert_eq!(snapshot.active_tool, "brush");
        assert_eq!(snapshot.workspace, "Édition photo");
        assert_eq!(snapshot.recents.len(), 4);
    }

    #[test]
    fn ajout_de_calque_apres_selection() {
        let mut state = state();
        state
            .apply(SessionCommand::SelectLayer("l-bg".into()))
            .unwrap();
        state
            .apply(SessionCommand::AddLayer {
                kind: LayerKind::Raster,
                name: "Calque".into(),
            })
            .unwrap();
        let snapshot = state.snapshot();
        assert_eq!(snapshot.layers.len(), 6);
        assert_eq!(snapshot.layers[2].name, "Calque 6");
        assert_eq!(
            snapshot.selected_layer.as_deref(),
            Some(snapshot.layers[2].id.as_str())
        );
        assert_eq!(snapshot.history.last().unwrap().label, "Nouveau calque");
    }

    #[test]
    fn suppression_du_dernier_calque_refusee() {
        let mut state = state();
        for layer in state.snapshot().layers {
            state.apply(SessionCommand::DeleteLayer(layer.id)).unwrap();
        }
        assert_eq!(state.snapshot().layers.len(), 1);
    }

    #[test]
    fn duplication_insere_avant_et_selectionne() {
        let mut state = state();
        state
            .apply(SessionCommand::DuplicateLayer("l-bg".into()))
            .unwrap();
        let snapshot = state.snapshot();
        assert_eq!(snapshot.layers.len(), 6);
        assert_eq!(snapshot.layers[1].name, "Arrière-plan copie");
        assert_eq!(
            snapshot.selected_layer.as_deref(),
            Some(snapshot.layers[1].id.as_str())
        );
    }

    #[test]
    fn deplacer_borne_la_pile() {
        let mut state = state();
        state
            .apply(SessionCommand::MoveLayer {
                id: "l-title".into(),
                delta: -5,
            })
            .unwrap();
        assert_eq!(state.snapshot().layers[0].id, "l-title");
    }

    #[test]
    fn reglage_ajoute_calque_et_instance() {
        let mut state = state();
        state
            .apply(SessionCommand::ApplyAdjustment(AdjustmentInfo::new(
                "exposure",
                "Exposition",
                "Lumière et couleur",
                "Luminosité globale",
            )))
            .unwrap();
        let snapshot = state.snapshot();
        assert_eq!(snapshot.applied_adjustments.len(), 2);
        assert_eq!(snapshot.layers[0].name, "Réglage — Exposition");
        assert_eq!(
            snapshot.selected_layer.as_deref(),
            Some(snapshot.layers[0].id.as_str())
        );
    }

    #[test]
    fn retrait_reglage_supprime_calque_et_controles() {
        let mut state = state();
        state
            .apply(SessionCommand::SetNumber {
                owner_id: "adj:adj-1".into(),
                control_id: "hue".into(),
                value: 200.0,
            })
            .unwrap();
        state
            .apply(SessionCommand::RemoveAdjustment("adj-1".into()))
            .unwrap();
        let snapshot = state.snapshot();
        assert!(snapshot.applied_adjustments.is_empty());
        assert!(snapshot
            .layers
            .iter()
            .all(|layer| layer.kind != LayerKind::Adjustment));
        assert!(snapshot.controls.is_empty());
    }

    #[test]
    fn apercu_suit_les_reglages() {
        let mut state = state();
        state
            .apply(SessionCommand::SetNumber {
                owner_id: "adj:adj-1".into(),
                control_id: "exposure".into(),
                value: 0.75,
            })
            .unwrap();
        assert!((state.snapshot().preview.exposure - 0.75).abs() < 1e-9);
        state
            .apply(SessionCommand::ToggleAdjustment("adj-1".into()))
            .unwrap();
        assert!(state.snapshot().preview.is_neutral());
    }

    #[test]
    fn historique_annule_et_retablit() {
        let mut state = state();
        state
            .apply(SessionCommand::PushHistory {
                label: "Test".into(),
                icon: "circle".into(),
            })
            .unwrap();
        assert!(state.snapshot().can_undo);
        state.apply(SessionCommand::Undo).unwrap();
        assert_eq!(state.snapshot().history_index, 4);
        state.apply(SessionCommand::Redo).unwrap();
        assert_eq!(state.snapshot().history_index, 5);
    }

    #[test]
    fn saut_historique_invalide_est_typé() {
        let mut state = state();
        let error = state
            .apply(SessionCommand::JumpHistory(99))
            .expect_err("index invalide");
        assert_eq!(error.code, "invalid_history_index");
    }

    #[test]
    fn nouveau_document_reinitialise() {
        let mut state = state();
        state
            .apply(SessionCommand::CreateDocument(NewDocumentSpec::square(
                "Nouveau", 1024,
            )))
            .unwrap();
        let snapshot = state.snapshot();
        let document = snapshot.document.unwrap();
        assert_eq!(document.name, "Nouveau");
        // M1 : graine = séquence avant incrément + 2, soit 2 sur une session
        // neuve (le document de démonstration utilise déjà la graine 3).
        assert_eq!(document.seed, 2);
        assert_eq!(snapshot.layers.len(), 1);
        assert_eq!(snapshot.history.len(), 1);
        assert_eq!(snapshot.recents[0].name, "Nouveau");
        assert!(snapshot.applied_adjustments.is_empty());
    }

    #[test]
    fn ouverture_recente_reprend_les_dimensions() {
        let mut state = state();
        state
            .apply(SessionCommand::OpenRecent(RecentDocument::new(
                "Affiche Festival",
                "2480 × 3508 px",
                "hier",
                7,
            )))
            .unwrap();
        let snapshot = state.snapshot();
        let document = snapshot.document.unwrap();
        assert_eq!((document.width, document.height), (2480, 3508));
        assert_eq!(snapshot.layers.len(), 2);
        assert_eq!(snapshot.history.len(), 1);
        assert_eq!(snapshot.history[0].label, "Ouverture — Affiche Festival");
    }

    #[test]
    fn fermeture_vide_la_session() {
        let mut state = state();
        state.apply(SessionCommand::CloseDocument).unwrap();
        let snapshot = state.snapshot();
        assert!(snapshot.document.is_none());
        assert!(snapshot.layers.is_empty());
        assert!(snapshot.history.is_empty());
        assert_eq!(snapshot.history_index, -1);
        assert!(state.export(&ExportSettings::default()).is_err());
    }

    #[test]
    fn export_reprend_le_libelle() {
        let state = state();
        let result = state.export(&ExportSettings::default()).unwrap();
        assert!(result
            .message
            .starts_with("Export simulé — Painted Hills.png"));
        assert_eq!(result.width, 5472);
    }

    #[test]
    fn generation_croissante() {
        let mut state = state();
        let before = state.generation();
        state.apply(SessionCommand::ToggleRulers).unwrap();
        assert_eq!(state.generation(), before + 1);
    }
}
