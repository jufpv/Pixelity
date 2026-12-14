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
    exposure: f64,
}

impl AdjustmentOp {
    /// Résout un réglage depuis ses métadonnées, son propriétaire de contrôles
    /// (`adj:<instance>`) et les valeurs explicites de la session.
    pub fn resolve(info: &AdjustmentInfo, owner_id: &str, controls: &ControlStore) -> Self {
        let exposure = if info.id == "exposure" {
            controls.number(owner_id, "exposure").unwrap_or(0.0)
        } else {
            0.0
        };
        Self {
            id: info.id.clone(),
            exposure,
        }
    }

    /// Vrai si les paramètres résolus sont neutres (aucun pixel modifié).
    pub fn is_neutral(&self) -> bool {
        self.exposure.abs() < 1e-12
    }

    /// Applique le réglage à un tampon linéaire prémultiplié de dimensions
    /// `width × height` (une tuile ou une image complète).
    pub fn apply_buffer(&self, buffer: &mut [LinRgba], _width: u32, _height: u32) {
        if self.exposure.abs() < 1e-12 {
            return;
        }
        let gain = 2f64.powf(self.exposure) as f32;
        for pixel in buffer {
            pixel.r = (pixel.r * gain).clamp(0.0, pixel.a);
            pixel.g = (pixel.g * gain).clamp(0.0, pixel.a);
            pixel.b = (pixel.b * gain).clamp(0.0, pixel.a);
        }
    }
}
