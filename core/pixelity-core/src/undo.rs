//! Historique par instantanés réversibles, borné par la mémoire.
//!
//! Chaque entrée conserve un **état complet** du document de rendu. Les états
//! étant des arbres immuables dont les tuiles sont partagées par `Arc`, un
//! instantané ne coûte que les tuiles réellement modifiées depuis l'état
//! précédent : `delta_bytes` mesure ce surcoût. La pile est bornée à la fois
//! par le nombre d'entrées (préférence utilisateur) et par un **budget
//! d'octets** ; au-delà, les états les plus anciens sont oubliés — jamais
//! l'état courant.
//!
//! Les gestes continus (glissement d'un curseur, trait de pinceau) passent par
//! `begin_gesture` / `update_gesture` / `end_gesture` : toutes les mises à jour
//! d'un même geste remplacent l'entrée courante au lieu d'empiler une entrée
//! par échantillon. C'est la coalescence exigée par `docs/PLAN.md` §5 (M3).
//!
//! Les étiquettes et l'index reproduisent exactement la sémantique de la pile
//! de M1 (`History`) : troncature de la branche future, profondeur minimale de
//! 1, `set_depth` sans troncature immédiate.

use crate::error::CoreError;
use crate::layer::HistoryEntry;

/// Entrée d'historique : métadonnées d'affichage et état associé.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot<T> {
    /// Libellé affiché (« Pinceau — 4 traits »).
    pub label: String,
    /// Nom d'icône stable, résolu côté Flutter.
    pub icon: String,
    /// État documentaire à restaurer.
    pub state: T,
    /// Octets de tuiles nouveaux par rapport à l'état précédent.
    pub delta_bytes: usize,
}

impl<T> Snapshot<T> {
    /// Métadonnées d'affichage.
    pub fn entry(&self) -> HistoryEntry {
        HistoryEntry::new(self.label.clone(), self.icon.clone())
    }
}

/// Profondeur d'historique par défaut (états).
pub const DEFAULT_DEPTH: u32 = 200;

/// Budget mémoire par défaut des instantanés (512 Mio).
///
/// Les tuiles partagées ne sont comptées qu'une fois par entrée ; ce budget
/// couvre donc les pixels réellement ajoutés par l'historique, pas la taille
/// totale des documents.
pub const DEFAULT_MEMORY_BUDGET: usize = 512 * 1024 * 1024;

/// Pile d'instantanés réversibles.
#[derive(Clone, Debug, PartialEq)]
pub struct DocHistory<T> {
    entries: Vec<Snapshot<T>>,
    index: i64,
    depth: u32,
    max_bytes: usize,
    bytes: usize,
    gesture: Option<u64>,
    /// Branche future mise de côté par `begin_gesture`, restaurée si le geste
    /// est annulé (`cancel_gesture`) au lieu d'être validé.
    gesture_future: Vec<Snapshot<T>>,
}

impl<T> Default for DocHistory<T> {
    fn default() -> Self {
        Self::new(DEFAULT_DEPTH)
    }
}

impl<T> DocHistory<T> {
    /// Pile vide bornée à `depth` états et au budget mémoire par défaut.
    pub fn new(depth: u32) -> Self {
        Self::with_budget(depth, DEFAULT_MEMORY_BUDGET)
    }

    /// Pile vide bornée à `depth` états et à `max_bytes` octets.
    pub fn with_budget(depth: u32, max_bytes: usize) -> Self {
        Self {
            entries: Vec::new(),
            index: -1,
            depth: depth.max(1),
            max_bytes,
            bytes: 0,
            gesture: None,
            gesture_future: Vec::new(),
        }
    }

    /// Entrées conservées, de la plus ancienne à la plus récente.
    pub fn entries(&self) -> &[Snapshot<T>] {
        &self.entries
    }

    /// Métadonnées d'affichage, pour l'instantané de session.
    pub fn labels(&self) -> Vec<HistoryEntry> {
        self.entries.iter().map(Snapshot::entry).collect()
    }

    /// Index de l'état courant (`-1` si vide).
    pub fn index(&self) -> i64 {
        self.index
    }

    /// Profondeur maximale.
    pub fn depth(&self) -> u32 {
        self.depth
    }

    /// Budget mémoire.
    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// Octets retenus par les instantanés.
    pub fn bytes_used(&self) -> usize {
        self.bytes
    }

    /// Nombre d'entrées.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Vrai si la pile est vide.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Vrai si une annulation est possible.
    pub fn can_undo(&self) -> bool {
        self.index > 0
    }

    /// Vrai si un rétablissement est possible.
    pub fn can_redo(&self) -> bool {
        self.index >= 0 && self.index < self.entries.len() as i64 - 1
    }

