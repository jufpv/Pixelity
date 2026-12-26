//! Support Adobe Photoshop PSD : export minimal et lecture/import.
//!
//! Ce module implémente le socle des phases P2.1 (export `.pixelity` → `.psd`
//! minimal) et P3.1/P3.3 (parseur PSD et conversion `.psd` → `.pixelity`) :
//! en-tête PSD v1 RGB 8 bits, ressources ICC/résolution, calques raster avec
//! noms Unicode (`luni`), groupes (`lsct`), masques bitmap, modes de fusion,
//! opacité, visibilité et données d'image en Raw/RLE/ZIP. Les formats hors
//! périmètre (PSB, 16/32 bits, CMYK…) renvoient une erreur typée.

use pixelity_app::SessionArchive;
use pixelity_core::BlendMode;

use crate::{IoError, IoResult};

mod convert;
mod descriptor;
mod reader;
mod rle;
mod writer;

pub use convert::{import_psd, inspect_psd, psd_to_pixelity};
pub use reader::read_psd;
pub use writer::write_psd;

/// Signature binaire d'un fichier PSD/PSB.
pub const PSD_SIGNATURE: &[u8; 4] = b"8BPS";
/// Extension canonique des fichiers Photoshop.
pub const PSD_EXTENSION: &str = "psd";
/// Type MIME des fichiers Photoshop.
pub const PSD_MIME_TYPE: &str = "image/vnd.adobe.photoshop";
/// Largeur ou hauteur maximale acceptée pour un document PSD.
pub const MAX_PSD_DIMENSION: u32 = 32_768;
/// Nombre maximal de pixels d'un document PSD.
pub const MAX_PSD_PIXELS: u64 = 100_000_000;
/// Nombre maximal de calques lus dans un PSD.
pub const MAX_PSD_LAYERS: usize = 4_096;
/// Budget maximal d'octets décompressés pour un PSD.
pub const MAX_PSD_DECOMPRESSED_BYTES: u64 = 512 * 1024 * 1024;

/// Vrai si `bytes` commence par la signature PSD/PSB `8BPS`.
pub fn is_psd_bytes(bytes: &[u8]) -> bool {
    bytes.starts_with(PSD_SIGNATURE)
}

/// Vrai si le nom de fichier porte l'extension `.psd` (insensible à la casse).
pub fn has_psd_extension(file_name: &str) -> bool {
    file_name
        .trim()
        .to_ascii_lowercase()
        .ends_with(&format!(".{PSD_EXTENSION}"))
}

/// Document PSD produit par l'export (modèle neutre sans dépendance de rendu).
#[derive(Clone, Debug, PartialEq)]
pub struct PsdDocument {
    /// Largeur du canevas en pixels.
    pub width: u32,
    /// Hauteur du canevas en pixels.
    pub height: u32,
    /// Calques raster, dans l'ordre bas → haut (ordre d'enregistrement PSD).
    pub layers: Vec<PsdLayer>,
    /// Image fusionnée RGBA8 (`width × height × 4`, non prémultipliée).
    pub composite: Vec<u8>,
    /// Profil ICC brut optionnel (ressource PSD 1039).
    pub icc_profile: Option<Vec<u8>>,
    /// Résolution en points par pouce (ressource PSD 1005).
    pub resolution: f32,
}

impl PsdDocument {
    /// Document avec une image fusionnée et aucun calque.
    pub fn new(width: u32, height: u32, composite: Vec<u8>) -> Self {
        Self {
            width,
            height,
            layers: Vec::new(),
            composite,
            icc_profile: None,
            resolution: 72.0,
        }
    }
}

