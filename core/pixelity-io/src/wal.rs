//! Journal d'autosave WAL pour la reprise après crash (M6).
//!
//! Contrat public consommé par l'acteur de session et le pont FFI.
//!
//! # Format des trames
//!
//! Le journal est un fichier binaire append-only composé de trames :
//!
//! ```text
//! offset  taille  contenu
//! 0       8       magie `IMGWAL1\n`
//! 8       8       génération `u64` petit-boutiste
//! 16      4       longueur de la charge utile `u32` petit-boutiste
//! 20      4       CRC32 de la charge utile `u32` petit-boutiste
//! 24      N       charge utile (octets `.pixelity` pour `append`)
//! ```
//!
//! `append` encode l'archive via [`crate::pixelity::write_pixelity`] puis ajoute
//! une trame ; `append_bytes` ajoute une charge utile arbitraire (tests).
//! Chaque écriture crée les répertoires parents si nécessaire, ouvre le
//! journal en append, écrit la trame complète puis appelle `sync_data`.
//!
//! # Récupération
//!
//! [`WalJournal::recover_last`] scanne les trames depuis le début et vérifie
//! la magie, la longueur et le CRC32. Il s'arrête proprement à la première
//! trame tronquée ou corrompue (y compris une queue partielle) et renvoie la
//! dernière trame complète valide. Un fichier absent, vide, ou ne commençant
//! pas par une trame valide renvoie `Ok(None)` sans jamais paniquer.
//!
//! [`WalJournal::recover_archive`] parcourt les trames valides de la plus
//! récente à la plus ancienne et retourne la première dont la charge utile se
//! décode comme une archive `.pixelity` valide (ou `.imgn` legacy). Si une trame a un CRC valide mais
//! une archive illisible, on remonte donc aux trames précédentes ; si aucune
//! trame valide ne contient d'archive décodable, l'erreur de décodage de la
//! dernière trame complète est renvoyée. Un journal sans trame valide renvoie
//! `Ok(None)`.
//!
//! [`WalJournal::reset`] tronque le journal (fichier vidé) et synchronise.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use pixelity_app::ports::{DocumentJournal, PortResult};
use pixelity_app::{SessionArchive, SessionError};

use crate::pixelity::{read_pixelity, write_pixelity};
use crate::{IoError, IoResult};

const WAL_MAGIC: &[u8; 8] = b"IMGWAL1\n";
const WAL_HEADER_LEN: usize = 8 + 8 + 4 + 4;

/// Journal append-only de trames vérifiées par CRC32.
#[derive(Clone, Debug)]
pub struct WalJournal {
    path: PathBuf,
}

fn io_error(message: impl Into<String>) -> IoError {
    IoError::new("io_error", message)
}

fn ensure_parent(path: &Path) -> IoResult<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| {
                io_error(format!(
                    "Création du répertoire du journal {} impossible : {error}",
                    parent.display()
                ))
            })?;
        }
    }
    Ok(())
}

fn read_journal(path: &Path) -> IoResult<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(format!(
            "Lecture du journal {} impossible : {error}",
            path.display()
        ))),
    }
}

