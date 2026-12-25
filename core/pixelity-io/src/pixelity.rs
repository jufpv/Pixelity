//! Format natif `.pixelity` : conteneur ZIP versionné et sans perte.
//!
//! Le format `.pixelity` est le format natif de sauvegarde de Pixelity. Il
//! reprend le conteneur historique `.imgn` (schéma `1.0`) : archive ZIP
//! déterministe, `manifest.json` lisible et tuiles brutes `.imgnr` RGBA8 non
//! prémultipliées. L'ancienne extension `.imgn` reste lue et convertie par le
//! composant de compatibilité [`crate::legacy_imgn`].

use std::path::Path;

use pixelity_app::SessionArchive;

use crate::{imgn, IoResult};

/// Extension canonique du format natif Pixelity (sans point).
pub const PIXELITY_EXTENSION: &str = "pixelity";
/// Ancienne extension `.imgn`, conservée pour la lecture et la conversion.
pub const LEGACY_IMGN_EXTENSION: &str = "imgn";
/// Type MIME du format natif `.pixelity`.
pub const PIXELITY_MIME_TYPE: &str = "application/x-pixelity";
/// Type MIME historique de l'ancien format `.imgn`.
pub const LEGACY_IMGN_MIME_TYPE: &str = "application/x-imgn";
/// Version de schéma écrite dans `manifest.json` pour `.pixelity`.
pub const PIXELITY_SCHEMA_VERSION: &str = imgn::IMGN_SCHEMA_VERSION;

/// Vrai si le nom de fichier porte l'extension `.pixelity` (insensible à la casse).
pub fn has_pixelity_extension(file_name: &str) -> bool {
    file_name
        .trim()
        .to_ascii_lowercase()
        .ends_with(&format!(".{PIXELITY_EXTENSION}"))
}

/// Vrai si le nom de fichier porte l'ancienne extension `.imgn` (insensible à la casse).
pub fn has_legacy_imgn_extension(file_name: &str) -> bool {
    file_name
        .trim()
        .to_ascii_lowercase()
        .ends_with(&format!(".{LEGACY_IMGN_EXTENSION}"))
}

/// Sérialise une archive de session en octets `.pixelity`.
pub fn write_pixelity(archive: &SessionArchive) -> IoResult<Vec<u8>> {
    imgn::write_archive(archive)
}

/// Relit une archive de session depuis des octets `.pixelity` (ou `.imgn`).
pub fn read_pixelity(bytes: &[u8]) -> IoResult<SessionArchive> {
    imgn::read_archive(bytes)
}

/// Écrit un fichier `.pixelity` de façon atomique (temporaire + fsync + rename).
pub fn write_pixelity_file(path: &Path, archive: &SessionArchive) -> IoResult<()> {
    imgn::write_archive_file(path, archive)
}

/// Lit un fichier `.pixelity` (ou `.imgn`).
pub fn read_pixelity_file(path: &Path) -> IoResult<SessionArchive> {
    imgn::read_archive_file(path)
}