/// Calque raster PSD (pixels non prémultipliés).
#[derive(Clone, Debug, PartialEq)]
pub struct PsdLayer {
    /// Nom affiché du calque.
    pub name: String,
    /// Abscisse du coin haut-gauche du rectangle de calque.
    pub left: i32,
    /// Ordonnée du coin haut-gauche du rectangle de calque.
    pub top: i32,
    /// Largeur du rectangle de calque en pixels.
    pub width: u32,
    /// Hauteur du rectangle de calque en pixels.
    pub height: u32,
    /// Pixels RGBA8 (`width × height × 4`, non prémultipliés).
    pub pixels: Vec<u8>,
    /// Visibilité du calque.
    pub visible: bool,
    /// Opacité `[0, 1]`.
    pub opacity: f32,
    /// Mode de fusion (libellé Pixelity, ex. `Normal`, `Produit`).
    pub blend: String,
    /// Calque écrêté au calque de base inférieur.
    pub clipping: bool,
    /// Transparence protégée (drapeau PSD).
    pub lock_transparency: bool,
    /// Marqueur de section (groupe) éventuel.
    pub section_divider: Option<PsdSectionDivider>,
    /// Masque bitmap optionnel.
    pub mask: Option<PsdLayerMask>,
    /// Fonctionnalités PSD détectées dans les blocs additionnels (texte, vecteur,
    /// réglage, effets, smart object…), pour le rapport d'import.
    pub features: Vec<String>,
    /// Remplissage couleur unie natif décodé depuis `SoCo` (`[R, G, B, A]`).
    pub solid_fill: Option<[u8; 4]>,
    /// Niveaux PSD décodés depuis `levl` : 4 canaux (`rgb`, `red`, `green`,
    /// `blue`) × `[inBlack, inWhite, gamma, outBlack, outWhite]` normalisés.
    pub psd_levels: Option<[[f32; 5]; 4]>,
    /// Balance couleur PSD décodée depuis `blnc` (ombres, tons moyens,
    /// hautes lumières × cyan‑rouge, magenta‑vert, jaune‑bleu dans `[-1, 1]`,
    /// et préservation de la luminosité).
    pub psd_color_balance: Option<PsdColorBalanceData>,
    /// Teinte/Saturation PSD décodée depuis `hue2` : maître + 6 plages
    /// (rouges, jaunes, verts, cyans, bleus, magentas) en
    /// `[teinte en degrés, saturation normalisée, luminance normalisée]`.
    pub psd_hsl: Option<PsdHslData>,
    /// Courbes PSD décodées depuis `curv` : 4 canaux (`rgb`, `red`, `green`,
    /// `blue`) de points `(x, y)` normalisés.
    pub psd_curves: Option<PsdCurvesData>,
    /// Vibrance PSD décodée depuis `vibA` (valeurs normalisées `[-1, 1]`).
    pub psd_vibrance: Option<PsdVibranceData>,
    /// Noir & blanc PSD décodé depuis `blwh`.
    pub psd_black_white: Option<PsdBlackWhiteData>,
    /// Mélangeur de canaux PSD décodé depuis `mixr`.
    pub psd_channel_mixer: Option<PsdChannelMixerData>,
    /// Exposition PSD décodée depuis `expA`.
    pub psd_exposure: Option<PsdExposureData>,
    /// Remplissage dégradé PSD décodé depuis `GdFl`.
    pub psd_gradient_fill: Option<PsdGradientFillData>,
    /// Nombre de niveaux du réglage Postérisation (`post`, 2..255).
    pub psd_posterize: Option<u16>,
    /// Seuil du réglage Seuil (`thrs`, 1..255).
    pub psd_threshold: Option<u16>,
}

/// Type géométrique d'un dégradé PSD (`GdFl`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PsdGradientKind {
    /// Linéaire (`Lnr `), mappé nativement.
    Linear,
    /// Radial (`Rdl `), mappé nativement.
    Radial,
    /// Angulaire (`Angl`), non mappé.
    Angle,
    /// Réfléchi (`Rflc`), non mappé.
    Reflected,
    /// Losange (`Dmnd`), non mappé.
    Diamond,
    /// Type inconnu ou absent.
    Unknown,
}

/// Mode d'interpolation des arrêts d'un dégradé PSD (`GdFl`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PsdGradientInterpolation {
    /// Classique (`Gcls`, comportement par défaut).
    Classic,
    /// Perceptif (`Perc`), non mappé tel quel.
    Perceptual,
    /// Linéaire (`Lnr `), non mappé tel quel.
    Linear,
    /// Lissage (`Smoo`), non mappé tel quel.
    Smooth,
    /// Mode inconnu.
    Unknown,
}

/// Arrêt couleur d'un dégradé PSD (`Clrs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PsdGradientColorStop {
    /// Position normalisée `[0, 1]`.
    pub location: f32,
    /// Couleur RVBA8 (alpha toujours 255, l'opacité vient de `Trns`).
    pub color: [u8; 4],
    /// Point médian normalisé `[0, 1]` (`Mdpn`).
    pub midpoint: f32,
    /// Arrêt couleur utilisateur (`UsrS`) ; faux pour les arrêts
    /// premier-plan/arrière-plan non représentables sans contexte.
    pub user_stop: bool,
}

