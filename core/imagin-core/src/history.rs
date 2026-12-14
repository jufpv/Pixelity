//! Historique par commandes (pile d'annulation).

use crate::error::CoreError;
use crate::layer::HistoryEntry;

/// Profondeur d'historique par défaut (états).
pub const DEFAULT_DEPTH: u32 = 200;

/// Pile d'historique linéaire avec pointeur d'état courant.
///
/// M2 conserve la sémantique de la session locale de M1 : l'historique est une
/// liste d'étiquettes et un index. La réversibilité réelle des commandes
/// (restauration d'état) est livrée en M3 ; l'API est déjà celle qui
/// l'accueillera.
#[derive(Clone, Debug, PartialEq)]
pub struct History {
    entries: Vec<HistoryEntry>,
    index: i64,
    depth: u32,
}

impl Default for History {
    fn default() -> Self {
        Self::new(DEFAULT_DEPTH)
    }
}

impl History {
    /// Historique vide, borné à `depth` états.
    pub fn new(depth: u32) -> Self {
        Self {
            entries: Vec::new(),
            index: -1,
            depth: depth.max(1),
        }
    }

    /// Entrées, de la plus ancienne à la plus récente.
    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    /// Index de l'état courant (`-1` si vide).
    pub fn index(&self) -> i64 {
        self.index
    }

    /// Profondeur maximale.
    pub fn depth(&self) -> u32 {
        self.depth
    }

    /// Modifie la profondeur maximale (sans tronquer l'existant, comme M1).
    pub fn set_depth(&mut self, depth: u32) {
        self.depth = depth.max(1);
    }

    /// Vrai si une annulation est possible.
    pub fn can_undo(&self) -> bool {
        self.index > 0
    }

    /// Vrai si un rétablissement est possible.
    pub fn can_redo(&self) -> bool {
        self.index >= 0 && self.index < self.entries.len() as i64 - 1
    }

