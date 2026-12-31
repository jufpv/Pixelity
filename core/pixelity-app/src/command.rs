//! Commandes reçues par la session.
//!
//! Une commande = une intention utilisateur, exactement la surface de
//! `PixelitySession` côté Flutter. Elle est appliquée par l'acteur puis diffusée
//! sous forme d'événement contenant un instantané complet.

use std::collections::BTreeMap;
use std::sync::Arc;

use pixelity_core::{
    AdjustmentInfo, Affine, Fill, LayerKind, LayerStyle, NewDocumentSpec, RecentDocument, TextData,
    TileGrid, VectorData,
};

use crate::archive::{PersistedPreferences, SessionArchive};

/// Point flottant en coordonnées document (traits, lassos).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointF {
    /// Abscisse en pixels du document.
    pub x: f32,
    /// Ordonnée en pixels du document.
    pub y: f32,
}

impl PointF {
    /// Construit un point.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Valeur numérique de contrôle fournie avec un réglage appliqué (M5).
#[derive(Clone, Debug, PartialEq)]
pub struct ControlNumber {
    /// Identifiant du contrôle dans le descripteur.
    pub control_id: String,
    /// Valeur numérique explicite.
    pub value: f64,
}

/// Valeur de choix de contrôle fournie avec un réglage appliqué (M5).
#[derive(Clone, Debug, PartialEq)]
pub struct ControlChoice {
    /// Identifiant du contrôle dans le descripteur.
    pub control_id: String,
    /// Libellé de l'option choisie.
    pub value: String,
}

/// Nature du changement produit par une commande.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    /// Document créé, ouvert ou fermé.
    Document,
    /// Arbre de calques modifié.
    Layers,
    /// Historique modifié.
    History,
    /// Préférences d'affichage (règles, grille, repères, magnétisme).
    View,
    /// Outil actif modifié.
    Tool,
    /// Préférences persistantes (langue, thème, autosave…).
    Preferences,
    /// Valeurs de contrôles modifiées.
    Controls,
    /// Pile de réglages modifiée.
    Adjustments,
    /// Pixels peints, recadrage ou transformation de calque modifiés.
    Content,
    /// Sélection active modifiée.
    Selection,
}

/// Partie d'un nœud vectoriel ciblée par un glissement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodePart {
    /// Ancre du nœud.
    Anchor,
    /// Poignée entrante (relative à l'ancre).
    InHandle,
    /// Poignée sortante (relative à l'ancre).
    OutHandle,
}

/// Commande appliquée à l'état de session.
///
/// Les champs nommés reprennent les paramètres de la méthode correspondante de
/// `PixelitySession` ; leurs noms suffisent à documenter l'intention.
#[allow(missing_docs)]
#[derive(Clone, Debug, PartialEq)]
pub enum SessionCommand {
    /// Crée un document.
    CreateDocument(NewDocumentSpec),
    /// Redimensionne le canevas du document courant sans mettre à l'échelle
    /// les calques (contenu conservé à ses coordonnées).
    ResizeCanvas {
        /// Nouvelle largeur du canevas en pixels.
        width: u32,
        /// Nouvelle hauteur du canevas en pixels.
        height: u32,
    },
    /// Ouvre un document récent.
    OpenRecent(RecentDocument),
    /// Ouvre une archive documentaire complète (`.pixelity`, legacy `.imgn`, WAL, import, M6).
    OpenArchive(SessionArchive),
    /// Associe le document courant à un emplacement système (URI/chemin), ou
    /// `None` pour un projet temporaire non enregistré.
    SetDocumentLocation {
        /// Emplacement système ; `None` marque le projet comme temporaire.
        location: Option<String>,
    },
    /// Renomme le document courant (et son entrée récente) sans changer son
    /// contenu.
    RenameDocument {
        /// Nouveau nom affiché du document.
        name: String,
    },
    /// Ferme le document courant et supprime l'entrée récente s'il était
    /// temporaire (projet abandonné sans enregistrement).
    DiscardDocument,
    /// Ferme le document courant.
    CloseDocument,
    /// Restaure la liste des projets récents persistés et leurs archives.
    RestoreRecents {
        /// Entrées récentes dans l'ordre d'affichage.
        recents: Vec<RecentDocument>,
        /// Archives réelles indexées par nom de projet.
        archives: BTreeMap<String, SessionArchive>,
    },
    /// Restaure des préférences d'interface persistées (langue, thème, etc.).
    RestorePreferences(PersistedPreferences),

