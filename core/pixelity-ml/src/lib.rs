//! Pixelity — inférence locale ONNX (feature-gated).
//!
//! Squelette M2 : le crate compile et fige son rôle. L'implémentation de
//! l'adaptateur (inférence locale ONNX) démarre au jalon suivant, derrière les ports de
//! `pixelity-app`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Rôle de l'adaptateur, utile aux tests d'architecture et aux diagnostics.
pub const ROLE: &str = "inférence locale ONNX";

/// Version du contrat d'adaptateur.
pub const ADAPTER_VERSION: u32 = 1;
