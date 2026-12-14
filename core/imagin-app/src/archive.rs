//! Archive documentaire échangeable avec les adaptateurs d'E/S (M6).
//!
//! Représentation pure, sans dépendance de sérialisation : `imagin-io`
//! l'encode dans le conteneur `.imgn` et la journalise dans le WAL. Elle
//! contient tout l'état d'édition nécessaire à un aller-retour sans perte
//! (calques, contenu COW, masques, réglages, contrôles, recadrage, sélection,
//! profil, dimensions source), à l'exclusion de la pile d'historique et des
//! préférences d'interface.

use std::sync::Arc;

use imagin_core::{
    AppliedAdjustment, ContentMap, ControlStore, CropSpec, Document, Layer, Rgba8, TileGrid,
};

/// État documentaire complet sérialisable d'une session.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionArchive {
    /// Version de schéma du format `.imgn` (ex. `1`).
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
    /// Couleur d'avant-plan de la session.
    pub foreground_color: Rgba8,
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
            foreground_color: Rgba8::new(0, 0, 0, 0),
            preview_bypass: false,
        }
    }
}
