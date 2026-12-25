//! Archive documentaire échangeable avec les adaptateurs d'E/S (M6).
//!
//! Représentation pure, sans dépendance de sérialisation : `pixelity-io`
//! l'encode dans le conteneur natif `.pixelity` (schéma hérité `.imgn`) et la journalise dans le WAL. Elle
//! contient tout l'état d'édition nécessaire à un aller-retour sans perte
//! (calques, contenu COW, masques, réglages, contrôles, recadrage, sélection,
//! profil, dimensions source), à l'exclusion de la pile d'historique et des
//! préférences d'interface. Les préférences persistantes sont décrites par
//! [`PersistedPreferences`] et stockées dans un fichier de configuration JSON
//! associé (voir `pixelity-io::pixelity`), sans modifier le schéma `.imgn` existant.

use std::sync::Arc;

use pixelity_core::{
    AppliedAdjustment, ContentMap, ControlStore, CropSpec, Document, Layer, TileGrid,
};

/// État documentaire complet sérialisable d'une session.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionArchive {
    /// Version de schéma du format `.pixelity` (ex. `1`).
    pub schema_version: u32,
    /// Document ouvert, s'il y en a un.
    pub document: Option<Document>,
    /// Calques, dans l'ordre d'affichage du panneau.
    pub layers: Vec<Layer>,
    /// Calque sélectionné explicitement.
    pub selected_layer: Option<String>,
    /// Contenu raster (tuiles) et masques des calques.
    pub content: ContentMap,
    /// Réglages appliqués au document.
    pub applied_adjustments: Vec<AppliedAdjustment>,
    /// Dérogations de contrôles (dont `adj:<instance>`).
    pub controls: ControlStore,
    /// Largeur de l'espace source.
    pub source_width: u32,
    /// Hauteur de l'espace source.
    pub source_height: u32,
    /// Recadrage non destructif actif.
    pub crop: Option<CropSpec>,
    /// Sélection active (masque de couverture), si présente.
    pub selection: Option<Arc<TileGrid>>,
    /// Contournement d'aperçu (avant/après).
    pub preview_bypass: bool,
}

impl Default for SessionArchive {
    fn default() -> Self {
        Self {
            schema_version: 1,
            document: None,
            layers: Vec::new(),
            selected_layer: None,
            content: ContentMap::new(),
            applied_adjustments: Vec::new(),
            controls: ControlStore::new(),
            source_width: 0,
            source_height: 0,
            crop: None,
            selection: None,
            preview_bypass: false,
        }
    }
}

/// Préférences persistantes de l'application, indépendantes du document.
///
/// Ce type sans dépendance de sérialisation sert de contrat entre l'état de
/// session (`pixelity-app`) et l'adaptateur de configuration JSON (`pixelity-io`).
/// `undo_depth` est inclus ici car il est exposé avec les préférences dans
/// l'instantané de session.
#[derive(Clone, Debug, PartialEq)]
pub struct PersistedPreferences {
    /// Enregistrement automatique activé.
    pub autosave: bool,
    /// Période d'enregistrement automatique, en secondes.
    pub autosave_seconds: u32,
    /// Profondeur maximale de l'historique.
    pub undo_depth: u32,
    /// Langue de l'interface.
    pub language: String,
    /// Nom du thème.
    pub theme_name: String,
    /// Interpolation d'affichage.
    pub interpolation: String,
    /// Curseur de pinceau visible.
    pub brush_cursor: bool,
    /// Côté du rail d'outils.
    pub tool_rail_side: String,
    /// Panneaux compacts.
    pub compact_panels: bool,
}

impl Default for PersistedPreferences {
    fn default() -> Self {
        let preferences = crate::session::Preferences::default();
        Self {
            autosave: preferences.autosave,
            autosave_seconds: preferences.autosave_seconds,
            undo_depth: pixelity_core::undo::DEFAULT_DEPTH,
            language: preferences.language,
            theme_name: preferences.theme_name,
            interpolation: preferences.interpolation,
            brush_cursor: preferences.brush_cursor,
            tool_rail_side: preferences.tool_rail_side,
            compact_panels: preferences.compact_panels,
        }
    }
}
