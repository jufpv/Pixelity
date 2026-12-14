//! Erreurs du domaine.
//!
//! Elles restent indépendantes du pont FFI : `imagin-ffi` les traduit en un DTO
//! typé (`ImaginError`) consommé par Dart.

use std::fmt;

/// Erreur de domaine, stable et testable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreError {
    /// Aucun document n'est ouvert.
    NoDocument,
    /// Le calque demandé n'existe pas.
    LayerNotFound(String),
    /// L'index d'historique est hors bornes.
    InvalidHistoryIndex(i64),
    /// L'opération exigerait de supprimer le dernier calque.
    LastLayer,
    /// Le nom du calque est vide.
    EmptyLayerName,
}

impl CoreError {
    /// Code stable exposé au pont FFI (jamais traduit dans l'UI).
    pub fn code(&self) -> &'static str {
        match self {
            CoreError::NoDocument => "no_document",
            CoreError::LayerNotFound(_) => "layer_not_found",
            CoreError::InvalidHistoryIndex(_) => "invalid_history_index",
            CoreError::LastLayer => "last_layer",
            CoreError::EmptyLayerName => "empty_layer_name",
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::NoDocument => write!(f, "aucun document ouvert"),
            CoreError::LayerNotFound(id) => write!(f, "calque introuvable : {id}"),
            CoreError::InvalidHistoryIndex(index) => {
                write!(f, "index d'historique hors bornes : {index}")
            }
            CoreError::LastLayer => write!(f, "le document doit conserver au moins un calque"),
            CoreError::EmptyLayerName => write!(f, "le nom du calque est vide"),
        }
    }
}

impl std::error::Error for CoreError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_sont_stables() {
        assert_eq!(CoreError::NoDocument.code(), "no_document");
        assert_eq!(
            CoreError::LayerNotFound("l-1".into()).code(),
            "layer_not_found"
        );
        assert_eq!(
            CoreError::InvalidHistoryIndex(-1).code(),
            "invalid_history_index"
        );
    }

    #[test]
    fn message_lisible() {
        assert_eq!(
            CoreError::LayerNotFound("l-3".into()).to_string(),
            "calque introuvable : l-3"
        );
    }
}
