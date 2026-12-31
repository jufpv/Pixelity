//! État de session : le document, ses calques, l'historique et les préférences.
//!
//! Cet état est pur (aucune E/S, aucune horloge) et reproduit exactement les
//! règles observables de la session locale de M1. L'acteur l'enferme dans un
//! thread dédié et diffuse un instantané après chaque lot de commandes.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use pixelity_core::auto_retouch::{
    analyze_auto_enhance_with, detect_straighten_angle, plan_auto_crop, super_resolution_layout,
    AutoCropOptions, AutoEnhanceOptions, BackgroundMaskOptions, CropRatio, SuperResolutionEngine,
    SuperResolutionError, SuperResolutionOptions,
};
use pixelity_core::blend::BlendMode;
use pixelity_core::crop::CropSpec;
use pixelity_core::effects::is_known_effect;
use pixelity_core::paint::{BrushSettings, PointerSample};
use pixelity_core::retouch::{CloneSource, RetouchKind, RetouchSettings};
use pixelity_core::selection::{
    self, ColorSelectionSource, ColorSelectionWorkspace, SelectionMode,
};
use pixelity_core::{
    layer_frame_in, AdjustmentInfo, AdjustmentOp, Affine, AppliedAdjustment, BooleanOp,
    ColorProfile, ContentMap, ControlStore, ControlValue, CoreError, DirtyRegion, DocHistory,
    DocModel, Document, EffectInstance, Fill, FillRule, FloodFillRequest, HistoryEntry, Layer,
    LayerFrame, LayerKind, LayerStyle, LineCap, LineJoin, NewDocumentSpec, PaintStrokeRequest,
    PathNode, PathStroke, PixelResolver, PixelStrokeRequest, PixelStrokeSession, Preview,
    RasterWarpRequest, RecentDocument, Rect, RetouchStrokeRequest, Rgba8, ShapeGeometry, ShapeKind,
    Subpath, TextData, TileGrid, TileId, Vec2, VectorData, VectorPath,
};

use crate::archive::{PersistedPreferences, SessionArchive};
use crate::bounds::{
    argb_to_rgba, background_fill_color, expand_source_rect, layer_style_extent,
    layer_visual_margin, text_approx_bounds,
};
use crate::command::{ControlChoice, ControlNumber, EventKind, NodePart, PointF, SessionCommand};
use crate::geometry::{clean_polygon, clip_polygon_to_rect, clip_polyline_to_rect};
use crate::ports::{GeometryKernel, UnsupportedGeometryKernel};

/// Transformation cumulée d'un calque dans le document : transformation du
/// calque puis celle de ses groupes ancêtres, de l'intérieur vers l'extérieur
/// (même ordre que l'arbre de rendu). Retourne l'identité si le calque est
/// introuvable.
pub fn world_transform_of_layer(layers: &[Layer], layer_id: &str) -> Affine {
    layer_frame_in(layers, layer_id)
        .map(|frame| frame.to_document())
        .unwrap_or(Affine::IDENTITY)
}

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

/// Résumé de la sélection active exposé à l'interface.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectionInfo {
    /// Boîte englobante dans le document affiché.
    pub bounds: Rect,
    /// Fraction de pixels couverts dans `[0, 1]`.
    pub coverage: f64,
    /// Contours fermés de la sélection dans le document affiché, pour le
    /// tracé de l'aide visuelle fidèle à la forme réelle (union, trous…).
    pub outline: Vec<Vec<Vec2>>,
}

/// Recadrage non destructif actif exposé à l'interface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropInfo {
    /// Coin haut-gauche de la fenêtre dans le document source.
    pub x: f32,
    /// Ordonnée du coin haut-gauche.
    pub y: f32,
    /// Largeur de sortie.
    pub width: u32,
    /// Hauteur de sortie.
    pub height: u32,
    /// Angle de redressement en degrés.
    pub angle_degrees: f32,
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
    /// Emplacement système du document courant (absent si temporaire).
    pub document_location: Option<String>,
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
    /// Révision de contenu (rendu) de la session.
    pub render_revision: u64,
    /// Sélection active, si elle n'est pas vide.
    pub selection: Option<SelectionInfo>,
    /// Recadrage non destructif actif.
    pub crop: Option<CropInfo>,
    /// Vrai si l'aperçu contourne les réglages (comparaison avant/après M5).
    pub preview_bypass: bool,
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
        if self.selected_layer.as_deref() == Some("") {
            return None;
        }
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
    selection: Option<Arc<TileGrid>>,
    crop: Option<CropSpec>,
    document_color_space: String,
    document_icc_profile: Option<Vec<u8>>,
    source_width: u32,
    source_height: u32,
}

/// Trait de pinceau/gomme ou de retouche en cours (geste coalescé).
#[derive(Clone, Debug)]
struct ActiveStroke {
    layer_id: String,
    pixels: PixelStrokeSession,
    history_started: bool,
    /// État courant du geste pas encore reporté dans l'entrée d'historique :
    /// la reconstruction complète de `HistoryState` est différée au prochain
    /// échantillon non-peinture ou à la fin du geste.
    history_pending: bool,
    gesture_id: Option<u64>,
    label: String,
    icon: String,
    /// Pour un geste de clonage : `Some(aligned)` afin de persister ou
    /// d'oublier le décalage source entre gestes.
    clone_aligned: Option<bool>,
}

/// Sélection par couleur interactive en cours : la source est figée pour le
/// geste et chaque changement de tolérance recalcule l'aperçu depuis la
/// sélection de base, sans toucher à l'historique.
#[derive(Clone, Debug)]
struct ActiveColorSelection {
    seed: (i32, i32),
    source: Option<ColorSelectionSource>,
    workspace: ColorSelectionWorkspace,
    base_selection: Option<Arc<TileGrid>>,
    mode: String,
    tolerance: f32,
}

/// Remplissage interactif en cours : la base reste immuable et chaque
/// changement de tolérance recalcule la prévisualisation depuis cette base.
#[derive(Clone, Debug)]
struct ActiveFill {
    layer_id: String,
    layer_name: String,
    base_content: ContentMap,
    base: Option<Arc<TileGrid>>,
    dense_source: Option<Arc<ColorSelectionSource>>,
    transform: Affine,
    seed: (i32, i32),
    color: Rgba8,
    opacity: f32,
    selection: Option<Arc<TileGrid>>,
    source_width: u32,
    source_height: u32,
    tolerance: f32,
    initialized: bool,
    preview_exists: bool,
    preview_dirty: Rect,
}

/// Port géométrique stocké par la session (clonable, débogage neutre).
#[derive(Clone)]
struct GeometryPort(Arc<dyn GeometryKernel>);

impl fmt::Debug for GeometryPort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GeometryPort(..)")
    }
}

/// Geste d'édition de nœuds en cours : une seule entrée d'historique et un
/// historique différé jusqu'à la fin du geste.
#[derive(Clone, Debug)]
struct ActiveNodeEdit {
    layer_id: String,
    base_vector: VectorData,
    history_started: bool,
    history_pending: bool,
    gesture_id: Option<u64>,
    label: String,
    icon: String,
}

/// Geste de redimensionnement de boîte texte en cours.
#[derive(Clone, Debug)]
struct ActiveTextFrameResize {
    layer_id: String,
    base: TextData,
    history_started: bool,
    history_pending: bool,
    gesture_id: Option<u64>,
    label: String,
    icon: String,
}

/// Geste de déplacement de calque en cours (coalescé en une entrée d'historique).
#[derive(Clone, Debug)]
struct ActiveTransform {
    layers: Vec<(String, Affine)>,
    history_started: bool,
    history_pending: bool,
    gesture_id: Option<u64>,
    label: String,
    icon: String,
}

/// Déformation par grille 3×3 en cours (aperçu persistant jusqu'à validation).
///
/// La base immuable du calque est conservée pendant toute la session de
/// déformation : chaque déplacement de poignée recalcule l'aperçu depuis cette
/// base, et la validation n'ajoute qu'une seule entrée d'historique.
#[derive(Clone, Debug)]
struct ActiveWarp {
    layer_id: String,
    layer_name: String,
    base_content: ContentMap,
    base: Option<Arc<TileGrid>>,
    base_bounds: Rect,
    selection: Option<Arc<TileGrid>>,
    dirty_region: Rect,
    changed: bool,
}

/// Entrée récente avec son archive réelle éventuelle.
pub(crate) type RecentEntry = (RecentDocument, Option<SessionArchive>);

/// Cache du résumé de sélection (bornes, couverture et contour vectoriel).
///
/// Le calcul du contour parcourt toute la surface du masque ; il est donc
/// mémorisé tant que le masque, le recadrage et les dimensions source ne
/// changent pas, au lieu d'être refait à chaque instantané.
#[derive(Clone, Debug)]
struct SelectionCache {
    selection: Arc<TileGrid>,
    crop: Option<CropSpec>,
    source_width: u32,
    source_height: u32,
    info: Option<SelectionInfo>,
}

/// État de session pur.
#[derive(Clone, Debug)]
pub struct SessionState {
    document: Option<Document>,
    /// Emplacement système du document courant (URI SAF ou chemin). `None`
    /// désigne un projet temporaire non encore enregistré.
    document_location: Option<String>,
    layers: Vec<Layer>,
    selected_layer: Option<String>,
    recents: Vec<RecentDocument>,
    /// Archives des projets récents réels (ouverts, créés ou importés), pour
    /// rouvrir leur contenu exact au lieu de régénérer l'illustration de
    /// démonstration. Les récents de démonstration de la graine n'y figurent
    /// pas et gardent leur comportement procédural.
    recent_archives: BTreeMap<String, SessionArchive>,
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
    /// Calque unique recevant l'illustration d'un récent de démonstration ;
    /// `None` pour la graine M1 à deux calques (`l-bg` + `l-cutout`).
    history: DocHistory<HistoryState>,
    render_revision: u64,
    dirty: DirtyRegion,
    preferences: Preferences,
    seq: u32,
    generation: u64,
    source_width: u32,
    source_height: u32,
    selection: Option<Arc<TileGrid>>,
    crop: Option<CropSpec>,
    selection_cache: RefCell<Option<SelectionCache>>,
    geometry: GeometryPort,
    active_stroke: Option<ActiveStroke>,
    active_color_selection: Option<ActiveColorSelection>,
    active_fill: Option<ActiveFill>,
    active_transform: Option<ActiveTransform>,
    active_text_frame_resize: Option<ActiveTextFrameResize>,
    active_node_edit: Option<ActiveNodeEdit>,
    active_warp: Option<ActiveWarp>,
    /// Décalages destination → source du tampon de clonage persistés par
    /// calque lorsque `aligned = 1` (conservés entre gestes alignés jusqu'à
    /// ce que la source soit redéfinie).
    retouch_clone_deltas: BTreeMap<String, (i32, i32)>,
    gesture_seq: u64,
    /// Geste de contrôle d'effet en cours (glissements de curseur coalescés
    /// en une seule entrée d'historique par instance).
    effect_control_gesture: Option<(u64, String)>,
    preview_bypass: bool,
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
            icc_profile: None,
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
            document_location: None,
            layers,
            selected_layer: None,
            recents: Vec::new(),
            recent_archives: BTreeMap::new(),
            active_tool: "draw".to_string(),
            show_rulers: false,
            show_grid: false,
            show_guides: false,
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
            source_width: 5472,
            source_height: 2736,
            selection: None,
            crop: None,
            selection_cache: RefCell::new(None),
            geometry: GeometryPort(Arc::new(UnsupportedGeometryKernel)),
            active_stroke: None,
            active_color_selection: None,
            active_fill: None,
            active_transform: None,
            active_text_frame_resize: None,
            active_node_edit: None,
            active_warp: None,
            retouch_clone_deltas: BTreeMap::new(),
            gesture_seq: 0,
            effect_control_gesture: None,
            preview_bypass: false,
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

    /// Injecte le noyau géométrique (booléens, fusion, texte) dans la session.
    pub fn with_geometry_kernel(mut self, kernel: Arc<dyn GeometryKernel>) -> Self {
        self.geometry = GeometryPort(kernel);
        self
    }

    /// Numéro de révision de rendu (change uniquement quand les pixels ou les
    /// propriétés composées changent).
    pub fn render_revision(&self) -> u64 {
        self.render_revision
    }

    /// Opérateurs de réglage résolus, associés à l'identifiant de leur calque.
    ///
    /// Un calque de réglage n'apparaît que si son instance est active et que
    /// l'opérateur résolu n'est pas neutre ; le contournement d'aperçu vide la
    /// liste. Le premier réglage actif correspondant l'emporte (la pile
    /// `applied` est ordonnée du plus récent au plus ancien), ce qui gère la
    /// collision historique `adj-1` de la graine M1.
    fn resolved_adjustments(&self) -> Vec<(String, AdjustmentOp)> {
        if self.preview_bypass {
            return Vec::new();
        }
        self.layers
            .iter()
            .filter_map(|layer| {
                let instance = layer.adjustment_instance.as_ref()?;
                let applied = self
                    .applied
                    .iter()
                    .find(|item| item.instance_id == *instance && item.enabled)?;
                let op = AdjustmentOp::resolve(&applied.info, &applied.owner_id(), &self.controls);
                if op.is_neutral() {
                    None
                } else {
                    Some((layer.id.clone(), op))
                }
            })
            .collect()
    }

    /// Modèle de rendu immuable dérivé de l'état courant.
    pub fn document_model(&self) -> DocModel {
        match &self.document {
            Some(document) => {
                let profile = ColorProfile::parse_label(&document.color_space).unwrap_or_default();
                let adjustments = self.resolved_adjustments();
                match &self.crop {
                    Some(crop) => {
                        let (width, height) = crop.output_size();
                        DocModel::from_layers_with_render(
                            width,
                            height,
                            self.source_width,
                            self.source_height,
                            crop.output_to_source(),
                            profile,
                            &self.layers,
                            &self.content,
                            &adjustments,
                            self.render_revision,
                        )
                        .with_effect_controls(self.controls.clone())
                    }
                    None => DocModel::from_layers_with_render(
                        document.width,
                        document.height,
                        self.source_width,
                        self.source_height,
                        Affine::IDENTITY,
                        profile,
                        &self.layers,
                        &self.content,
                        &adjustments,
                        self.render_revision,
                    )
                    .with_effect_controls(self.controls.clone()),
                }
            }
            None => DocModel::empty(1, 1, self.render_revision),
        }
    }

    /// Modèle de rendu miniature d'un calque isolé, cadré sur son contenu.
    ///
    /// Retourne `None` si le document ou le contenu du calque est absent. La
    /// vignette est calculée à la taille demandée (une tuile au plus) depuis
    /// les données source ; elle ne dépend ni du viewport affiché ni du frame
    /// courant, et reste ainsi bon marché à produire de façon différée.
    pub fn layer_preview_model(&mut self, layer_id: &str, size: u32) -> Option<DocModel> {
        let index = self.layer_index(layer_id)?;
        let document = self.document.clone()?;
        let size = size.clamp(8, 256);
        // Sans premier rendu de viewport, le contenu de démonstration n'est
        // pas encore matérialisé : on le génère une seule fois à la demande.
        if self.demo_enabled {
            // Complète aussi les tuiles manquantes si seul un viewport partiel
            // avait déjà été rendu.
            self.ensure_demo_region(Rect::from_size(self.source_width, self.source_height));
        }
        let local = self.layer_bounds_at(&self.layers, index);
        if local.is_empty() {
            return None;
        }
        let world = self.layer_world_transform(layer_id);
        let bounds = world.transform_rect(local);
        if bounds.width <= 0 || bounds.height <= 0 {
            return None;
        }
        let pad = ((bounds.width.max(bounds.height) as f32) * 0.04).max(1.0);
        let framed = Rect::new(
            bounds.x - pad.round() as i32,
            bounds.y - pad.round() as i32,
            bounds.width + pad.round() as i32 * 2,
            bounds.height + pad.round() as i32 * 2,
        );
        let target = &self.layers[index];
        let depth = target.depth;
        let mut end = index + 1;
        if target.kind == LayerKind::Group {
            while end < self.layers.len() && self.layers[end].depth > depth {
                end += 1;
            }
        }
        let mut filtered = Vec::with_capacity(end - index);
        for (offset, source) in self.layers[index..end].iter().enumerate() {
            let mut copy = source.clone();
            copy.depth = source.depth.saturating_sub(depth);
            if offset == 0 {
                copy.transform = world;
                // L'aperçu montre le contenu du calque même masqué ou
                // transparent ; la ligne de la liste signale ces états.
                copy.visible = true;
                copy.opacity = 1.0;
            }
            filtered.push(copy);
        }
        let fw = framed.width.max(1) as f32;
        let fh = framed.height.max(1) as f32;
        let out = size as f32;
        let scale = (out / fw).min(out / fh).max(f32::EPSILON);
        let draw_w = fw * scale;
        let draw_h = fh * scale;
        let offset_x = (out - draw_w) * 0.5;
        let offset_y = (out - draw_h) * 0.5;
        let inv = 1.0 / scale;
        let view = Affine {
            a: inv,
            b: 0.0,
            c: 0.0,
            d: inv,
            e: framed.x as f32 - offset_x * inv,
            f: framed.y as f32 - offset_y * inv,
        };
        let profile = ColorProfile::parse_label(&document.color_space).unwrap_or_default();
        let model = DocModel::from_layers_with_render(
            size,
            size,
            self.source_width.max(1),
            self.source_height.max(1),
            view,
            profile,
            &filtered,
            &self.content,
            &[],
            self.render_revision,
        )
        .with_effect_controls(self.controls.clone());
        Some(model)
    }

    /// Modèle de rendu plein format d'un calque isolé, cadré sur sa boîte
    /// visuelle (marges de styles/effets comprises), pour la projection en
    /// proxy raster PSD (P2.5).
    ///
    /// Le modèle produit un calque de la taille de la boîte englobante, dont
    /// l'origine dans le repère source est portée par `view.e`/`view.f` ; le
    /// calque source est rendu visible, opaque et en mode Normal afin que
    /// l'opacité et le mode de fusion PSD restent portés par la fiche du
    /// calque exporté. Retourne `None` si le calque n'a pas de contenu
    /// affichable (calque de réglage sans masque, calque vide).
    pub fn layer_proxy_model(&mut self, layer_id: &str) -> Option<DocModel> {
        let index = self.layer_index(layer_id)?;
        let document = self.document.clone()?;
        if self.demo_enabled {
            self.ensure_demo_region(Rect::from_size(self.source_width, self.source_height));
        }
        let target = &self.layers[index];
        if target.kind == LayerKind::Adjustment {
            return None;
        }
        let local = self.layer_bounds_at(&self.layers, index);
        if local.is_empty() {
            return None;
        }
        let margin = layer_visual_margin(target)
            + if target.effects.iter().any(|effect| effect.enabled) {
                32
            } else {
                0
            };
        let visual = expand_source_rect(local, margin);
        let world = self.layer_world_transform(layer_id);
        let bounds = world.transform_rect(visual);
        if bounds.width <= 0 || bounds.height <= 0 {
            return None;
        }
        let depth = target.depth;
        let mut end = index + 1;
        let mut filtered = Vec::with_capacity(1);
        // Pour un groupe, on aplatit l'ensemble de son sous-arbre en un seul
        // proxy ; pour un calque simple, seul ce calque est isolé.
        if target.kind == LayerKind::Group {
            while end < self.layers.len() && self.layers[end].depth > depth {
                end += 1;
            }
        }
        for (offset, source) in self.layers[index..end].iter().enumerate() {
            let mut copy = source.clone();
            copy.depth = source.depth.saturating_sub(depth);
            if offset == 0 {
                copy.transform = world;
                copy.visible = true;
                copy.opacity = 1.0;
                copy.blend = "Normal".to_string();
            }
            filtered.push(copy);
        }
        let width = bounds.width.max(1) as u32;
        let height = bounds.height.max(1) as u32;
        let view = Affine {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: bounds.x as f32,
            f: bounds.y as f32,
        };
        let profile = ColorProfile::parse_label(&document.color_space).unwrap_or_default();
        Some(
            DocModel::from_layers_with_render(
                width,
                height,
                self.source_width.max(1),
                self.source_height.max(1),
                view,
                profile,
                &filtered,
                &self.content,
                &[],
                self.render_revision,
            )
            .with_effect_controls(self.controls.clone()),
        )
    }

    /// Modèle de rendu plein format du sous-empilement situé sous un calque
    /// de réglage (réglage inclus), pour l'aplatir en proxy raster PSD (P2.5).
    ///
    /// Retourne `None` si le calque n'est pas un réglage, si le document est
    /// absent ou si le réglage n'a pas de contenu applicable. Le rendu est
    /// cadré sur le document entier (coordonnées source identité) : le proxy
    /// occupe donc tout le canevas à l'export.
    pub fn adjustment_proxy_model(&mut self, layer_id: &str) -> Option<DocModel> {
        let index = self.layer_index(layer_id)?;
        if self.layers[index].kind != LayerKind::Adjustment {
            return None;
        }
        let document = self.document.clone()?;
        if self.demo_enabled {
            self.ensure_demo_region(Rect::from_size(self.source_width, self.source_height));
        }
        let depth = self.layers[index].depth;
        let mut end = index + 1;
        // Le réglage s'applique aux calques situés en dessous dans le même
        // groupe (profondeur >= celle du réglage) jusqu'à la sortie du groupe.
        while end < self.layers.len() && self.layers[end].depth >= depth {
            end += 1;
        }
        let mut filtered = self.layers[index..end].to_vec();
        for layer in &mut filtered {
            layer.depth = layer.depth.saturating_sub(depth);
        }
        let adjustments = self.resolved_adjustments();
        let profile = ColorProfile::parse_label(&document.color_space).unwrap_or_default();
        Some(
            DocModel::from_layers_with_render(
                document.width,
                document.height,
                self.source_width.max(1),
                self.source_height.max(1),
                Affine::IDENTITY,
                profile,
                &filtered,
                &self.content,
                &adjustments,
                self.render_revision,
            )
            .with_effect_controls(self.controls.clone()),
        )
    }

    /// Zones du document modifiées depuis le dernier rendu.
    pub fn take_dirty(&mut self) -> Vec<Rect> {
        let mut rects = self.dirty.take();
        rects.sort_by_key(|rect| (rect.y, rect.x));
        rects
    }

