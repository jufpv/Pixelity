//! Pixelity — codecs, métadonnées et conteneur natif `.pixelity`.
//!
//! Adaptateur d'entrées/sorties : décodage/encodage d'images, EXIF et
//! orientation, conteneur ZIP versionné `.pixelity` (hérité du schéma `.imgn`
//! `1.0`) et journal d'autosave WAL. Le crate ne dépend que du domaine, des
//! cas d'usage (ports) et de bibliothèques permissives validées par
//! `cargo deny`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::fmt;

pub mod codec;
pub mod imgn;
pub mod legacy_imgn;
pub mod pixelity;
pub mod psd;
pub mod recents;
pub mod svg;
pub mod svg_export;
pub mod wal;

pub use codec::{
    decode_image, detect_format, encode_image, encode_image_with_icc, metadata, DecodedImage,
    EncodeOptions, ImageFormat, ImageMetadata,
};
pub use imgn::{
    read_archive, read_archive_file, write_archive, write_archive_file, IMGN_SCHEMA_VERSION,
};
pub use legacy_imgn::{convert_legacy_imgn_to_pixelity, LegacyImgnToPixelityConverter};
pub use pixelity::{
    has_legacy_imgn_extension, has_pixelity_extension, read_pixelity, read_pixelity_file,
    write_pixelity, write_pixelity_file, LEGACY_IMGN_EXTENSION, LEGACY_IMGN_MIME_TYPE,
    PIXELITY_EXTENSION, PIXELITY_MIME_TYPE, PIXELITY_SCHEMA_VERSION,
};
pub use psd::{
    blend_key_from_label, blend_label_from_key, has_psd_extension, import_psd, inspect_psd,
    is_psd_bytes, psd_to_pixelity, read_psd, write_psd, PsdDocument, PsdFile, PsdGradientColorStop,
    PsdGradientFillData, PsdGradientInterpolation, PsdGradientKind, PsdGradientOpacityStop,
    PsdImportIssue, PsdImportOptions, PsdImportPolicy, PsdImportReport, PsdImportResult, PsdLayer,
    PsdLayerMask, PsdResource, PsdSectionDivider, PSD_EXTENSION, PSD_MIME_TYPE, PSD_SIGNATURE,
};
pub use recents::{load_recent_projects, save_recent_projects, MAX_RECENT_PROJECTS};
pub use svg::{parse_svg, SvgImport, SvgLayer};
pub use svg_export::export_svg;
pub use wal::WalJournal;

/// Rôle de l'adaptateur, utile aux tests d'architecture et aux diagnostics.
pub const ROLE: &str = "entrées/sorties et codecs";

/// Version du contrat d'adaptateur.
pub const ADAPTER_VERSION: u32 = 1;

/// Erreur typée et stable des opérations d'E/S.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IoError {
    /// Code stable (`unsupported_format`, `invalid_image`, `corrupt_archive`…).
    pub code: String,
    /// Message affichable.
    pub message: String,
}

impl IoError {
    /// Construit une erreur.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for IoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.code)
    }
}

impl std::error::Error for IoError {}

/// Résultat d'une opération d'E/S.
pub type IoResult<T> = Result<T, IoError>;