    /// Sélectionne un outil.
    SelectTool(String),

    /// Affiche ou masque les règles.
    ToggleRulers,
    /// Affiche ou masque la grille.
    ToggleGrid,
    /// Affiche ou masque les repères.
    ToggleGuides,
    /// Active ou désactive le magnétisme.
    ToggleSnap,
    /// Change d'espace de travail.
    SetWorkspace(String),

    /// Sélectionne un calque.
    SelectLayer(String),
    /// Inverse la visibilité d'un calque.
    ToggleLayerVisibility(String),
    /// Définit la visibilité d'un ensemble de calques (Masquer/Afficher).
    SetLayersVisibility { ids: Vec<String>, visible: bool },
    /// Inverse le verrouillage d'un calque.
    ToggleLayerLock(String),
    /// Inverse l'état déplié d'un groupe.
    ToggleLayerExpanded(String),
    /// Change l'opacité d'un calque.
    SetLayerOpacity { id: String, value: f32 },
    /// Change le mode de fusion d'un calque.
    SetLayerBlend { id: String, mode: String },
    /// Change l'opacité de remplissage d'un calque (sans affecter ses styles).
    SetLayerFillOpacity { id: String, value: f32 },
    /// Active ou désactive l'écrêtage d'un calque au calque de base inférieur.
    SetLayerClipping { id: String, clipping: bool },
    /// Remplace les paramètres du masque bitmap d'un calque.
    SetLayerMaskSettings {
        id: String,
        density: f32,
        feather: f32,
        inverted: bool,
        linked: bool,
        disabled: bool,
    },
    /// Renomme un calque.
    RenameLayer { id: String, name: String },
    /// Ajoute un calque après le calque sélectionné.
    AddLayer { kind: LayerKind, name: String },
    /// Ajoute un calque de remplissage (couleur unie ou dégradé), avec un
    /// masque vectoriel optionnel.
    AddFillLayer {
        /// Remplissage du calque.
        fill: Fill,
        /// Masque vectoriel optionnel (tracé définissant la forme).
        vector_mask: Option<VectorData>,
        /// Nom affiché ; `None` utilise « Remplissage ».
        name: Option<String>,
    },
    /// Définit ou efface le remplissage d'un calque `Fill`.
    SetLayerFill {
        /// Identifiant du calque.
        layer_id: String,
        /// Remplissage ; `None` le vide (le calque devient transparent).
        fill: Option<Fill>,
    },
    /// Définit ou efface le masque vectoriel d'un calque.
    SetLayerVectorMask {
        /// Identifiant du calque.
        layer_id: String,
        /// Masque vectoriel ; `None` le retire.
        vector_mask: Option<VectorData>,
    },
    /// Ajoute un calque pixel à partir de pixels importés (image ou tuiles).
    AddRasterLayer {
        /// Nom affiché du calque.
        name: String,
        /// Contenu raster importé (coordonnées locales du calque).
        tiles: Arc<TileGrid>,
        /// Placement du contenu dans le repère du document.
        transform: Affine,
    },
    /// Duplique un calque.
    DuplicateLayer(String),
    /// Duplique plusieurs calques en une seule intention d'historique.
    DuplicateLayers(Vec<String>),
    /// Supprime un calque.
    DeleteLayer(String),
    /// Supprime plusieurs calques en une seule intention d'historique.
    DeleteLayers(Vec<String>),
    /// Ajoute un groupe en tête.
    AddGroup(String),
    /// Crée un groupe et place le calque ciblé dedans.
    GroupLayer(String),
    /// Crée un groupe et y place tous les calques ciblés.
    GroupLayers(Vec<String>),
    /// Ajoute un masque à un calque.
    AddMask(String),
    /// Déplace un calque dans la pile.
    MoveLayer { id: String, delta: i32 },