    /// Calque en cours de déplacement Disposition, s'il y en a un.
    pub fn active_transform_layer(&self) -> Option<&str> {
        self.active_transform
            .as_ref()
            .and_then(|active| active.layers.first())
            .map(|(id, _)| id.as_str())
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
        if self.document.is_none() || !self.demo_enabled {
            return 0;
        }
        let width = self.source_width;
        let height = self.source_height;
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

    /// Boîtes englobantes de tous les calques, dérivées de leur contenu.
    ///
    /// Un calque sans contenu reste de taille nulle. Les tuiles raster sont
    /// bornées par leur grille de contenu (bornée au document) ; les tracés
    /// vectoriels par leur chemin ; le texte par une boîte dérivée de sa
    /// position, de sa taille de police et de ses lignes ; un groupe par
    /// l'union des bornes de ses enfants. Les bornes restent dans le repère
    /// local du calque ; sa transformation est appliquée au rendu.
    fn layer_bounds_at(&self, layers: &[Layer], index: usize) -> Rect {
        let Some(layer) = layers.get(index) else {
            return Rect::empty();
        };
        let local = match layer.kind {
            LayerKind::Raster => self
                .content
                .tiles(&layer.id)
                .map(|grid| grid.content_rect())
                .unwrap_or_else(Rect::empty),
            LayerKind::Vector => layer
                .vector
                .as_ref()
                .map(|data| data.effective_path().bounds())
                .unwrap_or_else(Rect::empty),
            LayerKind::Text => layer
                .text
                .as_ref()
                .map(text_approx_bounds)
                .unwrap_or_else(Rect::empty),
            LayerKind::Group => {
                let group_depth = layer.depth;
                let mut bounds = Rect::empty();
                let mut child = index + 1;
                while let Some(next) = layers.get(child) {
                    if next.depth <= group_depth {
                        break;
                    }
                    bounds = bounds.union(&self.layer_bounds_at(layers, child));
                    child += 1;
                }
                bounds
            }
            LayerKind::Adjustment => Rect::empty(),
            LayerKind::Fill => layer
                .vector_mask
                .as_ref()
                .map(|mask| mask.ink_bounds())
                .or_else(|| {
                    self.document_size()
                        .map(|(width, height)| Rect::from_size(width, height))
                })
                .unwrap_or_else(Rect::empty),
        };
        local
    }

    /// Instantané de l'état courant.
    ///
    /// Les calques exposés portent leur boîte englobante dérivée du contenu
    /// courant ; un calque vide a une taille nulle.
    pub fn snapshot(&self) -> SessionSnapshot {
        let mut layers = self.layers.clone();
        for (index, layer) in layers.iter_mut().enumerate() {
            layer.bounds = self.layer_bounds_at(&self.layers, index);
        }
        let mut controls = Vec::with_capacity(self.controls.len());
        for (key, value) in self.controls.entries() {
            if let Some((owner_id, control_id)) = key.split_once('/') {
                controls.push(ControlEntry {
                    owner_id: owner_id.to_string(),
                    control_id: control_id.to_string(),
                    value: value.clone(),
                });
            }
        }
        SessionSnapshot {
            generation: self.generation,
            document: self.document.clone(),
            layers,
            selected_layer: self.selected_layer.clone(),
            document_location: self.document_location.clone(),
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
            controls,
            render_revision: self.render_revision,
            selection: self.selection_info(),
            crop: self.crop.map(|crop| CropInfo {
                x: crop.x,
                y: crop.y,
                width: crop.width,
                height: crop.height,
                angle_degrees: crop.angle_degrees,
            }),
            preview_bypass: self.preview_bypass,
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
        // Une prévisualisation de remplissage n'est valide que pour son geste :
        // toute autre commande documentaire l'annule avant application. Les
        // réglages de contrôles (tolérance mise à jour en direct) restent
        // autorisés pendant le geste.
        let keeps_active_fill = matches!(
            &command,
            C::BeginFloodFill { .. }
                | C::UpdateFloodFill { .. }
                | C::EndFloodFill { .. }
                | C::CancelFloodFill
                | C::SetNumber { .. }
                | C::SetChoice { .. }
                | C::SetControls { .. }
        );
        if self.active_fill.is_some() && !keeps_active_fill {
            self.cancel_flood_fill();
        }
        // Une prévisualisation de sélection couleur n'est valide que pour son
        // geste : toute autre commande la restaure avant de s'appliquer.
        let keeps_active_color_selection = matches!(
            &command,
            C::BeginColorSelection { .. }
                | C::UpdateColorSelection { .. }
                | C::EndColorSelection { .. }
                | C::CancelColorSelection
        );
        if self.active_color_selection.is_some() && !keeps_active_color_selection {
            self.cancel_color_selection();
        }
        // Les états de geste différés doivent être reportés avant toute
        // commande qui pourrait lire ou modifier l'historique. Les commandes
        // de peinture/déplacement eux-mêmes gèrent leur report à la fin du
        // geste (ou l'abandonnent à l'annulation).
        let keeps_active_warp = matches!(
            &command,
            C::BeginLayerWarp { .. }
                | C::UpdateLayerWarp { .. }
                | C::CommitLayerWarp
                | C::CancelLayerWarp
        );
        if self.active_warp.is_some() && !keeps_active_warp {
            // Toute autre intention valide la déformation en cours avant
            // d'être appliquée (une seule entrée d'historique).
            self.commit_layer_warp();
        }
        if !matches!(
            &command,
            C::BeginStroke { .. } | C::UpdateStroke { .. } | C::EndStroke | C::CancelStroke
        ) {
            self.flush_stroke_history();
        }
        if !matches!(
            &command,
            C::BeginLayerTransform { .. }
                | C::BeginLayersTransform { .. }
                | C::UpdateLayerTransform { .. }
                | C::EndLayerTransform
                | C::CancelLayerTransform
        ) {
            self.flush_transform_history();
        }
        if !matches!(
            &command,
            C::BeginTextFrameResize { .. }
                | C::UpdateTextFrameResize { .. }
                | C::EndTextFrameResize
                | C::CancelTextFrameResize
        ) {
            self.flush_text_frame_history();
        }
        if !matches!(
            &command,
            C::BeginNodeEdit { .. } | C::UpdateNodeDrag { .. } | C::EndNodeEdit | C::CancelNodeEdit
        ) {
            self.end_node_edit();
        }
        let is_effect_control = matches!(
            &command,
            C::SetNumber { owner_id, .. }
                | C::SetChoice { owner_id, .. }
                | C::SetControls { owner_id, .. }
                if owner_id.starts_with("effect:")
        );
        if !is_effect_control && self.effect_control_gesture.take().is_some() {
            self.history.end_gesture();
        }
        match command {
            C::CreateDocument(spec) => {
                self.remember_current_recent_archive();
                let name = spec.name.clone();
                self.create_document(spec);
                self.track_current_recent_archive(&name);
                Ok(EventKind::Document)
            }
            C::ResizeCanvas { width, height } => {
                self.resize_canvas(width, height)?;
                Ok(EventKind::Document)
            }
            C::OpenRecent(recent) => {
                self.open_recent(recent);
                Ok(EventKind::Document)
            }
            C::OpenArchive(archive) => {
                Self::validate_archive_vectors(&archive)?;
                self.remember_current_recent_archive();
                let recent_name = archive
                    .document
                    .as_ref()
                    .map(|document| document.name.clone());
                self.apply_archive(archive.clone());
                if let Some(name) = recent_name {
                    self.recent_archives.insert(name, archive);
                }
                Ok(EventKind::Document)
            }
            C::SetDocumentLocation { location } => {
                if let Some(document) = self.document.as_mut() {
                    document.dirty = false;
                }
                self.document_location = location.clone();
                if let Some(document) = self.document.clone() {
                    let existing_seed = self
                        .recents
                        .iter()
                        .find(|recent| recent.name == document.name)
                        .map(|recent| recent.seed)
                        .unwrap_or(document.seed);
                    let size = document.size_label();
                    self.record_recent(
                        RecentDocument::new(document.name, size, "à l'instant", existing_seed)
                            .with_location(location),
                    );
                }
                Ok(EventKind::Document)
            }
            C::RenameDocument { name } => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return Err(SessionError::new(
                        "invalid_document_name",
                        "Le nom du document ne peut pas être vide.",
                    ));
                }
                if let Some(document) = self.document.as_mut() {
                    let previous = std::mem::replace(&mut document.name, name.clone());
                    for recent in &mut self.recents {
                        if recent.name == previous {
                            recent.name = name.clone();
                            break;
                        }
                    }
                    if let Some(archive) = self.recent_archives.remove(&previous) {
                        self.recent_archives.insert(name.clone(), archive);
                    }
                }
                Ok(EventKind::Document)
            }
            C::DiscardDocument => {
                let temporary = self.document_location.is_none();
                let name = self.document.as_ref().map(|document| document.name.clone());
                if temporary {
                    if let Some(name) = name {
                        self.recents.retain(|recent| recent.name != name);
                        self.recent_archives.remove(&name);
                    }
                }
                self.close_document();
                Ok(EventKind::Document)
            }
            C::CloseDocument => {
                self.remember_current_recent_archive();
                self.close_document();
                Ok(EventKind::Document)
            }
            C::RestoreRecents { recents, archives } => {
                self.recents = recents.into_iter().take(20).collect();
                let names: std::collections::BTreeSet<String> =
                    self.recents.iter().map(|item| item.name.clone()).collect();
                self.recent_archives = archives
                    .into_iter()
                    .filter(|(name, _)| names.contains(name))
                    .collect();
                Ok(EventKind::Document)
            }
            C::RestorePreferences(preferences) => {
                self.restore_preferences(preferences);
                Ok(EventKind::Preferences)
            }
            C::SelectTool(id) => {
                // À chaque ouverture de l'outil Sélection de calque, le mode
                // revient au mode par défaut « = » (Nouveau/Remplacer).
                if id == "layerSelect" {
                    self.controls.reset_owner("tool:layerSelect");
                }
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
                // Chaîne vide : aucune sélection explicite de calque.
                self.selected_layer = Some(id);
                Ok(EventKind::Layers)
            }
            C::SetLayersVisibility { ids, visible } => {
                self.set_layers_visibility(&ids, visible);
                Ok(EventKind::Layers)
            }
            C::ToggleLayerVisibility(id) => {
                if self.layer_index(&id).is_none() {
                    return Ok(EventKind::Layers);
                }
                let old_bounds = self.layer_world_bounds(&id);
                let (visible, name) = {
                    let layer = self.layer_mut(&id).expect("calque vérifié");
                    layer.visible = !layer.visible;
                    (layer.visible, layer.name.clone())
                };
                let label = format!(
                    "{} — {}",
                    if visible { "Afficher" } else { "Masquer" },
                    name
                );
                let was_selected = self.selected_layer.as_deref() == Some(id.as_str());
                let region = self.layer_change_region(&id, old_bounds);
                self.push_history_region(label, "visibility", region);
                // Masquer le calque sélectionné ne doit pas laisser la
                // peinture sans cible : bascule sur un calque visible et
                // peignable s'il en existe un.
                if !visible && was_selected {
                    let fallback = self
                        .layers
                        .iter()
                        .find(|layer| {
                            layer.id != id
                                && layer.visible
                                && !layer.locked
                                && layer.kind == LayerKind::Raster
                        })
                        .or_else(|| {
                            self.layers
                                .iter()
                                .find(|layer| layer.id != id && layer.visible)
                        })
                        .map(|layer| layer.id.clone());
                    if let Some(fallback) = fallback {
                        self.selected_layer = Some(fallback);
                    }
                }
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
                if self.layer_index(&id).is_some() {
                    let old_bounds = self.layer_world_bounds(&id);
                    if let Some(layer) = self.layer_mut(&id) {
                        layer.opacity = value.clamp(0.0, 1.0);
                    }
                    let region = self.layer_change_region(&id, old_bounds);
                    self.touch_region(region);
                }
                Ok(EventKind::Layers)
            }
            C::SetLayerBlend { id, mode } => {
                // Comme M1 : un calque inexistant n'écrit rien, pas même une
                // entrée d'historique.
                if self.layer_index(&id).is_some() {
                    let old_bounds = self.layer_world_bounds(&id);
                    if let Some(layer) = self.layer_mut(&id) {
                        layer.blend = mode.clone();
                    }
                    let region = self.layer_change_region(&id, old_bounds);
                    self.push_history_region(
                        format!("Mode de fusion — {mode}"),
                        "layers_outlined",
                        region,
                    );
                }
                Ok(EventKind::Layers)
            }
            C::SetLayerFillOpacity { id, value } => {
                if self.layer_index(&id).is_some() {
                    let old_bounds = self.layer_world_bounds(&id);
                    let value = if value.is_finite() {
                        value.clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    if let Some(layer) = self.layer_mut(&id) {
                        layer.fill_opacity = value;
                    }
                    let region = self.layer_change_region(&id, old_bounds);
                    self.touch_region(region);
                }
                Ok(EventKind::Layers)
            }
            C::SetLayerClipping { id, clipping } => {
                if self.layer_index(&id).is_some() {
                    let old_bounds = self.layer_world_bounds(&id);
                    if let Some(layer) = self.layer_mut(&id) {
                        layer.clipping = clipping;
                    }
                    let region = self.layer_change_region(&id, old_bounds);
                    self.push_history_region(
                        if clipping {
                            "Écrêtage activé".to_string()
                        } else {
                            "Écrêtage désactivé".to_string()
                        },
                        "content_cut_outlined",
                        region,
                    );
                }
                Ok(EventKind::Layers)
            }
            C::SetLayerMaskSettings {
                id,
                density,
                feather,
                inverted,
                linked,
                disabled,
            } => {
                if self.layer_index(&id).is_some() {
                    let old_bounds = self.layer_world_bounds(&id);
                    let density = if density.is_finite() {
                        density.clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    let feather = if feather.is_finite() {
                        feather.max(0.0)
                    } else {
                        0.0
                    };
                    if let Some(layer) = self.layer_mut(&id) {
                        layer.mask_density = density;
                        layer.mask_feather = feather;
                        layer.mask_inverted = inverted;
                        layer.mask_linked = linked;
                        layer.mask_disabled = disabled;
                    }
                    let region = self.layer_change_region(&id, old_bounds);
                    let name = self
                        .layer_index(&id)
                        .and_then(|index| self.layers.get(index))
                        .map(|layer| layer.name.clone())
                        .unwrap_or_default();
                    self.push_history_region(
                        format!("Masque — {name}"),
                        "gradient_outlined",
                        region,
                    );
                }
                Ok(EventKind::Layers)
            }
            C::RenameLayer { id, name } => {
                if self.layer_index(&id).is_some() {
                    if let Some(layer) = self.layer_mut(&id) {
                        layer.name = name.clone();
                    }
                    self.push_history_metadata(format!("Renommer — {name}"), "edit_outlined");
                }
                Ok(EventKind::Layers)
            }
            C::AddLayer { kind, name } => {
                self.add_layer(kind, &name);
                Ok(EventKind::Layers)
            }
            C::AddFillLayer {
                fill,
                vector_mask,
                name,
            } => {
                self.add_fill_layer(fill, vector_mask, name)?;
                Ok(EventKind::Layers)
            }
            C::SetLayerFill { layer_id, fill } => {
                self.set_layer_fill(&layer_id, fill)?;
                Ok(EventKind::Content)
            }
            C::SetLayerVectorMask {
                layer_id,
                vector_mask,
            } => {
                self.set_layer_vector_mask(&layer_id, vector_mask)?;
                Ok(EventKind::Content)
            }
            C::AddRasterLayer {
                name,
                tiles,
                transform,
            } => {
                self.add_raster_layer(name, tiles, transform);
                Ok(EventKind::Layers)
            }
            C::DuplicateLayer(id) => {
                self.duplicate_layer(&id);
                Ok(EventKind::Layers)
            }
            C::DuplicateLayers(ids) => {
                self.duplicate_layers(&ids);
                Ok(EventKind::Layers)
            }
            C::DeleteLayer(id) => {
                self.delete_layer(&id);
                Ok(EventKind::Layers)
            }
            C::DeleteLayers(ids) => {
                self.delete_layers(&ids);
                Ok(EventKind::Layers)
            }
            C::AddGroup(name) => {
                self.add_group(&name);
                Ok(EventKind::Layers)
            }
            C::GroupLayer(id) => {
                self.group_layer(&id);
                Ok(EventKind::Layers)
            }
            C::GroupLayers(ids) => {
                self.group_layers(&ids);
                Ok(EventKind::Layers)
            }
            C::AddMask(id) => {
                if self.layer_index(&id).is_some() {
                    let old_bounds = self.layer_world_bounds(&id);
                    let name = {
                        let layer = self.layer_mut(&id).expect("calque vérifié");
                        layer.has_mask = true;
                        layer.name.clone()
                    };
                    if self.content.mask(&id).is_none() {
                        let width = self.source_width;
                        let height = self.source_height;
                        let mask =
                            Arc::new(PixelResolver::filled_grid(width, height, Rgba8::WHITE));
                        self.content.set_mask(id.clone(), mask);
                    }
                    let region = self.layer_change_region(&id, old_bounds);
                    self.push_history_region(
                        format!("Ajouter un masque — {name}"),
                        "masks_outlined",
                        region,
                    );
                }
                Ok(EventKind::Layers)
            }
            C::MoveLayer { id, delta } => {
                self.move_layer(&id, delta);
                Ok(EventKind::Layers)
            }
            C::AddVectorLayer { data, name } => {
                self.add_vector_layer(data, name)?;
                Ok(EventKind::Layers)
            }
            C::AddVectorGroup { name, layers } => {
                self.add_vector_group(name, layers)?;
                Ok(EventKind::Layers)
            }
            C::UpdateVectorLayer { id, data } => {
                self.update_vector_layer(&id, data)?;
                Ok(EventKind::Layers)
            }
            C::MergeVectorPaths { id } => {
                self.merge_vector_paths(&id)?;
                Ok(EventKind::Layers)
            }
            C::BooleanVectorLayers {
                base_id,
                other_id,
                operation,
            } => {
                self.boolean_vector_layers(&base_id, &other_id, &operation)?;
                Ok(EventKind::Layers)
            }
            C::BeginNodeEdit { layer_id } => {
                self.begin_node_edit(&layer_id)?;
                Ok(EventKind::Content)
            }
            C::UpdateNodeDrag {
                layer_id,
                subpath,
                node,
                part,
                x,
                y,
            } => {
                self.update_node_drag(&layer_id, subpath as usize, node as usize, part, x, y)?;
                Ok(EventKind::Content)
            }
            C::EndNodeEdit => {
                self.end_node_edit();
                Ok(EventKind::Content)
            }
            C::CancelNodeEdit => {
                self.cancel_node_edit();
                Ok(EventKind::Content)
            }
            C::DeleteNode {
                layer_id,
                subpath,
                node,
            } => {
                self.delete_node(&layer_id, subpath as usize, node as usize)?;
                Ok(EventKind::Layers)
            }
            C::InsertNode {
                layer_id,
                subpath,
                node,
            } => {
                self.insert_node(&layer_id, subpath as usize, node as usize)?;
                Ok(EventKind::Layers)
            }
            C::SetNodeSmooth {
                layer_id,
                subpath,
                node,
            } => {
                self.set_node_smooth(&layer_id, subpath as usize, node as usize)?;
                Ok(EventKind::Layers)
            }
            C::SetNodePosition {
                layer_id,
                subpath,
                node,
                x,
                y,
            } => {
                self.set_node_position(&layer_id, subpath as usize, node as usize, x, y)?;
                Ok(EventKind::Layers)
            }
            C::RoundNodeCorner {
                layer_id,
                subpath,
                node,
                radius,
            } => {
                self.round_node_corner(&layer_id, subpath as usize, node as usize, radius)?;
                Ok(EventKind::Layers)
            }
            C::AppendShapeToVectorLayer {
                layer_id,
                shape,
                fill,
                stroke,
            } => {
                self.append_shape_to_vector_layer(&layer_id, shape, fill, stroke)?;
                Ok(EventKind::Content)
            }
            C::SetVectorFill { layer_id, fill } => {
                self.set_vector_fill(&layer_id, fill)?;
                Ok(EventKind::Content)
            }
            C::SetVectorStroke { layer_id, stroke } => {
                self.set_vector_stroke(&layer_id, stroke)?;
                Ok(EventKind::Content)
            }
            C::AddTextLayer(data) => {
                self.add_text_layer(data);
                Ok(EventKind::Layers)
            }
            C::UpdateTextLayer { id, data } => {
                self.update_text_layer(&id, data);
                Ok(EventKind::Layers)
            }
            C::ConvertTextToVector { id } => {
                self.convert_text_to_vector(&id)?;
                Ok(EventKind::Layers)
            }
            C::TramerLayers { layer_ids } => {
                self.tramer_layers(&layer_ids)?;
                Ok(EventKind::Layers)
            }
            C::SetLayerStyle { id, style } => {
                self.set_layer_style(&id, style);
                Ok(EventKind::Layers)
            }
            C::SelectRectangle {
                x,
                y,
                width,
                height,
                feather,
                mode,
                antialias,
            } => {
                self.select_rectangle(x, y, width, height, feather, &mode, antialias);
                Ok(EventKind::Selection)
            }
            C::SelectEllipse {
                x,
                y,
                width,
                height,
                feather,
                mode,
                antialias,
            } => {
                self.select_ellipse(x, y, width, height, feather, &mode, antialias);
                Ok(EventKind::Selection)
            }
            C::SelectLasso {
                points,
                smooth,
                feather,
                mode,
                antialias,
            } => {
                self.select_lasso(&points, smooth, feather, &mode, antialias);
                Ok(EventKind::Selection)
            }
            C::SelectPolygon {
                points,
                feather,
                mode,
                antialias,
            } => {
                self.select_polygon(&points, feather, &mode, antialias);
                Ok(EventKind::Selection)
            }
            C::MagicWand {
                x,
                y,
                tolerance,
                contiguous,
                sample_all,
                feather,
                mode,
            } => {
                self.magic_wand(x, y, tolerance, contiguous, sample_all, feather, &mode);
                Ok(EventKind::Selection)
            }
            C::ColorRangeSelect {
                x,
                y,
                range,
                smoothness,
                sample_all,
                mode,
            } => {
                self.color_range_select(x, y, range, smoothness, sample_all, &mode);
                Ok(EventKind::Selection)
            }
            C::BeginColorSelection {
                x,
                y,
                tolerance,
                mode,
            } => {
                self.begin_color_selection(x, y, tolerance, &mode);
                Ok(EventKind::Selection)
            }
            C::UpdateColorSelection { tolerance } => {
                self.update_color_selection(tolerance);
                Ok(EventKind::Selection)
            }
            C::EndColorSelection { tolerance } => {
                self.end_color_selection(tolerance);
                Ok(EventKind::Selection)
            }
            C::CancelColorSelection => {
                self.cancel_color_selection();
                Ok(EventKind::Selection)
            }
            C::InvertSelection => {
                self.invert_selection();
                Ok(EventKind::Selection)
            }
            C::FeatherSelection { radius } => {
                self.feather_selection(radius);
                Ok(EventKind::Selection)
            }
            C::GrowSelection { radius } => {
                self.grow_selection(radius);
                Ok(EventKind::Selection)
            }
            C::ShrinkSelection { radius } => {
                self.shrink_selection(radius);
                Ok(EventKind::Selection)
            }
            C::ClearSelection => {
                self.clear_selection();
                Ok(EventKind::Selection)
            }
            C::MaskFromSelection { layer_id } => {
                self.mask_from_selection(&layer_id);
                Ok(EventKind::Layers)
            }
            C::BeginStroke {
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
            } => {
                self.begin_stroke(x, y, pressure, tilt_x, tilt_y);
                Ok(EventKind::Content)
            }
            C::UpdateStroke {
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
            } => {
                self.update_stroke(x, y, pressure, tilt_x, tilt_y);
                Ok(EventKind::Content)
            }
            C::EndStroke => {
                self.end_stroke();
                Ok(EventKind::Content)
            }
            C::CancelStroke => {
                self.cancel_stroke();
                Ok(EventKind::Content)
            }
            C::FloodFill {
                x,
                y,
                tolerance,
                contiguous,
                sample_all,
            } => {
                self.flood_fill(x, y, tolerance, contiguous, sample_all);
                Ok(EventKind::Content)
            }
            C::BeginFloodFill {
                x,
                y,
                tolerance,
                contiguous,
                sample_all,
            } => {
                self.begin_flood_fill(x, y, tolerance, contiguous, sample_all);
                Ok(EventKind::Content)
            }
            C::UpdateFloodFill { tolerance } => {
                self.update_flood_fill(tolerance);
                Ok(EventKind::Content)
            }
            C::EndFloodFill { tolerance } => {
                self.end_flood_fill(tolerance);
                Ok(EventKind::Content)
            }
            C::CancelFloodFill => {
                self.cancel_flood_fill();
                Ok(EventKind::Content)
            }
            C::ApplyCrop {
                x,
                y,
                width,
                height,
                angle_degrees,
            } => {
                self.apply_crop(x, y, width, height, angle_degrees);
                Ok(EventKind::Content)
            }
            C::ClearCrop => {
                self.clear_crop();
                Ok(EventKind::Content)
            }
            C::AutoEnhance {
                strength,
                preserve_tone,
            } => {
                self.auto_enhance(strength, preserve_tone)?;
                Ok(EventKind::Adjustments)
            }
            C::RemoveBackground {
                layer_id,
                tolerance,
                edge_refine,
                feather,
                sample_all,
            } => {
                self.remove_background(&layer_id, tolerance, edge_refine, feather, sample_all)?;
                Ok(EventKind::Layers)
            }
            C::AutoCrop {
                angle_degrees,
                auto_crop,
                ratio,
            } => {
                self.auto_crop(angle_degrees, auto_crop, &ratio);
                Ok(EventKind::Content)
            }
            C::SuperResolution {
                factor,
                denoise,
                face,
                engine,
            } => {
                self.super_resolution(factor, denoise, face, &engine)?;
                Ok(EventKind::Content)
            }
            C::CropLayers {
                x,
                y,
                width,
                height,
            } => {
                self.crop_layers(x, y, width, height);
                Ok(EventKind::Content)
            }
            C::SetLayerTransform { id, transform } => {
                self.set_layer_transform(&id, transform);
                Ok(EventKind::Content)
            }
            C::SetLayersTransform { transforms } => {
                self.set_layers_transform(&transforms);
                Ok(EventKind::Content)
            }
            C::BeginTextFrameResize { id } => {
                self.begin_text_frame_resize(&id);
                Ok(EventKind::Content)
            }
            C::UpdateTextFrameResize {
                id,
                x,
                y,
                width,
                height,
            } => {
                self.update_text_frame_resize(&id, x, y, width, height);
                Ok(EventKind::Content)
            }
            C::EndTextFrameResize => {
                self.end_text_frame_resize();
                Ok(EventKind::Content)
            }
            C::CancelTextFrameResize => {
                self.cancel_text_frame_resize();
                Ok(EventKind::Content)
            }
            C::BeginLayerTransform { id } => {
                self.begin_layer_transform(&id);
                Ok(EventKind::Content)
            }
            C::BeginLayersTransform { ids } => {
                self.begin_layers_transform(&ids);
                Ok(EventKind::Content)
            }
            C::UpdateLayerTransform { id, dx, dy } => {
                self.update_layer_transform(&id, dx, dy);
                Ok(EventKind::Content)
            }
            C::EndLayerTransform => {
                self.end_layer_transform();
                Ok(EventKind::Content)
            }
            C::CancelLayerTransform => {
                self.cancel_layer_transform();
                Ok(EventKind::Content)
            }
            C::TranslateLayer { id, dx, dy } => {
                self.translate_layer(&id, dx, dy);
                Ok(EventKind::Content)
            }
            C::FlipLayer { id, horizontal } => {
                self.flip_layer(&id, horizontal);
                Ok(EventKind::Content)
            }
            C::RotateLayer { id, degrees } => {
                self.rotate_layer(&id, degrees);
                Ok(EventKind::Content)
            }
            C::ResetLayerTransform { id } => {
                self.reset_layer_transform(&id);
                Ok(EventKind::Content)
            }
            C::BeginLayerWarp { layer_id } => {
                self.begin_layer_warp(&layer_id);
                Ok(EventKind::Content)
            }
            C::UpdateLayerWarp { layer_id, points } => {
                self.update_layer_warp(&layer_id, &points);
                Ok(EventKind::Content)
            }
            C::CommitLayerWarp => {
                self.commit_layer_warp();
                Ok(EventKind::Content)
            }
            C::CancelLayerWarp => {
                self.cancel_layer_warp();
                Ok(EventKind::Content)
            }
            C::SetNumber {
                owner_id,
                control_id,
                value,
            } => {
                if Self::is_clone_source_control(&owner_id, &control_id) {
                    // Redéfinir la source ré-ancre le vecteur au prochain geste.
                    self.retouch_clone_deltas.clear();
                }
                self.controls.set_number(&owner_id, &control_id, value);
                if owner_id.starts_with("effect:") {
                    let region = self.effect_owner_region(&owner_id);
                    self.touch_region(region);
                    self.record_effect_control_history(&owner_id);
                } else if owner_id.starts_with("adj:") {
                    let region = self.adjustment_owner_region(&owner_id);
                    self.touch_region(region);
                } else {
                    if owner_id == "tool:shape" || owner_id == "tool:pen" {
                        self.apply_shape_tool_style_to_selected_vector(
                            &owner_id,
                            &control_id,
                            value,
                        );
                    }
                    self.mark_document_dirty();
                }
                Ok(EventKind::Controls)
            }
            C::SetChoice {
                owner_id,
                control_id,
                value,
            } => {
                if owner_id == "tool:patch" && control_id == "mode" {
                    self.retouch_clone_deltas.clear();
                }
                if owner_id == "tool:arrange" && control_id == "mode" && value == "Classique" {
                    self.commit_layer_warp();
                }
                self.controls.set_choice(&owner_id, &control_id, value);
                if owner_id.starts_with("effect:") {
                    let region = self.effect_owner_region(&owner_id);
                    self.touch_region(region);
                    self.record_effect_control_history(&owner_id);
                } else if owner_id.starts_with("adj:") {
                    let region = self.adjustment_owner_region(&owner_id);
                    self.touch_region(region);
                } else {
                    self.mark_document_dirty();
                }
                Ok(EventKind::Controls)
            }
            C::ResetOwner(owner_id) => {
                if matches!(owner_id.as_str(), "tool:clone" | "tool:patch") {
                    self.retouch_clone_deltas.clear();
                }
                let had_entries = self
                    .controls
                    .entries()
                    .any(|(key, _)| key.starts_with(&format!("{owner_id}/")));
                self.controls.reset_owner(&owner_id);
                if had_entries && owner_id.starts_with("effect:") {
                    let region = self.effect_owner_region(&owner_id);
                    self.push_history_region(
                        format!("Réinitialiser l'effet — {owner_id}"),
                        "restart_alt",
                        region,
                    );
                } else if had_entries && owner_id.starts_with("adj:") {
                    let region = self.adjustment_owner_region(&owner_id);
                    self.touch_region(region);
                }
                Ok(EventKind::Controls)
            }
            C::SetControls {
                owner_id,
                numbers,
                choices,
                remove,
            } => {
                let mut changed = false;
                for control_id in &remove {
                    changed |= self.controls.remove(&owner_id, control_id);
                }
                for item in &numbers {
                    if Self::is_clone_source_control(&owner_id, &item.control_id) {
                        self.retouch_clone_deltas.clear();
                    }
                    self.controls
                        .set_number(&owner_id, &item.control_id, item.value);
                    changed = true;
                }
                for item in &choices {
                    self.controls
                        .set_choice(&owner_id, &item.control_id, &item.value);
                    changed = true;
                }
                if changed {
                    if owner_id.starts_with("effect:") {
                        let region = self.effect_owner_region(&owner_id);
                        self.touch_region(region);
                        self.record_effect_control_history(&owner_id);
                    } else if owner_id.starts_with("adj:") {
                        let region = self.adjustment_owner_region(&owner_id);
                        self.touch_region(region);
                    } else {
                        if owner_id == "tool:shape" || owner_id == "tool:pen" {
                            for item in &numbers {
                                self.apply_shape_tool_style_to_selected_vector(
                                    &owner_id,
                                    &item.control_id,
                                    item.value,
                                );
                            }
                        }
                        self.mark_document_dirty();
                    }
                }
                Ok(EventKind::Controls)
            }
            C::ApplyAdjustment(info) => {
                self.apply_adjustment(info);
                Ok(EventKind::Adjustments)
            }
            C::ApplyAdjustmentWithControls {
                info,
                numbers,
                choices,
            } => {
                self.apply_adjustment_with_controls(info, &numbers, &choices);
                Ok(EventKind::Adjustments)
            }
            C::SetPreviewBypass(enabled) => {
                if self.preview_bypass != enabled {
                    self.preview_bypass = enabled;
                    self.touch();
                }
                Ok(EventKind::Adjustments)
            }
            C::SetDocumentProfile(profile) => {
                self.set_document_profile(&profile)?;
                Ok(EventKind::Document)
            }
            C::RemoveAdjustment(instance_id) => {
                let region = self.adjustment_owner_region(&format!("adj:{instance_id}"));
                if self.remove_adjustment(&instance_id) {
                    self.touch_region(region);
                }
                Ok(EventKind::Adjustments)
            }
            C::ToggleAdjustment(instance_id) => {
                // M1 parcourt toute la pile : si deux instances partagent le
                // même identifiant (graine `adj-1` puis premier réglage), les
                // deux sont basculées.
                let mut changed = false;
                for applied in self
                    .applied
                    .iter_mut()
                    .filter(|item| item.instance_id == instance_id)
                {
                    applied.enabled = !applied.enabled;
                    changed = true;
                }
                if changed {
                    let region = self.adjustment_owner_region(&format!("adj:{instance_id}"));
                    self.touch_region(region);
                }
                Ok(EventKind::Adjustments)
            }
            C::AddEffect {
                layer_id,
                effect_id,
            } => {
                self.add_effect(&layer_id, &effect_id)?;
                Ok(EventKind::Layers)
            }
            C::RemoveEffect {
                layer_id,
                instance_id,
            } => {
                self.remove_effect(&layer_id, &instance_id);
                Ok(EventKind::Layers)
            }
            C::ToggleEffect {
                layer_id,
                instance_id,
            } => {
                self.toggle_effect(&layer_id, &instance_id);
                Ok(EventKind::Layers)
            }
            C::MoveEffect {
                layer_id,
                instance_id,
                delta,
            } => {
                self.move_effect(&layer_id, &instance_id, delta);
                Ok(EventKind::Layers)
            }
            C::RasterizeEffects { layer_id } => {
                self.rasterize_effects(&layer_id);
                Ok(EventKind::Content)
            }
            C::Undo => {
                self.active_stroke = None;
                self.active_fill = None;
                self.active_color_selection = None;
                self.active_transform = None;
                self.active_text_frame_resize = None;
                self.active_node_edit = None;
                self.active_warp = None;
                let state = self.history.undo().cloned();
                if let Some(state) = state {
                    self.restore(state);
                }
                Ok(EventKind::History)
            }
            C::Redo => {
                self.active_stroke = None;
                self.active_fill = None;
                self.active_color_selection = None;
                self.active_transform = None;
                self.active_text_frame_resize = None;
                self.active_node_edit = None;
                self.active_warp = None;
                let state = self.history.redo().cloned();
                if let Some(state) = state {
                    self.restore(state);
                }
                Ok(EventKind::History)
            }
            C::JumpHistory(index) => {
                self.active_stroke = None;
                self.active_fill = None;
                self.active_color_selection = None;
                self.active_transform = None;
                self.active_text_frame_resize = None;
                self.active_node_edit = None;
                self.active_warp = None;
                let state = self.history.jump(index)?.clone();
                self.restore(state);
                Ok(EventKind::History)
            }
            C::PushHistory { label, icon } => {
                self.push_history_metadata(label, &icon);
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

    /// Archive documentaire complète et sans perte de la session (M6).
    ///
    /// Capture le document, les calques, leur contenu, les réglages et
    /// contrôles, les dimensions source, le recadrage, la sélection, la couleur
    /// d'avant-plan, le contournement d'aperçu et la version de schéma.
    pub fn to_archive(&self) -> SessionArchive {
        SessionArchive {
            schema_version: 1,
            document: self.document.clone(),
            layers: self.layers.clone(),
            selected_layer: self.selected_layer.clone(),
            content: self.content.clone(),
            applied_adjustments: self.applied.clone(),
            controls: self.controls.clone(),
            source_width: self.source_width,
            source_height: self.source_height,
            crop: self.crop,
            selection: self.selection.clone(),
            preview_bypass: self.preview_bypass,
        }
    }

    /// Accès aux préférences persistantes courantes.
    pub fn preferences(&self) -> &Preferences {
        &self.preferences
    }

    /// Exporte les préférences persistantes (y compris la profondeur
    /// d'historique) vers le contrat de configuration.
    pub fn persisted_preferences(&self) -> PersistedPreferences {
        PersistedPreferences {
            autosave: self.preferences.autosave,
            autosave_seconds: self.preferences.autosave_seconds,
            undo_depth: self.history.depth(),
            language: self.preferences.language.clone(),
            theme_name: self.preferences.theme_name.clone(),
            interpolation: self.preferences.interpolation.clone(),
            brush_cursor: self.preferences.brush_cursor,
            tool_rail_side: self.preferences.tool_rail_side.clone(),
            compact_panels: self.preferences.compact_panels,
        }
    }

    /// Restaure des préférences persistantes sans toucher au document ni à
    /// l'historique (hors borne de profondeur).
    pub fn restore_preferences(&mut self, preferences: PersistedPreferences) {
        self.preferences = Preferences {
            autosave: preferences.autosave,
            autosave_seconds: preferences.autosave_seconds,
            language: preferences.language,
            theme_name: preferences.theme_name,
            interpolation: preferences.interpolation,
            brush_cursor: preferences.brush_cursor,
            tool_rail_side: preferences.tool_rail_side,
            compact_panels: preferences.compact_panels,
        };
        self.history.set_depth(preferences.undo_depth);
    }

    /// Reconstruit une session neuve depuis une archive documentaire (M6).
    ///
    /// Les préférences d'interface et la liste des documents récents gardent
    /// leurs valeurs par défaut ; l'état documentaire est entièrement restauré,
    /// la pile d'historique est vidée puis initialisée avec une entrée
    /// « Ouverture — <nom> », et la séquence d'identifiants est avancée pour
    /// éviter toute collision avec les identifiants `l-N` / `adj-N` importés.
    pub fn from_archive(archive: SessionArchive) -> Self {
        let mut state = Self::seeded();
        state.apply_archive(archive);
        state
    }

    /// Taille effective (après recadrage) du document ouvert, si présent.
    pub fn document_size(&self) -> Option<(u32, u32)> {
        self.document.as_ref().map(|_| self.effective_size())
    }

    fn apply_archive(&mut self, archive: SessionArchive) {
        let name = archive
            .document
            .as_ref()
            .map(|document| document.name.clone());
        self.document = archive.document;
        self.document_location = None;
        let mut layers = archive.layers;
        for layer in &mut layers {
            if let Some(vector) = layer.vector.as_mut() {
                vector.normalize_geometry();
            }
        }
        self.layers = layers;
        self.selected_layer = archive.selected_layer;
        self.content = archive.content;
        self.applied = archive.applied_adjustments;
        self.controls = archive.controls;
        self.source_width = archive.source_width;
        self.source_height = archive.source_height;
        self.crop = archive.crop;
        self.selection = archive.selection;
        self.active_tool = "hand".to_string();
        self.preview_bypass = archive.preview_bypass;
        self.active_stroke = None;
        self.active_fill = None;
        self.active_color_selection = None;
        self.active_transform = None;
        self.active_text_frame_resize = None;
        self.active_node_edit = None;
        self.active_warp = None;
        self.retouch_clone_deltas.clear();
        self.demo_enabled = false;
        self.demo_generated.clear();
        self.content_version += 1;
        self.render_revision += 1;
        if let Some(document) = self.document.as_ref() {
            if self.source_width == 0 || self.source_height == 0 {
                self.source_width = document.width;
                self.source_height = document.height;
            }
        }
        self.sync_document_size();
        let max_sequence = self.scan_max_sequence();
        self.seq = self.seq.max(max_sequence.saturating_add(2));
        self.history.clear();
        self.dirty.clear();
        if let Some((width, height)) = self.document_size() {
            self.dirty.add(Rect::from_size(width, height));
        }
        if let Some(name) = name {
            self.push_history_entry(HistoryEntry::new(
                format!("Ouverture — {name}"),
                "folder_open",
            ));
        }
        if let Some(document) = self.document.clone() {
            let existing_seed = self
                .recents
                .iter()
                .find(|recent| recent.name == document.name)
                .map(|recent| recent.seed)
                .unwrap_or(document.seed);
            self.record_recent(RecentDocument::new(
                document.name.clone(),
                document.size_label(),
                "à l'instant",
                existing_seed,
            ));
        }
    }

    /// Plus grand suffixe numérique des identifiants `l-N` / `adj-N` présents.
    fn scan_max_sequence(&self) -> u32 {
        let mut max = 0u32;
        let mut consider = |id: &str| {
            let suffix = id
                .strip_prefix("l-")
                .or_else(|| id.strip_prefix("adj-"))
                .or_else(|| id.strip_prefix("fx-"));
            if let Some(number) = suffix.and_then(|value| value.parse::<u32>().ok()) {
                max = max.max(number);
            }
        };
        for layer in &self.layers {
            consider(&layer.id);
            if let Some(instance) = layer.adjustment_instance.as_deref() {
                consider(instance);
            }
            for effect in &layer.effects {
                consider(&effect.id);
            }
        }
        for applied in &self.applied {
            consider(&applied.instance_id);
        }
        for (key, _) in self.controls.entries() {
            if let Some((owner, _)) = key.split_once('/') {
                if let Some(instance) = owner
                    .strip_prefix("adj:")
                    .or_else(|| owner.strip_prefix("effect:"))
                {
                    consider(instance);
                }
            }
        }
        max
    }

    // --- helpers ----------------------------------------------------------

    fn effective_size(&self) -> (u32, u32) {
        match &self.crop {
            Some(crop) => crop.output_size(),
            None => (self.source_width, self.source_height),
        }
    }

    fn sync_document_size(&mut self) {
        let (width, height) = self.effective_size();
        if let Some(document) = self.document.as_mut() {
            document.width = width;
            document.height = height;
        }
    }

    /// Couleur de l'outil Dessin (`tool:draw/color`), avec repli en lecture sur
    /// `tool:brush/color` pour les anciens documents.
    fn brush_color(&self) -> Rgba8 {
        const DEFAULT_BRUSH_COLOR: u32 = 0xFFF2_E6D8;
        let raw = self
            .controls
            .number("tool:draw", "color")
            .or_else(|| self.controls.number("tool:brush", "color"))
            .filter(|value| value.is_finite())
            .map(|value| value.round().clamp(0.0, u32::MAX as f64) as u32)
            .unwrap_or(DEFAULT_BRUSH_COLOR);
        Rgba8::new(
            ((raw >> 16) & 0xFF) as u8,
            ((raw >> 8) & 0xFF) as u8,
            (raw & 0xFF) as u8,
            ((raw >> 24) & 0xFF) as u8,
        )
    }

    /// Couleur du remplissage : contrôle partagé `tool:draw/color` lorsque le
    /// Remplissage est un mode de Dessin ; l'outil historique `fill` conserve
    /// son propre contrôle en repli.
    fn fill_color(&self) -> Rgba8 {
        const DEFAULT_FILL_COLOR: u32 = 0xFFF2_E6D8;
        let shared_draw_fill = self.active_tool == "draw" && self.draw_mode() == "Remplissage";
        let value = if shared_draw_fill {
            self.controls.number("tool:draw", "color")
        } else {
            self.controls
                .number("tool:fill", "color")
                .or_else(|| self.controls.number("tool:draw", "color"))
        };
        let raw = value
            .filter(|value| value.is_finite())
            .map(|value| value.round().clamp(0.0, u32::MAX as f64) as u32)
            .unwrap_or(DEFAULT_FILL_COLOR);
        Rgba8::new(
            ((raw >> 16) & 0xFF) as u8,
            ((raw >> 8) & 0xFF) as u8,
            (raw & 0xFF) as u8,
            ((raw >> 24) & 0xFF) as u8,
        )
    }

    /// Opacité du remplissage, partagée avec Dessin (`tool:draw/opacity`).
    fn fill_opacity(&self) -> f32 {
        let shared_draw_fill = self.active_tool == "draw" && self.draw_mode() == "Remplissage";
        let value = if shared_draw_fill {
            self.controls.number("tool:draw", "opacity")
        } else {
            self.controls
                .number("tool:fill", "opacity")
                .or_else(|| self.controls.number("tool:draw", "opacity"))
        };
        value
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(0.0, 1.0) as f32)
            .unwrap_or(1.0)
    }

    fn selection_info(&self) -> Option<SelectionInfo> {
        let mask = self.selection.as_ref()?;
        let crop = self.crop;
        {
            let cache = self.selection_cache.borrow();
            if let Some(cached) = cache.as_ref() {
                if Arc::ptr_eq(&cached.selection, mask)
                    && cached.crop == crop
                    && cached.source_width == self.source_width
                    && cached.source_height == self.source_height
                {
                    return cached.info.clone();
                }
            }
        }
        let summary = selection::summary(mask);
        let info = if summary.bounds.is_empty() {
            None
        } else {
            let source_outline = selection::outline_in_bounds(mask, summary.bounds);
            let (bounds, outline) = match &crop {
                Some(crop) => {
                    let bounds = crop.source_rect_to_output(summary.bounds);
                    let outline = match crop.source_to_output() {
                        Some(to_output) => source_outline
                            .into_iter()
                            .map(|contour| {
                                contour
                                    .into_iter()
                                    .map(|point| {
                                        let (x, y) = to_output.apply(point.x, point.y);
                                        Vec2::new(x, y)
                                    })
                                    .collect()
                            })
                            .collect(),
                        None => Vec::new(),
                    };
                    (bounds, outline)
                }
                None => (summary.bounds, source_outline),
            };
            let (width, height) = self.effective_size();
            let clipped = bounds.clip(width, height);
            Some(SelectionInfo {
                bounds: if clipped.is_empty() { bounds } else { clipped },
                coverage: summary.covered,
                outline,
            })
        };
        *self.selection_cache.borrow_mut() = Some(SelectionCache {
            selection: Arc::clone(mask),
            crop,
            source_width: self.source_width,
            source_height: self.source_height,
            info: info.clone(),
        });
        info
    }

    fn output_to_source_point(&self, x: f32, y: f32) -> (f32, f32) {
        match &self.crop {
            Some(crop) => crop.output_to_source().apply(x, y),
            None => (x, y),
        }
    }

    /// Transformation cumulée d'un calque : transformations des groupes
    /// ancêtres puis transformation propre du calque (même ordre que l'arbre
    /// de rendu).
    fn layer_world_transform(&self, layer_id: &str) -> Affine {
        world_transform_of_layer(&self.layers, layer_id)
    }

    /// Boîte englobante visible d'un calque (et de ses descendants pour un
    /// groupe) dans le repère source du document, transformations comprises.
    ///
    /// Sert à calculer la dirty-rect d'une édition locale sans diff pixel par
    /// pixel. Un calque de réglage sans masque peut modifier tout le document :
    /// sa zone sale est alors le canevas complet ; avec un masque, la zone
    /// couverte par le masque suffit.
    fn layer_world_bounds(&self, layer_id: &str) -> Rect {
        let Some(start) = self.layer_index(layer_id) else {
            return Rect::empty();
        };
        let root_depth = self.layers[start].depth;
        let mut bounds = Rect::empty();
        let mut index = start;
        while index < self.layers.len() {
            let layer = &self.layers[index];
            if index > start && layer.depth <= root_depth {
                break;
            }
            if layer.visible && layer.opacity > 0.0 {
                match layer.kind {
                    LayerKind::Adjustment => {
                        bounds = bounds.union(&self.adjustment_world_bounds(layer));
                    }
                    LayerKind::Raster | LayerKind::Vector | LayerKind::Text | LayerKind::Fill => {
                        let local = self.layer_bounds_at(&self.layers, index);
                        if !local.is_empty() {
                            let visual = expand_source_rect(local, layer_visual_margin(layer));
                            let world = self.layer_world_transform(&layer.id);
                            bounds = bounds.union(&world.transform_rect(visual));
                        }
                    }
                    LayerKind::Group => {}
                }
            }
            index += 1;
        }
        if bounds.is_empty() {
            Rect::empty()
        } else {
            // Marge d'un pixel pour l'échantillonnage bilinéaire des bords.
            Rect::new(
                bounds.x - 1,
                bounds.y - 1,
                bounds.width + 2,
                bounds.height + 2,
            )
        }
    }

    /// Zone d'effet d'un calque de réglage : le masque transformé s'il existe,
    /// sinon tout le canevas source.
    fn adjustment_world_bounds(&self, layer: &Layer) -> Rect {
        if let Some(mask) = self.content.mask(&layer.id) {
            if !mask.is_empty() {
                let local = mask.content_rect();
                if !local.is_empty() {
                    let world = self.layer_world_transform(&layer.id);
                    return world.transform_rect(local);
                }
            }
        }
        Rect::from_size(self.source_width, self.source_height)
    }

    fn full_source_bounds(&self) -> Rect {
        Rect::from_size(self.source_width, self.source_height)
    }

    /// Région sale d'un calque, ou canevas complet si ses bornes ne sont pas
    /// connues (calque raster sans contenu chargé par exemple).
    fn layer_region_or_full(&self, layer_id: &str) -> Rect {
        let bounds = self.layer_world_bounds(layer_id);
        if bounds.is_empty() {
            self.full_source_bounds()
        } else {
            bounds
        }
    }

    /// Région sale d'un changement de calque : ancienne ∪ nouvelle emprise,
    /// avec repli plein canevas si aucune borne n'est calculable.
    fn layer_change_region(&self, layer_id: &str, old_bounds: Rect) -> Rect {
        let new_bounds = self.layer_world_bounds(layer_id);
        let union = old_bounds.union(&new_bounds);
        if union.is_empty() {
            self.full_source_bounds()
        } else {
            union
        }
    }

    fn touch_layer_change(&mut self, layer_id: &str, old_bounds: Rect) {
        let region = self.layer_change_region(layer_id, old_bounds);
        self.touch_region(region);
    }

    /// Empile une entrée d'historique en ne salissant que `source_rect`.
    fn push_history_region(&mut self, label: impl Into<String>, icon: &str, source_rect: Rect) {
        self.touch_region(source_rect);
        self.push_history_entry(HistoryEntry::new(label, icon));
    }

    /// Empile une entrée d'historique sans invalidation de rendu (métadonnées).
    fn push_history_metadata(&mut self, label: impl Into<String>, icon: &str) {
        self.push_history_entry(HistoryEntry::new(label, icon));
    }

    /// Région affectée par les contrôles d'une instance d'effet : union des
    /// calques qui portent cette instance.
    fn effect_owner_region(&self, owner_id: &str) -> Rect {
        let mut region = Rect::empty();
        let mut found = false;
        for layer in &self.layers {
            if layer
                .effects
                .iter()
                .any(|effect| effect.owner_id() == owner_id)
            {
                found = true;
                region = region.union(&self.layer_region_or_full(&layer.id));
            }
        }
        if !found || region.is_empty() {
            self.full_source_bounds()
        } else {
            expand_source_rect(region, 32)
        }
    }

    /// Région affectée par une instance de réglage (canvases masqués ou tout
    /// le document pour un réglage global).
    fn adjustment_owner_region(&self, owner_id: &str) -> Rect {
        let Some(instance) = owner_id.strip_prefix("adj:") else {
            return self.full_source_bounds();
        };
        let mut region = Rect::empty();
        let mut found = false;
        for layer in &self.layers {
            if layer.kind == LayerKind::Adjustment
                && layer.adjustment_instance.as_deref() == Some(instance)
            {
                found = true;
                region = region.union(&self.layer_region_or_full(&layer.id));
            }
        }
        if !found || region.is_empty() {
            self.full_source_bounds()
        } else {
            region
        }
    }

    /// Convertit un point de sortie (coordonnées document/affichage) vers le
    /// repère local du calque cible, en tenant compte du recadrage et de la
    /// transformation du calque (et de ses groupes parents).
    fn output_to_layer_point(&self, layer_id: &str, x: f32, y: f32) -> (f32, f32) {
        let (sx, sy) = self.output_to_source_point(x, y);
        let inverse = self
            .layer_world_transform(layer_id)
            .inverse()
            .unwrap_or(Affine::IDENTITY);
        inverse.apply(sx, sy)
    }

    fn output_delta_to_source(&self, dx: f32, dy: f32) -> (f32, f32) {
        match &self.crop {
            Some(crop) => {
                let view = crop.output_to_source();
                let (x0, y0) = view.apply(0.0, 0.0);
                let (x1, y1) = view.apply(dx, dy);
                (x1 - x0, y1 - y0)
            }
            None => (dx, dy),
        }
    }

    fn output_rect_to_source_rect(&self, rect: Rect) -> Rect {
        match &self.crop {
            Some(crop) => crop.output_rect_to_source(rect),
            None => rect,
        }
    }

    /// Marque le document modifié sans invalider le rendu Rust (contrôles
    /// d'outil ou d'aperçu tant que leur effet n'est pas composé par le cœur).
    fn mark_document_dirty(&mut self) {
        if let Some(document) = self.document.as_mut() {
            document.dirty = true;
        }
    }

    fn touch(&mut self) {
        let (width, height) = self.effective_size();
        if let Some(document) = self.document.as_mut() {
            document.dirty = true;
            self.dirty.add(Rect::from_size(width, height));
        }
        self.render_revision += 1;
    }

    fn touch_region(&mut self, source_rect: Rect) {
        let (width, height) = self.effective_size();
        let out_rect = match &self.crop {
            Some(crop) => crop.source_rect_to_output(source_rect),
            None => source_rect,
        }
        .clip(width, height);
        if let Some(document) = self.document.as_mut() {
            document.dirty = true;
            if !out_rect.is_empty() {
                self.dirty.add(out_rect);
            }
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
            selection: self.selection.clone(),
            crop: self.crop,
            document_color_space: self
                .document
                .as_ref()
                .map(|document| document.color_space.clone())
                .unwrap_or_default(),
            document_icc_profile: self
                .document
                .as_ref()
                .and_then(|document| document.icc_profile.clone()),
            source_width: self.source_width,
            source_height: self.source_height,
        }
    }

    /// Applique un état d'historique sans toucher aux zones sales ; l'appelant
    /// choisit la région à invalider (`restore` salit tout le canevas).
    fn restore_state(&mut self, state: HistoryState) {
        // Les réglages d'outils (`tool:*`) sont des préférences d'édition
        // courantes : annuler/rétablir une action ne doit jamais modifier la
        // taille, la couleur ou un autre réglage du pinceau. Seuls les
        // contrôles documentaires (effets, réglages) suivent l'historique.
        let current_tool_controls: Vec<(String, String, ControlValue)> = self
            .controls
            .entries()
            .filter_map(|(key, value)| {
                let (owner, control) = key.split_once('/')?;
                owner
                    .starts_with("tool:")
                    .then(|| (owner.to_string(), control.to_string(), value.clone()))
            })
            .collect();
        let mut controls = state.controls;
        for (owner, control, value) in current_tool_controls {
            match value {
                ControlValue::Number(number) => controls.set_number(&owner, &control, number),
                ControlValue::Choice(choice) => controls.set_choice(&owner, &control, choice),
            }
        }
        self.layers = state.layers;
        self.applied = state.applied;
        self.controls = controls;
        self.content = state.content;
        self.content_version = state.content_version;
        self.selection = state.selection;
        self.crop = state.crop;
        self.source_width = state.source_width;
        self.source_height = state.source_height;
        self.active_stroke = None;
        self.active_fill = None;
        self.active_color_selection = None;
        self.active_transform = None;
        self.active_text_frame_resize = None;
        self.active_node_edit = None;
        self.active_warp = None;
        self.retouch_clone_deltas.clear();
        if let Some(document) = self.document.as_mut() {
            document.color_space = state.document_color_space;
            document.icc_profile = state.document_icc_profile;
        }
        self.sync_document_size();
    }

    fn restore(&mut self, state: HistoryState) {
        self.restore_state(state);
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

    /// Surcoût mémoire d'une mise à jour de geste par rapport à l'état qui
    /// précède l'entrée du geste (l'index courant est déjà celle du geste).
    fn delta_bytes_previous(&self, state: &HistoryState) -> usize {
        let index = self.history.index() - 1;
        if index >= 0 {
            if let Some(previous) = self.history.entries().get(index as usize) {
                return state.content.diff_bytes(&previous.state.content);
            }
        }
        state.content.byte_len()
    }

    /// Reporte l'état courant du trait dans l'entrée d'historique de son geste.
    ///
    /// Les mises à jour successives d'un même trait marquent seulement le
    /// geste comme en attente : une seule reconstruction de `HistoryState` est
    /// faite au moment où l'état devient observable (nouvelle commande, fin de
    /// geste, annulation de branche future).
    fn flush_pending_history(&mut self, pending: bool, started: bool, gesture_id: Option<u64>) {
        if !pending || !started {
            return;
        }
        let Some(gesture_id) = gesture_id else {
            return;
        };
        let state = self.history_state();
        let delta = self.delta_bytes_previous(&state);
        self.history.update_gesture(gesture_id, state, delta);
    }

    fn flush_stroke_history(&mut self) {
        let Some(active) = self.active_stroke.as_ref() else {
            return;
        };
        if !active.history_pending {
            return;
        }
        let started = active.history_started;
        let gesture_id = active.gesture_id;
        self.flush_pending_history(true, started, gesture_id);
        if let Some(active) = self.active_stroke.as_mut() {
            active.history_pending = false;
        }
    }

    /// Reporte l'état courant d'un déplacement de calque dans l'historique.
    fn flush_transform_history(&mut self) {
        let Some(active) = self.active_transform.as_ref() else {
            return;
        };
        if !active.history_pending {
            return;
        }
        let started = active.history_started;
        let gesture_id = active.gesture_id;
        self.flush_pending_history(true, started, gesture_id);
        if let Some(active) = self.active_transform.as_mut() {
            active.history_pending = false;
        }
    }

    fn flush_node_edit_history(&mut self) {
        let Some(active) = self.active_node_edit.as_ref() else {
            return;
        };
        if !active.history_pending {
            return;
        }
        let started = active.history_started;
        let gesture_id = active.gesture_id;
        self.flush_pending_history(true, started, gesture_id);
        if let Some(active) = self.active_node_edit.as_mut() {
            active.history_pending = false;
        }
    }

    fn push_history(&mut self, label: impl Into<String>, icon: &str) {
        self.touch();
        self.push_history_entry(HistoryEntry::new(label, icon));
    }

    fn push_history_plain(&mut self, label: impl Into<String>, icon: &str) {
        let state = self.history_state();
        let delta = self.delta_bytes(&state);
        self.history
            .push(HistoryEntry::new(label, icon), state, delta);
    }

    fn push_history_entry(&mut self, entry: HistoryEntry) {
        let state = self.history_state();
        let delta = self.delta_bytes(&state);
        self.history.push(entry, state, delta);
    }

    /// Calque effectivement sélectionné (pointeur explicite, sinon premier).
    fn effective_selected_layer(&self) -> Option<&Layer> {
        if self.selected_layer.as_deref() == Some("") {
            return None;
        }
        self.selected_layer
            .as_deref()
            .and_then(|id| self.layers.iter().find(|layer| layer.id == id))
            .or_else(|| self.layers.first())
    }

    /// Calque raster sélectionné, pour l'échantillonnage des sélections.
    fn selected_raster_layer_id(&self) -> Option<String> {
        self.effective_selected_layer()
            .filter(|layer| layer.kind == LayerKind::Raster)
            .map(|layer| layer.id.clone())
    }

    /// Cible de peinture : calque raster actif, visible et déverrouillé.
    fn paint_target_layer_id(&self) -> Option<String> {
        self.selected_raster_layer_id().filter(|id| {
            self.layers
                .iter()
                .any(|layer| &layer.id == id && layer.visible && !layer.locked)
        })
    }

    fn apply_selection_mask(
        &mut self,
        shape: TileGrid,
        feather: f32,
        mode: &str,
        label: &str,
        icon: &str,
    ) {
        let shape = if feather > 0.0 {
            selection::feather(&shape, feather)
        } else {
            shape
        };
        let combined = selection::combine(
            self.selection.as_deref(),
            &shape,
            SelectionMode::parse(mode),
        );
        let summary = selection::summary(&combined);
        self.selection = if summary.bounds.is_empty() {
            None
        } else {
            Some(Arc::new(combined))
        };
        self.push_history_plain(label, icon);
    }

    #[allow(clippy::too_many_arguments)]
    fn select_rectangle(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        feather: f32,
        mode: &str,
        antialias: bool,
    ) {
        if self.document.is_none() {
            return;
        }
        let rect = self.output_rect_to_source_rect(Rect::new(x, y, width, height));
        let shape = selection::from_rect(self.source_width, self.source_height, rect, antialias);
        self.apply_selection_mask(shape, feather, mode, "Sélection — Rectangle", "crop_square");
    }

    #[allow(clippy::too_many_arguments)]
    fn select_ellipse(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        feather: f32,
        mode: &str,
        antialias: bool,
    ) {
        if self.document.is_none() {
            return;
        }
        let rect = self.output_rect_to_source_rect(Rect::new(x, y, width, height));
        let shape = selection::from_ellipse(self.source_width, self.source_height, rect, antialias);
        self.apply_selection_mask(shape, feather, mode, "Sélection — Ellipse", "crop_square");
    }

    fn source_points(&self, points: &[PointF]) -> Vec<(f32, f32)> {
        points
            .iter()
            .map(|point| self.output_to_source_point(point.x, point.y))
            .collect()
    }

    fn select_lasso(
        &mut self,
        points: &[PointF],
        smooth: f32,
        feather: f32,
        mode: &str,
        antialias: bool,
    ) {
        if self.document.is_none() {
            return;
        }
        let points = self.source_points(points);
        let shape = selection::from_lasso(
            self.source_width,
            self.source_height,
            &points,
            smooth,
            antialias,
        );
        self.apply_selection_mask(shape, feather, mode, "Sélection — Lasso", "crop_square");
    }

    fn select_polygon(&mut self, points: &[PointF], feather: f32, mode: &str, antialias: bool) {
        if self.document.is_none() {
            return;
        }
        let points = self.source_points(points);
        let shape =
            selection::from_polygon(self.source_width, self.source_height, &points, antialias);
        self.apply_selection_mask(shape, feather, mode, "Sélection — Polygone", "crop_square");
    }

    /// Grille source échantillonnée pour la baguette / plage de couleurs.
    ///
    /// `None` signifie qu'aucun calque raster actif n'est disponible
    /// (`sample_all = false`) ou que le document est dégénéré : la sélection
    /// résultante doit être vide.
    fn sample_source_grid(&mut self, sample_all: bool) -> Option<TileGrid> {
        let width = self.source_width;
        let height = self.source_height;
        if width == 0 || height == 0 {
            return None;
        }
        if sample_all {
            if self.demo_enabled {
                self.ensure_demo_region(Rect::from_size(width, height));
            }
            let model = DocModel::from_layers(
                width,
                height,
                &self.layers,
                &self.content,
                self.render_revision,
            );
            return Some(PixelResolver::compose_source_grid(&model));
        }
        let id = self.selected_raster_layer_id()?;
        if self.demo_enabled && self.content.tiles(&id).is_none_or(|grid| grid.is_empty()) {
            self.ensure_demo_region(Rect::from_size(width, height));
        }
        let tiles = self.content.tiles(&id).cloned()?;
        if tiles.is_empty() {
            return None;
        }
        Some((*tiles).clone())
    }

    #[allow(clippy::too_many_arguments)]
    fn magic_wand(
        &mut self,
        x: i32,
        y: i32,
        tolerance: f32,
        contiguous: bool,
        sample_all: bool,
        feather: f32,
        mode: &str,
    ) {
        if self.document.is_none() {
            return;
        }
        let (sx, sy) = self.output_to_source_point(x as f32, y as f32);
        let seed = (sx.floor() as i32, sy.floor() as i32);
        let smoothness = self
            .controls
            .number("tool:wand", "smoothness")
            .unwrap_or(20.0) as f32;
        let shape = match self.sample_source_grid(sample_all) {
            Some(source) => {
                if contiguous {
                    selection::from_magic_wand(
                        &source,
                        self.source_width,
                        self.source_height,
                        seed,
                        tolerance,
                        true,
                    )
                } else {
                    let target = source.get(seed.0, seed.1);
                    selection::from_color_range(
                        self.source_width,
                        self.source_height,
                        &source,
                        target,
                        tolerance,
                        smoothness,
                    )
                }
            }
            None => TileGrid::new(self.source_width, self.source_height),
        };
        self.apply_selection_mask(
            shape,
            feather,
            mode,
            "Sélection — Baguette magique",
            "auto_fix_high",
        );
    }

    fn color_range_select(
        &mut self,
        x: i32,
        y: i32,
        range: f32,
        smoothness: f32,
        sample_all: bool,
        mode: &str,
    ) {
        if self.document.is_none() {
            return;
        }
        let (sx, sy) = self.output_to_source_point(x as f32, y as f32);
        let shape = match self.sample_source_grid(sample_all) {
            Some(source) => {
                let target = source.get(sx.floor() as i32, sy.floor() as i32);
                selection::from_color_range(
                    self.source_width,
                    self.source_height,
                    &source,
                    target,
                    range,
                    smoothness,
                )
            }
            None => TileGrid::new(self.source_width, self.source_height),
        };
        self.apply_selection_mask(
            shape,
            0.0,
            mode,
            "Sélection — Plage de couleurs",
            "invert_colors",
        );
    }

    fn apply_color_selection_preview(&mut self, tolerance: f32) {
        let Some(mut active) = self.active_color_selection.take() else {
            return;
        };
        let tolerance = if tolerance.is_finite() {
            tolerance.clamp(0.0, 100.0)
        } else {
            0.0
        };
        if active.tolerance.is_finite() && (active.tolerance - tolerance).abs() < f32::EPSILON {
            self.active_color_selection = Some(active);
            return;
        }
        let width = self.source_width;
        let height = self.source_height;
        let seed = active.seed;
        let shape = match active.source.as_ref() {
            Some(source) => active
                .workspace
                .from_magic_wand(source, seed, tolerance, true),
            None => TileGrid::new(width, height),
        };
        let combined = selection::combine(
            active.base_selection.as_deref(),
            &shape,
            SelectionMode::parse(&active.mode),
        );
        self.selection = Some(Arc::new(combined));
        *self.selection_cache.borrow_mut() = None;
        // Calcule et met en cache le résumé/contour une seule fois ; le
        // snapshot qui suit réutilise ce cache au lieu de refaire `summary`.
        if self.selection_info().is_none() {
            self.selection = None;
            *self.selection_cache.borrow_mut() = None;
        }
        active.tolerance = tolerance;
        self.active_color_selection = Some(active);
    }

    fn begin_color_selection(&mut self, x: i32, y: i32, tolerance: f32, mode: &str) {
        if self.document.is_none() {
            return;
        }
        if self.active_color_selection.is_some() {
            self.cancel_color_selection();
        }
        let (sx, sy) = self.output_to_source_point(x as f32, y as f32);
        let seed = (sx.floor() as i32, sy.floor() as i32);
        let width = self.source_width;
        let height = self.source_height;
        let source = self
            .sample_source_grid(false)
            .map(|grid| ColorSelectionSource::from_grid(&grid, width, height));
        let base_selection = self.selection.clone();
        self.active_color_selection = Some(ActiveColorSelection {
            seed,
            source,
            workspace: ColorSelectionWorkspace::new(),
            base_selection,
            mode: mode.to_string(),
            tolerance: f32::NAN,
        });
        self.apply_color_selection_preview(tolerance);
    }

    fn update_color_selection(&mut self, tolerance: f32) {
        if self.active_color_selection.is_none() {
            return;
        }
        self.apply_color_selection_preview(tolerance);
    }

    fn end_color_selection(&mut self, tolerance: f32) {
        let Some(active) = self.active_color_selection.take() else {
            return;
        };
        let tolerance = if tolerance.is_finite() {
            tolerance.clamp(0.0, 100.0)
        } else {
            0.0
        };
        let needs_recompute =
            !active.tolerance.is_finite() || (active.tolerance - tolerance).abs() >= f32::EPSILON;
        if needs_recompute {
            let width = self.source_width;
            let height = self.source_height;
            let seed = active.seed;
            let mut active = active;
            let shape = match active.source.as_ref() {
                Some(source) => active
                    .workspace
                    .from_magic_wand(source, seed, tolerance, true),
                None => TileGrid::new(width, height),
            };
            let combined = selection::combine(
                active.base_selection.as_deref(),
                &shape,
                SelectionMode::parse(&active.mode),
            );
            self.selection = Some(Arc::new(combined));
            *self.selection_cache.borrow_mut() = None;
            if self.selection_info().is_none() {
                self.selection = None;
                *self.selection_cache.borrow_mut() = None;
            }
        }
        self.push_history_plain("Sélection — Baguette magique", "auto_fix_high");
    }

    fn cancel_color_selection(&mut self) {
        let Some(active) = self.active_color_selection.take() else {
            return;
        };
        self.selection = active.base_selection;
        *self.selection_cache.borrow_mut() = None;
    }

    fn invert_selection(&mut self) {
        if self.document.is_none() {
            return;
        }
        let (mask, label) = match self.selection.as_deref() {
            Some(mask) => (selection::invert(mask), "Inverser la sélection"),
            None => (
                selection::from_rect(
                    self.source_width,
                    self.source_height,
                    Rect::from_size(self.source_width, self.source_height),
                    false,
                ),
                "Sélection — Tout",
            ),
        };
        let summary = selection::summary(&mask);
        self.selection = if summary.bounds.is_empty() {
            None
        } else {
            Some(Arc::new(mask))
        };
        self.push_history_plain(label, "invert_colors");
    }

    fn feather_selection(&mut self, radius: f32) {
        if !radius.is_finite() || radius <= 0.0 {
            return;
        }
        let Some(mask) = self.selection.as_deref() else {
            return;
        };
        let next = selection::feather(mask, radius);
        let summary = selection::summary(&next);
        self.selection = if summary.bounds.is_empty() {
            None
        } else {
            Some(Arc::new(next))
        };
        self.push_history_plain("Contour progressif", "crop_square");
    }

    fn grow_selection(&mut self, radius: i32) {
        if radius <= 0 {
            return;
        }
        let Some(mask) = self.selection.as_deref() else {
            return;
        };
        let next = selection::grow(mask, radius);
        let summary = selection::summary(&next);
        self.selection = if summary.bounds.is_empty() {
            None
        } else {
            Some(Arc::new(next))
        };
        self.push_history_plain("Dilater la sélection", "crop_square");
    }

    fn shrink_selection(&mut self, radius: i32) {
        if radius <= 0 {
            return;
        }
        let Some(mask) = self.selection.as_deref() else {
            return;
        };
        let next = selection::shrink(mask, radius);
        let summary = selection::summary(&next);
        self.selection = if summary.bounds.is_empty() {
            None
        } else {
            Some(Arc::new(next))
        };
        self.push_history_plain("Contracter la sélection", "crop_square");
    }

    fn clear_selection(&mut self) {
        if self.selection.take().is_some() {
            self.push_history_plain("Effacer la sélection", "crop_square");
        }
    }

    fn mask_from_selection(&mut self, layer_id: &str) {
        let Some(mask) = self.selection_for_layer(layer_id) else {
            return;
        };
        if self.layer_index(layer_id).is_none() {
            return;
        }
        let old_bounds = self.layer_world_bounds(layer_id);
        let name = {
            let Some(layer) = self.layer_mut(layer_id) else {
                return;
            };
            layer.has_mask = true;
            layer.name.clone()
        };
        self.content.set_mask(layer_id.to_string(), mask);
        let region = self.layer_change_region(layer_id, old_bounds);
        self.push_history_region(
            format!("Masque depuis la sélection — {name}"),
            "masks_outlined",
            region,
        );
    }

    /// Mode actif de l'outil Dessin : Peinture, Estompe ou Gomme.
    fn draw_mode(&self) -> &str {
        self.controls
            .choice("tool:draw", "mode")
            .unwrap_or("Peinture")
    }

    fn build_brush_settings(&self) -> BrushSettings {
        let erase = self.active_tool == "draw" && self.draw_mode() == "Gomme";
        let number = |id: &str, default: f64| -> f32 {
            self.controls
                .number("tool:draw", id)
                .or_else(|| self.controls.number("tool:brush", id))
                .unwrap_or(default) as f32
        };
        let size = number("size", 40.0).max(1.0);
        let hardness = number("hardness", 0.7).clamp(0.0, 1.0);
        let opacity = number("opacity", 1.0).clamp(0.0, 1.0);
        let flow = number("flow", 0.8).clamp(0.0, 1.0);
        let spacing = number("spacing", 0.08).clamp(0.01, 2.0);
        // La sensibilité à la pression n'est plus gérée par la Gomme ni le
        // pinceau : le trait reste insensible à la pression du stylet.
        let pressure_sensitivity = 0.0;
        let smoothing = number("smoothing", 0.2).clamp(0.0, 1.0);
        BrushSettings {
            size,
            hardness,
            opacity,
            flow,
            spacing,
            pressure_sensitivity,
            smoothing,
            tilt_sensitivity: 0.0,
            // La Peinture reste toujours en mode de fusion Normal.
            blend: BlendMode::Normal,
            erase,
        }
    }

    /// Action affichée dans les libellés d'historique conformes aux fiches
    /// M8 (« Réparation — <calque> », « Clonage — <calque> », etc.).
    fn retouch_history_action(kind: RetouchKind) -> &'static str {
        match kind {
            RetouchKind::Clone => "Clonage",
            RetouchKind::Repair => "Réparation",
            RetouchKind::Smudge => "Estompe",
            RetouchKind::Dodge => "Éclaircir",
            RetouchKind::Burn => "Assombrir",
            RetouchKind::Sharpen => "Netteté",
            RetouchKind::Soften => "Adoucir",
            RetouchKind::Saturate => "Saturer",
            RetouchKind::Warp => "Déformation",
        }
    }

    /// Vrai si le contrôle désigne la source utilisateur du tampon de
    /// clonage (`tool:clone` ou outil fusionné `tool:patch`).
    fn is_clone_source_control(owner_id: &str, control_id: &str) -> bool {
        matches!(owner_id, "tool:clone" | "tool:patch")
            && matches!(
                control_id,
                "sourceX" | "sourceY" | "cloneSourceX" | "cloneSourceY" | "source_x" | "source_y"
            )
    }

    /// Point source utilisateur du clone en repère local du calque cible.
    fn clone_source_point(&self, layer_id: &str) -> Option<(f32, f32)> {
        // `tool:clone` reste lu en second pour les anciens documents.
        let owners: [&str; 2] = ["tool:patch", "tool:clone"];
        let mut x = None;
        let mut y = None;
        for owner in owners {
            if x.is_none() {
                x = self
                    .controls
                    .number(owner, "sourceX")
                    .or_else(|| self.controls.number(owner, "cloneSourceX"))
                    .or_else(|| self.controls.number(owner, "source_x"));
            }
            if y.is_none() {
                y = self
                    .controls
                    .number(owner, "sourceY")
                    .or_else(|| self.controls.number(owner, "cloneSourceY"))
                    .or_else(|| self.controls.number(owner, "source_y"));
            }
        }
        let (x, y) = (x?, y?);
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        Some(self.output_to_layer_point(layer_id, x as f32, y as f32))
    }

    /// Composite visible du document source (coordonnées document, sans
    /// recadrage) utilisé par `sampleAll = 1` pour clone et réparation.
    fn retouch_sample_source(&self) -> Arc<TileGrid> {
        let model = self.source_document_model();
        Arc::new(PixelResolver::compose_source_grid(&model))
    }

    /// Décrit l'outil de retouche fusionné à modes (`patch`, `detailBrush`,
    /// `draw`, `arrange`, `warp`) : la variante active est lue dans le choix
    /// `mode`.
    fn merged_retouch_tool(&self) -> Option<(RetouchKind, &'static str, &'static str, f64)> {
        let owner = format!("tool:{}", self.active_tool);
        let mode = self.controls.choice(&owner, "mode");
        match self.active_tool.as_str() {
            "patch" => match mode.unwrap_or("Réparation") {
                "Clonage" => Some((RetouchKind::Clone, "Clonage", "content_copy", 50.0)),
                _ => Some((RetouchKind::Repair, "Réparation", "healing", 50.0)),
            },
            "detailBrush" => match mode.unwrap_or("Saturer") {
                "Netteté" => Some((RetouchKind::Sharpen, "Netteté", "details", 50.0)),
                "Adoucir" => Some((RetouchKind::Soften, "Adoucir", "blur_circular", 50.0)),
                _ => Some((RetouchKind::Saturate, "Saturer", "palette", 60.0)),
            },
            "warp" => Some((RetouchKind::Warp, "Déformation", "waves", 150.0)),
            "draw" => match mode.unwrap_or("Peinture") {
                "Estompe" => Some((RetouchKind::Smudge, "Estompe", "blur_on", 40.0)),
                "Netteté" => Some((RetouchKind::Sharpen, "Netteté", "details", 40.0)),
                "Adoucir" => Some((RetouchKind::Soften, "Adoucir", "blur_circular", 40.0)),
                "Exposition" => Some((RetouchKind::Dodge, "Exposition", "exposure", 40.0)),
                "Saturer" => Some((RetouchKind::Saturate, "Saturer", "palette", 40.0)),
                "Clonage" => Some((RetouchKind::Clone, "Clonage", "content_copy", 40.0)),
                "Réparation" => Some((RetouchKind::Repair, "Réparation", "healing", 40.0)),
                _ => None,
            },
            // Le mode Déformation de Disposition réutilise le pinceau warp
            // historique (`size`, `strength`, `warpMode`).
            "arrange" => match mode.unwrap_or("Classique") {
                "Déformation" => Some((RetouchKind::Warp, "Déformation", "waves", 150.0)),
                _ => None,
            },
            _ => None,
        }
    }

    /// Réglages de retouche résolus depuis les contrôles `tool:<outil>`.
    ///
    /// Les valeurs absentes retombent sur les défauts du catalogue
    /// (`ui/lib/domain/catalog.dart`).
    fn build_retouch_settings(
        &self,
        tool: &str,
        kind: RetouchKind,
        default_size: f64,
    ) -> RetouchSettings {
        let owner = format!("tool:{tool}");
        let number = |id: &str, default: f64| -> f32 {
            self.controls.number(&owner, id).unwrap_or(default) as f32
        };
        let is_draw = tool == "draw";
        let (min_size, max_size) = if kind == RetouchKind::Warp {
            (10.0, 500.0)
        } else if is_draw {
            (1.0, 500.0)
        } else {
            (1.0, 300.0)
        };
        let size = number("size", default_size).clamp(min_size, max_size);
        let hardness = if is_draw {
            number("hardness", 0.7)
        } else {
            number("hardness", 0.5)
        }
        .clamp(0.0, 1.0);
        let strength_default = match kind {
            RetouchKind::Sharpen | RetouchKind::Soften | RetouchKind::Saturate => 0.4,
            _ => 0.5,
        };
        // Tous les modes de retouche de Dessin partagent la même intensité
        // commune : opacité × flux (le flux étant porté par le type de pinceau).
        let intensity = if is_draw {
            let opacity = number("opacity", 1.0).clamp(0.0, 1.0);
            let flow = number("flow", 0.8).clamp(0.0, 1.0);
            opacity * flow
        } else {
            0.0
        };
        let strength = if is_draw {
            intensity
        } else {
            number("strength", strength_default).clamp(0.0, 1.0)
        };
        let exposure = if is_draw {
            intensity
        } else {
            number("exposure", 0.3).clamp(0.0, 1.0)
        };
        let range = if is_draw {
            "Tons moyens".to_string()
        } else {
            self.controls
                .choice(&owner, "range")
                .unwrap_or("Tons moyens")
                .to_string()
        };
        let smoothing = number("smoothing", 0.2).clamp(0.0, 1.0);
        let spacing = if is_draw {
            number("spacing", 0.08).clamp(0.02, 0.25)
        } else {
            number("spacing", 0.10).clamp(0.02, 0.25)
        };
        let pressure_sensitivity = if is_draw {
            0.0
        } else {
            number("pressure", 0.6).clamp(0.0, 1.0)
        };
        let aligned = number("aligned", 1.0) > 0.5;
        let sample_all = number("sampleAll", 0.0) > 0.5;
        let warp_mode = if tool == "arrange" {
            self.controls
                .choice(&owner, "warpMode")
                .unwrap_or("Pousser")
                .to_string()
        } else {
            self.controls
                .choice(&owner, "mode")
                .unwrap_or("Pousser")
                .to_string()
        };
        let repair_mode = self
            .controls
            .choice(&owner, "mode")
            .unwrap_or("Réparation")
            .to_string();
        RetouchSettings {
            kind,
            size,
            hardness,
            strength,
            exposure,
            range,
            smoothing,
            spacing,
            pressure_sensitivity,
            aligned,
            sample_all,
            repair_mode,
            warp_mode,
        }
    }

    /// Sélection active exprimée dans le repère local du calque.
    ///
    /// La sélection est stockée en coordonnées source du document ; la
    /// peinture et les retouches travaillent dans la grille locale du calque
    /// (avant sa transformation). Pour un calque déplacé/transformé, le
    /// masque est donc rééchantillonné dans ce repère afin que la zone
    /// restreinte suive le calque.
    fn selection_for_layer(&self, layer_id: &str) -> Option<Arc<TileGrid>> {
        let mask = self.selection.as_ref()?;
        Some(PixelResolver::transform_selection_mask(
            mask,
            self.source_width,
            self.source_height,
            self.layer_world_transform(layer_id),
        ))
    }

    fn begin_stroke(&mut self, x: f32, y: f32, pressure: f32, tilt_x: f32, tilt_y: f32) {
        if self.document.is_none() {
            return;
        }
        if self.active_stroke.is_some() {
            self.end_stroke();
        }
        let Some(layer_id) = self.paint_target_layer_id() else {
            return;
        };
        let layer_name = self
            .layers
            .iter()
            .find(|layer| layer.id == layer_id)
            .map(|layer| layer.name.clone())
            .unwrap_or_default();
        enum PreparedStroke {
            Paint(BrushSettings),
            Retouch(RetouchSettings),
        }
        let (prepared, label, icon, stroke_size): (PreparedStroke, String, String, f32) =
            if let Some((kind, _catalog_label, icon, default_size)) = self.merged_retouch_tool() {
                let settings = self.build_retouch_settings(&self.active_tool, kind, default_size);
                let size = settings.size;
                let history_action =
                    if self.active_tool == "draw" && self.draw_mode() == "Exposition" {
                        "Exposition"
                    } else {
                        Self::retouch_history_action(kind)
                    };
                (
                    PreparedStroke::Retouch(settings),
                    format!("{history_action} — {layer_name}"),
                    icon.to_string(),
                    size,
                )
            } else {
                let settings = self.build_brush_settings();
                let erase = settings.erase;
                let size = settings.size;
                (
                    PreparedStroke::Paint(settings),
                    if erase { "Gomme" } else { "Pinceau" }.to_string(),
                    if erase {
                        "cleaning_services_outlined"
                    } else {
                        "brush"
                    }
                    .to_string(),
                    size,
                )
            };
        let (sx, sy) = self.output_to_layer_point(&layer_id, x, y);
        if self.demo_enabled {
            let radius = stroke_size.max(1.0) * 1.5 + 4.0;
            let region = Rect::new(
                (sx - radius).floor() as i32,
                (sy - radius).floor() as i32,
                (2.0 * radius).ceil() as i32 + 1,
                (2.0 * radius).ceil() as i32 + 1,
            );
            self.ensure_demo_region(region);
        }
        let base = self.content.tiles(&layer_id).cloned();
        let color = self.brush_color();
        let layer_selection = self.selection_for_layer(&layer_id);
        let mut clone_aligned = None;
        let request = match prepared {
            PreparedStroke::Retouch(settings) => {
                let kind = settings.kind;
                let aligned = settings.aligned;
                let sample_all = settings.sample_all;
                let clone_source = if kind == RetouchKind::Clone {
                    clone_aligned = Some(aligned);
                    let user_source = self.clone_source_point(&layer_id);
                    if aligned {
                        if let Some(&(dx, dy)) = self.retouch_clone_deltas.get(&layer_id) {
                            Some(CloneSource::Delta((dx, dy)))
                        } else {
                            user_source.map(|(x, y)| CloneSource::Point((x, y)))
                        }
                    } else {
                        self.retouch_clone_deltas.remove(&layer_id);
                        user_source.map(|(x, y)| CloneSource::Point((x, y)))
                    }
                } else {
                    None
                };
                let sample_source = if sample_all {
                    Some(self.retouch_sample_source())
                } else {
                    None
                };
                PixelStrokeRequest::Retouch(RetouchStrokeRequest {
                    settings,
                    color,
                    selection: layer_selection,
                    sample_source,
                    clone_source,
                })
            }
            PreparedStroke::Paint(settings) => PixelStrokeRequest::Paint(PaintStrokeRequest {
                settings,
                color,
                selection: layer_selection,
            }),
        };
        let sample = PointerSample {
            x: sx,
            y: sy,
            pressure,
            tilt_x,
            tilt_y,
        };
        let (pixels, dirty) = PixelResolver::begin_stroke(base, request, sample);
        self.active_stroke = Some(ActiveStroke {
            layer_id,
            pixels,
            history_started: false,
            history_pending: false,
            gesture_id: None,
            label,
            icon,
            clone_aligned,
        });
        self.commit_stroke_dirty(dirty);
    }

    fn update_stroke(&mut self, x: f32, y: f32, pressure: f32, tilt_x: f32, tilt_y: f32) {
        let (sx, sy) = {
            let Some(active) = self.active_stroke.as_ref() else {
                return;
            };
            self.output_to_layer_point(&active.layer_id, x, y)
        };
        let sample = PointerSample {
            x: sx,
            y: sy,
            pressure,
            tilt_x,
            tilt_y,
        };
        let dirty = {
            let Some(active) = self.active_stroke.as_mut() else {
                return;
            };
            active.pixels.update(sample)
        };
        if !dirty.is_empty() {
            self.commit_stroke_dirty(dirty);
        }
    }

    fn end_stroke(&mut self) {
        let dirty = {
            let Some(active) = self.active_stroke.as_mut() else {
                return;
            };
            active.pixels.finish()
        };
        if !dirty.is_empty() {
            self.commit_stroke_dirty(dirty);
        }
        self.flush_stroke_history();
        let clone_state = self.active_stroke.as_ref().and_then(|active| {
            active
                .clone_aligned
                .map(|aligned| (aligned, active.pixels.clone_delta()))
        });
        if let Some(active) = self.active_stroke.take() {
            if let Some((aligned, delta)) = clone_state {
                if aligned {
                    if let Some(delta) = delta {
                        self.retouch_clone_deltas
                            .insert(active.layer_id.clone(), delta);
                    }
                } else {
                    self.retouch_clone_deltas.remove(&active.layer_id);
                }
            }
            if active.history_started {
                self.history.end_gesture();
            }
        }
    }

    fn cancel_stroke(&mut self) {
        let Some(active) = self.active_stroke.take() else {
            return;
        };
        if let (true, Some(gid)) = (active.history_started, active.gesture_id) {
            if self.history.cancel_gesture(gid) {
                let old_bounds = self.layer_world_bounds(&active.layer_id);
                if let Some(state) = self.history.current().cloned() {
                    self.restore_state(state);
                } else {
                    self.content
                        .set_raster(active.layer_id.clone(), active.pixels.base());
                }
                let region = self.layer_change_region(&active.layer_id, old_bounds);
                self.touch_region(region);
            }
        }
    }

    /// Remplissage par diffusion du calque raster actif.
    ///
    /// La couleur, l'opacité, la tolérance et la sélection active sont
    /// respectés. Le remplissage est toujours contigu et limité au calque
    /// actif : `contiguous` et `sample_all` sont ignorés. Une seule entrée
    /// d'historique est créée si au moins un pixel change.
    fn flood_fill(&mut self, x: f32, y: f32, tolerance: f32, _contiguous: bool, _sample_all: bool) {
        if self.document.is_none() {
            return;
        }
        let Some(layer_id) = self.paint_target_layer_id() else {
            return;
        };
        let layer_name = self
            .layers
            .iter()
            .find(|layer| layer.id == layer_id)
            .map(|layer| layer.name.clone())
            .unwrap_or_default();
        let transform = self.layer_world_transform(&layer_id);
        let (lx, ly) = self.output_to_layer_point(&layer_id, x, y);
        let seed = (lx.floor() as i32, ly.floor() as i32);
        if self.demo_enabled
            && self
                .content
                .tiles(&layer_id)
                .is_none_or(|grid| grid.is_empty())
        {
            self.ensure_demo_region(Rect::from_size(self.source_width, self.source_height));
        }
        let base = self.content.tiles(&layer_id).cloned();
        let selection_mask = self.selection_for_layer(&layer_id);
        let request = FloodFillRequest {
            seed,
            color: self.fill_color(),
            opacity: self.fill_opacity(),
            tolerance,
            contiguous: true,
            sample_source: None,
            sample_dense: None,
            selection: selection_mask,
            source_width: self.source_width,
            source_height: self.source_height,
            transform,
        };
        let Some((filled, dirty)) = PixelResolver::flood_fill(base.as_deref(), &request) else {
            return;
        };
        let source_dirty = if transform.is_identity() {
            dirty
        } else {
            transform.transform_rect(dirty)
        };
        self.content.set_raster(layer_id, Arc::new(filled));
        self.push_history_region(
            format!("Remplissage — {layer_name}"),
            "format_color_fill",
            source_dirty,
        );
    }

    /// Démarre un remplissage interactif en prévisualisant la tolérance.
    /// Toujours contigu et limité au calque actif.
    fn begin_flood_fill(
        &mut self,
        x: f32,
        y: f32,
        tolerance: f32,
        _contiguous: bool,
        _sample_all: bool,
    ) {
        self.cancel_flood_fill();
        if self.document.is_none() {
            return;
        }
        let Some(layer_id) = self.paint_target_layer_id() else {
            return;
        };
        let layer_name = self
            .layers
            .iter()
            .find(|layer| layer.id == layer_id)
            .map(|layer| layer.name.clone())
            .unwrap_or_default();
        let transform = self.layer_world_transform(&layer_id);
        let (lx, ly) = self.output_to_layer_point(&layer_id, x, y);
        let seed = (lx.floor() as i32, ly.floor() as i32);
        if self.demo_enabled
            && self
                .content
                .tiles(&layer_id)
                .is_none_or(|grid| grid.is_empty())
        {
            self.ensure_demo_region(Rect::from_size(self.source_width, self.source_height));
        }
        let base_content = self.content.clone();
        let base = base_content.tiles(&layer_id).cloned();
        let selection_mask = self.selection_for_layer(&layer_id);
        let dense_source = if transform.is_identity() {
            let empty = TileGrid::new(self.source_width, self.source_height);
            let grid = base.as_deref().unwrap_or(&empty);
            Some(Arc::new(ColorSelectionSource::from_grid(
                grid,
                self.source_width,
                self.source_height,
            )))
        } else {
            None
        };
        let mut active = ActiveFill {
            layer_id,
            layer_name,
            base_content,
            base,
            dense_source,
            transform,
            seed,
            color: self.fill_color(),
            opacity: self.fill_opacity(),
            selection: selection_mask,
            source_width: self.source_width,
            source_height: self.source_height,
            tolerance: f32::NAN,
            initialized: false,
            preview_exists: false,
            preview_dirty: Rect::empty(),
        };
        self.apply_flood_fill_preview(&mut active, tolerance);
        self.active_fill = Some(active);
    }

    /// Recalcule la prévisualisation du remplissage interactif depuis sa base.
    fn apply_flood_fill_preview(&mut self, active: &mut ActiveFill, tolerance: f32) {
        let tolerance = if tolerance.is_finite() {
            tolerance.clamp(0.0, 100.0)
        } else {
            0.0
        };
        if active.initialized && (active.tolerance - tolerance).abs() < f32::EPSILON {
            return;
        }
        let request = FloodFillRequest {
            seed: active.seed,
            color: active.color,
            opacity: active.opacity,
            tolerance,
            contiguous: true,
            sample_source: None,
            sample_dense: active.dense_source.clone(),
            selection: active.selection.clone(),
            source_width: active.source_width,
            source_height: active.source_height,
            transform: active.transform,
        };
        let result = PixelResolver::flood_fill(active.base.as_deref(), &request);
        let (exists, dirty) = match result {
            Some((filled, local_dirty)) => {
                let source_dirty = if active.transform.is_identity() {
                    local_dirty
                } else {
                    active.transform.transform_rect(local_dirty)
                };
                self.content
                    .set_raster(active.layer_id.clone(), Arc::new(filled));
                (true, source_dirty)
            }
            None => {
                self.content = active.base_content.clone();
                (false, Rect::empty())
            }
        };
        let combined = active.preview_dirty.union(&dirty);
        if !combined.is_empty() {
            self.touch_region(combined);
        }
        active.tolerance = tolerance;
        active.initialized = true;
        active.preview_exists = exists;
        active.preview_dirty = dirty;
    }

    /// Met à jour la prévisualisation du remplissage interactif.
    fn update_flood_fill(&mut self, tolerance: f32) {
        let Some(mut active) = self.active_fill.take() else {
            return;
        };
        self.apply_flood_fill_preview(&mut active, tolerance);
        self.active_fill = Some(active);
    }

    /// Valide le remplissage interactif : une seule entrée d'historique si un
    /// pixel a changé, sinon le calque reste intact.
    fn end_flood_fill(&mut self, tolerance: f32) {
        let Some(mut active) = self.active_fill.take() else {
            return;
        };
        self.apply_flood_fill_preview(&mut active, tolerance);
        if active.preview_exists {
            self.push_history_region(
                format!("Remplissage — {}", active.layer_name),
                "format_color_fill",
                active.preview_dirty,
            );
        }
    }

    /// Annule le remplissage interactif et restaure exactement le contenu
    /// d'origine (sans entrée d'historique).
    fn cancel_flood_fill(&mut self) {
        let Some(active) = self.active_fill.take() else {
            return;
        };
        if active.preview_exists {
            self.content = active.base_content;
            self.touch_region(active.preview_dirty);
        }
    }

    fn commit_stroke_dirty(&mut self, dirty: Rect) {
        if dirty.is_empty() {
            return;
        }
        let Some(active) = self.active_stroke.as_ref() else {
            return;
        };
        let layer_id = active.layer_id.clone();
        let target = active.pixels.target().clone();
        let started = active.history_started;
        let gesture_id = active.gesture_id;
        let world = self.layer_world_transform(&layer_id);
        let source_dirty = if world.is_identity() {
            dirty
        } else {
            world.transform_rect(dirty)
        };
        self.content.set_raster(layer_id, Arc::new(target));
        self.touch_region(source_dirty);
        if !started {
            let (label, icon) = match self.active_stroke.as_ref() {
                Some(active) => (active.label.clone(), active.icon.clone()),
                None => return,
            };
            let state = self.history_state();
            let delta = self.delta_bytes(&state);
            self.gesture_seq += 1;
            let gid = self.gesture_seq;
            self.history
                .begin_gesture(gid, HistoryEntry::new(label, icon), state, delta);
            if let Some(active) = self.active_stroke.as_mut() {
                active.history_started = true;
                active.history_pending = false;
                active.gesture_id = Some(gid);
            }
        } else if gesture_id.is_some() {
            if let Some(active) = self.active_stroke.as_mut() {
                if active.history_started {
                    active.history_pending = true;
                }
            }
        }
    }

    // --- actions automatiques classiques (M8) -----------------------------

    /// Modèle de rendu du document source complet, sans recadrage actif.
    ///
    /// Les actions automatiques AIM-01/02/03 analysent et transforment les
    /// pixels sources ; le recadrage non destructif reste une vue appliquée
    /// par-dessus.
    fn source_document_model(&self) -> DocModel {
        match &self.document {
            Some(document) => {
                let profile = ColorProfile::parse_label(&document.color_space).unwrap_or_default();
                let adjustments = self.resolved_adjustments();
                DocModel::from_layers_with_render(
                    self.source_width,
                    self.source_height,
                    self.source_width,
                    self.source_height,
                    Affine::IDENTITY,
                    profile,
                    &self.layers,
                    &self.content,
                    &adjustments,
                    self.render_revision,
                )
            }
            None => DocModel::empty(1, 1, self.render_revision),
        }
    }

    fn super_resolution_error(error: SuperResolutionError) -> SessionError {
        match error {
            SuperResolutionError::ServerUnavailable => SessionError {
                code: "super_resolution_server_unavailable".to_string(),
                message: "Moteur serveur indisponible en M8 (aucun appel réseau).".to_string(),
                detail: Some(error.to_string()),
            },
            SuperResolutionError::TooLarge {
                width,
                height,
                pixels,
            } => SessionError {
                code: "super_resolution_too_large".to_string(),
                message: format!(
                    "Sortie {width}×{height} ({pixels} pixels) au-delà du garde-fou 100 MP."
                ),
                detail: Some(error.to_string()),
            },
            SuperResolutionError::EmptyInput => SessionError {
                code: "super_resolution_empty_input".to_string(),
                message: "Image source vide pour la super-résolution.".to_string(),
                detail: Some(error.to_string()),
            },
        }
    }

    fn scale_vec2(value: Vec2, scale_x: f32, scale_y: f32) -> Vec2 {
        Vec2::new(value.x * scale_x, value.y * scale_y)
    }

    fn scale_rect(rect: Rect, scale_x: f32, scale_y: f32) -> Rect {
        if rect.is_empty() {
            return rect;
        }
        Rect::new(
            (rect.x as f32 * scale_x).round() as i32,
            (rect.y as f32 * scale_y).round() as i32,
            ((rect.width as f32 * scale_x).round() as i32).max(1),
            ((rect.height as f32 * scale_y).round() as i32).max(1),
        )
    }

    fn scale_node(node: &mut PathNode, scale_x: f32, scale_y: f32) {
        node.point = Self::scale_vec2(node.point, scale_x, scale_y);
        node.in_handle = node
            .in_handle
            .map(|handle| Self::scale_vec2(handle, scale_x, scale_y));
        node.out_handle = node
            .out_handle
            .map(|handle| Self::scale_vec2(handle, scale_x, scale_y));
    }

    fn scale_fill(fill: &mut Fill, scale_x: f32, scale_y: f32) {
        let average = (scale_x + scale_y) * 0.5;
        match fill {
            Fill::Solid(_) => {}
            Fill::LinearGradient { start, end, .. } => {
                *start = Self::scale_vec2(*start, scale_x, scale_y);
                *end = Self::scale_vec2(*end, scale_x, scale_y);
            }
            Fill::RadialGradient { center, radius, .. } => {
                *center = Self::scale_vec2(*center, scale_x, scale_y);
                *radius *= average;
            }
        }
    }

    fn scale_vector_data(data: &mut VectorData, scale_x: f32, scale_y: f32) {
        let average = (scale_x + scale_y) * 0.5;
        if let Some(shape) = data.shape.as_mut() {
            shape.rect = Self::scale_rect(shape.rect, scale_x, scale_y);
            shape.corner_radius *= average;
        }
        for subpath in &mut data.path.subpaths {
            for node in &mut subpath.nodes {
                Self::scale_node(node, scale_x, scale_y);
            }
        }
        if let Some(fill) = data.fill.as_mut() {
            Self::scale_fill(fill, scale_x, scale_y);
        }
        for fill in &mut data.fills {
            Self::scale_fill(fill, scale_x, scale_y);
        }
        let scale_path_stroke = |stroke: &mut PathStroke| {
            stroke.width *= average;
            for dash in &mut stroke.dash {
                *dash *= average;
            }
            if let Some(gradient) = stroke.gradient.as_mut() {
                Self::scale_fill(gradient, scale_x, scale_y);
            }
        };
        if let Some(stroke) = data.stroke.as_mut() {
            scale_path_stroke(stroke);
        }
        for stroke in &mut data.strokes {
            scale_path_stroke(stroke);
        }
    }

    fn scale_text_data(data: &mut TextData, scale_x: f32, scale_y: f32) {
        let average = (scale_x + scale_y) * 0.5;
        data.font_size *= average;
        data.position = Self::scale_vec2(data.position, scale_x, scale_y);
        data.box_width *= scale_x;
        data.box_height *= scale_y;
        data.space_before *= average;
        data.space_after *= average;
        data.first_line_indent *= scale_x;
        data.start_indent *= scale_x;
        data.end_indent *= scale_x;
        for run in &mut data.character_runs {
            run.style.font_size *= average;
            run.style.baseline_shift *= average;
        }
        for run in &mut data.paragraph_runs {
            run.style.space_before *= average;
            run.style.space_after *= average;
            run.style.first_line_indent *= scale_x;
            run.style.start_indent *= scale_x;
            run.style.end_indent *= scale_x;
        }
    }

    fn scale_styles(styles: &mut LayerStyle, scale_x: f32, scale_y: f32) {
        let average = (scale_x + scale_y) * 0.5;
        let mut strokes = styles.stroke_list();
        for stroke in &mut strokes {
            stroke.width *= average;
        }
        if let Some(first) = strokes.first().cloned() {
            styles.stroke = Some(first);
            if strokes.len() > 1 {
                styles.strokes = strokes;
            } else {
                styles.strokes.clear();
            }
        } else {
            styles.stroke = None;
            styles.strokes.clear();
        }
        for shadow in &mut styles.shadows {
            shadow.offset_x *= scale_x;
            shadow.offset_y *= scale_y;
            shadow.blur *= average;
            shadow.spread *= average;
        }
        for shadow in &mut styles.inner_shadows {
            shadow.offset_x *= scale_x;
            shadow.offset_y *= scale_y;
            shadow.blur *= average;
            shadow.spread *= average;
        }
        if let Some(glow) = styles.outer_glow.as_mut() {
            glow.blur *= average;
            glow.spread *= average;
        }
        if let Some(glow) = styles.inner_glow.as_mut() {
            glow.blur *= average;
            glow.spread *= average;
        }
        if let Some(bevel) = styles.bevel.as_mut() {
            bevel.size *= average;
            bevel.soften *= average;
        }
        if let Some(satin) = styles.satin.as_mut() {
            satin.distance *= average;
            satin.size *= average;
            satin.blur *= average;
        }
        if let Some(fill) = styles.fill.as_mut() {
            Self::scale_fill(fill, scale_x, scale_y);
        }
    }

    /// Amélioration automatique AIM-03 : analyse le composite source et ajoute
    /// des réglages M5 non destructifs en une seule entrée d'historique.
    fn auto_enhance(&mut self, strength: f32, preserve_tone: bool) -> Result<(), SessionError> {
        let Some(document) = self.document.clone() else {
            return Err(CoreError::NoDocument.into());
        };
        let options = AutoEnhanceOptions {
            strength,
            preserve_tone,
        }
        .sanitized();
        let grid = PixelResolver::compose_source_grid(&self.source_document_model());
        let suggestion =
            analyze_auto_enhance_with(&grid, self.source_width, self.source_height, options);
        let previous_selection = self.selected_layer.clone();

        let mut inserted = 0usize;
        if (suggestion.temperature - 6500.0).abs() > 1e-4 || suggestion.tint.abs() > 1e-4 {
            let instance = self.insert_adjustment(AdjustmentInfo::new(
                "whiteBalance",
                "Balance des blancs",
                "Lumière et couleur",
                "Température, teinte et point gris",
            ));
            let owner = format!("adj:{instance}");
            self.controls.set_number(
                &owner,
                "temperature",
                suggestion.temperature.clamp(2000.0, 11000.0) as f64,
            );
            self.controls
                .set_number(&owner, "tint", suggestion.tint.clamp(-100.0, 100.0) as f64);
            inserted += 1;
        }
        if suggestion.exposure.abs() > 1e-4 || suggestion.contrast.abs() > 1e-4 {
            let instance = self.insert_adjustment(AdjustmentInfo::new(
                "exposure",
                "Exposition",
                "Lumière et couleur",
                "Luminosité globale, contraste et point noir",
            ));
            let owner = format!("adj:{instance}");
            self.controls.set_number(
                &owner,
                "exposure",
                suggestion.exposure.clamp(-4.0, 4.0) as f64,
            );
            self.controls.set_number(
                &owner,
                "contrast",
                suggestion.contrast.clamp(-1.0, 1.0) as f64,
            );
            inserted += 1;
        }
        if suggestion.black_point.abs() > 1e-4 || (suggestion.white_point - 1.0).abs() > 1e-4 {
            let instance = self.insert_adjustment(AdjustmentInfo::new(
                "levels",
                "Niveaux",
                "Lumière et couleur",
                "",
            ));
            let owner = format!("adj:{instance}");
            self.controls
                .set_number(&owner, "inBlack", suggestion.black_point as f64);
            self.controls
                .set_number(&owner, "inWhite", suggestion.white_point as f64);
            self.controls.set_number(&owner, "gamma", 1.0);
            inserted += 1;
        }
        if suggestion.vibrance.abs() > 1e-4 || suggestion.saturation.abs() > 1e-4 {
            let instance =
                self.insert_adjustment(AdjustmentInfo::new("vibrance", "Vibrance", "Couleur", ""));
            let owner = format!("adj:{instance}");
            self.controls.set_number(
                &owner,
                "vibrance",
                suggestion.vibrance.clamp(-1.0, 1.0) as f64,
            );
            self.controls.set_number(
                &owner,
                "saturation",
                suggestion.saturation.clamp(-1.0, 1.0) as f64,
            );
            inserted += 1;
        }
        if inserted == 0 {
            // Image déjà neutre : une instance d'exposition neutre reste
            // modifiable et annulable exactement comme les autres.
            self.insert_adjustment(AdjustmentInfo::new(
                "exposure",
                "Exposition",
                "Lumière et couleur",
                "Luminosité globale, contraste et point noir",
            ));
        }
        self.selected_layer = previous_selection;
        self.push_history(
            format!("Amélioration automatique — {}", document.name),
            "auto_awesome",
        );
        Ok(())
    }

    /// Suppression de fond AIM-02 : calcule un masque doux et l'écrit sur le
    /// calque raster cible sans toucher aux pixels sources.
    fn remove_background(
        &mut self,
        layer_id: &str,
        tolerance: f32,
        edge_refine: bool,
        feather: f32,
        sample_all: bool,
    ) -> Result<(), SessionError> {
        if self.document.is_none() {
            return Err(CoreError::NoDocument.into());
        }
        let Some(index) = self.layer_index(layer_id) else {
            return Err(SessionError::new(
                "layer_not_found",
                format!("Calque introuvable : {layer_id}"),
            ));
        };
        let layer = &self.layers[index];
        if layer.kind != LayerKind::Raster {
            return Err(SessionError::new(
                "not_raster_layer",
                format!("Le calque « {} » n'est pas un calque raster.", layer.name),
            ));
        }
        if layer.locked {
            return Err(SessionError::new(
                "layer_locked",
                format!("Le calque « {} » est verrouillé.", layer.name),
            ));
        }
        let layer_name = layer.name.clone();
        let width = self.source_width;
        let height = self.source_height;
        if width == 0 || height == 0 {
            return Err(SessionError::new(
                "empty_image",
                "Dimensions de document invalides.",
            ));
        }
        let input_grid = if sample_all {
            PixelResolver::compose_source_grid(&self.source_document_model())
        } else {
            self.content
                .tiles(layer_id)
                .map(|grid| (**grid).clone())
                .unwrap_or_else(|| TileGrid::new(width, height))
        };
        let options = BackgroundMaskOptions {
            tolerance,
            edge_refine,
            feather,
            sample_all,
        };
        let old_bounds = self.layer_world_bounds(layer_id);
        let mask = PixelResolver::background_mask(&input_grid, width, height, options);
        self.content.set_mask(layer_id.to_string(), Arc::new(mask));
        if let Some(layer) = self.layer_mut(layer_id) {
            layer.has_mask = true;
        }
        let region = self.layer_change_region(layer_id, old_bounds);
        self.push_history_region(
            format!("Suppression de fond — {layer_name}"),
            "masks_outlined",
            region,
        );
        Ok(())
    }

    /// Recadrage et redressement automatiques AIM-05 non destructifs.
    fn auto_crop(&mut self, angle_degrees: Option<f32>, auto_crop: bool, ratio: &str) {
        if self.document.is_none() {
            return;
        }
        let grid = PixelResolver::compose_source_grid(&self.document_model());
        let width = grid.width();
        let height = grid.height();
        if width == 0 || height == 0 {
            return;
        }
        let angle = match angle_degrees {
            Some(value) if value.is_finite() => value.clamp(-45.0, 45.0),
            Some(_) => 0.0,
            None => detect_straighten_angle(&grid, width, height),
        };
        let options = AutoCropOptions {
            angle_degrees: angle,
            auto_crop,
            ratio: CropRatio::parse(ratio),
        }
        .sanitized();
        let plan = plan_auto_crop(&grid, width, height, options);
        let candidate = CropSpec::new(
            plan.rect.x as f32,
            plan.rect.y as f32,
            plan.rect.width.max(1) as u32,
            plan.rect.height.max(1) as u32,
            plan.angle_degrees,
        );
        let composed = match self.crop {
            Some(existing) => existing.compose(&candidate),
            None => candidate,
        };
        self.crop = Some(composed.clamped(self.source_width, self.source_height));
        self.sync_document_size();
        let name = self
            .document
            .as_ref()
            .map(|document| document.name.clone())
            .unwrap_or_default();
        self.push_history(format!("Recadrage automatique — {name}"), "crop");
    }

    /// Super-résolution classique AIM-01 : agrandit le document et son contenu
    /// de façon réversible par snapshot COW.
    fn super_resolution(
        &mut self,
        factor: f32,
        denoise: bool,
        face: bool,
        engine: &str,
    ) -> Result<(), SessionError> {
        let Some(document) = self.document.clone() else {
            return Err(CoreError::NoDocument.into());
        };
        let normalized = engine.trim().to_ascii_lowercase();
        let engine = if normalized == "serveur" || normalized == "server" {
            SuperResolutionEngine::Server
        } else {
            SuperResolutionEngine::Local
        };
        let options = SuperResolutionOptions {
            factor,
            denoise,
            face,
            engine,
        }
        .sanitized();
        let old_width = self.source_width;
        let old_height = self.source_height;
        let (new_width, new_height, applied_factor) =
            match super_resolution_layout(old_width, old_height, options) {
                Ok(layout) => layout,
                Err(error) => return Err(Self::super_resolution_error(error)),
            };

        let old_content = self.content.clone();
        let mut new_content = ContentMap::new();
        for layer in &self.layers {
            if layer.kind == LayerKind::Raster {
                if let Some(grid) = old_content.tiles(&layer.id) {
                    let upscaled = PixelResolver::super_resolution_raster(
                        grid, old_width, old_height, options,
                    )
                    .map_err(Self::super_resolution_error)?;
                    new_content.set_raster(layer.id.clone(), Arc::new(upscaled));
                }
            }
            if let Some(mask) = old_content.mask(&layer.id) {
                let resampled = PixelResolver::resample_coverage_grid(
                    mask, old_width, old_height, new_width, new_height,
                );
                new_content.set_mask(layer.id.clone(), Arc::new(resampled));
            }
        }

        let scale_x = if old_width == 0 {
            1.0
        } else {
            new_width as f32 / old_width as f32
        };
        let scale_y = if old_height == 0 {
            1.0
        } else {
            new_height as f32 / old_height as f32
        };
        for layer in &mut self.layers {
            layer.transform.e *= scale_x;
            layer.transform.f *= scale_y;
            if layer.kind == LayerKind::Raster {
                let old_subtitle = format!("{old_width} × {old_height} px");
                if layer.subtitle.as_deref() == Some(old_subtitle.as_str()) {
                    layer.subtitle = Some(format!("{new_width} × {new_height} px"));
                }
            }
            if let Some(vector) = layer.vector.as_mut() {
                Self::scale_vector_data(vector, scale_x, scale_y);
            }
            if let Some(text) = layer.text.as_mut() {
                Self::scale_text_data(text, scale_x, scale_y);
            }
            if let Some(styles) = layer.styles.as_mut() {
                Self::scale_styles(styles, scale_x, scale_y);
            }
        }
        if let Some(selection) = self.selection.take() {
            self.selection = Some(Arc::new(PixelResolver::resample_coverage_grid(
                &selection, old_width, old_height, new_width, new_height,
            )));
        }
        if let Some(crop) = self.crop {
            let scaled = CropSpec::new(
                crop.x * scale_x,
                crop.y * scale_y,
                ((crop.width as f32 * scale_x).round().max(1.0)) as u32,
                ((crop.height as f32 * scale_y).round().max(1.0)) as u32,
                crop.angle_degrees,
            );
            self.crop = Some(scaled.clamped(new_width, new_height));
        }
        self.content = new_content;
        self.source_width = new_width;
        self.source_height = new_height;
        self.active_stroke = None;
        self.active_fill = None;
        self.active_color_selection = None;
        self.active_transform = None;
        self.active_text_frame_resize = None;
        self.active_node_edit = None;
        self.active_warp = None;
        self.sync_document_size();
        let factor_label = if (applied_factor.fract()).abs() < 1e-3 {
            format!("{}", applied_factor.round() as i32)
        } else {
            format!("{applied_factor}").replace('.', ",")
        };
        self.push_history(
            format!("Super résolution ×{factor_label} — {}", document.name),
            "zoom_in",
        );
        Ok(())
    }

    fn apply_crop(&mut self, x: f32, y: f32, width: u32, height: u32, angle_degrees: f32) {
        if self.document.is_none() {
            return;
        }
        let candidate = CropSpec::new(x, y, width.max(1), height.max(1), angle_degrees);
        let composed = match self.crop {
            Some(existing) => existing.compose(&candidate),
            None => candidate,
        };
        self.crop = Some(composed.clamped(self.source_width, self.source_height));
        self.sync_document_size();
        self.push_history("Recadrage", "crop");
    }

    fn clear_crop(&mut self) {
        if self.crop.take().is_none() {
            return;
        }
        self.sync_document_size();
        self.push_history("Rétablir le canevas", "crop");
    }

    /// Rogne le calque sélectionné.
    ///
    /// Pour un calque raster, le contenu hors de la fenêtre est réellement
    /// retiré de la grille non bornée : le calque reste ensuite libre de
    /// grandir dans toutes les directions lors des peintures suivantes (aucun
    /// masque permanent ne fige ses bornes). Pour un calque vectoriel, le
    /// tracé (ou la forme) est coupé géométriquement au rectangle de rognage,
    /// avec des segments droits le long des coupures, sans masque.
    ///
    /// Le rognage ne gère pas les calques texte : leurs masques seront gérés
    /// séparément depuis l'outil Sélection de calque.
    fn crop_layers(&mut self, x: f32, y: f32, width: u32, height: u32) {
        if self.document.is_none() || width == 0 || height == 0 {
            return;
        }
        let Some(layer) = self.effective_selected_layer() else {
            return;
        };
        if !matches!(layer.kind, LayerKind::Raster | LayerKind::Vector) {
            return;
        }
        let layer_id = layer.id.clone();
        let layer_name = layer.name.clone();
        let layer_kind = layer.kind;
        let transform = layer.transform;
        let output_rect = Rect::new(
            x.round() as i32,
            y.round() as i32,
            width as i32,
            height as i32,
        );
        let mut source_rect = self.output_rect_to_source_rect(output_rect);
        if layer_kind != LayerKind::Raster {
            source_rect = source_rect.clip(self.source_width, self.source_height);
        }
        if source_rect.is_empty() {
            return;
        }
        let old_bounds = self.layer_world_bounds(&layer_id);
        if layer_kind == LayerKind::Raster {
            let Some(old_grid) = self.content.tiles(&layer_id).cloned() else {
                return;
            };
            let grid = PixelResolver::crop_raster_layer(&old_grid, transform, source_rect);
            self.content.set_raster(layer_id.clone(), Arc::new(grid));
        } else {
            let Some(index) = self.layer_index(&layer_id) else {
                return;
            };
            let Some(vector) = self.layers[index].vector.clone() else {
                return;
            };
            let frame = layer_frame_in(&self.layers, &layer_id).unwrap_or(LayerFrame::IDENTITY);
            let resolved = vector.resolve_in(frame);
            let source_path = resolved.effective_path().into_owned();
            let inverse_world = frame.from_document().unwrap_or(Affine::IDENTITY);
            let min_x = source_rect.x as f32;
            let min_y = source_rect.y as f32;
            let max_x = source_rect.right() as f32;
            let max_y = source_rect.bottom() as f32;
            let polylines = source_path.flatten(0.25);
            let mut clipped_path = VectorPath::new();
            for (subpath_index, line) in polylines.iter().enumerate() {
                if line.len() < 2 {
                    continue;
                }
                let closed = source_path
                    .subpaths
                    .get(subpath_index)
                    .is_some_and(|subpath| subpath.closed);
                let world_points: Vec<Vec2> = line
                    .iter()
                    .map(|point| {
                        let (wx, wy) = frame.to_document().apply(point.x, point.y);
                        Vec2::new(wx, wy)
                    })
                    .collect();
                let all_inside = world_points.iter().all(|point| {
                    point.x >= min_x && point.x <= max_x && point.y >= min_y && point.y <= max_y
                });
                if all_inside {
                    if let Some(subpath) = source_path.subpaths.get(subpath_index) {
                        clipped_path.subpaths.push(subpath.clone());
                    }
                    continue;
                }
                if closed {
                    let mut polygon = world_points;
                    if polygon.len() > 1
                        && polygon
                            .first()
                            .zip(polygon.last())
                            .is_some_and(|(first, last)| first.sub(*last).length() <= 1e-3)
                    {
                        polygon.pop();
                    }
                    let clipped =
                        clean_polygon(clip_polygon_to_rect(&polygon, min_x, min_y, max_x, max_y));
                    if clipped.len() >= 3 {
                        let nodes = clipped
                            .into_iter()
                            .map(|point| {
                                let (lx, ly) = inverse_world.apply(point.x, point.y);
                                PathNode::corner(Vec2::new(lx, ly))
                            })
                            .collect();
                        clipped_path.subpaths.push(Subpath {
                            nodes,
                            closed: true,
                        });
                    }
                } else {
                    for segment in clip_polyline_to_rect(&world_points, min_x, min_y, max_x, max_y)
                    {
                        if segment.len() < 2 {
                            continue;
                        }
                        let nodes = segment
                            .into_iter()
                            .map(|point| {
                                let (lx, ly) = inverse_world.apply(point.x, point.y);
                                PathNode::corner(Vec2::new(lx, ly))
                            })
                            .collect();
                        clipped_path.subpaths.push(Subpath {
                            nodes,
                            closed: false,
                        });
                    }
                }
            }
            let mut data = vector;
            data.shape = None;
            data.path = clipped_path;
            let subtitle = format!("Tracé · {} sous-tracé(s)", data.path.subpaths.len());
            if let Some(layer) = self.layers.get_mut(index) {
                layer.vector = Some(data);
                layer.subtitle = Some(subtitle);
            }
        }
        self.content_version += 1;
        let new_bounds = self.layer_world_bounds(&layer_id);
        let region = old_bounds.union(&new_bounds);
        let region = if region.is_empty() {
            self.full_source_bounds()
        } else {
            region
        };
        self.push_history_region(format!("Rogner — {layer_name}"), "crop", region);
    }

    fn layer_center(&self, id: &str) -> Option<(f32, f32)> {
        self.layer_index(id)?;
        let bounds = self.layer_world_bounds(id);
        let bounds = if bounds.is_empty() {
            Rect::from_size(self.source_width, self.source_height)
        } else {
            bounds
        };
        // Centre de l'emprise monde du calque (contenu, transformations des
        // descendants et transformations parentes compris) : le miroir et la
        // rotation s'effectuent autour de la forme visible, pas du canevas.
        Some((
            bounds.x as f32 + bounds.width as f32 / 2.0,
            bounds.y as f32 + bounds.height as f32 / 2.0,
        ))
    }

    fn set_layer_transform(&mut self, id: &str, transform: Affine) {
        let finite = [
            transform.a,
            transform.b,
            transform.c,
            transform.d,
            transform.e,
            transform.f,
        ]
        .iter()
        .all(|value| value.is_finite());
        if !finite {
            return;
        }
        if self.layer_index(id).is_none() {
            return;
        }
        let old_bounds = self.layer_world_bounds(id);
        let name = {
            let Some(layer) = self.layer_mut(id) else {
                return;
            };
            if layer.transform == transform {
                return;
            }
            layer.transform = transform;
            layer.name.clone()
        };
        let region = self.layer_change_region(id, old_bounds);
        self.push_history_region(format!("Transformer — {name}"), "open_with", region);
    }

    fn set_layers_transform(&mut self, updates: &[(String, Affine)]) {
        // Calcule toutes les anciennes empreintes avant d'appliquer quoi que
        // ce soit : si un groupe et un descendant figurent dans le même lot,
        // la région sale reste l'union exacte avant/après.
        let mut pending: Vec<(String, Affine, Rect, String)> = Vec::new();
        for (id, transform) in updates {
            let finite = [
                transform.a,
                transform.b,
                transform.c,
                transform.d,
                transform.e,
                transform.f,
            ]
            .iter()
            .all(|value| value.is_finite());
            if !finite || self.layer_index(id).is_none() {
                continue;
            }
            let Some(layer) = self.layers.iter().find(|layer| &layer.id == id) else {
                continue;
            };
            if layer.transform == *transform {
                continue;
            }
            let old_bounds = self.layer_world_bounds(id);
            pending.push((id.clone(), *transform, old_bounds, layer.name.clone()));
        }
        if pending.is_empty() {
            return;
        }
        let mut region = Rect::empty();
        let mut changed_names = Vec::new();
        for (id, transform, old_bounds, name) in pending {
            let Some(layer) = self.layer_mut(&id) else {
                continue;
            };
            layer.transform = transform;
            let change_region = self.layer_change_region(&id, old_bounds);
            region = region.union(&change_region);
            changed_names.push(name);
        }
        if changed_names.is_empty() {
            return;
        }
        let label = if changed_names.len() == 1 {
            format!("Transformer — {}", changed_names[0])
        } else {
            format!("Transformer — {} calques", changed_names.len())
        };
        self.push_history_region(label, "open_with", region);
    }

    fn begin_text_frame_resize(&mut self, id: &str) {
        let Some(index) = self.layer_index(id) else {
            return;
        };
        if self.layers[index].kind != LayerKind::Text {
            return;
        }
        let Some(base) = self.layers[index].text.clone() else {
            return;
        };
        if self
            .active_text_frame_resize
            .as_ref()
            .is_some_and(|active| active.layer_id == id)
        {
            return;
        }
        self.end_text_frame_resize();
        let label = format!("Redimensionner le texte — {}", self.layers[index].name);
        self.active_text_frame_resize = Some(ActiveTextFrameResize {
            layer_id: id.to_string(),
            base,
            history_started: false,
            history_pending: false,
            gesture_id: None,
            label,
            icon: "open_with".to_string(),
        });
    }

    fn update_text_frame_resize(&mut self, id: &str, x: f32, y: f32, width: f32, height: f32) {
        if ![x, y, width, height].iter().all(|value| value.is_finite()) {
            return;
        }
        let active_matches = self
            .active_text_frame_resize
            .as_ref()
            .is_some_and(|active| active.layer_id == id);
        if !active_matches {
            self.begin_text_frame_resize(id);
        }
        let Some(active) = self.active_text_frame_resize.as_ref() else {
            return;
        };
        let base = active.base.clone();
        let old_bounds = self.layer_world_bounds(id);
        let next = TextData {
            position: Vec2::new(x, y),
            box_width: width.max(1.0),
            box_height: height.max(1.0),
            ..base
        };
        let changed = match self.layer_mut(id) {
            Some(layer) if layer.kind == LayerKind::Text && layer.text.as_ref() != Some(&next) => {
                layer.text = Some(next);
                true
            }
            _ => false,
        };
        if !changed {
            return;
        }
        self.touch_layer_change(id, old_bounds);
        let (started, gesture_id, label, icon) = match self.active_text_frame_resize.as_ref() {
            Some(active) => (
                active.history_started,
                active.gesture_id,
                active.label.clone(),
                active.icon.clone(),
            ),
            None => return,
        };
        if !started {
            let state = self.history_state();
            let delta = self.delta_bytes(&state);
            self.gesture_seq += 1;
            let gid = self.gesture_seq;
            self.history
                .begin_gesture(gid, HistoryEntry::new(label, icon), state, delta);
            if let Some(active) = self.active_text_frame_resize.as_mut() {
                active.history_started = true;
                active.history_pending = false;
                active.gesture_id = Some(gid);
            }
        } else if gesture_id.is_some() {
            if let Some(active) = self.active_text_frame_resize.as_mut() {
                if active.history_started {
                    active.history_pending = true;
                }
            }
        }
    }

    fn flush_text_frame_history(&mut self) {
        let Some(active) = self.active_text_frame_resize.as_ref() else {
            return;
        };
        if !active.history_pending {
            return;
        }
        let started = active.history_started;
        let gesture_id = active.gesture_id;
        self.flush_pending_history(true, started, gesture_id);
        if let Some(active) = self.active_text_frame_resize.as_mut() {
            active.history_pending = false;
        }
    }

    fn end_text_frame_resize(&mut self) {
        self.flush_text_frame_history();
        if let Some(active) = self.active_text_frame_resize.take() {
            if active.history_started {
                self.history.end_gesture();
            }
        }
    }

    fn cancel_text_frame_resize(&mut self) {
        let Some(active) = self.active_text_frame_resize.take() else {
            return;
        };
        let old_bounds = self.layer_world_bounds(&active.layer_id);
        if active.history_started {
            if let Some(gesture_id) = active.gesture_id {
                if self.history.cancel_gesture(gesture_id) {
                    if let Some(state) = self.history.current().cloned() {
                        self.restore_state(state);
                    }
                }
            }
        }
        if let Some(layer) = self.layer_mut(&active.layer_id) {
            if layer.kind == LayerKind::Text {
                layer.text = Some(active.base);
            }
        }
        let new_bounds = self.layer_world_bounds(&active.layer_id);
        let region = old_bounds.union(&new_bounds);
        if !region.is_empty() {
            self.touch_region(region);
        }
    }

    fn begin_layer_transform(&mut self, id: &str) {
        self.begin_layers_transform(&[id.to_string()]);
    }

    fn begin_layers_transform(&mut self, ids: &[String]) {
        let mut entries: Vec<(String, Affine)> = Vec::new();
        for id in ids {
            if entries.iter().any(|(existing, _)| existing == id) {
                continue;
            }
            if let Some(layer) = self.layers.iter().find(|layer| &layer.id == id) {
                entries.push((id.clone(), layer.transform));
            }
        }
        if entries.is_empty() {
            return;
        }
        if self.active_transform.as_ref().is_some_and(|active| {
            active.history_started
                && active.layers.len() == entries.len()
                && active
                    .layers
                    .iter()
                    .zip(entries.iter())
                    .all(|((left, _), (right, _))| left == right)
        }) {
            return;
        }
        self.end_layer_transform();
        let label = if entries.len() > 1 {
            format!("Déplacer — {} calques", entries.len())
        } else {
            let name = self
                .layers
                .iter()
                .find(|layer| layer.id == entries[0].0)
                .map(|layer| layer.name.clone())
                .unwrap_or_default();
            format!("Déplacer — {name}")
        };
        self.active_transform = Some(ActiveTransform {
            layers: entries,
            history_started: false,
            history_pending: false,
            gesture_id: None,
            label,
            icon: "open_with".to_string(),
        });
    }

    fn update_layer_transform(&mut self, id: &str, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let active_contains_id = self
            .active_transform
            .as_ref()
            .is_some_and(|active| active.layers.iter().any(|(layer_id, _)| layer_id == id));
        if !active_contains_id {
            self.begin_layer_transform(id);
        }
        let Some(active) = self.active_transform.as_ref() else {
            return;
        };
        let entries = active.layers.clone();
        let (sdx, sdy) = self.output_delta_to_source(dx, dy);
        let mut any_changed = false;
        for (layer_id, base) in &entries {
            let old_bounds = self.layer_world_bounds(layer_id);
            let next = Affine::translation(sdx, sdy) * *base;
            let changed = match self.layer_mut(layer_id) {
                Some(layer) if layer.transform != next => {
                    layer.transform = next;
                    true
                }
                _ => false,
            };
            if changed {
                self.touch_layer_change(layer_id, old_bounds);
                any_changed = true;
            }
        }
        if !any_changed {
            return;
        }
        let (started, gesture_id) = {
            let Some(active) = self.active_transform.as_ref() else {
                return;
            };
            (active.history_started, active.gesture_id)
        };
        if !started {
            let (label, icon) = match self.active_transform.as_ref() {
                Some(active) => (active.label.clone(), active.icon.clone()),
                None => return,
            };
            let state = self.history_state();
            let delta = self.delta_bytes(&state);
            self.gesture_seq += 1;
            let gid = self.gesture_seq;
            self.history
                .begin_gesture(gid, HistoryEntry::new(label, icon), state, delta);
            if let Some(active) = self.active_transform.as_mut() {
                active.history_started = true;
                active.history_pending = false;
                active.gesture_id = Some(gid);
            }
        } else if gesture_id.is_some() {
            if let Some(active) = self.active_transform.as_mut() {
                if active.history_started {
                    active.history_pending = true;
                }
            }
        }
    }

    fn end_layer_transform(&mut self) {
        self.flush_transform_history();
        if let Some(active) = self.active_transform.take() {
            if active.history_started {
                self.history.end_gesture();
            }
        }
    }

    fn cancel_layer_transform(&mut self) {
        let Some(active) = self.active_transform.take() else {
            return;
        };
        let old_bounds = active
            .layers
            .iter()
            .fold(Rect::empty(), |acc, (layer_id, _)| {
                acc.union(&self.layer_world_bounds(layer_id))
            });
        if active.history_started {
            if let Some(gid) = active.gesture_id {
                if self.history.cancel_gesture(gid) {
                    if let Some(state) = self.history.current().cloned() {
                        self.restore_state(state);
                    } else {
                        for (layer_id, base) in &active.layers {
                            if let Some(layer) = self.layer_mut(layer_id) {
                                layer.transform = *base;
                            }
                        }
                    }
                    let new_bounds = active
                        .layers
                        .iter()
                        .fold(Rect::empty(), |acc, (layer_id, _)| {
                            acc.union(&self.layer_world_bounds(layer_id))
                        });
                    let region = old_bounds.union(&new_bounds);
                    let region = if region.is_empty() {
                        self.full_source_bounds()
                    } else {
                        region
                    };
                    self.touch_region(region);
                }
            }
        } else {
            for (layer_id, base) in &active.layers {
                if let Some(layer) = self.layer_mut(layer_id) {
                    layer.transform = *base;
                }
            }
        }
    }

    fn translate_layer(&mut self, id: &str, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let (sdx, sdy) = self.output_delta_to_source(dx, dy);
        if self.layer_index(id).is_none() {
            return;
        }
        let old_bounds = self.layer_world_bounds(id);
        let name = {
            let Some(layer) = self.layer_mut(id) else {
                return;
            };
            let next = Affine::translation(sdx, sdy) * layer.transform;
            if next == layer.transform {
                return;
            }
            layer.transform = next;
            layer.name.clone()
        };
        let region = self.layer_change_region(id, old_bounds);
        self.push_history_region(format!("Déplacer — {name}"), "open_with", region);
    }

    fn flip_layer(&mut self, id: &str, horizontal: bool) {
        let Some((cx, cy)) = self.layer_center(id) else {
            return;
        };
        let old_bounds = self.layer_world_bounds(id);
        let name = {
            let Some(layer) = self.layer_mut(id) else {
                return;
            };
            let next = Affine::flip(horizontal, !horizontal, cx, cy) * layer.transform;
            if next == layer.transform {
                return;
            }
            layer.transform = next;
            layer.name.clone()
        };
        let label = if horizontal {
            "Miroir horizontal"
        } else {
            "Miroir vertical"
        };
        let region = self.layer_change_region(id, old_bounds);
        self.push_history_region(format!("{label} — {name}"), "flip", region);
    }

    fn rotate_layer(&mut self, id: &str, degrees: f32) {
        if !degrees.is_finite() || degrees == 0.0 {
            return;
        }
        let Some((cx, cy)) = self.layer_center(id) else {
            return;
        };
        let old_bounds = self.layer_world_bounds(id);
        let name = {
            let Some(layer) = self.layer_mut(id) else {
                return;
            };
            let next =
                Affine::around(cx, cy, Affine::rotation(degrees.to_radians())) * layer.transform;
            if next == layer.transform {
                return;
            }
            layer.transform = next;
            layer.name.clone()
        };
        let region = self.layer_change_region(id, old_bounds);
        self.push_history_region(format!("Rotation — {name}"), "rotate_90_degrees_cw", region);
    }

    fn reset_layer_transform(&mut self, id: &str) {
        if self.layer_index(id).is_none() {
            return;
        }
        let old_bounds = self.layer_world_bounds(id);
        let name = {
            let Some(layer) = self.layer_mut(id) else {
                return;
            };
            if layer.transform == Affine::IDENTITY {
                return;
            }
            layer.transform = Affine::IDENTITY;
            layer.name.clone()
        };
        let region = self.layer_change_region(id, old_bounds);
        self.push_history_region(
            format!("Réinitialiser la transformation — {name}"),
            "restart_alt",
            region,
        );
    }

    fn begin_layer_warp(&mut self, layer_id: &str) {
        if self.document.is_none() {
            return;
        }
        if let Some(active) = self.active_warp.as_ref() {
            if active.layer_id == layer_id {
                return;
            }
            self.commit_layer_warp();
        }
        let Some(layer) = self.layers.iter().find(|layer| layer.id == layer_id) else {
            return;
        };
        if layer.kind != LayerKind::Raster || !layer.visible || layer.locked {
            return;
        }
        let layer_name = layer.name.clone();
        let base_content = self.content.clone();
        let Some(base) = base_content.tiles(layer_id).cloned() else {
            return;
        };
        let base_bounds = base.content_rect();
        if base.is_empty() || base_bounds.is_empty() {
            return;
        }
        let selection = self.selection_for_layer(layer_id);
        let base_world_bounds = self.layer_world_bounds(layer_id);
        self.active_warp = Some(ActiveWarp {
            layer_id: layer_id.to_string(),
            layer_name,
            base_content,
            base: Some(base),
            base_bounds,
            selection,
            dirty_region: base_world_bounds,
            changed: false,
        });
    }

    fn update_layer_warp(&mut self, layer_id: &str, points: &[PointF]) {
        if points.len() != 9 {
            return;
        }
        if self
            .active_warp
            .as_ref()
            .is_none_or(|active| active.layer_id != layer_id)
        {
            self.begin_layer_warp(layer_id);
        }
        let Some(mut active) = self.active_warp.take() else {
            return;
        };
        let Some(base) = active.base.clone() else {
            self.active_warp = Some(active);
            return;
        };
        let local_points: Vec<(f32, f32)> = points
            .iter()
            .map(|point| self.output_to_layer_point(layer_id, point.x, point.y))
            .collect();
        if local_points
            .iter()
            .any(|(x, y)| !x.is_finite() || !y.is_finite())
        {
            self.active_warp = Some(active);
            return;
        }
        let old_bounds = self.layer_world_bounds(layer_id);
        let request = RasterWarpRequest {
            bounds: active.base_bounds,
            points: local_points,
            selection: active.selection.clone(),
        };
        let warped = PixelResolver::warp_raster_layer(&base, &request);
        let changed_now = warped.is_some();
        let next_grid = warped.unwrap_or_else(|| (*base).clone());
        self.content
            .set_raster(layer_id.to_string(), Arc::new(next_grid));
        let new_bounds = self.layer_world_bounds(layer_id);
        let region = old_bounds.union(&new_bounds);
        let region = if region.is_empty() {
            active.dirty_region
        } else {
            region
        };
        active.dirty_region = active.dirty_region.union(&region);
        active.changed = changed_now;
        self.touch_region(region);
        self.active_warp = Some(active);
    }

    fn commit_layer_warp(&mut self) {
        let Some(active) = self.active_warp.take() else {
            return;
        };
        if !active.changed {
            return;
        }
        let region = if active.dirty_region.is_empty() {
            self.full_source_bounds()
        } else {
            active.dirty_region
        };
        self.push_history_region(
            format!("Déformation — {}", active.layer_name),
            "waves",
            region,
        );
    }

    fn cancel_layer_warp(&mut self) {
        let Some(active) = self.active_warp.take() else {
            return;
        };
        let old_bounds = self.layer_world_bounds(&active.layer_id);
        self.content = active.base_content;
        let new_bounds = self.layer_world_bounds(&active.layer_id);
        let region = old_bounds.union(&new_bounds).union(&active.dirty_region);
        if active.changed {
            let region = if region.is_empty() {
                self.full_source_bounds()
            } else {
                region
            };
            self.touch_region(region);
        }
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

    fn next_effect_id(&mut self) -> String {
        self.seq += 1;
        format!("fx-{}", self.seq)
    }

    /// Enregistre une modification de contrôle d'effet dans l'historique en
    /// coalesçant les modifications successives d'une même instance dans une
    /// seule entrée (geste).
    fn record_effect_control_history(&mut self, owner_id: &str) {
        let matches_instance = self.layers.iter().any(|layer| {
            layer
                .effects
                .iter()
                .any(|effect| effect.owner_id() == owner_id)
        });
        if !matches_instance {
            return;
        }
        let active_gesture = self
            .effect_control_gesture
            .as_ref()
            .and_then(|(gid, owner)| {
                (owner == owner_id
                    && self.history.gesture() == Some(*gid)
                    && self.history.current().is_some())
                .then_some(*gid)
            });
        if let Some(gesture_id) = active_gesture {
            let state = self.history_state();
            let delta = self.delta_bytes(&state);
            if self.history.update_gesture(gesture_id, state, delta) {
                return;
            }
        }
        let state = self.history_state();
        let delta = self.delta_bytes(&state);
        self.gesture_seq += 1;
        let gesture_id = self.gesture_seq;
        self.history.begin_gesture(
            gesture_id,
            HistoryEntry::new(format!("Effet — {owner_id}"), "tune"),
            state,
            delta,
        );
        self.effect_control_gesture = Some((gesture_id, owner_id.to_string()));
    }

    fn add_effect(&mut self, layer_id: &str, effect_id: &str) -> Result<(), SessionError> {
        if !is_known_effect(effect_id) {
            return Err(SessionError::new(
                "effect_not_found",
                format!("Effet inconnu : {effect_id}"),
            ));
        }
        let Some(index) = self.layer_index(layer_id) else {
            return Err(SessionError::new(
                "layer_not_found",
                format!("Calque introuvable : {layer_id}"),
            ));
        };
        let instance_id = self.next_effect_id();
        self.layers[index]
            .effects
            .push(EffectInstance::new(instance_id, effect_id));
        let region = expand_source_rect(self.layer_region_or_full(layer_id), 32);
        self.push_history_region(format!("Effet — {effect_id}"), "auto_awesome", region);
        Ok(())
    }

    fn remove_effect(&mut self, layer_id: &str, instance_id: &str) {
        let removed = {
            let Some(layer) = self.layer_mut(layer_id) else {
                return;
            };
            let Some(position) = layer.effects.iter().position(|e| e.id == instance_id) else {
                return;
            };
            layer.effects.remove(position)
        };
        self.controls.reset_owner(&removed.owner_id());
        let region = expand_source_rect(self.layer_region_or_full(layer_id), 32);
        self.push_history_region(
            format!("Supprimer l'effet — {}", removed.effect_id),
            "delete_outline",
            region,
        );
    }

    fn toggle_effect(&mut self, layer_id: &str, instance_id: &str) {
        let changed = {
            let Some(layer) = self.layer_mut(layer_id) else {
                return;
            };
            let Some(effect) = layer.effects.iter_mut().find(|e| e.id == instance_id) else {
                return;
            };
            effect.enabled = !effect.enabled;
            (effect.enabled, effect.effect_id.clone())
        };
        let (enabled, effect_id) = changed;
        let label = if enabled {
            format!("Activer l'effet — {effect_id}")
        } else {
            format!("Désactiver l'effet — {effect_id}")
        };
        let region = expand_source_rect(self.layer_region_or_full(layer_id), 32);
        self.push_history_region(label, "auto_awesome", region);
    }

    fn move_effect(&mut self, layer_id: &str, instance_id: &str, delta: i32) {
        let moved = {
            let Some(layer) = self.layer_mut(layer_id) else {
                return;
            };
            let len = layer.effects.len();
            if len == 0 {
                return;
            }
            let Some(position) = layer.effects.iter().position(|e| e.id == instance_id) else {
                return;
            };
            let target = (position as i32 + delta).clamp(0, len as i32 - 1) as usize;
            if target == position {
                return;
            }
            let effect = layer.effects.remove(position);
            let effect_id = effect.effect_id.clone();
            layer.effects.insert(target, effect);
            effect_id
        };
        let region = expand_source_rect(self.layer_region_or_full(layer_id), 32);
        self.push_history_region(
            format!("Réorganiser l'effet — {moved}"),
            "swap_vert",
            region,
        );
    }

    fn rasterize_effects(&mut self, layer_id: &str) {
        let Some(index) = self.layer_index(layer_id) else {
            return;
        };
        if self.layers[index].kind != LayerKind::Raster || self.layers[index].effects.is_empty() {
            return;
        }
        let effects = self.layers[index].effects.clone();
        let name = self.layers[index].name.clone();
        let old_bounds = self.layer_world_bounds(layer_id);
        let base = self
            .content
            .tiles(layer_id)
            .cloned()
            .unwrap_or_else(|| Arc::new(TileGrid::new(self.source_width, self.source_height)));
        let rendered = PixelResolver::rasterize_effects(
            &base,
            &effects,
            &self.controls,
            self.source_width,
            self.source_height,
        );
        self.content
            .set_raster(layer_id.to_string(), Arc::new(rendered));
        for effect in &effects {
            self.controls.reset_owner(&effect.owner_id());
        }
        self.layers[index].effects.clear();
        let region = expand_source_rect(self.layer_change_region(layer_id, old_bounds), 32);
        self.push_history_region(
            format!("Rastériser les effets — {name}"),
            "auto_awesome",
            region,
        );
    }

    fn create_document(&mut self, spec: NewDocumentSpec) {
        // M1 calcule la graine avec la séquence *avant* l'incrément : sur une
        // session neuve le premier document créé reçoit la graine 2 et le
        // calque `l-1`.
        let seed = self.seq + 2;
        self.seq += 1;
        self.document_location = None;
        self.document = Some(Document {
            name: spec.name.clone(),
            width: spec.width,
            height: spec.height,
            resolution: spec.resolution,
            color_space: spec.color_space.clone(),
            bit_depth: spec.bit_depth,
            icc_profile: None,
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
        if let Some(color) = background_fill_color(&spec.background) {
            self.content.set_raster(
                first_id.clone(),
                Arc::new(PixelResolver::filled_grid(spec.width, spec.height, color)),
            );
        }
        self.content_version += 1;
        self.demo_generated.clear();
        self.demo_enabled = false;
        self.selected_layer = Some(first_id);
        self.history.clear();
        self.source_width = spec.width;
        self.source_height = spec.height;
        self.selection = None;
        self.crop = None;
        self.active_tool = "hand".to_string();
        self.active_stroke = None;
        self.active_fill = None;
        self.active_color_selection = None;
        self.active_transform = None;
        self.active_text_frame_resize = None;
        self.active_node_edit = None;
        self.active_warp = None;
        self.retouch_clone_deltas.clear();
        self.preview_bypass = false;
        self.render_revision += 1;
        self.dirty.add(Rect::from_size(spec.width, spec.height));
        self.push_history_entry(HistoryEntry::new("Nouveau document", "add_box_outlined"));
        self.record_recent(RecentDocument::new(
            spec.name,
            format!("{} × {} px", spec.width, spec.height),
            "à l'instant",
            4,
        ));
    }

    /// Redimensionne le canevas du document courant.
    ///
    /// Les calques ne sont ni mis à l'échelle ni déplacés : leur contenu reste
    /// ancré en haut à gauche. Un canevas agrandi révèle l'espace autour du
    /// contenu existant, un canevas réduit masque simplement le débordement
    /// (réversible par annulation/agrandissement).
    fn resize_canvas(&mut self, width: u32, height: u32) -> Result<(), SessionError> {
        if self.document.is_none() {
            return Err(CoreError::NoDocument.into());
        }
        if width == 0 || height == 0 || width > 30_000 || height > 30_000 {
            return Err(SessionError::new(
                "invalid_canvas_size",
                "Les dimensions du canevas doivent être comprises entre 1 et 30000 pixels.",
            ));
        }
        let old_subtitle = format!("{} × {} px", self.source_width, self.source_height);
        let new_subtitle = format!("{width} × {height} px");
        if self.crop.is_none() && self.source_width == width && self.source_height == height {
            return Ok(());
        }
        for layer in &mut self.layers {
            if layer.kind == LayerKind::Raster
                && layer.subtitle.as_deref() == Some(old_subtitle.as_str())
            {
                layer.subtitle = Some(new_subtitle.clone());
            }
        }
        // Le recadrage non destructif s'applique à l'ancien espace source :
        // le redimensionnement de canevas repart d'un espace source neuf.
        self.crop = None;
        self.selection = None;
        self.source_width = width;
        self.source_height = height;
        self.active_stroke = None;
        self.active_fill = None;
        self.active_color_selection = None;
        self.active_transform = None;
        self.active_text_frame_resize = None;
        self.active_node_edit = None;
        self.active_warp = None;
        self.retouch_clone_deltas.clear();
        self.sync_document_size();
        self.push_history(
            format!("Redimensionner le canvas — {width} × {height}"),
            "crop",
        );
        Ok(())
    }

    /// Enregistre un projet en tête des récents (dédoublonné, limité à 20).
    fn record_recent(&mut self, recent: RecentDocument) {
        self.recents.retain(|item| item.name != recent.name);
        if !recent.temporary {
            self.recent_archives.remove(&recent.name);
        }
        self.recents.insert(0, recent);
        self.recents.truncate(20);
        let names: std::collections::BTreeSet<String> =
            self.recents.iter().map(|item| item.name.clone()).collect();
        self.recent_archives.retain(|name, _| names.contains(name));
    }

    /// Archive d'un projet récent : l'état courant s'il est ouvert, sinon le
    /// cache des archives réelles.
    pub(crate) fn recent_archive(&mut self, name: &str) -> Option<SessionArchive> {
        if self
            .document
            .as_ref()
            .is_some_and(|document| document.name == name)
        {
            return Some(self.to_archive());
        }
        self.recent_archives.get(name).cloned()
    }

    /// Liste ordonnée des projets récents avec leur archive (pour la
    /// persistance disque et les miniatures).
    pub(crate) fn recent_entries(&mut self) -> Vec<RecentEntry> {
        let current_name = self.document.as_ref().map(|document| document.name.clone());
        let current_temporary = self.document_location.is_none();
        let recents: Vec<RecentDocument> = self.recents.iter().take(20).cloned().collect();
        recents
            .into_iter()
            .map(|recent| {
                let archive = if current_name.as_deref() == Some(recent.name.as_str()) {
                    current_temporary.then(|| self.to_archive())
                } else if recent.temporary {
                    self.recent_archives.get(&recent.name).cloned()
                } else {
                    None
                };
                (recent, archive)
            })
            .collect()
    }

    /// Mémorise l'état courant dans le cache des récents s'il s'agit d'un
    /// projet temporaire réel (déjà suivi) ou d'un document modifié. Les
    /// projets enregistrés ne sont pas recopiés : seul leur emplacement est
    /// conservé.
    fn remember_current_recent_archive(&mut self) {
        if self.document_location.is_some() {
            return;
        }
        let Some(document) = self.document.as_ref() else {
            return;
        };
        let name = document.name.clone();
        if !self.recent_archives.contains_key(&name) && !document.dirty {
            return;
        }
        let archive = self.to_archive();
        self.recent_archives.insert(name, archive);
    }

    /// Associe l'archive de l'état courant à un récent temporaire réel.
    fn track_current_recent_archive(&mut self, name: &str) {
        if self.document.is_some() && self.document_location.is_none() {
            let archive = self.to_archive();
            self.recent_archives.insert(name.to_string(), archive);
        }
    }

    fn open_recent(&mut self, recent: RecentDocument) {
        self.remember_current_recent_archive();
        if let Some(archive) = self.recent_archives.get(&recent.name).cloned() {
            self.apply_archive(archive);
            self.document_location = recent.location.clone();
            return;
        }
        let (width, height) = recent.dimensions();
        self.document_location = recent.location.clone();
        self.document = Some(Document {
            name: recent.name.clone(),
            width,
            height,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            icc_profile: None,
            dirty: false,
            seed: recent.seed,
        });

        let first = self.next_layer_id();
        let second = self.next_layer_id();
        let subtitle = format!("{width} × {height} px");
        self.layers = vec![
            Layer::new(first.clone(), "Calque 1", LayerKind::Raster)
                .with_subtitle(subtitle.clone()),
            Layer::new(second.clone(), "Arrière-plan", LayerKind::Raster).with_subtitle(subtitle),
        ];
        self.selected_layer = Some(first);
        self.content = ContentMap::new();
        self.content_version += 1;
        self.demo_generated.clear();
        // Un récent de démonstration recharge son illustration : générée à la
        // demande sur le calque d'arrière-plan, avec la graine du document.
        self.demo_enabled = false;
        self.history.clear();
        self.source_width = width;
        self.source_height = height;
        self.selection = None;
        self.crop = None;
        self.active_tool = "hand".to_string();
        self.active_stroke = None;
        self.active_fill = None;
        self.active_color_selection = None;
        self.active_transform = None;
        self.active_text_frame_resize = None;
        self.active_node_edit = None;
        self.active_warp = None;
        self.retouch_clone_deltas.clear();
        self.preview_bypass = false;
        self.render_revision += 1;
        self.dirty.add(Rect::from_size(width, height));
        self.push_history_entry(HistoryEntry::new(
            format!("Ouverture — {}", recent.name),
            "folder_open",
        ));
    }

    fn close_document(&mut self) {
        self.document = None;
        self.document_location = None;
        self.layers.clear();
        self.applied.clear();
        self.controls.clear();
        self.content = ContentMap::new();
        self.content_version += 1;
        self.demo_generated.clear();
        self.demo_enabled = false;
        self.selected_layer = None;
        self.history.clear();
        self.source_width = 0;
        self.source_height = 0;
        self.selection = None;
        self.crop = None;
        self.active_stroke = None;
        self.active_fill = None;
        self.active_color_selection = None;
        self.active_transform = None;
        self.active_text_frame_resize = None;
        self.active_node_edit = None;
        self.active_warp = None;
        self.retouch_clone_deltas.clear();
        self.preview_bypass = false;
        self.render_revision += 1;
        self.dirty.clear();
    }

    fn add_vector_layer(
        &mut self,
        mut data: VectorData,
        name: Option<String>,
    ) -> Result<(), SessionError> {
        data.normalize_geometry();
        Self::check_vector_data(&data)?;
        let default_name = match data.shape.map(|shape| shape.kind) {
            Some(ShapeKind::Rectangle) => "Rectangle",
            Some(ShapeKind::RoundedRectangle) => "Rectangle arrondi",
            Some(ShapeKind::Ellipse) => "Ellipse",
            Some(ShapeKind::Line) => "Ligne",
            Some(ShapeKind::Triangle) => "Triangle",
            Some(ShapeKind::Diamond) => "Losange",
            Some(ShapeKind::Pentagon) => "Pentagone",
            Some(ShapeKind::Star) => "Étoile",
            Some(ShapeKind::Arrow) => "Flèche",
            Some(ShapeKind::Heart) => "Cœur",
            None => "Tracé",
        };
        let layer_name = name.unwrap_or_else(|| default_name.to_string());
        let id = self.next_layer_id();
        let layer = Layer::new(id.clone(), layer_name.clone(), LayerKind::Vector)
            .with_subtitle("Vecteur")
            .with_vector(data);
        // Les nouveaux calques arrivent toujours au premier plan (haut de pile).
        self.layers.insert(0, layer);
        self.selected_layer = Some(id.clone());
        let region = self.layer_region_or_full(&id);
        self.push_history_region(format!("Forme — {layer_name}"), "category_outlined", region);
        Ok(())
    }

    fn add_vector_group(
        &mut self,
        name: String,
        layers: Vec<(String, VectorData)>,
    ) -> Result<(), SessionError> {
        if layers.is_empty() {
            return Ok(());
        }
        for (_, data) in &layers {
            let mut normalized = data.clone();
            normalized.normalize_geometry();
            Self::check_vector_data(&normalized)?;
        }
        let group_id = self.next_layer_id();
        let mut inserted = Vec::with_capacity(layers.len() + 1);
        inserted.push(Layer::new(group_id.clone(), name.clone(), LayerKind::Group));
        let mut name_counts: BTreeMap<String, usize> = BTreeMap::new();
        for (suggested_name, mut data) in layers.into_iter().rev() {
            data.normalize_geometry();
            let base = suggested_name.trim();
            let base = if base.is_empty() { "Tracé" } else { base };
            let count = name_counts.entry(base.to_string()).or_insert(0);
            *count += 1;
            let child_name = if *count == 1 {
                base.to_string()
            } else {
                format!("{base} {count}")
            };
            let child_id = self.next_layer_id();
            inserted.push(
                Layer::new(child_id, child_name, LayerKind::Vector)
                    .with_subtitle("Vecteur")
                    .with_vector(data)
                    .with_depth(1),
            );
        }
        let selected = inserted.get(1).map(|layer| layer.id.clone());
        self.layers.splice(0..0, inserted);
        self.selected_layer = selected.or(Some(group_id.clone()));
        let region = self.layer_region_or_full(&group_id);
        self.push_history_region(format!("Importer — {name}"), "file_upload_outlined", region);
        Ok(())
    }

    /// Applique une modification de style de l'outil Forme ou Plume au calque
    /// vecteur actif (forme ou tracé) : couleur de remplissage, couleur et
    /// épaisseur de contour s'appliquent à tous ses tracés.
    fn apply_shape_tool_style_to_selected_vector(
        &mut self,
        owner_id: &str,
        control_id: &str,
        value: f64,
    ) -> bool {
        let Some(id) = self
            .effective_selected_layer()
            .filter(|layer| layer.kind == LayerKind::Vector && layer.vector.is_some())
            .map(|layer| layer.id.clone())
        else {
            return false;
        };
        let Some(mut data) = self
            .layers
            .iter()
            .find(|layer| layer.id == id)
            .and_then(|layer| layer.vector.clone())
        else {
            return false;
        };
        let shape_default_color = 0xFFF2_E6D8u32 as f64;
        let changed = match control_id {
            "fill" => {
                let fill = Some(Fill::Solid(argb_to_rgba(value)));
                if data.fill == fill {
                    false
                } else {
                    data.fill = fill;
                    true
                }
            }
            "stroke" => {
                let color = argb_to_rgba(value);
                if let Some(stroke) = data.stroke.as_mut() {
                    if stroke.color == color && stroke.gradient.is_none() {
                        false
                    } else {
                        stroke.color = color;
                        stroke.gradient = None;
                        true
                    }
                } else {
                    let width = self.controls.number(owner_id, "strokeWidth").unwrap_or(0.0);
                    if width.is_finite() && width > 0.0 {
                        data.stroke = Some(PathStroke {
                            color,
                            width: width as f32,
                            cap: LineCap::Round,
                            join: LineJoin::Round,
                            dash: Vec::new(),

                            gradient: None,

                            opacity: 1.0,
                        });
                        true
                    } else {
                        false
                    }
                }
            }
            "strokeWidth" => {
                let width = if value.is_finite() {
                    value.max(0.0) as f32
                } else {
                    0.0
                };
                if width <= 0.0 {
                    if data.stroke.is_some() {
                        data.stroke = None;
                        true
                    } else {
                        false
                    }
                } else if let Some(stroke) = data.stroke.as_mut() {
                    if (stroke.width - width).abs() <= f32::EPSILON {
                        false
                    } else {
                        stroke.width = width;
                        true
                    }
                } else {
                    let color = argb_to_rgba(
                        self.controls
                            .number(owner_id, "stroke")
                            .unwrap_or(shape_default_color),
                    );
                    data.stroke = Some(PathStroke {
                        color,
                        width,
                        cap: LineCap::Round,
                        join: LineJoin::Round,
                        dash: Vec::new(),

                        gradient: None,

                        opacity: 1.0,
                    });
                    true
                }
            }
            "cornerRadius" => {
                let Some(mut shape) = data.shape else {
                    return false;
                };
                let radius = if value.is_finite() {
                    value.max(0.0) as f32
                } else {
                    0.0
                };
                if (shape.corner_radius - radius).abs() <= f32::EPSILON {
                    false
                } else {
                    shape.corner_radius = radius;
                    data.path = shape.to_path();
                    data.shape = Some(shape);
                    true
                }
            }
            _ => false,
        };
        if changed {
            let _ = self.update_vector_layer(&id, data);
        }
        changed
    }

    fn update_vector_layer(&mut self, id: &str, mut data: VectorData) -> Result<(), SessionError> {
        let Some(index) = self.layer_index(id) else {
            return Ok(());
        };
        if self.layers[index].kind != LayerKind::Vector {
            return Ok(());
        }
        data.normalize_geometry();
        Self::check_vector_data(&data)?;
        let subtitle = if data.shape.is_some() {
            format!("Forme · {} tracé(s)", data.path.subpaths.len())
        } else {
            format!("Tracé · {} sous-tracé(s)", data.path.subpaths.len())
        };
        let old_bounds = self.layer_world_bounds(id);
        let name = {
            let layer = &mut self.layers[index];
            layer.vector = Some(data);
            layer.subtitle = Some(subtitle);
            layer.name.clone()
        };
        let region = self.layer_change_region(id, old_bounds);
        self.push_history_region(format!("Modifier le tracé — {name}"), "timeline", region);
        Ok(())
    }

    fn vector_error(code: &str, message: impl Into<String>) -> SessionError {
        SessionError::new(code, message)
    }

    fn check_vector_data(data: &VectorData) -> Result<(), SessionError> {
        if data.is_valid() {
            Ok(())
        } else {
            Err(Self::vector_error(
                "invalid_vector_data",
                "Données vectorielles invalides (coordonnées ou style non finis).",
            ))
        }
    }

    fn validate_archive_vectors(archive: &SessionArchive) -> Result<(), SessionError> {
        for layer in &archive.layers {
            if let Some(data) = layer.vector.as_ref() {
                Self::check_vector_data(data)?;
            }
            if let Some(mask) = layer.vector_mask.as_ref() {
                Self::check_vector_data(mask)?;
            }
        }
        Ok(())
    }

    fn fill_in_local(fill: Fill, inverse: Affine) -> Fill {
        match fill {
            Fill::Solid(color) => Fill::Solid(color),
            Fill::LinearGradient { start, end, stops } => {
                let (sx, sy) = inverse.apply(start.x, start.y);
                let (ex, ey) = inverse.apply(end.x, end.y);
                Fill::LinearGradient {
                    start: Vec2::new(sx, sy),
                    end: Vec2::new(ex, ey),
                    stops,
                }
            }
            Fill::RadialGradient {
                center,
                radius,
                stops,
            } => {
                let (cx, cy) = inverse.apply(center.x, center.y);
                let sx = (inverse.a * inverse.a + inverse.b * inverse.b).sqrt();
                let sy = (inverse.c * inverse.c + inverse.d * inverse.d).sqrt();
                let factor = if sx.is_finite() && sy.is_finite() && sx > 0.0 && sy > 0.0 {
                    (sx + sy) * 0.5
                } else {
                    1.0
                };
                Fill::RadialGradient {
                    center: Vec2::new(cx, cy),
                    radius: radius * factor,
                    stops,
                }
            }
        }
    }

    fn validate_vector_layer(&self, id: &str) -> Result<usize, SessionError> {
        let Some(index) = self.layer_index(id) else {
            return Err(Self::vector_error(
                "layer_not_found",
                format!("Calque introuvable : {id}"),
            ));
        };
        if self.layers[index].kind != LayerKind::Vector {
            return Err(Self::vector_error(
                "not_vector_layer",
                format!(
                    "Le calque « {} » n'est pas un calque vectoriel.",
                    self.layers[index].name
                ),
            ));
        }
        if self.layers[index].vector.is_none() {
            return Err(Self::vector_error(
                "missing_vector_data",
                format!(
                    "Le calque vectoriel « {} » ne contient aucune donnée vectorielle.",
                    self.layers[index].name
                ),
            ));
        }
        Ok(index)
    }

    fn update_vector_subtitle(&mut self, index: usize) {
        let Some(data) = self.layers[index].vector.as_ref() else {
            return;
        };
        let subtitle = if data.shape.is_some() {
            format!("Forme · {} tracé(s)", data.path.subpaths.len())
        } else {
            format!("Tracé · {} sous-tracé(s)", data.path.subpaths.len())
        };
        self.layers[index].subtitle = Some(subtitle);
    }

    fn vector_data_for_node_edit(data: &mut VectorData) {
        if data.shape.is_some() {
            data.path = data.resolved_path();
            data.shape = None;
        }
    }

    fn apply_node_drag(
        data: &mut VectorData,
        subpath: usize,
        node_index: usize,
        part: NodePart,
        x: f32,
        y: f32,
    ) -> Result<bool, SessionError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(Self::vector_error(
                "invalid_node_position",
                "Position de nœud non finie.",
            ));
        }
        Self::vector_data_for_node_edit(data);
        let Some(sub) = data.path.subpaths.get_mut(subpath) else {
            return Err(Self::vector_error(
                "invalid_node_index",
                format!("Sous-tracé introuvable : {subpath}"),
            ));
        };
        let Some(node) = sub.nodes.get_mut(node_index) else {
            return Err(Self::vector_error(
                "invalid_node_index",
                format!("Nœud introuvable : {node_index}"),
            ));
        };
        match part {
            NodePart::Anchor => {
                if node.point.x == x && node.point.y == y {
                    return Ok(false);
                }
                node.point = Vec2::new(x, y);
                Ok(true)
            }
            NodePart::InHandle | NodePart::OutHandle => {
                let delta = Vec2::new(x - node.point.x, y - node.point.y);
                if !delta.is_finite() {
                    return Err(Self::vector_error(
                        "invalid_node_position",
                        "Poignée non finie.",
                    ));
                }
                if part == NodePart::InHandle {
                    node.in_handle = Some(delta);
                    if node.smooth {
                        node.out_handle = Some(delta.scale(-1.0));
                    }
                } else {
                    node.out_handle = Some(delta);
                    if node.smooth {
                        node.in_handle = Some(delta.scale(-1.0));
                    }
                }
                Ok(true)
            }
        }
    }

    fn begin_node_edit(&mut self, layer_id: &str) -> Result<(), SessionError> {
        let index = self.validate_vector_layer(layer_id)?;
        if self
            .active_node_edit
            .as_ref()
            .is_some_and(|active| active.layer_id == layer_id)
        {
            return Ok(());
        }
        if self.active_node_edit.is_some() {
            self.cancel_node_edit();
        }
        let data = self.layers[index].vector.clone().expect("validé");
        let name = self.layers[index].name.clone();
        self.active_node_edit = Some(ActiveNodeEdit {
            layer_id: layer_id.to_string(),
            base_vector: data,
            history_started: false,
            history_pending: false,
            gesture_id: None,
            label: format!("Modifier le tracé — {name}"),
            icon: "timeline".to_string(),
        });
        Ok(())
    }

    fn update_node_drag(
        &mut self,
        layer_id: &str,
        subpath: usize,
        node: usize,
        part: NodePart,
        x: f32,
        y: f32,
    ) -> Result<(), SessionError> {
        if self
            .active_node_edit
            .as_ref()
            .is_none_or(|active| active.layer_id != layer_id)
        {
            self.begin_node_edit(layer_id)?;
        }
        let index = self.validate_vector_layer(layer_id)?;
        let old_bounds = self.layer_world_bounds(layer_id);
        let changed = {
            let data = self.layers[index].vector.as_mut().expect("validé");
            Self::apply_node_drag(data, subpath, node, part, x, y)?
        };
        if !changed {
            return Ok(());
        }
        self.update_vector_subtitle(index);
        let new_bounds = self.layer_world_bounds(layer_id);
        let region = old_bounds.union(&new_bounds);
        let region = if region.is_empty() {
            self.full_source_bounds()
        } else {
            region
        };
        self.touch_region(region);
        let (started, pending, label, icon) = {
            let active = self.active_node_edit.as_ref().expect("geste ouvert");
            (
                active.history_started,
                active.history_pending,
                active.label.clone(),
                active.icon.clone(),
            )
        };
        if !started {
            let state = self.history_state();
            let delta = self.delta_bytes(&state);
            self.gesture_seq += 1;
            let gid = self.gesture_seq;
            self.history
                .begin_gesture(gid, HistoryEntry::new(label, icon), state, delta);
            if let Some(active) = self.active_node_edit.as_mut() {
                active.history_started = true;
                active.history_pending = false;
                active.gesture_id = Some(gid);
            }
        } else if pending {
            // déjà en attente, rien de plus à faire avant le flush
        } else if let Some(active) = self.active_node_edit.as_mut() {
            active.history_pending = true;
        }
        Ok(())
    }

    fn end_node_edit(&mut self) {
        self.flush_node_edit_history();
        if let Some(active) = self.active_node_edit.take() {
            if active.history_started {
                self.history.end_gesture();
            }
        }
    }

    fn cancel_node_edit(&mut self) {
        let Some(active) = self.active_node_edit.take() else {
            return;
        };
        let old_bounds = self.layer_world_bounds(&active.layer_id);
        let restored_by_history = if active.history_started {
            active
                .gesture_id
                .is_some_and(|gid| self.history.cancel_gesture(gid))
        } else {
            false
        };
        if restored_by_history {
            if let Some(state) = self.history.current().cloned() {
                self.restore_state(state);
            }
        } else if let Some(index) = self.layer_index(&active.layer_id) {
            self.layers[index].vector = Some(active.base_vector);
            self.update_vector_subtitle(index);
        }
        let new_bounds = self.layer_world_bounds(&active.layer_id);
        let region = old_bounds.union(&new_bounds);
        let region = if region.is_empty() {
            self.full_source_bounds()
        } else {
            region
        };
        self.touch_region(region);
    }

    fn delete_node(
        &mut self,
        layer_id: &str,
        subpath: usize,
        node: usize,
    ) -> Result<(), SessionError> {
        let index = self.validate_vector_layer(layer_id)?;
        let old_bounds = self.layer_world_bounds(layer_id);
        let changed = {
            let data = self.layers[index].vector.as_mut().expect("validé");
            Self::vector_data_for_node_edit(data);
            data.path.remove_node(subpath, node)
        };
        if !changed {
            return Ok(());
        }
        self.update_vector_subtitle(index);
        let region = self.node_change_region(layer_id, old_bounds);
        let name = self.layers[index].name.clone();
        self.push_history_region(format!("Modifier le tracé — {name}"), "timeline", region);
        Ok(())
    }

    fn insert_node(
        &mut self,
        layer_id: &str,
        subpath: usize,
        node: usize,
    ) -> Result<(), SessionError> {
        let index = self.validate_vector_layer(layer_id)?;
        let old_bounds = self.layer_world_bounds(layer_id);
        let changed = {
            let data = self.layers[index].vector.as_mut().expect("validé");
            Self::vector_data_for_node_edit(data);
            let Some(sp) = data.path.subpaths.get(subpath) else {
                return Err(Self::vector_error(
                    "invalid_node_index",
                    format!("Sous-tracé introuvable : {subpath}"),
                ));
            };
            let nodes = &sp.nodes;
            if node >= nodes.len() {
                return Err(Self::vector_error(
                    "invalid_node_index",
                    format!("Nœud introuvable : {node}"),
                ));
            }
            let next = if node + 1 < nodes.len() {
                node + 1
            } else if sp.closed {
                0
            } else {
                return Err(Self::vector_error(
                    "invalid_node_index",
                    "Segment final d'un tracé ouvert.",
                ));
            };
            let mid = crate::geometry::evaluate_node_segment(&nodes[node], &nodes[next]);
            let insert_at = node + 1;
            data.path.insert_node(subpath, insert_at, mid)
        };
        if !changed {
            return Err(Self::vector_error(
                "invalid_node_index",
                "Impossible d'insérer le nœud.",
            ));
        }
        self.update_vector_subtitle(index);
        let region = self.node_change_region(layer_id, old_bounds);
        let name = self.layers[index].name.clone();
        self.push_history_region(format!("Modifier le tracé — {name}"), "timeline", region);
        Ok(())
    }

    fn set_node_smooth(
        &mut self,
        layer_id: &str,
        subpath: usize,
        node: usize,
    ) -> Result<(), SessionError> {
        let index = self.validate_vector_layer(layer_id)?;
        let old_bounds = self.layer_world_bounds(layer_id);
        let changed = {
            let data = self.layers[index].vector.as_mut().expect("validé");
            Self::vector_data_for_node_edit(data);
            data.path.toggle_smooth(subpath, node)
        };
        if !changed {
            return Err(Self::vector_error(
                "invalid_node_index",
                "Nœud introuvable.",
            ));
        }
        self.update_vector_subtitle(index);
        let region = self.node_change_region(layer_id, old_bounds);
        let name = self.layers[index].name.clone();
        self.push_history_region(format!("Modifier le tracé — {name}"), "timeline", region);
        Ok(())
    }

    fn set_node_position(
        &mut self,
        layer_id: &str,
        subpath: usize,
        node: usize,
        x: f32,
        y: f32,
    ) -> Result<(), SessionError> {
        let index = self.validate_vector_layer(layer_id)?;
        if !x.is_finite() || !y.is_finite() {
            return Err(Self::vector_error(
                "invalid_node_position",
                "Position de nœud non finie.",
            ));
        }
        let target = Vec2::new(x, y);
        let old_bounds = self.layer_world_bounds(layer_id);
        let changed = {
            let data = self.layers[index].vector.as_mut().expect("validé");
            let resolved = data.resolved_path();
            let Some(sp) = resolved.subpaths.get(subpath) else {
                return Err(Self::vector_error(
                    "invalid_node_index",
                    format!("Sous-tracé introuvable : {subpath}"),
                ));
            };
            let Some(existing) = sp.nodes.get(node) else {
                return Err(Self::vector_error(
                    "invalid_node_index",
                    format!("Nœud introuvable : {node}"),
                ));
            };
            if existing.point == target {
                false
            } else {
                Self::vector_data_for_node_edit(data);
                data.path.set_node_position(subpath, node, target)
            }
        };
        if !changed {
            return Ok(());
        }
        self.update_vector_subtitle(index);
        let region = self.node_change_region(layer_id, old_bounds);
        let name = self.layers[index].name.clone();
        self.push_history_region(format!("Déplacer le nœud — {name}"), "open_with", region);
        Ok(())
    }

    fn round_node_corner(
        &mut self,
        layer_id: &str,
        subpath: usize,
        node: usize,
        radius: f32,
    ) -> Result<(), SessionError> {
        let index = self.validate_vector_layer(layer_id)?;
        let old_bounds = self.layer_world_bounds(layer_id);
        let changed = {
            let data = self.layers[index].vector.as_mut().expect("validé");
            Self::vector_data_for_node_edit(data);
            data.path.set_corner_radius(subpath, node, radius)
        };
        if !changed {
            return Err(Self::vector_error(
                "invalid_corner",
                "Le nœud sélectionné ne peut pas être arrondi.",
            ));
        }
        self.update_vector_subtitle(index);
        let region = self.node_change_region(layer_id, old_bounds);
        let name = self.layers[index].name.clone();
        self.push_history_region(
            format!("Arrondir le coin — {name}"),
            "rounded_corner",
            region,
        );
        Ok(())
    }

    fn node_change_region(&self, layer_id: &str, old_bounds: Rect) -> Rect {
        let new_bounds = self.layer_world_bounds(layer_id);
        let region = old_bounds.union(&new_bounds);
        if region.is_empty() {
            self.full_source_bounds()
        } else {
            region
        }
    }

    fn append_shape_to_vector_layer(
        &mut self,
        layer_id: &str,
        shape: ShapeGeometry,
        fill: Option<Fill>,
        stroke: Option<PathStroke>,
    ) -> Result<(), SessionError> {
        let Some(index) = self.layer_index(layer_id) else {
            return Err(Self::vector_error(
                "layer_not_found",
                format!("Calque introuvable : {layer_id}"),
            ));
        };
        if self.layers[index].kind != LayerKind::Vector {
            return Err(Self::vector_error(
                "not_vector_layer",
                format!(
                    "Le calque « {} » n'est pas un calque vectoriel.",
                    self.layers[index].name
                ),
            ));
        }
        let frame = layer_frame_in(&self.layers, layer_id).ok_or_else(|| {
            Self::vector_error(
                "layer_not_found",
                format!("Calque introuvable : {layer_id}"),
            )
        })?;
        let inverse = frame.from_document().ok_or_else(|| {
            Self::vector_error(
                "non_invertible_transform",
                format!("Transformation du calque « {layer_id} » non inversible."),
            )
        })?;
        if !shape.is_valid() {
            return Err(Self::vector_error(
                "invalid_vector_data",
                "Forme vectorielle invalide.",
            ));
        }
        let local_shape = shape.to_path().transformed(inverse);
        let old_bounds = self.layer_world_bounds(layer_id);
        let mut data = self.layers[index].vector.clone().unwrap_or_default();
        let mut base = data.resolved_path();
        base.subpaths.extend(local_shape.subpaths);
        data.shape = None;
        data.path = base;
        if let Some(fill) = fill {
            data.fill = Some(Self::fill_in_local(fill, inverse));
        }
        data.stroke = stroke.map(|mut stroke| {
            if let Some(gradient) = stroke.gradient.take() {
                stroke.gradient = Some(Self::fill_in_local(gradient, inverse));
            }
            stroke
        });
        Self::check_vector_data(&data)?;
        self.layers[index].vector = Some(data);
        self.update_vector_subtitle(index);
        let region = self.node_change_region(layer_id, old_bounds);
        let name = self.layers[index].name.clone();
        self.push_history_region(format!("Modifier le tracé — {name}"), "timeline", region);
        Ok(())
    }

    fn set_vector_fill(&mut self, layer_id: &str, fill: Option<Fill>) -> Result<(), SessionError> {
        let index = self.validate_vector_layer(layer_id)?;
        let old_bounds = self.layer_world_bounds(layer_id);
        let mut data = self.layers[index].vector.clone().expect("validé");
        if data.fill == fill {
            return Ok(());
        }
        data.fill = fill;
        Self::check_vector_data(&data)?;
        self.layers[index].vector = Some(data);
        let region = self.node_change_region(layer_id, old_bounds);
        let name = self.layers[index].name.clone();
        self.push_history_region(format!("Modifier le tracé — {name}"), "timeline", region);
        Ok(())
    }

    fn set_vector_stroke(
        &mut self,
        layer_id: &str,
        stroke: Option<PathStroke>,
    ) -> Result<(), SessionError> {
        let index = self.validate_vector_layer(layer_id)?;
        let old_bounds = self.layer_world_bounds(layer_id);
        let mut data = self.layers[index].vector.clone().expect("validé");
        if data.stroke == stroke {
            return Ok(());
        }
        data.stroke = stroke;
        Self::check_vector_data(&data)?;
        self.layers[index].vector = Some(data);
        let region = self.node_change_region(layer_id, old_bounds);
        let name = self.layers[index].name.clone();
        self.push_history_region(format!("Modifier le tracé — {name}"), "timeline", region);
        Ok(())
    }

    fn merge_vector_paths(&mut self, id: &str) -> Result<(), SessionError> {
        let index = self.validate_vector_layer(id)?;
        let data = self.layers[index].vector.as_ref().expect("validé");
        let source = data.resolved_path();
        let result = self
            .geometry
            .0
            .merge_subpaths(&source, data.fill_rule, BooleanOp::Union)?;
        let old_bounds = self.layer_world_bounds(id);
        let mut updated = self.layers[index].vector.clone().expect("validé");
        updated.shape = None;
        updated.path = result;
        updated.fill_rule = FillRule::NonZero;
        let name = self.layers[index].name.clone();
        self.layers[index].vector = Some(updated);
        self.update_vector_subtitle(index);
        let new_bounds = self.layer_world_bounds(id);
        let region = old_bounds.union(&new_bounds);
        let region = if region.is_empty() {
            self.full_source_bounds()
        } else {
            region
        };
        self.push_history_region(
            format!("Fusionner les tracés — {name}"),
            "merge_type",
            region,
        );
        Ok(())
    }

    fn boolean_vector_layers(
        &mut self,
        base_id: &str,
        other_id: &str,
        operation: &str,
    ) -> Result<(), SessionError> {
        let op = BooleanOp::parse(operation).ok_or_else(|| {
            Self::vector_error(
                "invalid_operation",
                format!("Opération booléenne inconnue : {operation}"),
            )
        })?;
        if base_id == other_id {
            return Ok(());
        }
        let base_index = self.layer_index(base_id).ok_or_else(|| {
            Self::vector_error("layer_not_found", format!("Calque introuvable : {base_id}"))
        })?;
        let other_index = self.layer_index(other_id).ok_or_else(|| {
            Self::vector_error(
                "layer_not_found",
                format!("Calque introuvable : {other_id}"),
            )
        })?;
        let base_kind = self.layers[base_index].kind;
        let other_kind = self.layers[other_index].kind;
        if !matches!(base_kind, LayerKind::Vector | LayerKind::Raster)
            || !matches!(other_kind, LayerKind::Vector | LayerKind::Raster)
        {
            return Err(Self::vector_error(
                "not_boolean_layer",
                "Les opérations booléennes nécessitent des calques vectoriels ou pixel.",
            ));
        }
        if base_kind == LayerKind::Vector && self.layers[base_index].vector.is_none() {
            return Err(Self::vector_error(
                "missing_vector_data",
                format!(
                    "Le calque vectoriel « {} » ne contient aucune donnée vectorielle.",
                    self.layers[base_index].name
                ),
            ));
        }
        if other_kind == LayerKind::Vector && self.layers[other_index].vector.is_none() {
            return Err(Self::vector_error(
                "missing_vector_data",
                format!(
                    "Le calque vectoriel « {} » ne contient aucune donnée vectorielle.",
                    self.layers[other_index].name
                ),
            ));
        }
        let base_frame = layer_frame_in(&self.layers, base_id).ok_or_else(|| {
            Self::vector_error("layer_not_found", format!("Calque introuvable : {base_id}"))
        })?;
        let other_frame = layer_frame_in(&self.layers, other_id).ok_or_else(|| {
            Self::vector_error(
                "layer_not_found",
                format!("Calque introuvable : {other_id}"),
            )
        })?;
        let base_from_doc = base_frame.from_document().ok_or_else(|| {
            Self::vector_error(
                "non_invertible_transform",
                format!("Transformation du calque « {base_id} » non inversible."),
            )
        })?;
        if other_frame.from_document().is_none() {
            return Err(Self::vector_error(
                "non_invertible_transform",
                format!("Transformation du calque « {other_id} » non inversible."),
            ));
        }
        let base_name = self.layers[base_index].name.clone();
        let old_bounds = self
            .layer_world_bounds(base_id)
            .union(&self.layer_world_bounds(other_id));

        if base_kind == LayerKind::Vector && other_kind == LayerKind::Vector {
            let base_data = self.layers[base_index]
                .vector
                .clone()
                .expect("validé ci-dessus");
            let other_data = self.layers[other_index]
                .vector
                .clone()
                .expect("validé ci-dessus");
            let subject = base_frame.path_to_document(base_data.effective_path().as_ref());
            let clip = other_frame.path_to_document(other_data.effective_path().as_ref());
            let result_document = self.geometry.0.boolean_paths(
                &subject,
                base_data.fill_rule,
                &clip,
                other_data.fill_rule,
                op,
            )?;
            let Some(result) = base_frame
                .from_document()
                .map(|inverse| result_document.transformed(inverse))
            else {
                return Err(Self::vector_error(
                    "non_invertible_transform",
                    format!("Transformation du calque « {base_id} » non inversible."),
                ));
            };
            let mut updated = base_data;
            updated.shape = None;
            updated.path = result;
            updated.fill_rule = FillRule::NonZero;
            self.layers[base_index].vector = Some(updated);
            self.update_vector_subtitle(base_index);
        } else {
            let other_to_base = base_from_doc * other_frame.to_document();
            let operand = if other_kind == LayerKind::Raster {
                let source = self
                    .content
                    .tiles(other_id)
                    .map(|grid| grid.as_ref().clone())
                    .unwrap_or_else(TileGrid::new_unbounded);
                PixelResolver::transform_raster_grid(&source, other_to_base)
            } else {
                let data = self.layers[other_index]
                    .vector
                    .clone()
                    .expect("validé ci-dessus");
                let local = self.geometry.0.rasterize_vector(
                    &data,
                    self.source_width,
                    self.source_height,
                )?;
                PixelResolver::transform_raster_grid(&local, other_to_base)
            };
            match base_kind {
                LayerKind::Raster => {
                    let base_grid = self
                        .content
                        .tiles(base_id)
                        .map(|grid| grid.as_ref().clone())
                        .unwrap_or_else(|| TileGrid::new(self.source_width, self.source_height))
                        .into_unbounded();
                    let result = PixelResolver::combine_boolean_grids(&base_grid, &operand, op);
                    self.content
                        .set_raster(base_id.to_string(), Arc::new(result));
                }
                LayerKind::Vector if op == BooleanOp::Subtract => {
                    let data = self.layers[base_index]
                        .vector
                        .clone()
                        .expect("validé ci-dessus");
                    let silhouette = VectorPath {
                        subpaths: PixelResolver::alpha_outline(&operand)
                            .into_iter()
                            .filter(|contour| contour.len() >= 3)
                            .map(|contour| Subpath {
                                nodes: contour.into_iter().map(PathNode::corner).collect(),
                                closed: true,
                            })
                            .collect(),
                    };
                    let base_path = data.effective_path();
                    let result = self.geometry.0.boolean_paths(
                        &base_path,
                        data.fill_rule,
                        &silhouette,
                        FillRule::EvenOdd,
                        op,
                    )?;
                    let mut updated = data;
                    updated.shape = None;
                    updated.path = result;
                    updated.fill_rule = FillRule::NonZero;
                    self.layers[base_index].vector = Some(updated);
                    self.update_vector_subtitle(base_index);
                }
                LayerKind::Vector => {
                    let data = self.layers[base_index]
                        .vector
                        .clone()
                        .expect("validé ci-dessus");
                    let base_grid = self
                        .geometry
                        .0
                        .rasterize_vector(&data, self.source_width, self.source_height)?
                        .into_unbounded();
                    let result = PixelResolver::combine_boolean_grids(&base_grid, &operand, op);
                    self.content
                        .set_raster(base_id.to_string(), Arc::new(result));
                    let layer = &mut self.layers[base_index];
                    layer.kind = LayerKind::Raster;
                    layer.vector = None;
                    layer.subtitle =
                        Some(format!("{} × {} px", self.source_width, self.source_height));
                }
                _ => unreachable!("types validés ci-dessus"),
            }
        }

        self.layers.remove(other_index);
        self.content.clear_layer(other_id);
        self.selected_layer = Some(base_id.to_string());
        let label = match op {
            BooleanOp::Subtract => "Soustraction",
            BooleanOp::Intersect => "Intersection",
            BooleanOp::Exclude => "Exclusion",
            BooleanOp::Union => "Union",
        };
        let new_bounds = self.layer_world_bounds(base_id);
        let region = old_bounds.union(&new_bounds);
        let region = if region.is_empty() {
            self.full_source_bounds()
        } else {
            region
        };
        self.push_history_region(format!("{label} — {base_name}"), "join_full", region);
        Ok(())
    }

    fn text_snippet_name(content: &str) -> Option<String> {
        let snippet = content.trim().replace('\n', " ");
        if snippet.is_empty() {
            return None;
        }
        let short = if snippet.chars().count() > 22 {
            let prefix: String = snippet.chars().take(22).collect();
            format!("{prefix}…")
        } else {
            snippet
        };
        Some(format!("Texte — {short}"))
    }

    fn text_subtitle(data: &TextData) -> String {
        format!(
            "{} · {} px",
            data.font_family,
            data.font_size.round() as i64
        )
    }

    fn add_text_layer(&mut self, data: TextData) {
        let name = Self::text_snippet_name(&data.content).unwrap_or_else(|| "Texte".to_string());
        let subtitle = Self::text_subtitle(&data);
        let history_label = format!("Texte — {}", data.font_family);
        let id = self.next_layer_id();
        let layer = Layer::new(id.clone(), name, LayerKind::Text)
            .with_subtitle(subtitle)
            .with_text(data);
        self.layers.insert(0, layer);
        self.selected_layer = Some(id.clone());
        let region = self.layer_region_or_full(&id);
        self.push_history_region(history_label, "title", region);
    }

    fn update_text_layer(&mut self, id: &str, data: TextData) {
        let Some(index) = self.layer_index(id) else {
            return;
        };
        if self.layers[index].kind != LayerKind::Text {
            return;
        }
        let subtitle = Self::text_subtitle(&data);
        let new_name = Self::text_snippet_name(&data.content);
        let old_bounds = self.layer_world_bounds(id);
        let name = {
            let layer = &mut self.layers[index];
            layer.text = Some(data);
            layer.subtitle = Some(subtitle);
            if let Some(new_name) = new_name {
                layer.name = new_name;
            }
            layer.name.clone()
        };
        let region = self.layer_change_region(id, old_bounds);
        self.push_history_region(
            format!("Modifier le texte — {name}"),
            "edit_outlined",
            region,
        );
    }

    fn convert_text_to_vector(&mut self, id: &str) -> Result<(), SessionError> {
        let Some(index) = self.layer_index(id) else {
            return Err(Self::vector_error(
                "layer_not_found",
                format!("Calque introuvable : {id}"),
            ));
        };
        if self.layers[index].kind != LayerKind::Text {
            return Err(Self::vector_error(
                "not_text_layer",
                format!(
                    "Le calque « {} » n'est pas un calque texte.",
                    self.layers[index].name
                ),
            ));
        }
        let old_name = self.layers[index].name.clone();
        let old_bounds = self.layer_world_bounds(id);
        let text = self.layers[index].text.clone().unwrap_or_default();
        let target_path = text
            .path_layer_id
            .as_deref()
            .and_then(|path_id| {
                self.layers.iter().find(|layer| {
                    layer.id == path_id && layer.kind == LayerKind::Vector && layer.vector.is_some()
                })
            })
            .and_then(|layer| layer.vector.as_ref())
            .map(|vector| vector.resolved_path());
        let path = self.geometry.0.text_to_path(&text, target_path.as_ref())?;
        let new_name = if old_name.starts_with("Contour — ") {
            old_name.clone()
        } else {
            format!("Contour — {old_name}")
        };
        let vector = VectorData {
            shape: None,
            path,
            fill: Some(Fill::Solid(text.color)),
            stroke: None,
            fill_rule: FillRule::NonZero,

            fills: Vec::new(),
            strokes: Vec::new(),
        };
        {
            let layer = &mut self.layers[index];
            layer.name = new_name;
            layer.kind = LayerKind::Vector;
            layer.subtitle = Some("Contour vectoriel".to_string());
            layer.vector = Some(vector);
            layer.text = None;
        }
        self.selected_layer = Some(id.to_string());
        let region = self.layer_change_region(id, old_bounds);
        self.push_history_region(
            format!("Convertir en contour — {old_name}"),
            "gesture",
            region,
        );
        Ok(())
    }

    /// Convertit des calques non Pixel en calques Pixel (« Tramer »).
    ///
    /// Chaque calque conserve son identité, son ordre, sa transformation et
    /// ses propriétés de rendu (opacité, fusion, masque, style, effets) ; seul
    /// son contenu est aplati dans une grille pixel locale. Un groupe est
    /// rendu avec ses descendants puis ces derniers sont retirés, car leur
    /// composition vit désormais dans la grille du groupe.
    fn tramer_layers(&mut self, layer_ids: &[String]) -> Result<(), SessionError> {
        if self.document.is_none() {
            return Err(SessionError::new("no_document", "Aucun document ouvert."));
        }
        let requested: BTreeSet<String> = layer_ids.iter().cloned().collect();
        if requested.is_empty() {
            return Ok(());
        }
        let mut old_region = Rect::empty();
        for layer in &self.layers {
            if requested.contains(&layer.id) && layer.kind != LayerKind::Raster {
                old_region = old_region.union(&self.layer_world_bounds(&layer.id));
            }
        }
        let mut converted_names = Vec::new();
        let mut converted_ids = Vec::new();
        let mut cursor = 0usize;
        while cursor < self.layers.len() {
            let id = self.layers[cursor].id.clone();
            let kind = self.layers[cursor].kind;
            if requested.contains(&id) && kind != LayerKind::Raster {
                self.tramer_layer_in_place(cursor)?;
                converted_names.push(self.layers[cursor].name.clone());
                converted_ids.push(id);
            }
            cursor += 1;
        }
        if converted_ids.is_empty() {
            return Ok(());
        }
        if let Some(selected) = self.selected_layer.clone() {
            if !self.layers.iter().any(|layer| layer.id == selected) {
                self.selected_layer = Some(converted_ids[0].clone());
            }
        }
        let mut new_region = Rect::empty();
        for id in &converted_ids {
            new_region = new_region.union(&self.layer_world_bounds(id));
        }
        let region = old_region.union(&new_region);
        let region = if region.is_empty() {
            self.full_source_bounds()
        } else {
            region
        };
        let label = if converted_names.len() == 1 {
            format!("Tramer — {}", converted_names[0])
        } else {
            format!("Tramer — {} calques", converted_names.len())
        };
        self.push_history_region(label, "photo_outlined", region);
        Ok(())
    }

    fn tramer_layer_in_place(&mut self, index: usize) -> Result<(), SessionError> {
        let kind = self.layers[index].kind;
        let grid = match kind {
            LayerKind::Raster => return Ok(()),
            LayerKind::Vector => {
                let data = self.layers[index].vector.clone().unwrap_or_default();
                self.geometry
                    .0
                    .rasterize_vector(&data, self.source_width, self.source_height)?
            }
            LayerKind::Text => {
                let text = self.layers[index].text.clone().unwrap_or_default();
                let target_path = text
                    .path_layer_id
                    .as_deref()
                    .and_then(|path_id| {
                        self.layers.iter().find(|layer| {
                            layer.id == path_id
                                && layer.kind == LayerKind::Vector
                                && layer.vector.is_some()
                        })
                    })
                    .and_then(|layer| layer.vector.as_ref())
                    .map(|vector| vector.resolved_path());
                let path = self.geometry.0.text_to_path(&text, target_path.as_ref())?;
                let vector = VectorData {
                    shape: None,
                    path,
                    fill: Some(Fill::Solid(text.color)),
                    stroke: None,
                    fill_rule: FillRule::NonZero,

                    fills: Vec::new(),
                    strokes: Vec::new(),
                };
                self.geometry
                    .0
                    .rasterize_vector(&vector, self.source_width, self.source_height)?
            }
            LayerKind::Fill => {
                let vector = self.layers[index]
                    .fill_vector_data(self.source_width, self.source_height)
                    .unwrap_or_default();
                self.geometry
                    .0
                    .rasterize_vector(&vector, self.source_width, self.source_height)?
            }
            LayerKind::Group => {
                let model = self.isolated_group_model(index);
                let frame = self.geometry.0.render_model(&model)?;
                let core_frame = pixelity_core::Frame {
                    width: frame.width,
                    height: frame.height,
                    pixels: frame.pixels,
                    revision: frame.revision,
                };
                PixelResolver::grid_from_frame(&core_frame)
            }
            LayerKind::Adjustment => {
                // Un calque de réglage ne porte pas de pixels propres : sa
                // conversion produit un calque Pixel vide, sans son réglage.
                TileGrid::new(self.source_width, self.source_height)
            }
        };
        let group_id = self.layers[index].id.clone();
        if kind == LayerKind::Group {
            let depth = self.layers[index].depth;
            let mut end = index + 1;
            while end < self.layers.len() && self.layers[end].depth > depth {
                end += 1;
            }
            let removed: Vec<String> = self.layers[index + 1..end]
                .iter()
                .map(|layer| layer.id.clone())
                .collect();
            self.layers.drain(index + 1..end);
            for removed_id in removed {
                self.content.clear_layer(&removed_id);
                self.retouch_clone_deltas.remove(&removed_id);
            }
        }
        {
            let layer = &mut self.layers[index];
            layer.kind = LayerKind::Raster;
            layer.vector = None;
            layer.text = None;
            layer.adjustment_instance = None;
            layer.subtitle = Some(format!("{} × {} px", self.source_width, self.source_height));
        }
        self.content.set_raster(group_id.clone(), Arc::new(grid));
        Ok(())
    }

    /// Modèle isolé d'un groupe dans son repère local (transformation du
    /// groupe neutralisée pour être conservée sur le calque Pixel final).
    fn isolated_group_model(&self, index: usize) -> DocModel {
        let depth = self.layers[index].depth;
        let mut end = index + 1;
        while end < self.layers.len() && self.layers[end].depth > depth {
            end += 1;
        }
        let mut filtered = self.layers[index..end].to_vec();
        let group = &mut filtered[0];
        let group_id = group.id.clone();
        group.transform = Affine::IDENTITY;
        group.opacity = 1.0;
        group.blend = "Normal".to_string();
        group.visible = true;
        group.locked = false;
        group.styles = None;
        group.effects.clear();
        group.has_mask = false;
        let mut content = self.content.clone();
        content.clear_layer(&group_id);
        let profile = self
            .document
            .as_ref()
            .map(|doc| ColorProfile::parse_label(&doc.color_space).unwrap_or_default())
            .unwrap_or_default();
        DocModel::from_layers_with_render(
            self.source_width,
            self.source_height,
            self.source_width,
            self.source_height,
            Affine::IDENTITY,
            profile,
            &filtered,
            &content,
            &self.resolved_adjustments(),
            self.render_revision,
        )
        .with_effect_controls(self.controls.clone())
    }

    fn set_layer_style(&mut self, id: &str, style: Option<LayerStyle>) {
        let Some(index) = self.layer_index(id) else {
            return;
        };
        let normalized = style.filter(|style| !style.is_empty()).map(|mut style| {
            style.normalize_strokes();
            style
        });
        let name = self.layers[index].name.clone();
        let old_margin = layer_style_extent(self.layers[index].styles.as_ref());
        let old_bounds = expand_source_rect(self.layer_world_bounds(id), old_margin);
        self.layers[index].styles = normalized;
        let new_margin = layer_style_extent(self.layers[index].styles.as_ref());
        let new_bounds = expand_source_rect(self.layer_world_bounds(id), new_margin);
        let region = old_bounds.union(&new_bounds);
        let region = if region.is_empty() {
            self.full_source_bounds()
        } else {
            region
        };
        self.push_history_region(format!("Style de calque — {name}"), "auto_awesome", region);
    }

    fn add_layer(&mut self, kind: LayerKind, name: &str) {
        let id = self.next_layer_id();
        let label = format!("{name} {}", self.layers.len() + 1);
        self.layers.insert(0, Layer::new(id.clone(), label, kind));
        self.selected_layer = Some(id.clone());
        let region = self.layer_region_or_full(&id);
        self.push_history_region("Nouveau calque", "add", region);
    }

    fn add_fill_layer(
        &mut self,
        fill: Fill,
        mut vector_mask: Option<VectorData>,
        name: Option<String>,
    ) -> Result<(), SessionError> {
        if !fill.is_valid() {
            return Err(Self::vector_error(
                "invalid_fill",
                "Remplissage invalide (bornes ou arrêts non finis).",
            ));
        }
        if let Some(mask) = vector_mask.as_mut() {
            mask.normalize_geometry();
            Self::check_vector_data(mask)?;
        }
        let id = self.next_layer_id();
        let layer_name = name
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "Remplissage".to_string());
        let mut layer = Layer::new(id.clone(), layer_name.clone(), LayerKind::Fill)
            .with_subtitle("Remplissage")
            .with_fill(fill);
        layer.vector_mask = vector_mask;
        self.layers.insert(0, layer);
        self.selected_layer = Some(id.clone());
        let region = self.layer_region_or_full(&id);
        self.push_history_region(
            format!("Remplissage — {layer_name}"),
            "format_color_fill",
            region,
        );
        Ok(())
    }

    fn set_layer_fill(&mut self, layer_id: &str, fill: Option<Fill>) -> Result<(), SessionError> {
        let Some(index) = self.layer_index(layer_id) else {
            return Err(Self::vector_error(
                "layer_not_found",
                format!("Calque introuvable : {layer_id}"),
            ));
        };
        if self.layers[index].kind != LayerKind::Fill {
            return Err(Self::vector_error(
                "not_fill_layer",
                format!(
                    "Le calque « {} » n'est pas un calque de remplissage.",
                    self.layers[index].name
                ),
            ));
        }
        if fill.as_ref().is_some_and(|fill| !fill.is_valid()) {
            return Err(Self::vector_error(
                "invalid_fill",
                "Remplissage invalide (bornes ou arrêts non finis).",
            ));
        }
        if self.layers[index].fill == fill {
            return Ok(());
        }
        let old_bounds = self.layer_world_bounds(layer_id);
        self.layers[index].fill = fill;
        let region = self.node_change_region(layer_id, old_bounds);
        let name = self.layers[index].name.clone();
        self.push_history_region(format!("Remplissage — {name}"), "format_color_fill", region);
        Ok(())
    }

    fn set_layer_vector_mask(
        &mut self,
        layer_id: &str,
        mut vector_mask: Option<VectorData>,
    ) -> Result<(), SessionError> {
        let Some(index) = self.layer_index(layer_id) else {
            return Err(Self::vector_error(
                "layer_not_found",
                format!("Calque introuvable : {layer_id}"),
            ));
        };
        if let Some(mask) = vector_mask.as_mut() {
            mask.normalize_geometry();
            Self::check_vector_data(mask)?;
        }
        if self.layers[index].vector_mask == vector_mask {
            return Ok(());
        }
        let old_bounds = self.layer_world_bounds(layer_id);
        self.layers[index].vector_mask = vector_mask;
        let region = self.node_change_region(layer_id, old_bounds);
        let name = self.layers[index].name.clone();
        self.push_history_region(
            format!("Masque vectoriel — {name}"),
            "polyline_outlined",
            region,
        );
        Ok(())
    }

    fn add_raster_layer(&mut self, name: String, tiles: Arc<TileGrid>, transform: Affine) {
        let id = self.next_layer_id();
        let bounds = tiles.content_rect();
        let subtitle = format!("{} × {} px", bounds.width.max(0), bounds.height.max(0));
        let layer = Layer::new(id.clone(), name.clone(), LayerKind::Raster)
            .with_subtitle(subtitle)
            .with_transform(transform)
            .with_bounds(bounds);
        self.content.set_raster(id.clone(), tiles);
        self.content_version += 1;
        self.layers.insert(0, layer);
        self.selected_layer = Some(id.clone());
        let region = self.layer_region_or_full(&id);
        self.push_history_region(format!("Importer — {name}"), "file_upload_outlined", region);
    }

    /// Définit la visibilité de plusieurs calques en une seule entrée
    /// d'historique. Masquer la cible principale bascule vers un calque
    /// visible hors de la sélection, comme l'action unitaire.
    fn set_layers_visibility(&mut self, ids: &[String], visible: bool) {
        let targets: BTreeSet<String> = ids
            .iter()
            .filter(|id| self.layer_index(id).is_some())
            .cloned()
            .collect();
        if targets.is_empty() {
            return;
        }
        let mut old_bounds = Rect::empty();
        for id in &targets {
            old_bounds = old_bounds.union(&self.layer_world_bounds(id));
        }
        let mut changed_names = Vec::new();
        for layer in &mut self.layers {
            if targets.contains(layer.id.as_str()) && layer.visible != visible {
                layer.visible = visible;
                changed_names.push(layer.name.clone());
            }
        }
        if changed_names.is_empty() {
            return;
        }
        let mut new_bounds = Rect::empty();
        for id in &targets {
            new_bounds = new_bounds.union(&self.layer_world_bounds(id));
        }
        let region = old_bounds.union(&new_bounds);
        let region = if region.is_empty() {
            self.full_source_bounds()
        } else {
            region
        };
        let verb = if visible { "Afficher" } else { "Masquer" };
        let label = if changed_names.len() == 1 {
            format!("{verb} — {}", changed_names[0])
        } else {
            format!("{verb} — {} calques", changed_names.len())
        };
        self.push_history_region(label, "visibility", region);
    }

    fn duplicate_layer_entry(&mut self, id: &str) -> Option<(String, String)> {
        let index = self.layer_index(id)?;
        let original_name = self.layers[index].name.clone();
        let mut copy = self.layers[index].clone();
        copy.id = self.next_layer_id();
        copy.name = format!("{original_name} copie");
        // M1 ne recopie ni le verrou ni l'état déplié : la copie naît
        // éditable et dépliée.
        copy.locked = false;
        copy.expanded = true;
        let copy_id = copy.id.clone();
        // Les instances d'effets dupliquées reçoivent de nouveaux identifiants
        // (les contrôles étant adressés par `effect:<instance_id>`) et leurs
        // dérogations sont copiées vers le nouveau propriétaire.
        let original_effects = std::mem::take(&mut copy.effects);
        for effect in original_effects {
            let old_owner = effect.owner_id();
            let new_instance_id = self.next_effect_id();
            let new_owner = format!("effect:{new_instance_id}");
            let overrides: Vec<(String, ControlValue)> = self
                .controls
                .entries()
                .filter_map(|(key, value)| {
                    let (owner, control_id) = key.split_once('/')?;
                    (owner == old_owner).then(|| (control_id.to_string(), value.clone()))
                })
                .collect();
            for (control_id, value) in overrides {
                match value {
                    ControlValue::Number(number) => {
                        self.controls.set_number(&new_owner, &control_id, number);
                    }
                    ControlValue::Choice(choice) => {
                        self.controls.set_choice(&new_owner, &control_id, choice);
                    }
                }
            }
            copy.effects.push(EffectInstance {
                id: new_instance_id,
                effect_id: effect.effect_id,
                enabled: effect.enabled,
            });
        }
        if let Some(tiles) = self.content.tiles(id).cloned() {
            self.content.set_raster(copy_id.clone(), tiles);
        }
        if let Some(mask) = self.content.mask(id).cloned() {
            self.content.set_mask(copy_id.clone(), mask);
        }
        self.layers.insert(index, copy);
        Some((copy_id, original_name))
    }

    fn duplicate_layer(&mut self, id: &str) {
        let Some((copy_id, original_name)) = self.duplicate_layer_entry(id) else {
            return;
        };
        self.selected_layer = Some(copy_id.clone());
        let region = self.layer_region_or_full(&copy_id);
        self.push_history_region(format!("Dupliquer — {original_name}"), "copy", region);
    }

    fn duplicate_layers(&mut self, ids: &[String]) {
        let targets: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
        let ordered: Vec<String> = self
            .layers
            .iter()
            .filter(|layer| targets.contains(layer.id.as_str()))
            .map(|layer| layer.id.clone())
            .collect();
        if ordered.is_empty() {
            return;
        }
        if ordered.len() == 1 {
            self.duplicate_layer(&ordered[0]);
            return;
        }
        let mut old_bounds = Rect::empty();
        for id in &ordered {
            old_bounds = old_bounds.union(&self.layer_world_bounds(id));
        }
        let mut copy_ids = Vec::new();
        let mut names = Vec::new();
        for id in &ordered {
            if let Some((copy_id, name)) = self.duplicate_layer_entry(id) {
                copy_ids.push(copy_id);
                names.push(name);
            }
        }
        if copy_ids.is_empty() {
            return;
        }
        self.selected_layer = copy_ids.last().cloned();
        let mut new_bounds = Rect::empty();
        for id in copy_ids.iter().chain(ordered.iter()) {
            new_bounds = new_bounds.union(&self.layer_world_bounds(id));
        }
        let region = old_bounds.union(&new_bounds);
        let region = if region.is_empty() {
            self.full_source_bounds()
        } else {
            region
        };
        let label = if names.len() == 1 {
            format!("Dupliquer — {}", names[0])
        } else {
            format!("Dupliquer — {} calques", names.len())
        };
        self.push_history_region(label, "copy", region);
    }

    fn delete_layer(&mut self, id: &str) {
        if self.layers.len() <= 1 {
            return;
        }
        let Some(index) = self.layer_index(id) else {
            return;
        };
        let depth = self.layers[index].depth;
        // Supprimer un groupe supprime tout son sous-arbre (descendants inclus).
        let mut end = index + 1;
        if self.layers[index].kind == LayerKind::Group {
            while end < self.layers.len() && self.layers[end].depth > depth {
                end += 1;
            }
        }
        if end - index >= self.layers.len() {
            return;
        }
        let old_bounds = self.layer_world_bounds(id);
        let removed_layers: Vec<Layer> = self.layers.drain(index..end).collect();
        let removed_ids: Vec<String> = removed_layers
            .iter()
            .map(|layer| layer.id.clone())
            .collect();
        for removed in &removed_layers {
            let effect_owners: Vec<String> = removed
                .effects
                .iter()
                .map(EffectInstance::owner_id)
                .collect();
            for owner in effect_owners {
                self.controls.reset_owner(&owner);
            }
            self.content.clear_layer(&removed.id);
        }
        if self
            .selected_layer
            .as_ref()
            .is_some_and(|selected| removed_ids.contains(selected))
        {
            self.selected_layer = self.layers.first().map(|layer| layer.id.clone());
        }
        let region = if old_bounds.is_empty() {
            self.full_source_bounds()
        } else {
            old_bounds
        };
        let name = removed_layers
            .first()
            .map(|layer| layer.name.clone())
            .unwrap_or_default();
        self.push_history_region(format!("Supprimer — {name}"), "delete_outline", region);
    }

    /// Blocs de lignes couverts par les calques sélectionnés : un groupe
    /// sélectionné emporte toute sa descendance, et les descendants déjà
    /// couverts par un ancêtre sélectionné ne créent pas de doublon.
    fn selected_layer_blocks(&self, ids: &[String]) -> Vec<(usize, usize)> {
        let targets: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
        let mut blocks = Vec::new();
        let mut index = 0;
        while index < self.layers.len() {
            if targets.contains(self.layers[index].id.as_str()) {
                let depth = self.layers[index].depth;
                let mut end = index + 1;
                while end < self.layers.len() && self.layers[end].depth > depth {
                    end += 1;
                }
                blocks.push((index, end));
                index = end;
            } else {
                index += 1;
            }
        }
        blocks
    }

    fn delete_layers(&mut self, ids: &[String]) {
        let blocks = self.selected_layer_blocks(ids);
        if blocks.is_empty() {
            return;
        }
        if self.layers.len() <= 1 {
            return;
        }
        let removed_count: usize = blocks.iter().map(|(start, end)| end - start).sum();
        if removed_count >= self.layers.len() {
            return;
        }
        let root_ids: Vec<String> = blocks
            .iter()
            .map(|(start, _)| self.layers[*start].id.clone())
            .collect();
        let names: Vec<String> = blocks
            .iter()
            .map(|(start, _)| self.layers[*start].name.clone())
            .collect();
        let mut old_bounds = Rect::empty();
        for id in &root_ids {
            old_bounds = old_bounds.union(&self.layer_world_bounds(id));
        }
        let mut removed_layers = Vec::new();
        for (start, end) in blocks.into_iter().rev() {
            removed_layers.extend(self.layers.drain(start..end));
        }
        for removed in &removed_layers {
            let effect_owners: Vec<String> = removed
                .effects
                .iter()
                .map(EffectInstance::owner_id)
                .collect();
            for owner in effect_owners {
                self.controls.reset_owner(&owner);
            }
            self.content.clear_layer(&removed.id);
        }
        // La suppression via l'outil de sélection de calques laisse toujours
        // l'état « aucun calque sélectionné » : on ne bascule pas sur le
        // calque suivant.
        self.selected_layer = Some(String::new());
        let region = if old_bounds.is_empty() {
            self.full_source_bounds()
        } else {
            old_bounds
        };
        let label = if names.len() == 1 {
            format!("Supprimer — {}", names[0])
        } else {
            format!("Supprimer — {} calques", names.len())
        };
        self.push_history_region(label, "delete_outline", region);
    }

    fn add_group(&mut self, name: &str) {
        let id = self.next_layer_id();
        self.layers
            .insert(0, Layer::new(id.clone(), name, LayerKind::Group));
        self.selected_layer = Some(id.clone());
        let region = self.layer_region_or_full(&id);
        self.push_history_region("Nouveau groupe", "create_new_folder_outlined", region);
    }

    fn group_layer(&mut self, id: &str) {
        let Some(index) = self.layer_index(id) else {
            return;
        };
        let depth = self.layers[index].depth;
        let target_name = self.layers[index].name.clone();
        let old_bounds = self.layer_world_bounds(id);
        let is_group = self.layers[index].kind == LayerKind::Group;
        // Pour un groupe existant, ses descendants doivent aussi être
        // décalés afin de rester dans son sous-arbre une fois imbriqué.
        let mut end = index + 1;
        if is_group {
            while end < self.layers.len() && self.layers[end].depth > depth {
                end += 1;
            }
        }
        for layer in &mut self.layers[index..end] {
            layer.depth = layer.depth.saturating_add(1);
        }
        let group_id = self.next_layer_id();
        let mut group = Layer::new(group_id.clone(), "Groupe", LayerKind::Group);
        group.depth = depth;
        self.layers.insert(index, group);
        // Le groupe n'est pas une cible d'outil : on sélectionne normalement
        // son premier calque enfant de contenu s'il existe.
        let selected_child = self.layers[index + 1..]
            .iter()
            .take_while(|layer| layer.depth > depth)
            .find(|layer| layer.kind != LayerKind::Group)
            .map(|layer| layer.id.clone());
        self.selected_layer = Some(selected_child.unwrap_or(group_id));
        let region = if old_bounds.is_empty() {
            self.full_source_bounds()
        } else {
            old_bounds
        };
        self.push_history_region(
            format!("Grouper — {target_name}"),
            "create_new_folder_outlined",
            region,
        );
    }

    fn group_layers(&mut self, ids: &[String]) {
        let blocks = self.selected_layer_blocks(ids);
        if blocks.is_empty() {
            return;
        }
        if blocks.len() == 1 {
            let root_id = self.layers[blocks[0].0].id.clone();
            self.group_layer(&root_id);
            return;
        }
        let top_index = blocks[0].0;
        let top_depth = self.layers[top_index].depth;
        let names: Vec<String> = blocks
            .iter()
            .map(|(start, _)| self.layers[*start].name.clone())
            .collect();
        let mut old_bounds = Rect::empty();
        for (start, _) in &blocks {
            let id = self.layers[*start].id.clone();
            old_bounds = old_bounds.union(&self.layer_world_bounds(&id));
        }
        let mut selected_mask = vec![false; self.layers.len()];
        let mut root_depth = vec![0u32; self.layers.len()];
        for (start, end) in &blocks {
            let depth = self.layers[*start].depth;
            for index in *start..*end {
                selected_mask[index] = true;
                root_depth[index] = depth;
            }
        }
        let old_layers = std::mem::take(&mut self.layers);
        let removed_count = selected_mask.iter().filter(|selected| **selected).count();
        let mut remaining = Vec::with_capacity(old_layers.len() - removed_count + 1);
        let mut moved = Vec::with_capacity(removed_count);
        for (index, mut layer) in old_layers.into_iter().enumerate() {
            if selected_mask[index] {
                layer.depth = layer.depth.saturating_sub(root_depth[index]);
                moved.push(layer);
            } else {
                remaining.push(layer);
            }
        }
        let group_id = self.next_layer_id();
        let mut group = Layer::new(group_id.clone(), "Groupe", LayerKind::Group);
        group.depth = top_depth;
        let insert_at = top_index.min(remaining.len());
        remaining.insert(insert_at, group);
        let child_base = top_depth.saturating_add(1);
        for (offset, mut layer) in moved.into_iter().enumerate() {
            layer.depth = child_base.saturating_add(layer.depth);
            remaining.insert(insert_at + 1 + offset, layer);
        }
        self.layers = remaining;
        let selected_child = self.layers[insert_at + 1..]
            .iter()
            .take_while(|layer| layer.depth > top_depth)
            .find(|layer| layer.kind != LayerKind::Group)
            .map(|layer| layer.id.clone());
        self.selected_layer = Some(selected_child.unwrap_or(group_id));
        let region = if old_bounds.is_empty() {
            self.full_source_bounds()
        } else {
            old_bounds
        };
        let label = if names.len() == 1 {
            format!("Grouper — {}", names[0])
        } else {
            format!("Grouper — {} calques", names.len())
        };
        self.push_history_region(label, "create_new_folder_outlined", region);
    }

    fn move_layer(&mut self, id: &str, delta: i32) {
        let Some(index) = self.layer_index(id) else {
            return;
        };
        let depth = self.layers[index].depth;
        // Un groupe déplace tout son sous-arbre (descendants de profondeur
        // supérieure qui le suivent immédiatement).
        let mut end = index + 1;
        while end < self.layers.len() && self.layers[end].depth > depth {
            end += 1;
        }
        let block_len = end - index;
        let remaining_len = self.layers.len() - block_len;
        let target = (index as i32 + delta).clamp(0, remaining_len as i32) as usize;
        let name = self.layers[index].name.clone();
        let low = index.min(target);
        let high = end.max((target + block_len).min(self.layers.len()));
        let mut region = Rect::empty();
        for layer in &self.layers[low..high] {
            region = region.union(&self.layer_world_bounds(&layer.id));
        }
        if region.is_empty() {
            region = self.full_source_bounds();
        }
        let mut block: Vec<Layer> = self.layers.drain(index..end).collect();
        let new_depth = if target == 0 {
            0
        } else {
            let previous = &self.layers[target - 1];
            if previous.kind == LayerKind::Group {
                previous.depth.saturating_add(1)
            } else if target < self.layers.len() {
                self.layers[target].depth
            } else {
                previous.depth
            }
        };
        if target == index && new_depth == depth {
            self.layers.splice(index..index, block);
            return;
        }
        let depth_delta = new_depth as i64 - depth as i64;
        for layer in &mut block {
            layer.depth = ((layer.depth as i64) + depth_delta).max(0) as u32;
        }
        self.layers.splice(target..target, block);
        self.push_history_region(format!("Réorganiser — {name}"), "swap_vert", region);
    }

    fn insert_adjustment(&mut self, info: AdjustmentInfo) -> String {
        self.seq += 1;
        let instance_id = format!("adj-{}", self.seq);
        self.seq += 1;
        let layer_id = format!("l-{}", self.seq);

        self.applied
            .insert(0, AppliedAdjustment::new(instance_id.clone(), info.clone()));
        self.layers.insert(
            0,
            Layer::new(
                layer_id.clone(),
                format!("Réglage — {}", info.name),
                LayerKind::Adjustment,
            )
            .with_subtitle(info.summary.clone())
            .with_adjustment_instance(instance_id.clone()),
        );
        self.selected_layer = Some(layer_id);
        instance_id
    }

    fn apply_adjustment(&mut self, info: AdjustmentInfo) {
        let name = info.name.clone();
        self.insert_adjustment(info);
        self.push_history(format!("Réglage — {name}"), "tune");
    }

    fn apply_adjustment_with_controls(
        &mut self,
        info: AdjustmentInfo,
        numbers: &[ControlNumber],
        choices: &[ControlChoice],
    ) {
        let name = info.name.clone();
        let instance_id = self.insert_adjustment(info);
        let owner_id = format!("adj:{instance_id}");
        for item in numbers {
            self.controls
                .set_number(&owner_id, &item.control_id, item.value);
        }
        for item in choices {
            self.controls
                .set_choice(&owner_id, &item.control_id, &item.value);
        }
        self.push_history(format!("Réglage — {name}"), "tune");
    }

    fn set_document_profile(&mut self, profile: &str) -> Result<(), SessionError> {
        let parsed = ColorProfile::parse_label(profile).ok_or_else(|| {
            SessionError::new(
                "invalid_profile",
                format!("Profil colorimétrique inconnu : {profile}"),
            )
        })?;
        let label = parsed.label();
        let Some(document) = self.document.as_mut() else {
            return Err(CoreError::NoDocument.into());
        };
        if document.color_space == label {
            return Ok(());
        }
        document.color_space = label.to_string();
        document.icc_profile = None;
        self.push_history(format!("Profil — {label}"), "color_lens");
        Ok(())
    }

    /// Retire un réglage et retourne vrai si la pile ou les contrôles ont
    /// effectivement changé.
    fn remove_adjustment(&mut self, instance_id: &str) -> bool {
        let owner_id = format!("adj:{instance_id}");
        let had_controls = self
            .controls
            .entries()
            .any(|(key, _)| key.starts_with(&format!("{owner_id}/")));
        self.controls.reset_owner(&owner_id);
        // M1 conserve le nom de la *dernière* instance trouvée : la boucle
        // Dart écrase `name` à chaque correspondance.
        let name = self
            .applied
            .iter()
            .rev()
            .find(|item| item.instance_id == instance_id)
            .map(|item| item.info.name.clone());
        let before_applied = self.applied.len();
        self.applied.retain(|item| item.instance_id != instance_id);
        let mut removed = self.applied.len() != before_applied;
        if let Some(name) = name {
            let layer_name = format!("Réglage — {name}");
            let before_layers = self.layers.len();
            self.layers
                .retain(|layer| !(layer.kind == LayerKind::Adjustment && layer.name == layer_name));
            removed |= self.layers.len() != before_layers;
        }
        removed |= had_controls;
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelity_core::compose_document;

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
        assert_eq!(snapshot.active_tool, "draw");
        assert_eq!(snapshot.workspace, "Édition photo");
        assert_eq!(snapshot.recents.len(), 0);
    }

    #[test]
    fn ouverture_document_selectionne_l_outil_main() {
        let mut state = state();
        state
            .apply(SessionCommand::SelectTool("draw".into()))
            .unwrap();
        state
            .apply(SessionCommand::OpenRecent(RecentDocument::new(
                "Projet",
                "320 × 240 px",
                "à l'instant",
                7,
            )))
            .unwrap();
        assert_eq!(state.snapshot().active_tool, "hand");

        state
            .apply(SessionCommand::SelectTool("crop".into()))
            .unwrap();
        let archive = state.to_archive();
        state.apply(SessionCommand::OpenArchive(archive)).unwrap();
        assert_eq!(state.snapshot().active_tool, "hand");

        state
            .apply(SessionCommand::SelectTool("draw".into()))
            .unwrap();
        state
            .apply(SessionCommand::CreateDocument(NewDocumentSpec {
                name: "Nouveau".into(),
                width: 64,
                height: 64,
                resolution: 72.0,
                color_space: "sRGB".into(),
                bit_depth: 8,
                background: "Transparent".into(),
            }))
            .unwrap();
        assert_eq!(state.snapshot().active_tool, "hand");
    }

    #[test]
    fn ajout_de_calque_au_premier_plan() {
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
        assert_eq!(snapshot.layers[0].name, "Calque 6");
        assert_eq!(snapshot.layers[0].depth, 0);
        assert_eq!(
            snapshot.selected_layer.as_deref(),
            Some(snapshot.layers[0].id.as_str())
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
    fn supprimer_un_groupe_supprime_tous_ses_enfants() {
        let mut state = state();
        // Imbrique un groupe dans « Sujet » pour vérifier toute la descendance.
        state
            .apply(SessionCommand::GroupLayer("l-cutout".into()))
            .unwrap();
        state
            .apply(SessionCommand::DeleteLayer("l-group".into()))
            .unwrap();
        let layers = state.snapshot().layers;
        assert_eq!(
            layers.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
            ["l-title", "l-bg"]
        );
        assert!(state.content.tiles("l-cutout").is_none());
        assert!(state.content.mask("l-cutout").is_none());
    }

    #[test]
    fn deplacer_dans_un_groupe_preserve_la_hierarchie() {
        let mut state = state();
        // Dépose l'arrière-plan juste après l'en-tête du groupe : il devient
        // son premier enfant.
        state
            .apply(SessionCommand::MoveLayer {
                id: "l-bg".into(),
                delta: 1,
            })
            .unwrap();
        let layers = state.snapshot().layers;
        assert_eq!(
            layers.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
            ["l-title", "l-group", "l-bg", "l-adjust", "l-cutout"]
        );
        assert_eq!(
            layers.iter().map(|l| l.depth).collect::<Vec<_>>(),
            [0, 0, 1, 1, 1]
        );

        // Déplacer le groupe déplace tout son sous-arbre.
        state
            .apply(SessionCommand::MoveLayer {
                id: "l-group".into(),
                delta: -1,
            })
            .unwrap();
        let layers = state.snapshot().layers;
        assert_eq!(
            layers.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
            ["l-group", "l-bg", "l-adjust", "l-cutout", "l-title"]
        );
        assert_eq!(
            layers.iter().map(|l| l.depth).collect::<Vec<_>>(),
            [0, 1, 1, 1, 0]
        );

        // Sortir un enfant du groupe le remet à la profondeur 0.
        state
            .apply(SessionCommand::MoveLayer {
                id: "l-bg".into(),
                delta: -1,
            })
            .unwrap();
        let layers = state.snapshot().layers;
        assert_eq!(
            layers.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
            ["l-bg", "l-group", "l-adjust", "l-cutout", "l-title"]
        );
        assert_eq!(
            layers.iter().map(|l| l.depth).collect::<Vec<_>>(),
            [0, 0, 1, 1, 0]
        );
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
    fn nouveau_document_fond_et_bornes_disposition() {
        let mut state = state();
        state
            .apply(SessionCommand::CreateDocument(NewDocumentSpec {
                name: "Fond blanc".into(),
                width: 64,
                height: 64,
                resolution: 72.0,
                color_space: "sRGB".into(),
                bit_depth: 8,
                background: "Blanc".into(),
            }))
            .unwrap();
        let snapshot = state.snapshot();
        let layer = snapshot.layers.first().expect("calque unique");
        assert_eq!(snapshot.layers.len(), 1);
        assert_eq!(layer.bounds, Rect::new(0, 0, 64, 64));
        let grid = state.content.tiles(&layer.id).expect("fond rempli");
        assert_eq!(grid.get(0, 0), Rgba8::new(255, 255, 255, 255));
        assert_eq!(grid.get(63, 63), Rgba8::new(255, 255, 255, 255));

        // Transparent : aucune tuile, mais le calque unique couvre le canevas
        // pour rester sélectionnable/déplaçable avec Disposition.
        let mut transparent = SessionState::seeded();
        transparent
            .apply(SessionCommand::CreateDocument(NewDocumentSpec {
                name: "Vide".into(),
                width: 48,
                height: 32,
                resolution: 72.0,
                color_space: "sRGB".into(),
                bit_depth: 8,
                background: "Transparent".into(),
            }))
            .unwrap();
        let snapshot = transparent.snapshot();
        let layer = snapshot.layers.first().expect("calque unique");
        assert_eq!(layer.name, "Calque 1");
        assert_eq!(layer.bounds, Rect::empty());
        assert!(transparent.content.tiles(&layer.id).is_none());

        let mut black = SessionState::seeded();
        black
            .apply(SessionCommand::CreateDocument(NewDocumentSpec {
                name: "Fond noir".into(),
                width: 16,
                height: 16,
                resolution: 72.0,
                color_space: "sRGB".into(),
                bit_depth: 8,
                background: "Noir".into(),
            }))
            .unwrap();
        let snapshot = black.snapshot();
        let layer = snapshot.layers.first().expect("calque unique");
        assert_eq!(
            black.content.tiles(&layer.id).expect("fond noir").get(8, 8),
            Rgba8::new(0, 0, 0, 255)
        );
    }

    #[test]
    fn deplacement_calcule_une_dirty_rect_locale() {
        let mut state = SessionState::seeded();
        state
            .apply(SessionCommand::CreateDocument(NewDocumentSpec {
                name: "Dirty".into(),
                width: 200,
                height: 200,
                resolution: 72.0,
                color_space: "sRGB".into(),
                bit_depth: 8,
                background: "Transparent".into(),
            }))
            .unwrap();
        let vector = VectorData {
            shape: None,
            path: VectorPath {
                subpaths: vec![pixelity_core::Subpath {
                    nodes: vec![
                        PathNode::corner(Vec2::new(20.0, 30.0)),
                        PathNode::corner(Vec2::new(60.0, 30.0)),
                        PathNode::corner(Vec2::new(60.0, 70.0)),
                        PathNode::corner(Vec2::new(20.0, 70.0)),
                    ],
                    closed: true,
                }],
            },
            fill: Some(Fill::Solid(Rgba8::new(220, 40, 30, 255))),
            stroke: None,
            fill_rule: FillRule::NonZero,

            fills: Vec::new(),
            strokes: Vec::new(),
        };
        state
            .apply(SessionCommand::AddVectorLayer {
                data: vector,
                name: Some("Rectangle".into()),
            })
            .unwrap();
        let layer_id = state
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.name == "Rectangle")
            .expect("calque vectoriel")
            .id;
        let _ = state.take_dirty();
        state
            .apply(SessionCommand::BeginLayerTransform {
                id: layer_id.clone(),
            })
            .unwrap();
        state
            .apply(SessionCommand::UpdateLayerTransform {
                id: layer_id,
                dx: 12.0,
                dy: 8.0,
            })
            .unwrap();
        let dirty = state.take_dirty();
        assert_eq!(dirty.len(), 1, "une seule dirty-rect pour le déplacement");
        let rect = dirty[0];
        assert!(rect.width > 0 && rect.height > 0);
        assert!(
            rect.area() < 200 * 200 / 2,
            "la dirty-rect doit rester locale au calque déplacé : {rect:?}"
        );
        assert!(rect.x <= 20 && rect.right() >= 72);
        assert!(rect.y <= 30 && rect.bottom() >= 78);
    }

    #[test]
    fn ouverture_recente_reprend_les_dimensions() {
        let mut state = state();
        state
            .apply(SessionCommand::OpenRecent(RecentDocument::new(
                "Projet",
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
        assert_eq!(snapshot.history[0].label, "Ouverture — Projet");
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
    }

    #[test]
    fn generation_croissante() {
        let mut state = state();
        let before = state.generation();
        state.apply(SessionCommand::ToggleRulers).unwrap();
        assert_eq!(state.generation(), before + 1);
    }

    #[test]
    fn rognage_retire_le_contenu_hors_fenetre_du_calque_selectionne() {
        let mut state = state();
        state.ensure_demo_region(Rect::new(0, 0, 200, 200));
        state
            .apply(SessionCommand::SelectLayer("l-bg".into()))
            .unwrap();
        state
            .apply(SessionCommand::CropLayers {
                x: 0.0,
                y: 0.0,
                width: 100,
                height: 80,
            })
            .unwrap();
        let snapshot = state.snapshot();
        let document = snapshot.document.expect("document");
        assert_eq!((document.width, document.height), (5472, 2736));
        assert_eq!(
            snapshot.history.last().unwrap().label,
            "Rogner — Arrière-plan"
        );
        let background = snapshot
            .layers
            .iter()
            .find(|layer| layer.id == "l-bg")
            .expect("arrière-plan");
        assert!(!background.has_mask);
        assert_eq!(background.bounds, Rect::new(0, 0, 100, 80));
        let tiles = state.content.tiles("l-bg").expect("tuiles");
        assert!(tiles.is_unbounded());
        assert!(tiles.get(50, 50).a > 0);
        assert_eq!(tiles.get(120, 50).a, 0);
        let title = snapshot
            .layers
            .iter()
            .find(|layer| layer.id == "l-title")
            .expect("titre");
        assert!(!title.has_mask);
        assert!(state.content.mask("l-title").is_none());
        state.apply(SessionCommand::Undo).unwrap();
        let restored = state.content.tiles("l-bg").expect("tuiles restaurées");
        assert!(restored.get(120, 50).a > 0);
    }

    #[test]
    fn rognage_ignore_une_selection_non_contenu() {
        let mut state = state();
        state
            .apply(SessionCommand::SelectLayer("l-group".into()))
            .unwrap();
        let before = state.snapshot().history.len();
        state
            .apply(SessionCommand::CropLayers {
                x: 0.0,
                y: 0.0,
                width: 100,
                height: 80,
            })
            .unwrap();
        assert_eq!(state.snapshot().history.len(), before);
        assert!(state.content.mask("l-group").is_none());
        assert!(state.content.mask("l-bg").is_none());
        assert!(state.content.mask("l-title").is_none());
    }
    fn dirty_raster_state_with(offset: (f32, f32)) -> (SessionState, String) {
        let mut state = SessionState::seeded();
        state
            .apply(SessionCommand::CreateDocument(NewDocumentSpec {
                name: "Dirty".into(),
                width: 200,
                height: 200,
                resolution: 72.0,
                color_space: "sRGB".into(),
                bit_depth: 8,
                background: "Transparent".into(),
            }))
            .unwrap();
        let id = state.snapshot().layers[0].id.clone();
        let grid = TileGrid::from_fn(64, 64, |x, y| {
            let in_vertical = (8..32).contains(&x) && (8..56).contains(&y);
            let in_horizontal = (8..56).contains(&x) && (8..32).contains(&y);
            if in_vertical || in_horizontal {
                Rgba8::new(220, 40, 30, 255)
            } else {
                Rgba8::TRANSPARENT
            }
        });
        state.content.set_raster(id.clone(), Arc::new(grid));
        state.layers[0].transform = Affine::translation(offset.0, offset.1);
        state
            .apply(SessionCommand::PushHistory {
                label: "Base".into(),
                icon: "circle".into(),
            })
            .unwrap();
        state.take_dirty();
        (state, id)
    }

    fn dirty_raster_state() -> (SessionState, String) {
        dirty_raster_state_with((50.0, 50.0))
    }

    fn dirty_pixel(state: &SessionState, x: u32, y: u32) -> Rgba8 {
        let frame = compose_document(&state.document_model());
        let offset = ((y as usize) * frame.width as usize + x as usize) * 4;
        Rgba8::new(
            frame.pixels[offset],
            frame.pixels[offset + 1],
            frame.pixels[offset + 2],
            frame.pixels[offset + 3],
        )
    }

    fn local_dirty(dirty: &[Rect], canvas: i64, context: &str) -> Rect {
        assert_eq!(dirty.len(), 1, "{context} : {dirty:?}");
        let rect = dirty[0];
        assert!(rect.width > 0 && rect.height > 0, "{context} : {rect:?}");
        assert!(
            rect.area() < canvas / 2,
            "{context} : dirty-rect non locale {rect:?}"
        );
        rect
    }

    #[test]
    fn transformations_ont_des_dirty_rects_locales_et_pixels_exacts() {
        let canvas = 200 * 200;

        // SetLayerTransform : translation absolue (90, 80).
        let (mut state, id) = dirty_raster_state();
        assert_eq!(dirty_pixel(&state, 65, 70), Rgba8::new(220, 40, 30, 255));
        state
            .apply(SessionCommand::SetLayerTransform {
                id: id.clone(),
                transform: Affine::translation(90.0, 80.0),
            })
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "set_layer_transform");
        assert_eq!(dirty_pixel(&state, 65, 70).a, 0);
        assert_eq!(dirty_pixel(&state, 105, 100), Rgba8::new(220, 40, 30, 255));

        // TranslateLayer : (+20, +10) par rapport à l'état courant.
        let (mut state, id) = dirty_raster_state();
        state
            .apply(SessionCommand::TranslateLayer {
                id: id.clone(),
                dx: 20.0,
                dy: 10.0,
            })
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "translate_layer");
        assert_eq!(dirty_pixel(&state, 65, 70).a, 0);
        assert_eq!(dirty_pixel(&state, 85, 80), Rgba8::new(220, 40, 30, 255));

        // FlipLayer : miroir horizontal autour du centre.
        let (mut state, id) = dirty_raster_state();
        state
            .apply(SessionCommand::FlipLayer {
                id: id.clone(),
                horizontal: true,
            })
            .unwrap();
        let rect = local_dirty(&state.take_dirty(), canvas, "flip_layer");
        assert_eq!(rect, Rect::new(49, 49, 66, 66));
        assert_eq!(dirty_pixel(&state, 65, 95).a, 0);
        assert_eq!(dirty_pixel(&state, 99, 95), Rgba8::new(220, 40, 30, 255));

        // RotateLayer : 90° autour du centre.
        let (mut state, id) = dirty_raster_state();
        state
            .apply(SessionCommand::RotateLayer {
                id: id.clone(),
                degrees: 90.0,
            })
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "rotate_layer");
        assert_eq!(dirty_pixel(&state, 65, 95).a, 0);
        assert_eq!(dirty_pixel(&state, 95, 95), Rgba8::new(220, 40, 30, 255));
    }

    #[test]
    fn reset_et_annulation_de_transformation_restent_locales() {
        let canvas = 200 * 200;
        let (mut state, id) = dirty_raster_state_with((10.0, 10.0));
        state
            .apply(SessionCommand::SetLayerTransform {
                id: id.clone(),
                transform: Affine::translation(50.0, 50.0),
            })
            .unwrap();
        state.take_dirty();
        state
            .apply(SessionCommand::ResetLayerTransform { id: id.clone() })
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "reset_layer_transform");
        assert_eq!(dirty_pixel(&state, 25, 30), Rgba8::new(220, 40, 30, 255));
        assert_eq!(dirty_pixel(&state, 65, 70).a, 0);

        let (mut state, id) = dirty_raster_state();
        let history_len = state.snapshot().history.len();
        state
            .apply(SessionCommand::BeginLayerTransform { id: id.clone() })
            .unwrap();
        state
            .apply(SessionCommand::UpdateLayerTransform {
                id: id.clone(),
                dx: 30.0,
                dy: 15.0,
            })
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "update_layer_transform");
        state.take_dirty();
        state.apply(SessionCommand::CancelLayerTransform).unwrap();
        local_dirty(&state.take_dirty(), canvas, "cancel_layer_transform");
        assert_eq!(dirty_pixel(&state, 65, 70), Rgba8::new(220, 40, 30, 255));
        assert_eq!(dirty_pixel(&state, 95, 85).a, 0);
        assert_eq!(state.snapshot().history.len(), history_len);
    }

    #[test]
    fn transformation_sous_recadrage_garde_une_dirty_locale_en_sortie() {
        let (mut state, id) = dirty_raster_state();
        state
            .apply(SessionCommand::ApplyCrop {
                x: 20.0,
                y: 10.0,
                width: 160,
                height: 160,
                angle_degrees: 0.0,
            })
            .unwrap();
        state.take_dirty();
        state
            .apply(SessionCommand::TranslateLayer {
                id,
                dx: 10.0,
                dy: 5.0,
            })
            .unwrap();
        let dirty = state.take_dirty();
        let rect = local_dirty(&dirty, 160 * 160, "transform sous recadrage");
        assert!(rect.x + rect.width <= 160 && rect.y + rect.height <= 160);
        let frame = compose_document(&state.document_model());
        assert_eq!((frame.width, frame.height), (160, 160));
        let pixel = |x: u32, y: u32| {
            let offset = ((y as usize) * frame.width as usize + x as usize) * 4;
            Rgba8::new(
                frame.pixels[offset],
                frame.pixels[offset + 1],
                frame.pixels[offset + 2],
                frame.pixels[offset + 3],
            )
        };
        // Source (65, 70) → sortie (45, 60) libérée ; (75, 75) → sortie (55, 65).
        assert_eq!(pixel(45, 60).a, 0);
        assert_eq!(pixel(55, 65), Rgba8::new(220, 40, 30, 255));
    }

    #[test]
    fn opacite_fusion_visibilite_ordre_effets_et_reglages_sales_locale() {
        let canvas = 200 * 200;
        let (mut state, id) = dirty_raster_state();
        state
            .apply(SessionCommand::SetLayerOpacity {
                id: id.clone(),
                value: 0.5,
            })
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "opacité");
        let pixel = dirty_pixel(&state, 65, 70);
        assert!(
            pixel.a > 100 && pixel.a < 160,
            "alpha attendu ~128 : {pixel:?}"
        );

        state
            .apply(SessionCommand::SetLayerBlend {
                id: id.clone(),
                mode: "Produit".into(),
            })
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "mode de fusion");

        state
            .apply(SessionCommand::ToggleLayerVisibility(id.clone()))
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "visibilité");
        assert_eq!(dirty_pixel(&state, 65, 70).a, 0);
        state
            .apply(SessionCommand::ToggleLayerVisibility(id.clone()))
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "réaffichage");

        // Ordre : union des calques dont l'empilement change, pas plein cadre.
        let path = VectorPath {
            subpaths: vec![pixelity_core::Subpath {
                nodes: [(10.0, 10.0), (25.0, 10.0), (25.0, 25.0), (10.0, 25.0)]
                    .iter()
                    .map(|&(x, y)| PathNode::corner(Vec2::new(x, y)))
                    .collect(),
                closed: true,
            }],
        };
        state
            .apply(SessionCommand::AddVectorLayer {
                data: VectorData {
                    shape: None,
                    path,
                    fill: Some(Fill::Solid(Rgba8::new(30, 80, 220, 255))),
                    stroke: None,
                    fill_rule: FillRule::NonZero,

                    fills: Vec::new(),
                    strokes: Vec::new(),
                },
                name: Some("Petit".into()),
            })
            .unwrap();
        state.take_dirty();
        let index = state.layer_index(&id).expect("forme");
        state
            .apply(SessionCommand::MoveLayer {
                id: id.clone(),
                delta: -(index as i32),
            })
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "ordre des calques");

