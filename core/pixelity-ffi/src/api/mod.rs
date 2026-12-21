//! Surface Dart du pont (générée par `flutter_rust_bridge_codegen`).

pub mod dto;
pub mod engine;
mod import;
pub mod mapping;
mod viewport_transport;

pub use dto::*;
pub use engine::{create_session, SessionHandle};

/// Version du contrat d'API exposé à Dart.
pub const API_VERSION: &str = "0.7.0";

/// Initialisation appelée une fois par `RustLib.init()`.
#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}

/// Retourne la version du contrat (diagnostic, garde-fou de compatibilité).
#[flutter_rust_bridge::frb(sync)]
pub fn api_version() -> String {
    API_VERSION.to_string()
}
