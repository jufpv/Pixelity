//! Journal d'autosave WAL pour la reprise après crash (M6).
//!
//! Contrat public consommé par l'acteur de session et le pont FFI.

use std::path::{Path, PathBuf};

use imagin_app::ports::{DocumentJournal, PortResult};
use imagin_app::{SessionArchive, SessionError};

use crate::{IoError, IoResult};

/// Journal append-only de trames vérifiées par CRC32.
#[derive(Clone, Debug)]
pub struct WalJournal {
    path: PathBuf,
}

impl WalJournal {
    /// Ouvre (ou prépare) un journal au chemin donné.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Chemin du fichier journal.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Ajoute une archive complète encodée `.imgn` au journal.
    pub fn append(&mut self, generation: u64, archive: &SessionArchive) -> IoResult<()> {
        let _ = (generation, archive);
        Err(IoError::new("unsupported_wal", "WAL non implémenté."))
    }

    /// Ajoute une trame de charge utile arbitraire (utilisé par les tests).
    pub fn append_bytes(&mut self, generation: u64, payload: &[u8]) -> IoResult<()> {
        let _ = (generation, payload);
        Err(IoError::new("unsupported_wal", "WAL non implémenté."))
    }

    /// Relit la dernière trame complète et valide, en ignorant une queue
    /// tronquée ou corrompue.
    pub fn recover_last(&self) -> IoResult<Option<(u64, Vec<u8>)>> {
        Err(IoError::new("unsupported_wal", "WAL non implémenté."))
    }

    /// Relit la dernière archive valide du journal.
    pub fn recover_archive(&self) -> IoResult<Option<SessionArchive>> {
        Err(IoError::new("unsupported_wal", "WAL non implémenté."))
    }

    /// Tronque le journal (après un enregistrement explicite réussi).
    pub fn reset(&mut self) -> IoResult<()> {
        Err(IoError::new("unsupported_wal", "WAL non implémenté."))
    }
}

impl DocumentJournal for WalJournal {
    fn record(&mut self, generation: u64, archive: &SessionArchive) -> PortResult<()> {
        self.append(generation, archive).map_err(|error| SessionError {
            code: error.code,
            message: error.message,
            detail: None,
        })
    }
}