        let (mut state, id) = dirty_raster_state();
        state
            .apply(SessionCommand::AddEffect {
                layer_id: id.clone(),
                effect_id: "posterize".into(),
            })
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "ajout d'effet");
        let instance = state
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == id)
            .and_then(|layer| layer.effects.last().cloned())
            .expect("instance d'effet");
        state
            .apply(SessionCommand::SetNumber {
                owner_id: format!("effect:{}", instance.id),
                control_id: "levels".into(),
                value: 4.0,
            })
            .unwrap();
        local_dirty(&state.take_dirty(), canvas, "contrôle d'effet");

        // Un réglage global reste plein canevas : il peut modifier tout le
        // document situé sous lui.
        let (mut state, _) = dirty_raster_state();
        state
            .apply(SessionCommand::ApplyAdjustment(AdjustmentInfo::new(
                "exposure",
                "Exposition",
                "Lumière et couleur",
                "Luminosité globale",
            )))
            .unwrap();
        let dirty = state.take_dirty();
        assert_eq!(dirty.len(), 1);
        assert_eq!(dirty[0], Rect::from_size(200, 200));
        assert!(dirty[0].covers(&Rect::from_size(200, 200)));
    }

    fn transparent_brush_state() -> SessionState {
        let mut state = SessionState::seeded();
        state
            .apply(SessionCommand::CreateDocument(NewDocumentSpec {
                name: "Trait".into(),
                width: 64,
                height: 64,
                resolution: 72.0,
                color_space: "sRGB".into(),
                bit_depth: 8,
                background: "Transparent".into(),
            }))
            .unwrap();
        for (control_id, value) in [
            ("color", 0xFF204080u32 as f64),
            ("size", 10.0),
            ("hardness", 1.0),
            ("opacity", 1.0),
            ("flow", 1.0),
            ("smoothing", 0.0),
            ("spacing", 0.1),
        ] {
            state
                .apply(SessionCommand::SetNumber {
                    owner_id: "tool:draw".into(),
                    control_id: control_id.into(),
                    value,
                })
                .unwrap();
        }
        state.take_dirty();
        state
    }

    fn frame_pixel(state: &SessionState, x: usize, y: usize) -> Rgba8 {
        let frame = compose_document(&state.document_model());
        let width = frame.width as usize;
        let offset = (y * width + x) * 4;
        Rgba8::new(
            frame.pixels[offset],
            frame.pixels[offset + 1],
            frame.pixels[offset + 2],
            frame.pixels[offset + 3],
        )
    }

    #[test]
    fn trait_multiple_conserve_annulation_retablissement_et_revision() {
        let mut state = transparent_brush_state();
        let before_history = state.snapshot().history.len();
        let before_revision = state.render_revision();

        state
            .apply(SessionCommand::BeginStroke {
                x: 10.0,
                y: 20.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            })
            .unwrap();
        let mut revision = state.render_revision();
        assert!(revision > before_revision);
        assert_eq!(state.snapshot().history.len(), before_history + 1);

        for x in [16.0, 24.0, 32.0, 40.0] {
            state
                .apply(SessionCommand::UpdateStroke {
                    x,
                    y: 20.0,
                    pressure: 1.0,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                })
                .unwrap();
            let next_revision = state.render_revision();
            assert!(next_revision > revision);
            revision = next_revision;
        }
        state.apply(SessionCommand::EndStroke).unwrap();

        let snapshot = state.snapshot();
        assert_eq!(snapshot.history.len(), before_history + 1);
        assert_eq!(snapshot.history.last().unwrap().label, "Pinceau");
        assert_eq!(snapshot.render_revision, state.render_revision());
        let painted = Rgba8::new(0x20, 0x40, 0x80, 255);
        assert_eq!(frame_pixel(&state, 10, 20), painted);
        assert_eq!(frame_pixel(&state, 24, 20), painted);
        assert_eq!(frame_pixel(&state, 40, 20), painted);

        let revision_before_undo = state.render_revision();
        state.apply(SessionCommand::Undo).unwrap();
        assert!(state.render_revision() > revision_before_undo);
        assert_eq!(frame_pixel(&state, 24, 20), Rgba8::TRANSPARENT);
        assert_eq!(state.snapshot().history_index, before_history as i64 - 1);

        state.apply(SessionCommand::Redo).unwrap();
        assert_eq!(frame_pixel(&state, 40, 20), painted);
        assert_eq!(state.snapshot().history.last().unwrap().label, "Pinceau");
    }

    #[test]
    fn annuler_un_trait_conserve_les_reglages_de_l_outil() {
        let mut state = transparent_brush_state();
        let snapshot = state.snapshot();
        assert_eq!(
            snapshot
                .controls
                .iter()
                .find(|entry| entry.owner_id == "tool:draw" && entry.control_id == "size")
                .map(|entry| entry.value.clone()),
            Some(ControlValue::Number(10.0))
        );

        state
            .apply(SessionCommand::BeginStroke {
                x: 10.0,
                y: 20.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            })
            .unwrap();
        state
            .apply(SessionCommand::UpdateStroke {
                x: 40.0,
                y: 20.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            })
            .unwrap();
        state.apply(SessionCommand::EndStroke).unwrap();

        // Modifier ensuite un réglage ne doit pas non plus être écrasé par
        // l'annulation du trait.
        state
            .apply(SessionCommand::SetNumber {
                owner_id: "tool:draw".into(),
                control_id: "size".into(),
                value: 27.0,
            })
            .unwrap();

        state.apply(SessionCommand::Undo).unwrap();
        assert_eq!(state.controls.number("tool:draw", "size"), Some(27.0));
        assert_eq!(state.controls.number("tool:draw", "hardness"), Some(1.0));
        assert_eq!(frame_pixel(&state, 24, 20), Rgba8::TRANSPARENT);

        state.apply(SessionCommand::Redo).unwrap();
        assert_eq!(state.controls.number("tool:draw", "size"), Some(27.0));
        assert_eq!(
            frame_pixel(&state, 40, 20),
            Rgba8::new(0x20, 0x40, 0x80, 255)
        );
    }

    #[test]
    fn annulation_en_cours_de_trait_reporte_l_etat_final_du_geste() {
        let mut state = transparent_brush_state();
        state
            .apply(SessionCommand::BeginStroke {
                x: 10.0,
                y: 20.0,
                pressure: 1.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
            })
            .unwrap();
        for x in [24.0, 40.0] {
            state
                .apply(SessionCommand::UpdateStroke {
                    x,
                    y: 20.0,
                    pressure: 1.0,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                })
                .unwrap();
        }

        // Annuler sans EndStroke : l'état différé doit avoir été reporté avant
        // l'annulation pour que Rétablir restaure aussi la dernière mise à jour.
        state.apply(SessionCommand::Undo).unwrap();
        assert_eq!(frame_pixel(&state, 40, 20), Rgba8::TRANSPARENT);
        state.apply(SessionCommand::Redo).unwrap();
        assert_eq!(
            frame_pixel(&state, 40, 20),
            Rgba8::new(0x20, 0x40, 0x80, 255)
        );
    }
}

