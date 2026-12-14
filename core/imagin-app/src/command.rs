//! Commandes reçues par la session.
//!
//! Une commande = une intention utilisateur, exactement la surface de
//! `ImaginSession` côté Flutter. Elle est appliquée par l'acteur puis diffusée
//! sous forme d'événement contenant un instantané complet.

use imagin_core::{AdjustmentInfo, LayerKind, NewDocumentSpec, RecentDocument};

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
    /// Export demandé.
    Export,
}

/// Commande appliquée à l'état de session.
///
/// Les champs nommés reprennent les paramètres de la méthode correspondante de
/// `ImaginSession` ; leurs noms suffisent à documenter l'intention.
#[allow(missing_docs)]
#[derive(Clone, Debug, PartialEq)]
pub enum SessionCommand {
    /// Crée un document.
    CreateDocument(NewDocumentSpec),
    /// Ouvre un document récent.
    OpenRecent(RecentDocument),
    /// Ferme le document courant.
    CloseDocument,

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
    /// Inverse le verrouillage d'un calque.
    ToggleLayerLock(String),
    /// Inverse l'état déplié d'un groupe.
    ToggleLayerExpanded(String),
    /// Change l'opacité d'un calque.
    SetLayerOpacity { id: String, value: f32 },
    /// Change le mode de fusion d'un calque.
    SetLayerBlend { id: String, mode: String },
    /// Renomme un calque.
    RenameLayer { id: String, name: String },
    /// Ajoute un calque après le calque sélectionné.
    AddLayer { kind: LayerKind, name: String },
    /// Duplique un calque.
    DuplicateLayer(String),
    /// Supprime un calque.
    DeleteLayer(String),
    /// Ajoute un groupe en tête.
    AddGroup(String),
    /// Ajoute un masque à un calque.
    AddMask(String),
    /// Déplace un calque dans la pile.
    MoveLayer { id: String, delta: i32 },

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

    /// Applique un réglage.
    ApplyAdjustment(AdjustmentInfo),
    /// Retire un réglage.
    RemoveAdjustment(String),
    /// Active ou désactive un réglage.
    ToggleAdjustment(String),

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