    // --- sélections (M4) --------------------------------------------------
    /// Sélectionne un rectangle (coordonnées document source).
    SelectRectangle {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        feather: f32,
        mode: String,
        antialias: bool,
    },
    /// Sélectionne une ellipse inscrite dans un rectangle.
    SelectEllipse {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        feather: f32,
        mode: String,
        antialias: bool,
    },
    /// Sélection au lasso libre.
    SelectLasso {
        points: Vec<PointF>,
        smooth: f32,
        feather: f32,
        mode: String,
        antialias: bool,
    },
    /// Sélection polygonale (lasso polygonal).
    SelectPolygon {
        points: Vec<PointF>,
        feather: f32,
        mode: String,
        antialias: bool,
    },
    /// Baguette magique en un point du document.
    MagicWand {
        x: i32,
        y: i32,
        tolerance: f32,
        contiguous: bool,
        sample_all: bool,
        feather: f32,
        mode: String,
    },
    /// Sélection par plage de couleurs autour du pixel cliqué.
    ColorRangeSelect {
        x: i32,
        y: i32,
        range: f32,
        smoothness: f32,
        sample_all: bool,
        mode: String,
    },
    /// Début d'une sélection par couleur interactive (aperçu live).
    BeginColorSelection {
        x: i32,
        y: i32,
        tolerance: f32,
        mode: String,
    },
    /// Met à jour la tolérance de la sélection par couleur interactive.
    UpdateColorSelection { tolerance: f32 },
    /// Valide la sélection par couleur interactive (une seule entrée).
    EndColorSelection { tolerance: f32 },
    /// Annule la prévisualisation de sélection par couleur.
    CancelColorSelection,
    /// Inverse la sélection active.
    InvertSelection,
    /// Adoucit le contour de la sélection active.
    FeatherSelection { radius: f32 },
    /// Dilate la sélection active.
    GrowSelection { radius: i32 },
    /// Contracte la sélection active.
    ShrinkSelection { radius: i32 },
    /// Efface la sélection active.
    ClearSelection,
    /// Convertit la sélection active en masque bitmap du calque.
    MaskFromSelection { layer_id: String },

    // --- peinture (M4) ----------------------------------------------------
    /// Démarre un trait avec l'outil actif (pinceau ou gomme).
    BeginStroke {
        x: f32,
        y: f32,
        pressure: f32,
        tilt_x: f32,
        tilt_y: f32,
    },
    /// Poursuit le trait en cours.
    UpdateStroke {
        x: f32,
        y: f32,
        pressure: f32,
        tilt_x: f32,
        tilt_y: f32,
    },
    /// Termine le trait en cours (une entrée d'historique coalescée).
    EndStroke,
    /// Annule le trait en cours sans créer ni modifier d'entrée d'historique.
    CancelStroke,
    /// Remplissage par diffusion au point cliqué (couleur et opacité lues
    /// dans les contrôles `tool:fill`).
    FloodFill {
        x: f32,
        y: f32,
        tolerance: f32,
        contiguous: bool,
        sample_all: bool,
    },
    /// Démarre un remplissage interactif : capture la base du calque cible,
    /// les paramètres figés et applique une première prévisualisation.
    BeginFloodFill {
        x: f32,
        y: f32,
        tolerance: f32,
        contiguous: bool,
        sample_all: bool,
    },
    /// Met à jour la prévisualisation du remplissage interactif en cours.
    UpdateFloodFill { tolerance: f32 },
    /// Valide le remplissage interactif en cours (une seule entrée d'historique).
    EndFloodFill { tolerance: f32 },
    /// Annule le remplissage interactif en cours et restaure le calque d'origine.
    CancelFloodFill,

