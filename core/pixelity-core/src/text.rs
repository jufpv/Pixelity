//! Modèle de document des calques texte.
//!
//! Pixelity expose un seul mode d'édition : une **boîte texte** délimitée qui
//! revient automatiquement à la ligne et masque ou laisse déborder le contenu
//! verticalement sans jamais mettre à l'échelle les glyphes. Le modèle conserve
//! néanmoins les propriétés nécessaires à une future compatibilité PSD :
//! origine sémantique Point/Paragraph, ancrage ponctuel d'origine, styles de
//! caractères et de paragraphes par plages. Le façonnage et la rastérisation
//! restent entièrement délégués à `pixelity-render-cpu`.

use crate::color::Rgba8;
use crate::geom::Rect;
use crate::vector::Vec2;

/// Dimensions par défaut d'une nouvelle boîte texte, en pixels document.
pub const DEFAULT_TEXT_BOX_WIDTH: f32 = 320.0;
/// Hauteur par défaut d'une nouvelle boîte texte, en pixels document.
pub const DEFAULT_TEXT_BOX_HEIGHT: f32 = 160.0;

/// Alignement horizontal d'un paragraphe.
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

/// Sens d'écriture de base d'un paragraphe (compatibilité PSD).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextDirection {
    /// Gauche à droite.
    #[default]
    Ltr,
    /// Droite à gauche.
    Rtl,
}

impl TextDirection {
    /// Libellé stable.
    pub fn as_str(self) -> &'static str {
        match self {
            TextDirection::Ltr => "ltr",
            TextDirection::Rtl => "rtl",
        }
    }

    /// Parse.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "ltr" | "left-to-right" => TextDirection::Ltr,
            "rtl" | "right-to-left" => TextDirection::Rtl,
            _ => return None,
        })
    }
}

/// Origine sémantique d'un calque texte.
///
/// L'interface Pixelity édite toujours une boîte délimitée ; cette distinction
/// est conservée pour ne pas perdre l'information lors de futurs échanges PSD.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextOrigin {
    /// Texte ponctuel à l'origine (ancré en un point, sans boîte PSD).
    Point,
    /// Texte de paragraphe à l'origine (zone de texte PSD).
    #[default]
    Paragraph,
}

impl TextOrigin {
    /// Libellé stable.
    pub fn as_str(self) -> &'static str {
        match self {
            TextOrigin::Point => "point",
            TextOrigin::Paragraph => "paragraph",
        }
    }

    /// Parse.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "point" | "pointText" => TextOrigin::Point,
            "paragraph" | "box" | "boxText" => TextOrigin::Paragraph,
            _ => return None,
        })
    }
}

/// Comportement du contenu qui dépasse la hauteur de la boîte texte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextOverflow {
    /// Le texte est visible au-delà de la boîte.
    Visible,
    /// Le texte est découpé aux limites de la boîte.
    #[default]
    Clip,
}

impl TextOverflow {
    /// Libellé stable.
    pub fn as_str(self) -> &'static str {
        match self {
            TextOverflow::Visible => "visible",
            TextOverflow::Clip => "clip",
        }
    }

    /// Parse.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "visible" | "overflow" => TextOverflow::Visible,
            "clip" | "hidden" => TextOverflow::Clip,
            _ => return None,
        })
    }
}

/// Plage de texte exprimée en unités de code UTF-16 (convention PSD).
///
/// Les conversions vers les indices d'octets du moteur de rendu sont faites
/// par le moteur texte ; le modèle documentaire reste ainsi sans perte pour
/// les caractères hors BMP.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextRange {
    /// Début de la plage en unités UTF-16.
    pub start: u32,
    /// Longueur de la plage en unités UTF-16.
    pub length: u32,
}

impl TextRange {
    /// Construit une plage.
    pub const fn new(start: u32, length: u32) -> Self {
        Self { start, length }
    }

    /// Fin exclusive de la plage.
    pub const fn end(self) -> u32 {
        self.start.saturating_add(self.length)
    }

    /// Vrai si la plage est vide.
    pub const fn is_empty(self) -> bool {
        self.length == 0
    }
}

