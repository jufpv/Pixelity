//! Pont Flutter d'ImagIN.
//!
//! Ce crate est le seul à parler à Dart. Il ne contient aucune règle métier :
//! il traduit des commandes en [`imagin_app::SessionCommand`], expose des DTO
//! plats et convertit les erreurs typées.

#![deny(unsafe_code)]
#![warn(missing_docs)]

pub mod api;
pub mod renderer;

// Code produit par `flutter_rust_bridge_codegen` : il contient des blocs
// `unsafe` et des `unimplemented!` internes au pont. Ne pas modifier à la main.
#[allow(unsafe_code, clippy::unimplemented)]
mod frb_generated;