    // --- recadrage et transformation (M4) ---------------------------------
    /// Applique un recadrage non destructif avec redressement (coordonnées
    /// exprimées dans le document affiché courant).
    ApplyCrop {
        x: f32,
        y: f32,
        width: u32,
        height: u32,
        angle_degrees: f32,
    },
    /// Rétablit le canevas source entier (annule le recadrage actif).
    ClearCrop,

    // --- actions automatiques classiques (M8) -----------------------------
    /// Amélioration automatique (AIM-03) : analyse le document courant et
    /// ajoute des réglages M5 non destructifs en une seule entrée d'historique.
    AutoEnhance {
        /// Amplitude globale `[0, 1]`.
        strength: f32,
        /// Limite l'écrêtage des hautes lumières et des ombres.
        preserve_tone: bool,
    },
    /// Suppression de fond automatique (AIM-02) : produit un masque de calque
    /// doux et éditable sans modifier les pixels sources.
    RemoveBackground {
        /// Calque raster cible.
        layer_id: String,
        /// Tolérance de distance OKLab au modèle de fond `[0,02, 0,4]`.
        tolerance: f32,
        /// Raffinement guidé des bords.
        edge_refine: bool,
        /// Adoucissement gaussien final en pixels `[0, 4]`.
        feather: f32,
        /// Analyser le composite visible au lieu du calque seul.
        sample_all: bool,
    },
    /// Recadrage et redressement automatiques (AIM-05), non destructifs.
    AutoCrop {
        /// Angle imposé en degrés ; `None` détecte l'horizon automatiquement.
        angle_degrees: Option<f32>,
        /// Rogner les bords uniformes et appliquer le rectangle inscrit.
        auto_crop: bool,
        /// Proportions du catalogue (`Libre`, `Original`, `1:1`, `4:3`, `3:2`,
        /// `16:9`, `9:16`).
        ratio: String,
    },
    /// Super-résolution classique (AIM-01) du document courant.
    SuperResolution {
        /// Facteur `×1,5`, `×2`, `×3` ou `×4`.
        factor: f32,
        /// Débruitage classique léger avant agrandissement.
        denoise: bool,
        /// Conservé pour M11 ; sans effet en M8.
        face: bool,
        /// `Local` en M8 ; `Serveur` est refusé.
        engine: String,
    },
    /// Rogne le calque sélectionné (masque rectangulaire) sans modifier les
    /// dimensions du document.
    CropLayers {
        x: f32,
        y: f32,
        width: u32,
        height: u32,
    },
    /// Définit la transformation affine d'un calque.
    SetLayerTransform { id: String, transform: Affine },
    /// Définit en une seule transaction les transformations de plusieurs
    /// calques (redimensionnement/rotation d'une sélection multiple).
    SetLayersTransform { transforms: Vec<(String, Affine)> },
    /// Démarre un geste de déplacement interactif coalescé (un seul historique).
    BeginLayerTransform { id: String },
    /// Démarre un déplacement interactif groupé de plusieurs calques.
    BeginLayersTransform { ids: Vec<String> },
    /// Met à jour le déplacement cumulé du geste en cours (coordonnées
    /// affichées, comme `TranslateLayer`).
    UpdateLayerTransform { id: String, dx: f32, dy: f32 },
    /// Termine le geste de déplacement interactif.
    EndLayerTransform,
    /// Annule le geste de déplacement interactif et restaure la transformation
    /// initiale.
    CancelLayerTransform,
    /// Translate un calque (coordonnées source).
    TranslateLayer { id: String, dx: f32, dy: f32 },
    /// Retourne horizontalement ou verticalement un calque autour de son centre.
    FlipLayer { id: String, horizontal: bool },
    /// Tourne un calque autour de son centre (degrés, sens horaire écran).
    RotateLayer { id: String, degrees: f32 },
    /// Remet la transformation d'un calque à l'identité.
    ResetLayerTransform { id: String },
    /// Démarre (ou poursuit) une déformation par grille 3×3 sur un calque
    /// raster. La base du calque est figée jusqu'à validation ou annulation.
    BeginLayerWarp { layer_id: String },
    /// Met à jour l'aperçu de la déformation avec les neuf points de contrôle
    /// en coordonnées document (ligne par ligne, haut-gauche → bas-droite).
    UpdateLayerWarp {
        layer_id: String,
        points: Vec<PointF>,
    },
    /// Valide la déformation en cours : une seule entrée d'historique.
    CommitLayerWarp,
    /// Annule la déformation en cours et restaure la base du calque.
    CancelLayerWarp,

