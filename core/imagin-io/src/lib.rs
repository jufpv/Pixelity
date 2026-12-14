//! ImagIN — codecs, métadonnées et conteneur natif .imgn.
//!
//! Squelette M2 : le crate compile et fige son rôle. L'implémentation de
//! l'adaptateur (entrées/sorties et codecs) démarre au jalon suivant, derrière les ports de
//! `imagin-app`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Rôle de l'adaptateur, utile aux tests d'architecture et aux diagnostics.
pub const ROLE: &str = "entrées/sorties et codecs";

/// Version du contrat d'adaptateur.
pub const ADAPTER_VERSION: u32 = 1;