/// Arrêt d'opacité d'un dégradé PSD (`Trns`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PsdGradientOpacityStop {
    /// Position normalisée `[0, 1]`.
    pub location: f32,
    /// Opacité normalisée `[0, 1]`.
    pub opacity: f32,
    /// Point médian normalisé `[0, 1]` (`Mdpn`).
    pub midpoint: f32,
}

/// Paramètres PSD d'un remplissage dégradé (`GdFl`).
#[derive(Clone, Debug, PartialEq)]
pub struct PsdGradientFillData {
    /// Géométrie du dégradé.
    pub kind: PsdGradientKind,
    /// Angle en degrés (convention Photoshop : 90° du bas vers le haut).
    pub angle: f32,
    /// Échelle normalisée (`1.0` = 100 %).
    pub scale: f32,
    /// Inversion du dégradé (`Rvrs`).
    pub reverse: bool,
    /// Décalage horizontal normalisé par rapport à la largeur (`Ofst`/`Hrzn`).
    pub offset_x: f32,
    /// Décalage vertical normalisé par rapport à la hauteur (`Ofst`/`Vrtc`).
    pub offset_y: f32,
    /// Mode d'interpolation (`gradientsInterpolationMethod`).
    pub interpolation: PsdGradientInterpolation,
    /// Lissage normalisé `[0, 1]` (`Intr / 4096`).
    pub smoothness: f32,
    /// Dégradé à arrêts personnalisés (`GradF = CstS`) plutôt que bruit.
    pub custom_stops: bool,
    /// Arrêts couleur.
    pub color_stops: Vec<PsdGradientColorStop>,
    /// Arrêts d'opacité (vides = opaque).
    pub opacity_stops: Vec<PsdGradientOpacityStop>,
}

/// Paramètres PSD d'Exposition (`expA`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PsdExposureData {
    /// Exposition en EV.
    pub exposure: f32,
    /// Décalage linéaire (`[-0.5, 0.5]`).
    pub offset: f32,
    /// Correction gamma (`1.0` pour un mapping natif).
    pub gamma: f32,
}

/// Paramètres PSD du mélangeur de canaux (`mixr`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PsdChannelMixerData {
    /// Mode monochrome (utilise la première rangée comme coefficients gris).
    pub monochrome: bool,
    /// Trois rangées (rouge, vert, bleu) × trois coefficients d'entrée
    /// normalisés (`[-4, 4]`, PSD `[-200, 200] %`).
    pub rows: [[f32; 3]; 3],
}

/// Paramètres PSD de Noir & blanc (`blwh`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PsdBlackWhiteData {
    /// Six plages (`red`, `yellow`, `green`, `cyan`, `blue`, `magenta`)
    /// normalisées autour du neutre : `(valeur PSD − 50) / 100`.
    pub ranges: [f32; 6],
    /// Virage (`useTint`) activé, non mappé nativement.
    pub use_tint: bool,
}

/// Paramètres PSD de Vibrance (`vibA`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PsdVibranceData {
    /// Vibrance normalisée `[-1, 1]`.
    pub vibrance: f32,
    /// Saturation normalisée `[-1, 1]`.
    pub saturation: f32,
}

/// Paramètres PSD de Teinte/Saturation (`hue2`).
#[derive(Clone, Debug, PartialEq)]
pub struct PsdHslData {
    /// Maître `[hue°, saturation, luminance]`.
    pub master: [f32; 3],
    /// Six plages dans l'ordre PSD : rouges, jaunes, verts, cyans, bleus, magentas.
    pub ranges: [[f32; 3]; 6],
    /// Coloration activée (non mappée nativement).
    pub colorize: bool,
}

/// Paramètres PSD de Courbes (`curv`).
#[derive(Clone, Debug, PartialEq)]
pub struct PsdCurvesData {
    /// Quatre canaux (`rgb`, `red`, `green`, `blue`) de points `(x, y)` dans `[0, 1]`.
    pub channels: [Vec<(f32, f32)>; 4],
}

/// Paramètres PSD de balance couleur (`blnc`).
#[derive(Clone, Debug, PartialEq)]
pub struct PsdColorBalanceData {
    /// Trois plages × trois composantes normalisées `[-1, 1]`.
    pub ranges: [[f32; 3]; 3],
    /// Préservation de la luminosité.
    pub preserve_luminosity: bool,
}

