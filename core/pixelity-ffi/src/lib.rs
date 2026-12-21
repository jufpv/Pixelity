//! Pont Flutter de Pixelity.
//!
//! Ce crate est le seul à parler à Dart. Il ne contient aucune règle métier :
//! il traduit des commandes en [`pixelity_app::SessionCommand`], expose des DTO
//! plats et convertit les erreurs typées.

#![deny(unsafe_code)]
#![warn(missing_docs)]

pub mod api;
pub mod renderer;

// Conversion JNI/NDK (`Surface` Android -> `ANativeWindow`) : seul module du
// crate autorisé à utiliser `unsafe`, avec un périmètre strictement borné aux
// appels de plateforme (voir les commentaires de sûreté du module).
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
mod android_surface;

// Code produit par `flutter_rust_bridge_codegen` : il contient des blocs
// `unsafe` et des `unimplemented!` internes au pont. Ne pas modifier à la main.
#[allow(unsafe_code, clippy::unimplemented)]
mod frb_generated;
