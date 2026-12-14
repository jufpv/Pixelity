//! Moteur pur des réglages (M5).
//!
//! Contrat public consommé par l'arbre de rendu, la session et le pont FFI.
//! Les opérateurs sont résolus depuis le catalogue de descripteurs (défauts
//! inclus) et les dérogations de [`ControlStore`], puis appliqués à des tampons
//! linéaires prémultipliés.

use crate::color::LinRgba;
use crate::controls::ControlStore;
use crate::layer::AdjustmentInfo;

/// Opérateur de réglage résolu, prêt à être appliqué à un tampon.
#[derive(Clone, Debug, PartialEq)]
pub struct AdjustmentOp {
    /// Identifiant du réglage (`exposure`, `curves`…).
    pub id: String,
}

impl AdjustmentOp {
    /// Résout un réglage depuis ses métadonnées, son propriétaire de contrôles
    /// (`adj:<instance>`) et les valeurs explicites de la session.
    pub fn resolve(info: &AdjustmentInfo, _owner_id: &str, _controls: &ControlStore) -> Self {
        Self {
            id: info.id.clone(),
        }
    }

    /// Vrai si les paramètres résolus sont neutres (aucun pixel modifié).
    pub fn is_neutral(&self) -> bool {
        true
    }

    /// Applique le réglage à un tampon linéaire prémultiplié de dimensions
    /// `width × height` (une tuile ou une image complète).
    pub fn apply_buffer(&self, _buffer: &mut [LinRgba], _width: u32, _height: u32) {}
}
