//! Conteneur natif `.imgn` : ZIP versionné et sans perte (M6).
//!
//! Contrat public consommé par le pont FFI et le journal WAL.

use std::path::Path;

use imagin_app::SessionArchive;

use crate::{IoError, IoResult};

/// Version de schéma écrite dans `manifest.json`.
pub const IMGN_SCHEMA_VERSION: &str = "1.0";

/// Sérialise une archive de session en octets `.imgn`.
pub fn write_archive(archive: &SessionArchive) -> IoResult<Vec<u8>> {
    let _ = archive;
    Err(IoError::new("unsupported_archive", "Archive non implémentée."))
}

/// Relit une archive de session depuis des octets `.imgn`.
pub fn read_archive(bytes: &[u8]) -> IoResult<SessionArchive> {
    let _ = bytes;
    Err(IoError::new("unsupported_archive", "Archive non implémentée."))
}

/// Écrit un fichier `.imgn` de façon atomique (temporaire + fsync + rename).
pub fn write_archive_file(path: &Path, archive: &SessionArchive) -> IoResult<()> {
    let _ = (path, archive);
    Err(IoError::new("unsupported_archive", "Archive non implémentée."))
}

/// Lit un fichier `.imgn`.
pub fn read_archive_file(path: &Path) -> IoResult<SessionArchive> {
    let _ = path;
    Err(IoError::new("unsupported_archive", "Archive non implémentée."))
}
