//! Cas d'usage de Pixelity : état de session, commandes, événements et ports.
//!
//! L'acteur de session possède le document ; l'interface n'envoie que des
//! commandes et reçoit des instantanés. Aucune règle métier ne vit côté
//! Flutter.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod actor;
pub mod archive;
mod bounds;
pub mod command;
pub mod demo;
mod geometry;
pub mod ports;
pub mod session;

pub use actor::SessionActor;
pub use archive::SessionArchive;
pub use command::{ControlChoice, ControlNumber, EventKind, NodePart, PointF, SessionCommand};
pub use session::{
    world_transform_of_layer, ControlEntry, CropInfo, Preferences, SelectionInfo, SessionError,
    SessionEvent, SessionSnapshot, SessionState,
};
