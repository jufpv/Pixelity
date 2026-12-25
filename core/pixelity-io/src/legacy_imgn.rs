//! Convertisseur factice `.imgn` → `.pixelity` (compatibilité legacy).
//!
//! Le conteneur `.imgn` et le format natif `.pixelity` partagent exactement le
//! même schéma `1.0` : seuls le nom d'extension, le MIME et l'usage applicatif
//! changent. Ce composant **factice** ne transforme donc pas les pixels ni les
//! calques : il valide l'archive legacy, la relit puis la ré-émet sous forme
//! d'archive `.pixelity` canonique. Il sert de point d'entrée unique pour
//! conserver la prise en charge des anciens fichiers `.imgn` et pourra être
//! remplacé plus tard par une vraie migration si le schéma `.pixelity` évolue.

use crate::pixelity::write_pixelity;
use crate::{imgn, IoResult};

/// Convertisseur factice de compatibilité `.imgn` → `.pixelity`.
///
/// Implémentation actuelle : décode l'archive `.imgn` avec le lecteur du
/// conteneur natif, puis la ré-encode en `.pixelity`. La conversion est sans
/// perte et déterministe puisque les deux formats partagent le schéma `1.0`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LegacyImgnToPixelityConverter;

impl LegacyImgnToPixelityConverter {
    /// Construit le convertisseur.
    pub const fn new() -> Self {
        Self
    }

    /// Convertit des octets `.imgn` en octets `.pixelity`.
    ///
    /// Renvoie les mêmes codes d'erreur typés que le lecteur d'archive
    /// (`corrupt_archive`, `empty_archive`, `unsupported_schema`…).
    pub fn convert(&self, legacy_bytes: &[u8]) -> IoResult<Vec<u8>> {
        let archive = imgn::read_archive(legacy_bytes)?;
        write_pixelity(&archive)
    }
}

/// Raccourci fonctionnel du convertisseur factice `.imgn` → `.pixelity`.
pub fn convert_legacy_imgn_to_pixelity(legacy_bytes: &[u8]) -> IoResult<Vec<u8>> {
    LegacyImgnToPixelityConverter::new().convert(legacy_bytes)
}