impl PsdLayer {
    /// Calque raster opaque et visible.
    pub fn new(name: impl Into<String>, width: u32, height: u32, pixels: Vec<u8>) -> Self {
        Self {
            name: name.into(),
            left: 0,
            top: 0,
            width,
            height,
            pixels,
            visible: true,
            opacity: 1.0,
            blend: "Normal".to_string(),
            clipping: false,
            lock_transparency: false,
            section_divider: None,
            mask: None,
            features: Vec::new(),
            solid_fill: None,
            psd_levels: None,
            psd_color_balance: None,
            psd_hsl: None,
            psd_curves: None,
            psd_vibrance: None,
            psd_black_white: None,
            psd_channel_mixer: None,
            psd_exposure: None,
            psd_gradient_fill: None,
            psd_posterize: None,
            psd_threshold: None,
        }
    }
}

/// Type de marqueur de section PSD (`lsct`/`lsdk`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PsdSectionDivider {
    /// Groupe ouvert (`lsct` = 1).
    OpenFolder,
    /// Groupe fermé (`lsct` = 2).
    ClosedFolder,
    /// Marqueur de fin de groupe (`lsct` = 3).
    BoundingDivider,
    /// Autre type inconnu, conservé tel quel.
    Other(u32),
}

impl PsdSectionDivider {
    /// Construit un marqueur depuis le code PSD `lsct`.
    pub fn from_code(code: u32) -> Self {
        match code {
            1 => PsdSectionDivider::OpenFolder,
            2 => PsdSectionDivider::ClosedFolder,
            3 => PsdSectionDivider::BoundingDivider,
            other => PsdSectionDivider::Other(other),
        }
    }

    /// Code PSD `lsct`.
    pub const fn code(self) -> u32 {
        match self {
            PsdSectionDivider::OpenFolder => 1,
            PsdSectionDivider::ClosedFolder => 2,
            PsdSectionDivider::BoundingDivider => 3,
            PsdSectionDivider::Other(other) => other,
        }
    }
}

/// Masque bitmap de calque PSD (niveaux de gris 8 bits).
#[derive(Clone, Debug, PartialEq)]
pub struct PsdLayerMask {
    /// Abscisse du rectangle de masque.
    pub left: i32,
    /// Ordonnée du rectangle de masque.
    pub top: i32,
    /// Largeur du masque en pixels.
    pub width: u32,
    /// Hauteur du masque en pixels.
    pub height: u32,
    /// Couverture du masque (`width × height`, 0 = masqué, 255 = révélé).
    pub pixels: Vec<u8>,
    /// Masque désactivé dans le PSD.
    pub disabled: bool,
    /// Masque inversé dans le PSD.
    pub inverted: bool,
}

/// Ressource d'image PSD brute (bloc `8BIM`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsdResource {
    /// Identifiant de ressource (ex. 1039 ICC, 1005 résolution).
    pub id: u16,
    /// Nom Pascal de la ressource.
    pub name: String,
    /// Données brutes de la ressource.
    pub data: Vec<u8>,
}

/// Fichier PSD relu et décodé.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdFile {
    /// Version du format (`1` = PSD, `2` = PSB non pris en charge).
    pub version: u16,
    /// Nombre de canaux de l'image fusionnée.
    pub channels: u16,
    /// Mode couleur PSD (`3` = RGB).
    pub color_mode: u16,
    /// Profondeur en bits par canal (`8`).
    pub bit_depth: u16,
    /// Largeur du canevas.
    pub width: u32,
    /// Hauteur du canevas.
    pub height: u32,
    /// Calques, dans l'ordre du fichier PSD (bas → haut).
    pub layers: Vec<PsdLayer>,
    /// Image fusionnée RGBA8 (`width × height × 4`).
    pub composite: Vec<u8>,
    /// Profil ICC embarqué (ressource 1039), s'il existe.
    pub icc_profile: Option<Vec<u8>>,
    /// Résolution en points par pouce (ressource 1005), 72 par défaut.
    pub resolution: f32,
    /// Toutes les ressources d'image rencontrées.
    pub resources: Vec<PsdResource>,
}

