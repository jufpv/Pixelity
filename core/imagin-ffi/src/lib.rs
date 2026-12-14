//! Pont Flutter d'ImagIN.
//!
//! Ce crate est le seul à parler à Dart. Il ne contient aucune règle métier :
//! il traduit des commandes en [`imagin_app::SessionCommand`], expose des DTO
//! plats et convertit les erreurs typées.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod api;
