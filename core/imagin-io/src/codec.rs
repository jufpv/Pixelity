//! Codecs d'images, EXIF, orientation et ICC (M6).
//!
//! Contrat public consommé par le pont FFI. L'implémentation réelle est livrée
//! par l'adaptateur (`image`, `heif-oxide`, `kamadak-exif`).

use crate::{IoError, IoResult};

/// Format d'image reconnu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// WebP.
    WebP,
    /// TIFF.
    Tiff,
    /// HEIC/HEIF.
    Heic,
}

impl ImageFormat {
    /// Extension canonique sans point.
    pub fn extension(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            ImageFormat::WebP => "webp",
            ImageFormat::Tiff => "tif",
            ImageFormat::Heic => "heic",
        }
    }

    /// Type MIME canonique.
    pub fn mime(self) -> &'static str {
        match self {
            ImageFormat::Png => "image/png",
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::WebP => "image/webp",
            ImageFormat::Tiff => "image/tiff",
            ImageFormat::Heic => "image/heic",
        }
    }

    /// Parse un format depuis un nom de format ou une extension.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "png" => Some(ImageFormat::Png),
            "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
            "webp" => Some(ImageFormat::WebP),
            "tif" | "tiff" => Some(ImageFormat::Tiff),
            "heic" | "heif" => Some(ImageFormat::Heic),
            _ => None,
        }
    }
}

/// Métadonnées extraites d'une image.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageMetadata {
    /// Format détecté.
    pub format: ImageFormat,
    /// Largeur après application de l'orientation EXIF.
    pub width: u32,
    /// Hauteur après application de l'orientation EXIF.
    pub height: u32,
    /// Orientation EXIF d'origine (`1..=8`, 1 par défaut).
    pub orientation: u16,
    /// Résolution en points par pouce, si déclarée.
    pub resolution_dpi: Option<f32>,
    /// Libellé de profil colorimétrique reconnu (`sRGB`, `Display P3`…).
    pub color_space: Option<String>,
    /// Octets bruts du profil ICC éventuellement embarqué.
    pub icc_profile: Option<Vec<u8>>,
    /// Entrées EXIF lisibles (`tag: valeur`), triées.
    pub exif: Vec<(String, String)>,
}

/// Image décodée en RGBA8 non prémultiplié, orientation déjà appliquée.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedImage {
    /// Largeur (après orientation).
    pub width: u32,
    /// Hauteur (après orientation).
    pub height: u32,
    /// Pixels RGBA8 ligne par ligne.
    pub pixels: Vec<u8>,
    /// Métadonnées (dimensions cohérentes avec l'orientation appliquée).
    pub metadata: ImageMetadata,
}

/// Options d'encodage.
#[derive(Clone, Debug, PartialEq)]
pub struct EncodeOptions {
    /// Format de sortie.
    pub format: ImageFormat,
    /// Qualité `[0, 1]` pour les formats lossy (JPEG/WebP).
    pub quality: f32,
    /// Conserver les métadonnées (EXIF/ICC) si disponibles.
    pub keep_metadata: bool,
    /// Conserver la transparence ; sinon composer sur blanc.
    pub transparent: bool,
}

impl Default for EncodeOptions {
    fn default() -> Self {
        Self {
            format: ImageFormat::Png,
            quality: 0.9,
            keep_metadata: true,
            transparent: true,
        }
    }
}

/// Détecte le format à partir des octets magiques.
pub fn detect_format(bytes: &[u8]) -> Option<ImageFormat> {
    let _ = bytes;
    None
}

/// Décode une image (orientation EXIF appliquée, EXIF/ICC extraits).
pub fn decode_image(bytes: &[u8]) -> IoResult<DecodedImage> {
    let _ = bytes;
    Err(IoError::new("unsupported_format", "Décodeur non implémenté."))
}

/// Lit uniquement les métadonnées d'une image.
pub fn metadata(bytes: &[u8]) -> IoResult<ImageMetadata> {
    let _ = bytes;
    Err(IoError::new("unsupported_format", "Métadonnées non implémentées."))
}

/// Encode une frame RGBA8 dans le format demandé.
pub fn encode_image(
    width: u32,
    height: u32,
    pixels: &[u8],
    options: &EncodeOptions,
) -> IoResult<Vec<u8>> {
    let _ = (width, height, pixels, options);
    Err(IoError::new("unsupported_format", "Encodeur non implémenté."))
}