#[cfg(test)]
mod extra_regression_tests {
    use super::*;

    #[test]
    fn miroir_et_rotation_pivotent_autour_de_la_forme_vectorielle() {
        let mut state = SessionState::seeded();
        state
            .apply(SessionCommand::CreateDocument(NewDocumentSpec {
                name: "Pivot".into(),
                width: 400,
                height: 300,
                resolution: 72.0,
                color_space: "sRGB".into(),
                bit_depth: 8,
                background: "Transparent".into(),
            }))
            .unwrap();
        let path = VectorPath {
            subpaths: vec![Subpath {
                nodes: vec![
                    PathNode::corner(Vec2::new(20.0, 30.0)),
                    PathNode::corner(Vec2::new(60.0, 30.0)),
                    PathNode::corner(Vec2::new(60.0, 90.0)),
                    PathNode::corner(Vec2::new(20.0, 90.0)),
                ],
                closed: true,
            }],
        };
        state
            .apply(SessionCommand::AddVectorLayer {
                data: VectorData {
                    shape: None,
                    path,
                    fill: Some(Fill::Solid(Rgba8::new(220, 40, 30, 255))),
                    stroke: None,
                    fill_rule: FillRule::NonZero,

                    fills: Vec::new(),
                    strokes: Vec::new(),
                },
                name: Some("Forme".into()),
            })
            .unwrap();
        let id = state.selected_layer.clone().expect("sélection");
        let before = state.layer_world_bounds(&id);
        state
            .apply(SessionCommand::FlipLayer {
                id: id.clone(),
                horizontal: true,
            })
            .unwrap();
        let after = state.layer_world_bounds(&id);
        assert_eq!(
            (before.x, before.y, before.width, before.height),
            (after.x, after.y, after.width, after.height),
            "le miroir doit conserver l'emprise de la forme"
        );
        state
            .apply(SessionCommand::RotateLayer {
                id: id.clone(),
                degrees: 90.0,
            })
            .unwrap();
        let rotated = state.layer_world_bounds(&id);
        let center_x = rotated.x as f32 + rotated.width as f32 / 2.0;
        let center_y = rotated.y as f32 + rotated.height as f32 / 2.0;
        assert!((center_x - 40.0).abs() <= 1.0, "centre x = {center_x}");
        assert!((center_y - 60.0).abs() <= 1.0, "centre y = {center_y}");
    }
    #[cfg(test)]
    mod fill_layer_command_tests {
        use super::*;
        use pixelity_core::{FillRule, GradientStop, PathNode, Subpath, VectorPath};

