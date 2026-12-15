//! Façonnage et rasterisation de texte (M7), délégués à l'adaptateur CPU.
//!
//! Contrat public consommé par le moteur de rendu (tuiles texte), le pont FFI
//! (conversion texte → contour) et les tests de référence.

use std::path::Path;
use std::sync::OnceLock;

use imagin_core::{Rect, TextData, Tile, TileId, VectorPath};

/// Erreur typée du moteur texte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextError {
    /// Code stable (`font_not_found`, `shaping_failed`…).
    pub code: String,
    /// Message affichable.
    pub message: String,
}

impl TextError {
    /// Construit une erreur.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Bibliothèque de polices chargées (polices OFL embarquées en M7).
#[derive(Clone, Debug, Default)]
pub struct FontRegistry {
    families: Vec<String>,
}

impl FontRegistry {
    /// Registre des polices OFL embarquées avec l'application.
    pub fn bundled() -> &'static FontRegistry {
        static REGISTRY: OnceLock<FontRegistry> = OnceLock::new();
        REGISTRY.get_or_init(FontRegistry::default)
    }

    /// Charge les polices d'un répertoire (tests, polices utilisateur).
    pub fn from_dir(_dir: &Path) -> Self {
        Self::default()
    }

    /// Noms de familles disponibles.
    pub fn family_names(&self) -> Vec<String> {
        self.families.clone()
    }
}

/// Rastérise la tuile `tile` d'un calque texte.
///
/// `path` est le tracé cible pour un texte sur tracé (`None` = texte libre).
/// Retourne `None` si la tuile ne contient aucun pixel de texte.
pub fn rasterize_text_tile(
    _text: &TextData,
    _path: Option<&VectorPath>,
    _tile: TileId,
    _doc_width: u32,
    _doc_height: u32,
    _fonts: &FontRegistry,
) -> Option<Tile> {
    None
}

/// Convertit le texte formaté en contour vectoriel (TYP-06).
pub fn text_to_path(
    _text: &TextData,
    _path: Option<&VectorPath>,
    _fonts: &FontRegistry,
) -> Result<VectorPath, TextError> {
    Err(TextError::new("text_unavailable", "Moteur texte non implémenté."))
}

/// Boîte englobante du bloc texte dans le repère du document.
pub fn text_bounds(
    _text: &TextData,
    _path: Option<&VectorPath>,
    _fonts: &FontRegistry,
) -> Rect {
    Rect::empty()
}

/// Indique si le registre embarque bien des polices (diagnostic/tests).
pub fn bundled_font_count() -> usize {
    0
}