/// Style de caractère complet (base ou surcharge de plage).
#[derive(Clone, Debug, PartialEq)]
pub struct TextCharacterStyle {
    /// Famille de police.
    pub font_family: String,
    /// Corps en pixels.
    pub font_size: f32,
    /// Graisse (`300` … `900`).
    pub font_weight: u32,
    /// Italique.
    pub italic: bool,
    /// Couleur du texte.
    pub color: Rgba8,
    /// Interlettrage en em.
    pub tracking: f32,
    /// Crénage supplémentaire en em (0 = naturel).
    pub kerning: f32,
    /// Décalage de ligne de base en pixels.
    pub baseline_shift: f32,
    /// Échelle horizontale (1 = normale).
    pub horizontal_scale: f32,
    /// Échelle verticale (1 = normale).
    pub vertical_scale: f32,
    /// Active les ligatures typographiques.
    pub ligatures: bool,
    /// Souligné.
    pub underline: bool,
    /// Barré.
    pub strikethrough: bool,
}

impl Default for TextCharacterStyle {
    fn default() -> Self {
        Self {
            font_family: "Inter".to_string(),
            font_size: 48.0,
            font_weight: 400,
            italic: false,
            color: Rgba8::rgb(255, 255, 255),
            tracking: 0.0,
            kerning: 0.0,
            baseline_shift: 0.0,
            horizontal_scale: 1.0,
            vertical_scale: 1.0,
            ligatures: true,
            underline: false,
            strikethrough: false,
        }
    }
}

/// Style de paragraphe complet (base ou surcharge de plage).
#[derive(Clone, Debug, PartialEq)]
pub struct TextParagraphStyle {
    /// Alignement horizontal.
    pub align: TextAlign,
    /// Interligne en em.
    pub line_height: f32,
    /// Espace avant le paragraphe en pixels.
    pub space_before: f32,
    /// Espace après le paragraphe en pixels.
    pub space_after: f32,
    /// Retrait de première ligne en pixels (négatif = pendante).
    pub first_line_indent: f32,
    /// Retrait de début de paragraphe en pixels.
    pub start_indent: f32,
    /// Retrait de fin de paragraphe en pixels.
    pub end_indent: f32,
    /// Césure automatique (propriété conservée pour PSD).
    pub hyphenation: bool,
    /// Sens de base du paragraphe.
    pub direction: TextDirection,
}

impl Default for TextParagraphStyle {
    fn default() -> Self {
        Self {
            align: TextAlign::Left,
            line_height: 1.2,
            space_before: 0.0,
            space_after: 0.0,
            first_line_indent: 0.0,
            start_indent: 0.0,
            end_indent: 0.0,
            hyphenation: false,
            direction: TextDirection::Ltr,
        }
    }
}

/// Surcharge de style de caractère sur une plage de texte.
#[derive(Clone, Debug, PartialEq)]
pub struct TextCharacterRun {
    /// Plage couverte (unités UTF-16).
    pub range: TextRange,
    /// Style de caractère appliqué à la plage.
    pub style: TextCharacterStyle,
}

/// Surcharge de style de paragraphe sur une plage de texte.
#[derive(Clone, Debug, PartialEq)]
pub struct TextParagraphRun {
    /// Plage couverte (unités UTF-16).
    pub range: TextRange,
    /// Style de paragraphe appliqué.
    pub style: TextParagraphStyle,
}

/// Paramètres d'un calque texte.
#[derive(Clone, Debug, PartialEq)]
pub struct TextData {
    /// Contenu textuel (peut contenir des retours à la ligne).
    pub content: String,
    /// Coin haut-gauche de la boîte texte dans le repère du calque.
    pub position: Vec2,
    /// Largeur délimitée de la boîte texte en pixels.
    pub box_width: f32,
    /// Hauteur délimitée de la boîte texte en pixels.
    pub box_height: f32,
    /// Comportement du débordement vertical.
    pub overflow: TextOverflow,
    /// Famille de police (style de base).
    pub font_family: String,
    /// Corps en pixels (style de base).
    pub font_size: f32,
    /// Graisse (`300` Light … `900` Black) (style de base).
    pub font_weight: u32,
    /// Italique (style de base).
    pub italic: bool,
    /// Couleur du texte (style de base).
    pub color: Rgba8,
    /// Alignement (style de paragraphe de base).
    pub align: TextAlign,
    /// Interlettrage en em (style de base).
    pub tracking: f32,
    /// Crénage en em (style de base).
    pub kerning: f32,
    /// Décalage de ligne de base en pixels (style de base).
    pub baseline_shift: f32,
    /// Échelle horizontale des glyphes (style de base).
    pub horizontal_scale: f32,
    /// Échelle verticale des glyphes (style de base).
    pub vertical_scale: f32,
    /// Interligne en em (style de paragraphe de base).
    pub line_height: f32,
    /// Active les ligatures typographiques.
    pub ligatures: bool,
    /// Souligné (style de base).
    pub underline: bool,
    /// Barré (style de base).
    pub strikethrough: bool,
    /// Espace avant paragraphe en pixels (style de base).
    pub space_before: f32,
    /// Espace après paragraphe en pixels (style de base).
    pub space_after: f32,
    /// Retrait de première ligne en pixels (style de base).
    pub first_line_indent: f32,
    /// Retrait de début en pixels (style de base).
    pub start_indent: f32,
    /// Retrait de fin en pixels (style de base).
    pub end_indent: f32,
    /// Césure automatique (style de base).
    pub hyphenation: bool,
    /// Sens de base des paragraphes.
    pub direction: TextDirection,
    /// Origine sémantique PSD conservée (Point ou Paragraph).
    pub origin: TextOrigin,
    /// Ancre d'origine d'un texte ponctuel converti en boîte.
    pub point_origin: Option<Vec2>,
    /// Surcharges de style de caractère par plage.
    pub character_runs: Vec<TextCharacterRun>,
    /// Surcharges de style de paragraphe par plage.
    pub paragraph_runs: Vec<TextParagraphRun>,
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
    /// Vrai si le texte est associé à un calque de tracé.
    pub fn is_on_path(&self) -> bool {
        self.path_layer_id
            .as_deref()
            .is_some_and(|identifier| !identifier.trim().is_empty())
    }