    /// Enregistre une valeur numérique de contrôle.
    SetNumber {
        owner_id: String,
        control_id: String,
        value: f64,
    },
    /// Enregistre une valeur de choix de contrôle.
    SetChoice {
        owner_id: String,
        control_id: String,
        value: String,
    },
    /// Réinitialise les contrôles d'un propriétaire.
    ResetOwner(String),
    /// Applique atomiquement des dérogations à un propriétaire : supprime
    /// d'abord les contrôles listés dans `remove`, puis écrit `numbers` et
    /// `choices`. Les contrôles non mentionnés sont conservés.
    ///
    /// Sert notamment aux réglages PSD structurés (courbes à points variables)
    /// qui doivent retirer les clés obsolètes sans perdre les contrôles
    /// standard du même propriétaire.
    SetControls {
        owner_id: String,
        numbers: Vec<ControlNumber>,
        choices: Vec<ControlChoice>,
        remove: Vec<String>,
    },

    /// Applique un réglage.
    ApplyAdjustment(AdjustmentInfo),
    // --- vecteur, texte et styles de calque (M7) --------------------------
    /// Ajoute un calque vectoriel au-dessus du calque sélectionné.
    AddVectorLayer {
        /// Données vectorielles initiales.
        data: VectorData,
        /// Nom affiché optionnel (nom par défaut dérivé de la forme sinon).
        name: Option<String>,
    },
    /// Ajoute un groupe de calques vectoriels issu d'un SVG (styles multiples).
    AddVectorGroup {
        /// Nom du groupe.
        name: String,
        /// Calques enfants dans l'ordre de peinture (du fond vers le premier
        /// plan) avec leur nom suggéré et leurs données vectorielles.
        layers: Vec<(String, VectorData)>,
    },
    /// Remplace les données vectorielles d'un calque vectoriel.
    UpdateVectorLayer {
        /// Identifiant du calque.
        id: String,
        /// Nouvelles données vectorielles.
        data: VectorData,
    },
    /// Fusionne géométriquement les sous-tracés d'un calque vectoriel.
    MergeVectorPaths {
        /// Calque vectoriel dont les tracés sont fusionnés.
        id: String,
    },
    /// Applique une opération booléenne entre deux calques vectoriels.
    ///
    /// La session calcule le résultat via son noyau géométrique injecté, met
    /// à jour le calque de base et retire le second.
    BooleanVectorLayers {
        /// Calque de base qui reçoit le résultat.
        base_id: String,
        /// Calque opérande retiré après l'opération.
        other_id: String,
        /// Nom stable de l'opération (`union`, `subtract`, `intersect`, `exclude`).
        operation: String,
    },
    /// Démarre une édition de nœuds coalescée (une seule entrée d'historique).
    BeginNodeEdit {
        /// Calque vectoriel édité.
        layer_id: String,
    },
    /// Met à jour le glissement de nœud/poignée en cours (coordonnées locales).
    UpdateNodeDrag {
        /// Calque vectoriel édité.
        layer_id: String,
        /// Index du sous-tracé.
        subpath: u32,
        /// Index du nœud.
        node: u32,
        /// Partie ciblée.
        part: NodePart,
        /// Position locale de l'ancre ou de la poignée (absolue).
        x: f32,
        /// Ordonnée locale.
        y: f32,
    },
    /// Termine l'édition de nœuds en cours.
    EndNodeEdit,
    /// Annule l'édition de nœuds en cours sans historique.
    CancelNodeEdit,
    /// Supprime un nœud d'un sous-tracé.
    DeleteNode {
        /// Calque vectoriel.
        layer_id: String,
        /// Index du sous-tracé.
        subpath: u32,
        /// Index du nœud.
        node: u32,
    },
    /// Insère un nœud au milieu du segment qui suit `node`.
    InsertNode {
        /// Calque vectoriel.
        layer_id: String,
        /// Index du sous-tracé.
        subpath: u32,
        /// Index du nœud de départ du segment.
        node: u32,
    },
    /// Fait tourner un nœud entre coin, lisse symétrique et poignées
    /// indépendantes.
    SetNodeSmooth {
        /// Calque vectoriel.
        layer_id: String,
        /// Index du sous-tracé.
        subpath: u32,
        /// Index du nœud.
        node: u32,
    },
    /// Positionne précisément l'ancre d'un nœud (coordonnées locales).
    SetNodePosition {
        /// Calque vectoriel.
        layer_id: String,
        /// Index du sous-tracé.
        subpath: u32,
        /// Index du nœud.
        node: u32,
        /// Abscisse locale de l'ancre.
        x: f32,
        /// Ordonnée locale de l'ancre.
        y: f32,
    },
    /// Définit le rayon d'un coin arrondi : convertit un coin droit en deux
    /// nœuds tangents ou ajuste un arrondi existant (rayon 0 : coin net).
    RoundNodeCorner {
        /// Calque vectoriel.
        layer_id: String,
        /// Index du sous-tracé.
        subpath: u32,
        /// Index du nœud formant le coin.
        node: u32,
        /// Rayon du congé en pixels locaux.
        radius: f32,
    },
    /// Ajoute une forme comme sous-tracé d'un calque vectoriel existant.
    AppendShapeToVectorLayer {
        /// Calque vectoriel cible.
        layer_id: String,
        /// Forme en coordonnées document (convertie en local par la session).
        shape: pixelity_core::ShapeGeometry,
        /// Remplissage (couleur unie ou dégradé déjà calculé en local).
        fill: Option<pixelity_core::Fill>,
        /// Contour (couleur unie ou dégradé déjà calculé en local).
        stroke: Option<pixelity_core::PathStroke>,
    },
    /// Applique un remplissage (couleur ou dégradé) au calque vectoriel.
    SetVectorFill {
        /// Calque vectoriel cible.
        layer_id: String,
        /// Nouveau remplissage ; `None` l'efface.
        fill: Option<pixelity_core::Fill>,
    },
    /// Applique un contour (couleur ou dégradé) au calque vectoriel.
    SetVectorStroke {
        /// Calque vectoriel cible.
        layer_id: String,
        /// Nouveau contour ; `None` l'efface.
        stroke: Option<pixelity_core::PathStroke>,
    },
    /// Ajoute un calque texte au-dessus du calque sélectionné.
    AddTextLayer(TextData),
    /// Met à jour le contenu et le style d'un calque texte.
    UpdateTextLayer {
        /// Identifiant du calque.
        id: String,
        /// Nouvelles données typographiques.
        data: TextData,
    },
    /// Convertit un calque texte en calque vectoriel (contour des glyphes).
    ConvertTextToVector {
        /// Identifiant du calque texte.
        id: String,
    },
    /// Convertit des calques non Pixel en calques Pixel (« Tramer »).
    TramerLayers {
        /// Identifiants des calques à convertir.
        layer_ids: Vec<String>,
    },
    /// Démarre le redimensionnement interactif de la boîte d'un calque texte.
    BeginTextFrameResize {
        /// Identifiant du calque texte.
        id: String,
    },
    /// Met à jour la boîte texte pendant le geste (coalescé en une entrée).
    UpdateTextFrameResize {
        /// Identifiant du calque texte.
        id: String,
        /// Coin haut-gauche local de la boîte.
        x: f32,
        /// Coin haut-gauche local de la boîte.
        y: f32,
        /// Largeur locale de la boîte.
        width: f32,
        /// Hauteur locale de la boîte.
        height: f32,
    },
    /// Termine le redimensionnement interactif de la boîte texte.
    EndTextFrameResize,
    /// Annule le redimensionnement interactif de la boîte texte.
    CancelTextFrameResize,
    /// Définit ou efface le style non destructif d'un calque.
    SetLayerStyle {
        /// Identifiant du calque.
        id: String,
        /// Style (un style vide est normalisé à `None`).
        style: Option<LayerStyle>,
    },