        #[test]
        fn calque_de_remplissage_commandes_et_annulation() {
            let mut state = SessionState::seeded();
            let gradient = Fill::LinearGradient {
                start: Vec2::new(10.0, 10.0),
                end: Vec2::new(80.0, 60.0),
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: Rgba8::rgb(255, 80, 30),
                    },
                    GradientStop {
                        offset: 1.0,
                        color: Rgba8::rgb(20, 60, 220),
                    },
                ],
            };
            let mask = VectorData {
                shape: None,
                path: VectorPath {
                    subpaths: vec![Subpath {
                        nodes: vec![
                            PathNode::corner(Vec2::new(10.0, 10.0)),
                            PathNode::corner(Vec2::new(80.0, 10.0)),
                            PathNode::corner(Vec2::new(80.0, 60.0)),
                            PathNode::corner(Vec2::new(10.0, 60.0)),
                        ],
                        closed: true,
                    }],
                },
                fill: None,
                stroke: None,
                fill_rule: FillRule::NonZero,

                fills: Vec::new(),
                strokes: Vec::new(),
            };
            state
                .apply(SessionCommand::AddFillLayer {
                    fill: gradient.clone(),
                    vector_mask: Some(mask.clone()),
                    name: Some("Dégradé".into()),
                })
                .unwrap();
            let snapshot = state.snapshot();
            let layer = snapshot.layers[0].clone();
            assert_eq!(layer.kind, LayerKind::Fill);
            assert_eq!(layer.fill, Some(gradient));
            assert_eq!(layer.vector_mask, Some(mask));
            assert_eq!(snapshot.selected_layer.as_deref(), Some(layer.id.as_str()));
            assert_eq!(
                snapshot.history.last().unwrap().label,
                "Remplissage — Dégradé"
            );

            let solid = Fill::Solid(Rgba8::rgb(30, 180, 90));
            state
                .apply(SessionCommand::SetLayerFill {
                    layer_id: layer.id.clone(),
                    fill: Some(solid.clone()),
                })
                .unwrap();
            assert_eq!(state.snapshot().layers[0].fill, Some(solid));
            state
                .apply(SessionCommand::SetLayerVectorMask {
                    layer_id: layer.id.clone(),
                    vector_mask: None,
                })
                .unwrap();
            assert!(state.snapshot().layers[0].vector_mask.is_none());
            state.apply(SessionCommand::Undo).unwrap();
            assert!(state.snapshot().layers[0].vector_mask.is_some());

            let raster = state
                .snapshot()
                .layers
                .into_iter()
                .find(|candidate| candidate.kind == LayerKind::Raster)
                .expect("calque raster");
            let error = state
                .apply(SessionCommand::SetLayerFill {
                    layer_id: raster.id,
                    fill: None,
                })
                .unwrap_err();
            assert_eq!(error.code, "not_fill_layer");
        }
    }
}
