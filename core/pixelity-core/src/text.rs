//! Modèle de calque texte (M7) : contenu, style typographique, alignement et
//! texte sur tracé. Le façonnage et la rasterisation sont délégués à
//! `pixelity-render-cpu` (`cosmic-text`/`swash`).

use crate::color::Rgba8;
use crate::vector::Vec2;

/// Alignement horizontal d'un bloc texte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextAlign {
    /// Aligné à gauche.
    #[default]
    Left,
    /// Centré.
    Center,
    /// Aligné à droite.
    Right,
    /// Justifié.
    Justify,
}

impl TextAlign {
    /// Libellé stable (`left`, `center`, `right`, `justify`).
    pub fn as_str(self) -> &'static str {
        match self {
            TextAlign::Left => "left",
            TextAlign::Center => "center",
            TextAlign::Right => "right",
            TextAlign::Justify => "justify",
        }
    }

    /// Parse.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "left" | "gauche" => TextAlign::Left,
            "center" | "centré" | "centre" => TextAlign::Center,
            "right" | "droite" => TextAlign::Right,
            "justify" | "justifié" => TextAlign::Justify,
            _ => return None,
        })
    }
}

/// Paramètres d'un calque texte.
#[derive(Clone, Debug, PartialEq)]
pub struct TextData {
    /// Contenu textuel (peut contenir des retours à la ligne).
    pub content: String,
    /// Famille de police (nom logique ou fichier de la bibliothèque).
    pub font_family: String,
    /// Corps en pixels.
    pub font_size: f32,
    /// Graisse (`300` Light … `900` Black).
    pub font_weight: u32,
    /// Couleur du texte.
    pub color: Rgba8,
    /// Alignement.
    pub align: TextAlign,
    /// Interlettrage en em.
    pub tracking: f32,
    /// Interligne en em.
    pub line_height: f32,
    /// Active les ligatures typographiques.
    pub ligatures: bool,
    /// Position du bloc dans le repère du calque (haut-gauche de la ligne de base).
    pub position: Vec2,
    /// Largeur maximale de retour à la ligne (`None` = pas de retour auto).
    pub max_width: Option<f32>,
    /// Calque vectoriel portant le tracé pour un texte sur tracé.
    pub path_layer_id: Option<String>,
    /// Départ le long du tracé `[0, 1]`.
    pub path_offset: f32,
    /// Inverse le sens de lecture le long du tracé.
    pub path_flip: bool,
    /// Espacement supplémentaire entre glyphes sur tracé (en em).
    pub path_spacing: f32,
}

impl TextData {
    /// Vrai si le texte est associé à un calque de tracé (identifiant non vide).
    pub fn is_on_path(&self) -> bool {
        self.path_layer_id
            .as_deref()
            .is_some_and(|identifier| !identifier.trim().is_empty())
    }

    /// Départ le long du tracé, borné dans `[0, 1]` (0 si non fini).
    pub fn path_offset_clamped(&self) -> f32 {
        if self.path_offset.is_finite() {
            self.path_offset.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

impl Default for TextData {
    fn default() -> Self {
        Self {
            content: "Texte".to_string(),
            font_family: "Inter".to_string(),
            font_size: 48.0,
            font_weight: 400,
            color: Rgba8::rgb(255, 255, 255),
            align: TextAlign::Left,
            tracking: 0.0,
            line_height: 1.2,
            ligatures: true,
            position: Vec2::new(0.0, 0.0),
            max_width: None,
            path_layer_id: None,
            path_offset: 0.0,
            path_flip: false,
            path_spacing: 0.0,
        }
    }
}