/// Clé PSD 4 octets correspondant à un libellé de mode de fusion Pixelity.
pub fn blend_key_from_label(label: &str) -> [u8; 4] {
    let mode = BlendMode::parse_label(label).unwrap_or(BlendMode::Normal);
    match mode {
        BlendMode::Normal => *b"norm",
        BlendMode::Darken => *b"dark",
        BlendMode::Multiply => *b"mul ",
        BlendMode::ColorBurn => *b"idiv",
        BlendMode::LinearBurn => *b"lbrn",
        BlendMode::DarkerColor => *b"dkCl",
        BlendMode::Lighten => *b"lite",
        BlendMode::Screen => *b"scrn",
        BlendMode::ColorDodge => *b"div ",
        BlendMode::LinearDodge => *b"lddg",
        BlendMode::LighterColor => *b"lgCl",
        BlendMode::Overlay => *b"over",
        BlendMode::SoftLight => *b"sLit",
        BlendMode::HardLight => *b"hLit",
        BlendMode::VividLight => *b"vLit",
        BlendMode::LinearLight => *b"lLit",
        BlendMode::PinLight => *b"pLit",
        BlendMode::HardMix => *b"hMix",
        BlendMode::Difference => *b"diff",
        BlendMode::Exclusion => *b"smud",
        BlendMode::Subtract => *b"fsub",
        BlendMode::Divide => *b"fdiv",
        BlendMode::Hue => *b"hue ",
        BlendMode::Saturation => *b"sat ",
        BlendMode::Color => *b"colr",
        BlendMode::Luminosity => *b"lum ",
        BlendMode::PassThrough => *b"pass",
    }
}

/// Libellé Pixelity d'une clé PSD 4 octets (inconnue → `Normal`).
pub fn blend_label_from_key(key: &[u8; 4]) -> String {
    let mode = match key {
        b"norm" => BlendMode::Normal,
        b"dark" => BlendMode::Darken,
        b"mul " => BlendMode::Multiply,
        b"idiv" => BlendMode::ColorBurn,
        b"lbrn" => BlendMode::LinearBurn,
        b"dkCl" => BlendMode::DarkerColor,
        b"lite" => BlendMode::Lighten,
        b"scrn" => BlendMode::Screen,
        b"div " => BlendMode::ColorDodge,
        b"lddg" => BlendMode::LinearDodge,
        b"lgCl" => BlendMode::LighterColor,
        b"over" => BlendMode::Overlay,
        b"sLit" => BlendMode::SoftLight,
        b"hLit" => BlendMode::HardLight,
        b"vLit" => BlendMode::VividLight,
        b"lLit" => BlendMode::LinearLight,
        b"pLit" => BlendMode::PinLight,
        b"hMix" => BlendMode::HardMix,
        b"diff" => BlendMode::Difference,
        b"smud" => BlendMode::Exclusion,
        b"fsub" => BlendMode::Subtract,
        b"fdiv" => BlendMode::Divide,
        b"hue " => BlendMode::Hue,
        b"sat " => BlendMode::Saturation,
        b"colr" => BlendMode::Color,
        b"lum " => BlendMode::Luminosity,
        b"pass" => BlendMode::PassThrough,
        _ => BlendMode::Normal,
    };
    mode.label().to_string()
}

/// Politique de conversion appliquée à l'import d'un PSD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PsdImportPolicy {
    /// Ouvre uniquement sans conversion destructive ni élément non pris en
    /// charge ; renvoie `psd_conversion_required` sinon.
    Strict,
    /// Autorise les conversions natives/approximées, mais exige une
    /// confirmation explicite (`allow_destructive`) pour les conversions
    /// destructives (texte/vecteur/effets aplatis, fallback composite…).
    VisualCompatibility,
    /// Autorise toutes les conversions destructives sans dialogue (rapport
    /// toujours produit).
    Automatic,
}

impl PsdImportPolicy {
    /// Libellé stable côté interface/FFI (`strict`, `visual`, `automatic`).
    pub const fn as_str(self) -> &'static str {
        match self {
            PsdImportPolicy::Strict => "strict",
            PsdImportPolicy::VisualCompatibility => "visual",
            PsdImportPolicy::Automatic => "automatic",
        }
    }

    /// Analyse un libellé de politique (casse/espaces tolérés).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "strict" | "stricte" => Some(PsdImportPolicy::Strict),
            "visual"
            | "compatibility"
            | "compatibilite"
            | "compatibilité"
            | "visualcompatibility" => Some(PsdImportPolicy::VisualCompatibility),
            "automatic" | "auto" | "automatique" => Some(PsdImportPolicy::Automatic),
            _ => None,
        }
    }
}

/// Options d'import PSD.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsdImportOptions {
    /// Politique de conversion.
    pub policy: PsdImportPolicy,
    /// Confirmation explicite de l'utilisateur pour les conversions
    /// destructives (utilisée en politique `VisualCompatibility`).
    pub allow_destructive: bool,
}

