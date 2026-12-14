//! Cœur métier d'ImagIN : domaine pur, sans OS, sans GPU, sans horloge.
//!
//! Ce crate ne connaît ni Flutter, ni le système de fichiers. Il décrit le
//! document, son arbre de calques, l'historique, les valeurs de contrôles et les
//! calculs déterministes qui peuvent être testés sans interface (aperçu du
//! canevas, libellé d'export).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod controls;
pub mod document;
pub mod error;
pub mod export;
pub mod history;
pub mod layer;
pub mod preview;

pub use controls::{ControlStore, ControlValue};
pub use document::{Document, NewDocumentSpec, RecentDocument};
pub use error::CoreError;
pub use export::{ExportResult, ExportSettings};
pub use history::History;
pub use layer::{AdjustmentInfo, AppliedAdjustment, HistoryEntry, Layer, LayerKind};
pub use preview::Preview;

/// Version du modèle de domaine sérialisable (format natif, M6).
pub const MODEL_VERSION: &str = "0.1";