    /// Départ le long du tracé, borné à `[0, 1]`.
    pub fn path_offset_clamped(&self) -> f32 {
        if self.path_offset.is_finite() {
            self.path_offset.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Rectangle de la boîte texte dans le repère local du calque.
    pub fn box_rect(&self) -> Rect {
        let x = if self.position.x.is_finite() {
            self.position.x.floor() as i32
        } else {
            0
        };
        let y = if self.position.y.is_finite() {
            self.position.y.floor() as i32
        } else {
            0
        };
        let width = if self.box_width.is_finite() {
            self.box_width.max(1.0).ceil() as i32
        } else {
            DEFAULT_TEXT_BOX_WIDTH as i32
        };
        let height = if self.box_height.is_finite() {
            self.box_height.max(1.0).ceil() as i32
        } else {
            DEFAULT_TEXT_BOX_HEIGHT as i32
        };
        Rect::new(x, y, width, height)
    }

    /// Style de caractère de base dérivé des champs plats.
    pub fn base_character_style(&self) -> TextCharacterStyle {
        TextCharacterStyle {
            font_family: self.font_family.clone(),
            font_size: self.font_size,
            font_weight: self.font_weight,
            italic: self.italic,
            color: self.color,
            tracking: self.tracking,
            kerning: self.kerning,
            baseline_shift: self.baseline_shift,
            horizontal_scale: self.horizontal_scale,
            vertical_scale: self.vertical_scale,
            ligatures: self.ligatures,
            underline: self.underline,
            strikethrough: self.strikethrough,
        }
    }

    /// Style de paragraphe de base dérivé des champs plats.
    pub fn base_paragraph_style(&self) -> TextParagraphStyle {
        TextParagraphStyle {
            align: self.align,
            line_height: self.line_height,
            space_before: self.space_before,
            space_after: self.space_after,
            first_line_indent: self.first_line_indent,
            start_indent: self.start_indent,
            end_indent: self.end_indent,
            hyphenation: self.hyphenation,
            direction: self.direction,
        }
    }
}

impl Default for TextData {
    fn default() -> Self {
        Self {
            content: "Texte".to_string(),
            position: Vec2::new(0.0, 0.0),
            box_width: DEFAULT_TEXT_BOX_WIDTH,
            box_height: DEFAULT_TEXT_BOX_HEIGHT,
            overflow: TextOverflow::Clip,
            font_family: "Inter".to_string(),
            font_size: 48.0,
            font_weight: 400,
            italic: false,
            color: Rgba8::rgb(255, 255, 255),
            align: TextAlign::Left,
            tracking: 0.0,
            kerning: 0.0,
            baseline_shift: 0.0,
            horizontal_scale: 1.0,
            vertical_scale: 1.0,
            line_height: 1.2,
            ligatures: true,
            underline: false,
            strikethrough: false,
            space_before: 0.0,
            space_after: 0.0,
            first_line_indent: 0.0,
            start_indent: 0.0,
            end_indent: 0.0,
            hyphenation: false,
            direction: TextDirection::Ltr,
            origin: TextOrigin::Paragraph,
            point_origin: None,
            character_runs: Vec::new(),
            paragraph_runs: Vec::new(),
            path_layer_id: None,
            path_offset: 0.0,
            path_flip: false,
            path_spacing: 0.0,
        }
    }
}