impl Default for PsdImportOptions {
    fn default() -> Self {
        Self {
            policy: PsdImportPolicy::VisualCompatibility,
            allow_destructive: false,
        }
    }
}

/// Entrée du rapport d'import PSD.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsdImportIssue {
    /// Fonctionnalité PSD concernée (`texte`, `vecteur`, `image_fusionnée`…).
    pub feature: String,
    /// Nom du calque concerné (vide pour un élément global au document).
    pub layer_name: String,
    /// Action appliquée : `native`, `approximated`, `converted_destructive`,
    /// `ignored` ou `unsupported`.
    pub action: String,
    /// Message lisible destiné à l'utilisateur.
    pub message: String,
    /// Gravité (`info`, `warning`, `error`).
    pub severity: String,
}

/// Rapport structuré d'import PSD (P3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsdImportReport {
    /// Nom du fichier source.
    pub file_name: String,
    /// Version PSD (1) ou PSB (2, non pris en charge).
    pub version: u16,
    /// Largeur du document.
    pub width: u32,
    /// Hauteur du document.
    pub height: u32,
    /// Profondeur en bits par canal.
    pub bit_depth: u16,
    /// Mode couleur PSD.
    pub color_mode: u16,
    /// Nombre de calques lus (hors marqueurs de fin de groupe).
    pub layers_read: usize,
    /// Nombre de groupes lus.
    pub groups_read: usize,
    /// Vrai si l'image fusionnée a servi de repli faute de calques.
    pub composite_used: bool,
    /// Éléments natifs, approximés, convertis ou non pris en charge.
    pub issues: Vec<PsdImportIssue>,
    /// Politique appliquée.
    pub policy: PsdImportPolicy,
    /// Vrai si les conversions destructives ont été autorisées.
    pub destructive_allowed: bool,
    /// Rappel : le PSD source n'a jamais été modifié.
    pub source_intact: bool,
}

/// Résultat d'un import PSD : archive native + rapport.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdImportResult {
    /// Archive `.pixelity` produite en mémoire.
    pub archive: SessionArchive,
    /// Rapport d'import structuré.
    pub report: PsdImportReport,
}

pub(crate) fn invalid_psd(message: impl Into<String>) -> IoError {
    IoError::new("invalid_psd", message)
}

pub(crate) fn corrupt_psd(message: impl Into<String>) -> IoError {
    IoError::new("psd_corrupt", message)
}

pub(crate) fn unsupported_psd(message: impl Into<String>) -> IoError {
    IoError::new("unsupported_psd_feature", message)
}

pub(crate) fn too_large_psd(message: impl Into<String>) -> IoError {
    IoError::new("psd_too_large", message)
}

fn validate_dimensions(width: u32, height: u32, layers: usize) -> IoResult<()> {
    if width == 0 || height == 0 {
        return Err(invalid_psd("Dimensions PSD nulles."));
    }
    if width > MAX_PSD_DIMENSION || height > MAX_PSD_DIMENSION {
        return Err(too_large_psd(format!(
            "Dimensions PSD hors limite : {width} × {height} (max {MAX_PSD_DIMENSION})."
        )));
    }
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or_else(|| too_large_psd("Dimensions PSD débordantes."))?;
    if pixels > MAX_PSD_PIXELS {
        return Err(too_large_psd(format!(
            "Document PSD trop grand : {pixels} pixels (max {MAX_PSD_PIXELS})."
        )));
    }
    if layers > MAX_PSD_LAYERS {
        return Err(too_large_psd(format!(
            "Trop de calques PSD : {layers} (max {MAX_PSD_LAYERS})."
        )));
    }
    Ok(())
}

fn validate_layer_size(width: u32, height: u32) -> IoResult<()> {
    if width > MAX_PSD_DIMENSION || height > MAX_PSD_DIMENSION {
        return Err(too_large_psd(format!(
            "Calque PSD hors limite : {width} × {height}."
        )));
    }
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or_else(|| too_large_psd("Calque PSD débordant."))?;
    if pixels > MAX_PSD_PIXELS {
        return Err(too_large_psd(format!(
            "Calque PSD trop grand : {pixels} pixels."
        )));
    }
    Ok(())
}

fn rgba_len(width: u32, height: u32) -> IoResult<usize> {
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or_else(|| too_large_psd("Dimensions débordantes."))?;
    pixels
        .checked_mul(4)
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or_else(|| too_large_psd("Taille d'image débordante."))
}