    /// Applique un réglage et fixe immédiatement des dérogations de contrôles
    /// numériques et de choix sur la nouvelle instance (M5).
    ApplyAdjustmentWithControls {
        /// Métadonnées du réglage à appliquer.
        info: AdjustmentInfo,
        /// Dérogations numériques initiales.
        numbers: Vec<ControlNumber>,
        /// Dérogations de choix initiales.
        choices: Vec<ControlChoice>,
    },
    /// Active ou désactive le contournement des réglages pour la comparaison
    /// avant/après (M5).
    SetPreviewBypass(bool),
    /// Change le profil colorimétrique du document (M5).
    SetDocumentProfile(String),
    /// Retire un réglage.
    RemoveAdjustment(String),
    /// Active ou désactive un réglage.
    ToggleAdjustment(String),

    // --- effets non destructifs (M8) --------------------------------------
    /// Ajoute un effet (valeurs par défaut du catalogue) à la pile d'un calque.
    AddEffect {
        /// Identifiant du calque cible.
        layer_id: String,
        /// Identifiant catalogue de l'effet.
        effect_id: String,
    },
    /// Retire un effet de la pile d'un calque et efface ses contrôles.
    RemoveEffect {
        /// Identifiant du calque cible.
        layer_id: String,
        /// Identifiant d'instance de l'effet (`effect:<instance_id>`).
        instance_id: String,
    },
    /// Active ou désactive un effet de la pile d'un calque.
    ToggleEffect {
        /// Identifiant du calque cible.
        layer_id: String,
        /// Identifiant d'instance de l'effet.
        instance_id: String,
    },
    /// Déplace un effet dans la pile ordonnée d'un calque.
    MoveEffect {
        /// Identifiant du calque cible.
        layer_id: String,
        /// Identifiant d'instance de l'effet.
        instance_id: String,
        /// Déplacement relatif (positif = vers la fin de la pile d'application).
        delta: i32,
    },
    /// Applique définitivement les effets d'un calque raster dans ses tuiles et
    /// vide sa pile d'effets (action réversible par l'historique).
    RasterizeEffects {
        /// Identifiant du calque cible.
        layer_id: String,
    },

    /// Annule.
    Undo,
    /// Rétablit.
    Redo,
    /// Saute à un état d'historique.
    JumpHistory(i64),
    /// Journalise une action déclenchée par l'UI.
    PushHistory { label: String, icon: String },

    /// Active ou désactive l'enregistrement automatique.
    SetAutosave(bool),
    /// Change la période d'enregistrement automatique.
    SetAutosaveSeconds(u32),
    /// Change la profondeur d'historique.
    SetUndoDepth(u32),
    /// Change la langue.
    SetLanguage(String),
    /// Change le thème.
    SetThemeName(String),
    /// Change l'interpolation d'affichage.
    SetInterpolation(String),
    /// Affiche ou masque le curseur de pinceau.
    SetBrushCursor(bool),
    /// Change le côté du rail d'outils.
    SetToolRailSide(String),
    /// Active ou désactive les panneaux compacts.
    SetCompactPanels(bool),
}