/// Retourne les plages des trames complètes et valides, dans l'ordre du
/// fichier, jusqu'à la première trame tronquée ou corrompue.
fn valid_frames(data: &[u8]) -> Vec<(u64, Range<usize>)> {
    let mut frames = Vec::new();
    let mut offset = 0usize;
    while offset + WAL_HEADER_LEN <= data.len() {
        if &data[offset..offset + 8] != WAL_MAGIC {
            break;
        }
        let mut generation_bytes = [0u8; 8];
        generation_bytes.copy_from_slice(&data[offset + 8..offset + 16]);
        let generation = u64::from_le_bytes(generation_bytes);
        let mut length_bytes = [0u8; 4];
        length_bytes.copy_from_slice(&data[offset + 16..offset + 20]);
        let payload_len = u32::from_le_bytes(length_bytes) as usize;
        let mut crc_bytes = [0u8; 4];
        crc_bytes.copy_from_slice(&data[offset + 20..offset + 24]);
        let expected_crc = u32::from_le_bytes(crc_bytes);

        let Some(start) = offset.checked_add(WAL_HEADER_LEN) else {
            break;
        };
        let Some(end) = start.checked_add(payload_len) else {
            break;
        };
        if end > data.len() {
            break;
        }
        let payload = &data[start..end];
        if crc32fast::hash(payload) != expected_crc {
            break;
        }
        frames.push((generation, start..end));
        offset = end;
    }
    frames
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

    /// Ajoute une archive complète encodée `.pixelity` au journal.
    pub fn append(&mut self, generation: u64, archive: &SessionArchive) -> IoResult<()> {
        let payload = write_pixelity(archive)?;
        self.append_bytes(generation, &payload)
    }

    /// Ajoute une trame de charge utile arbitraire (utilisé par les tests).
    pub fn append_bytes(&mut self, generation: u64, payload: &[u8]) -> IoResult<()> {
        let payload_len = u32::try_from(payload.len()).map_err(|_| {
            IoError::new(
                "invalid_wal",
                "Charge utile WAL supérieure à 4 Gio : impossible à tramer.",
            )
        })?;
        ensure_parent(&self.path)?;
        let mut frame = Vec::with_capacity(WAL_HEADER_LEN + payload.len());
        frame.extend_from_slice(WAL_MAGIC);
        frame.extend_from_slice(&generation.to_le_bytes());
        frame.extend_from_slice(&payload_len.to_le_bytes());
        frame.extend_from_slice(&crc32fast::hash(payload).to_le_bytes());
        frame.extend_from_slice(payload);

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|error| {
                io_error(format!(
                    "Ouverture du journal {} impossible : {error}",
                    self.path.display()
                ))
            })?;
        file.write_all(&frame).map_err(|error| {
            io_error(format!(
                "Écriture du journal {} impossible : {error}",
                self.path.display()
            ))
        })?;
        file.sync_data().map_err(|error| {
            io_error(format!(
                "Synchronisation du journal {} impossible : {error}",
                self.path.display()
            ))
        })
    }

    /// Relit la dernière trame complète et valide, en ignorant une queue
    /// tronquée ou corrompue.
    pub fn recover_last(&self) -> IoResult<Option<(u64, Vec<u8>)>> {
        let Some(data) = read_journal(&self.path)? else {
            return Ok(None);
        };
        let frames = valid_frames(&data);
        Ok(frames
            .last()
            .map(|(generation, range)| (*generation, data[range.clone()].to_vec())))
    }

    /// Relit la dernière archive valide du journal.
    ///
    /// Parcourt les trames valides de la plus récente à la plus ancienne et
    /// retourne la première archive `.pixelity`/`.imgn` décodable. Si aucune ne se décode,
    /// renvoie l'erreur de décodage de la dernière trame complète valide.
    pub fn recover_archive(&self) -> IoResult<Option<SessionArchive>> {
        let Some(data) = read_journal(&self.path)? else {
            return Ok(None);
        };
        let frames = valid_frames(&data);
        if frames.is_empty() {
            return Ok(None);
        }
        let mut last_error = None;
        for (_, range) in frames.iter().rev() {
            match read_pixelity(&data[range.clone()]) {
                Ok(archive) => return Ok(Some(archive)),
                Err(error) => {
                    if last_error.is_none() {
                        last_error = Some(error);
                    }
                }
            }
        }
        Err(last_error.unwrap_or_else(|| {
            IoError::new(
                "corrupt_archive",
                "Aucune archive décodable dans le journal.",
            )
        }))
    }

    /// Tronque le journal (après un enregistrement explicite réussi).
    pub fn reset(&mut self) -> IoResult<()> {
        ensure_parent(&self.path)?;
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&self.path)
            .map_err(|error| {
                io_error(format!(
                    "Ouverture du journal {} impossible : {error}",
                    self.path.display()
                ))
            })?;
        file.sync_data().map_err(|error| {
            io_error(format!(
                "Synchronisation du journal {} impossible : {error}",
                self.path.display()
            ))
        })
    }
}

impl DocumentJournal for WalJournal {
    fn record(&mut self, generation: u64, archive: &SessionArchive) -> PortResult<()> {
        self.append(generation, archive)
            .map_err(|error| SessionError {
                code: error.code,
                message: error.message,
                detail: None,
            })
    }
}