    /// Vide l'historique.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.index = -1;
    }

    /// Ajoute un état, tronque la branche future et borne la profondeur.
    pub fn push(&mut self, entry: HistoryEntry) {
        if self.index < self.entries.len() as i64 - 1 {
            self.entries.truncate((self.index + 1).max(0) as usize);
        }
        self.entries.push(entry);
        while self.entries.len() > self.depth as usize {
            self.entries.remove(0);
        }
        self.index = self.entries.len() as i64 - 1;
    }

    /// Recule d'un état. Retourne vrai si l'index a bougé.
    pub fn undo(&mut self) -> bool {
        if !self.can_undo() {
            return false;
        }
        self.index -= 1;
        true
    }

    /// Avance d'un état. Retourne vrai si l'index a bougé.
    pub fn redo(&mut self) -> bool {
        if !self.can_redo() {
            return false;
        }
        self.index += 1;
        true
    }

    /// Saute à un état précis.
    pub fn jump(&mut self, index: i64) -> Result<(), CoreError> {
        if index < 0 || index >= self.entries.len() as i64 {
            return Err(CoreError::InvalidHistoryIndex(index));
        }
        self.index = index;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(label: &str) -> HistoryEntry {
        HistoryEntry::new(label, "circle")
    }

    #[test]
    fn vide() {
        let history = History::default();
        assert_eq!(history.index(), -1);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
        assert!(history.entries().is_empty());
    }

    #[test]
    fn premier_etat_non_annulable() {
        let mut history = History::new(10);
        history.push(entry("Ouverture"));
        assert_eq!(history.index(), 0);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
    }

    #[test]
    fn annulation_et_retablissement() {
        let mut history = History::new(10);
        history.push(entry("A"));
        history.push(entry("B"));
        history.push(entry("C"));
        assert_eq!(history.index(), 2);
        assert!(history.can_undo());
        assert!(history.undo());
        assert_eq!(history.index(), 1);
        assert!(history.can_redo());
        assert!(history.redo());
        assert_eq!(history.index(), 2);
    }

    #[test]
    fn nouvelle_commande_tronque_le_futur() {
        let mut history = History::new(10);
        history.push(entry("A"));
        history.push(entry("B"));
        history.push(entry("C"));
        history.undo();
        history.push(entry("D"));
        let labels: Vec<_> = history.entries().iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["A", "B", "D"]);
        assert_eq!(history.index(), 2);
    }

    #[test]
    fn profondeur_bornee() {
        let mut history = History::new(2);
        history.push(entry("A"));
        history.push(entry("B"));
        history.push(entry("C"));
        let labels: Vec<_> = history.entries().iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["B", "C"]);
        assert_eq!(history.index(), 1);
    }

    #[test]
    fn saut_borne() {
        let mut history = History::new(10);
        history.push(entry("A"));
        history.push(entry("B"));
        assert!(history.jump(0).is_ok());
        assert_eq!(history.index(), 0);
        assert_eq!(history.jump(9), Err(CoreError::InvalidHistoryIndex(9)));
    }

    #[test]
    fn profondeur_minimale_un() {
        let mut history = History::new(0);
        assert_eq!(history.depth(), 1);
        history.push(entry("A"));
        history.push(entry("B"));
        assert_eq!(history.entries().len(), 1);
        assert_eq!(history.entries()[0].label, "B");
    }

    #[test]
    fn profondeur_reduite_sans_troncature() {
        // M1 ne tronque pas l'existant quand la préférence change…
        let mut history = History::new(10);
        for label in ["A", "B", "C", "D"] {
            history.push(entry(label));
        }
        history.set_depth(2);
        assert_eq!(history.depth(), 2);
        assert_eq!(history.entries().len(), 4);
        assert_eq!(history.index(), 3);

        // … mais la commande suivante applique la nouvelle borne.
        history.push(entry("E"));
        let labels: Vec<_> = history.entries().iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["D", "E"]);
        assert_eq!(history.index(), 1);
    }

    #[test]
    fn profondeur_jamais_nulle() {
        let mut history = History::new(5);
        history.set_depth(0);
        assert_eq!(history.depth(), 1);
    }

    #[test]
    fn saut_desactive_l_annulation_au_debut() {
        let mut history = History::new(10);
        history.push(entry("A"));
        history.push(entry("B"));
        history.push(entry("C"));
        assert!(history.jump(0).is_ok());
        assert!(!history.can_undo());
        assert!(history.can_redo());
        assert!(!history.undo());
        assert_eq!(history.index(), 0);
        assert!(history.redo());
        assert_eq!(history.index(), 1);
    }

    #[test]
    fn saut_hors_bornes_negatif() {
        let mut history = History::new(10);
        history.push(entry("A"));
        assert_eq!(history.jump(-1), Err(CoreError::InvalidHistoryIndex(-1)));
        assert_eq!(history.jump(1), Err(CoreError::InvalidHistoryIndex(1)));
        assert_eq!(history.index(), 0);
    }

    #[test]
    fn effacement_puis_reutilisation() {
        let mut history = History::new(10);
        history.push(entry("A"));
        history.push(entry("B"));
        history.clear();
        assert!(history.entries().is_empty());
        assert_eq!(history.index(), -1);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
        history.push(entry("C"));
        assert_eq!(history.index(), 0);
        assert_eq!(history.entries()[0].label, "C");
    }

    #[test]
    fn retablissement_impossible_au_dernier_etat() {
        let mut history = History::new(10);
        history.push(entry("A"));
        history.push(entry("B"));
        assert!(!history.redo());
        assert_eq!(history.index(), 1);
    }

    #[test]
    fn profondeur_un_jamais_annulable() {
        let mut history = History::new(1);
        for label in ["A", "B", "C"] {
            history.push(entry(label));
        }
        assert_eq!(history.entries().len(), 1);
        assert_eq!(history.index(), 0);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
    }
}