    /// Vrai si un geste est en cours.
    pub fn gesture(&self) -> Option<u64> {
        self.gesture
    }

    /// Change la profondeur maximale, sans tronquer l'existant (comme M1).
    pub fn set_depth(&mut self, depth: u32) {
        self.depth = depth.max(1);
    }

    /// Change le budget mémoire et évince si nécessaire.
    pub fn set_memory_budget(&mut self, max_bytes: usize) {
        self.max_bytes = max_bytes;
        self.enforce_budget();
    }

    /// Vide la pile et interrompt un éventuel geste.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.index = -1;
        self.bytes = 0;
        self.gesture = None;
        self.gesture_future.clear();
    }

    /// État courant, si la pile n'est pas vide.
    pub fn current(&self) -> Option<&T> {
        if self.index < 0 {
            None
        } else {
            self.entries
                .get(self.index as usize)
                .map(|entry| &entry.state)
        }
    }

    /// Empile un nouvel état, tronque la branche future et borne la pile.
    ///
    /// Interrompt un geste en cours : une nouvelle intention distincte ne doit
    /// pas se fondre dans le geste précédent.
    pub fn push(&mut self, entry: HistoryEntry, state: T, delta_bytes: usize) {
        self.gesture = None;
        self.gesture_future.clear();
        self.push_entry(entry, state, delta_bytes);
    }

    /// Démarre un geste : l'entrée devient la cible des mises à jour.
    pub fn begin_gesture(
        &mut self,
        gesture: u64,
        entry: HistoryEntry,
        state: T,
        delta_bytes: usize,
    ) {
        self.gesture = Some(gesture);
        self.gesture_future = self.take_future_entries();
        self.push_entry_without_truncate(entry, state, delta_bytes);
    }

    /// Annule le geste en cours : retire son entrée et restaure la branche
    /// future éventuellement tronquée par `begin_gesture`.
    ///
    /// Retourne `false` si aucun geste de cet identifiant n'est actif.
    pub fn cancel_gesture(&mut self, gesture: u64) -> bool {
        if self.gesture != Some(gesture) || self.index < 0 {
            return false;
        }
        let index = self.index as usize;
        if index + 1 != self.entries.len() {
            return false;
        }
        let removed = self.entries.remove(index);
        self.bytes = self.bytes.saturating_sub(removed.delta_bytes);
        self.index = self.entries.len() as i64 - 1;
        let mut future = std::mem::take(&mut self.gesture_future);
        if index == self.entries.len() {
            for entry in future.drain(..) {
                self.bytes += entry.delta_bytes;
                self.entries.push(entry);
            }
        }
        self.gesture = None;
        true
    }

    /// Remplace l'état de l'entrée courante si le geste correspond.
    ///
    /// Retourne `false` si aucun geste de cet identifiant n'est actif (la
    /// session retombe alors sur un `push` ordinaire).
    pub fn update_gesture(&mut self, gesture: u64, state: T, delta_bytes: usize) -> bool {
        if self.gesture != Some(gesture) || self.index < 0 {
            return false;
        }
        let index = self.index as usize;
        if index >= self.entries.len() {
            return false;
        }
        let old = std::mem::replace(
            &mut self.entries[index],
            Snapshot {
                label: String::new(),
                icon: String::new(),
                state,
                delta_bytes,
            },
        );
        self.bytes = self.bytes.saturating_sub(old.delta_bytes) + delta_bytes;
        // L'étiquette et l'icône du geste sont conservées.
        self.entries[index].label = old.label;
        self.entries[index].icon = old.icon;
        self.enforce_budget();
        true
    }

    /// Termine le geste courant (les commandes suivantes sont des intentions).
    pub fn end_gesture(&mut self) {
        self.gesture = None;
        self.gesture_future.clear();
    }

    /// Applique une mise à jour à tous les états conservés.
    ///
    /// Réservé aux changements qui ne sont pas des éditions utilisateur (par
    /// exemple le contenu de démonstration généré après coup) : ils doivent
    /// s'appliquer aussi aux états antérieurs pour qu'une annulation ne les
    /// fasse pas disparaître.
    pub fn update_states(&mut self, mut update: impl FnMut(&mut T)) {
        for entry in &mut self.entries {
            update(&mut entry.state);
        }
    }

    /// Recule d'un état et retourne l'état à restaurer.
    pub fn undo(&mut self) -> Option<&T> {
        self.gesture = None;
        self.gesture_future.clear();
        if !self.can_undo() {
            return None;
        }
        self.index -= 1;
        self.current()
    }

    /// Avance d'un état et retourne l'état à restaurer.
    pub fn redo(&mut self) -> Option<&T> {
        self.gesture = None;
        self.gesture_future.clear();
        if !self.can_redo() {
            return None;
        }
        self.index += 1;
        self.current()
    }

    /// Saute à un état précis et le retourne.
    pub fn jump(&mut self, index: i64) -> Result<&T, CoreError> {
        if index < 0 || index >= self.entries.len() as i64 {
            return Err(CoreError::InvalidHistoryIndex(index));
        }
        self.gesture = None;
        self.gesture_future.clear();
        self.index = index;
        self.current().ok_or(CoreError::InvalidHistoryIndex(index))
    }

    fn take_future_entries(&mut self) -> Vec<Snapshot<T>> {
        if self.index < self.entries.len() as i64 - 1 {
            let keep = (self.index + 1).max(0) as usize;
            let removed: Vec<_> = self.entries.drain(keep..).collect();
            for entry in &removed {
                self.bytes = self.bytes.saturating_sub(entry.delta_bytes);
            }
            removed
        } else {
            Vec::new()
        }
    }

    fn push_entry(&mut self, entry: HistoryEntry, state: T, delta_bytes: usize) {
        self.take_future_entries();
        self.push_entry_without_truncate(entry, state, delta_bytes);
    }

    fn push_entry_without_truncate(&mut self, entry: HistoryEntry, state: T, delta_bytes: usize) {
        self.entries.push(Snapshot {
            label: entry.label,
            icon: entry.icon,
            state,
            delta_bytes,
        });
        self.bytes += delta_bytes;
        self.index = self.entries.len() as i64 - 1;
        while self.entries.len() > self.depth as usize {
            self.drop_oldest();
        }
        self.enforce_budget();
    }

    fn drop_oldest(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        let removed = self.entries.remove(0);
        self.bytes = self.bytes.saturating_sub(removed.delta_bytes);
        if self.index > 0 {
            self.index -= 1;
        } else {
            self.index = if self.entries.is_empty() { -1 } else { 0 };
        }
    }

    fn enforce_budget(&mut self) {
        // On ne supprime jamais l'état courant : l'annulation doit toujours
        // pouvoir revenir à ce que l'utilisateur voit.
        while self.bytes > self.max_bytes && self.entries.len() > 1 && self.index > 0 {
            self.drop_oldest();
        }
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
        let history: DocHistory<u32> = DocHistory::new(10);
        assert_eq!(history.index(), -1);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
        assert!(history.current().is_none());
        assert!(history.labels().is_empty());
        assert_eq!(history.bytes_used(), 0);
    }

    #[test]
    fn empilement_et_annulation() {
        let mut history = DocHistory::new(10);
        history.push(entry("A"), 1u32, 0);
        history.push(entry("B"), 2, 100);
        history.push(entry("C"), 3, 200);
        assert_eq!(history.index(), 2);
        assert_eq!(history.current(), Some(&3));
        assert_eq!(history.bytes_used(), 300);
        assert_eq!(history.undo(), Some(&2));
        assert_eq!(history.undo(), Some(&1));
        assert_eq!(history.undo(), None);
        assert_eq!(history.index(), 0);
        assert_eq!(history.redo(), Some(&2));
        assert_eq!(history.jump(2), Ok(&3));
        assert_eq!(history.jump(9), Err(CoreError::InvalidHistoryIndex(9)));
        assert_eq!(history.labels()[0].label, "A");
    }

    #[test]
    fn branche_future_tronquee() {
        let mut history = DocHistory::new(10);
        history.push(entry("A"), 1, 0);
        history.push(entry("B"), 2, 0);
        history.push(entry("C"), 3, 0);
        history.undo();
        history.push(entry("D"), 4, 0);
        assert_eq!(history.len(), 3);
        assert_eq!(history.current(), Some(&4));
        assert_eq!(
            history
                .labels()
                .iter()
                .map(|item| item.label.as_str())
                .collect::<Vec<_>>(),
            ["A", "B", "D"]
        );
    }

    #[test]
    fn profondeur_bornee() {
        let mut history = DocHistory::new(2);
        history.push(entry("A"), 1, 0);
        history.push(entry("B"), 2, 0);
        history.push(entry("C"), 3, 0);
        assert_eq!(history.len(), 2);
        assert_eq!(history.current(), Some(&3));
        assert_eq!(history.index(), 1);
        history.set_depth(0);
        assert_eq!(history.depth(), 1);
    }

    #[test]
    fn budget_memoire_evince_les_anciens() {
        let mut history = DocHistory::with_budget(100, 250);
        history.push(entry("A"), 1, 0);
        history.push(entry("B"), 2, 100);
        history.push(entry("C"), 3, 100);
        history.push(entry("D"), 4, 100);
        // 300 octets > 250 : les états les plus anciens sont oubliés jusqu'à
        // repasser sous le budget (200 octets), jamais l'état courant.
        assert_eq!(history.len(), 2);
        assert_eq!(history.bytes_used(), 200);
        assert_eq!(history.current(), Some(&4));
        assert_eq!(history.index(), 1);
    }

    #[test]
    fn budget_ne_supprime_jamais_l_etat_courant() {
        let mut history = DocHistory::with_budget(10, 10);
        history.push(entry("A"), 1, 1000);
        assert_eq!(history.len(), 1);
        assert_eq!(history.current(), Some(&1));
        assert_eq!(history.bytes_used(), 1000);
        history.set_memory_budget(0);
        assert_eq!(history.current(), Some(&1));
    }

    #[test]
    fn geste_coalesce() {
        let mut history = DocHistory::new(10);
        history.push(entry("Ouverture"), 0u32, 0);
        history.begin_gesture(7, entry("Pinceau"), 1, 10);
        assert_eq!(history.gesture(), Some(7));
        assert!(history.update_gesture(7, 2, 20));
        assert!(history.update_gesture(7, 3, 30));
        assert_eq!(history.len(), 2);
        assert_eq!(history.current(), Some(&3));
        assert_eq!(history.bytes_used(), 30);
        assert_eq!(history.labels()[1].label, "Pinceau");
        // Un autre geste n'est pas accepté.
        assert!(!history.update_gesture(8, 4, 40));
        history.end_gesture();
        assert_eq!(history.gesture(), None);
        assert!(!history.update_gesture(7, 5, 50));
        history.push(entry("Après"), 6, 0);
        assert_eq!(history.len(), 3);
    }

    #[test]
    fn annulation_termine_le_geste() {
        let mut history = DocHistory::new(10);
        history.push(entry("A"), 1, 0);
        history.begin_gesture(1, entry("G"), 2, 0);
        history.undo();
        assert_eq!(history.gesture(), None);
        assert_eq!(history.current(), Some(&1));
    }

    #[test]
    fn geste_annule_retire_l_entree() {
        let mut history = DocHistory::new(10);
        history.push(entry("A"), 1u32, 0);
        history.push(entry("B"), 2, 0);
        history.begin_gesture(7, entry("Pinceau"), 3, 10);
        assert!(history.cancel_gesture(7));
        assert_eq!(history.gesture(), None);
        assert_eq!(history.len(), 2);
        assert_eq!(history.current(), Some(&2));
        assert_eq!(history.index(), 1);
        assert_eq!(history.bytes_used(), 0);
        assert!(!history.cancel_gesture(7));
        // Un geste validé n'est plus annulable.
        history.begin_gesture(8, entry("Gomme"), 4, 10);
        history.end_gesture();
        assert!(!history.cancel_gesture(8));
        assert_eq!(history.current(), Some(&4));
    }

    #[test]
    fn geste_annule_restaure_la_branche_future() {
        let mut history = DocHistory::new(10);
        history.push(entry("A"), 1u32, 0);
        history.push(entry("B"), 2, 0);
        history.push(entry("C"), 3, 0);
        history.undo();
        assert_eq!(history.current(), Some(&2));
        history.begin_gesture(7, entry("Pinceau"), 9, 10);
        assert_eq!(history.len(), 3);
        assert_eq!(history.labels()[2].label, "Pinceau");
        assert!(history.cancel_gesture(7));
        assert_eq!(
            history
                .labels()
                .iter()
                .map(|item| item.label.as_str())
                .collect::<Vec<_>>(),
            ["A", "B", "C"]
        );
        assert_eq!(history.index(), 1);
        assert_eq!(history.current(), Some(&2));
        assert_eq!(history.redo(), Some(&3));
    }

    #[test]
    fn profondeur_changee_sans_troncature() {
        let mut history = DocHistory::new(10);
        for (index, label) in ["A", "B", "C", "D"].iter().enumerate() {
            history.push(entry(label), index as u32, 0);
        }
        history.set_depth(2);
        assert_eq!(history.len(), 4);
        history.push(entry("E"), 9, 0);
        let labels: Vec<_> = history
            .labels()
            .into_iter()
            .map(|item| item.label)
            .collect();
        assert_eq!(labels, ["D", "E"]);
    }

    #[test]
    fn mise_a_jour_de_tous_les_etats() {
        let mut history = DocHistory::new(10);
        history.push(entry("A"), 1u32, 0);
        history.push(entry("B"), 2, 0);
        history.update_states(|state| *state += 10);
        assert_eq!(history.current(), Some(&12));
        history.undo();
        assert_eq!(history.current(), Some(&11));
    }

    #[test]
    fn effacement() {
        let mut history = DocHistory::new(10);
        history.push(entry("A"), 1, 10);
        history.clear();
        assert!(history.is_empty());
        assert_eq!(history.index(), -1);
        assert_eq!(history.bytes_used(), 0);
        assert!(history.current().is_none());
    }
}
