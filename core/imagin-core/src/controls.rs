//! Valeurs des contrôles générés par descripteurs.
//!
//! La clé est `owner_id/control_id`. Les valeurs absentes retombent sur le
//! défaut du descripteur, qui reste côté interface en M2 : le cœur ne stocke
//! que les dérogations explicites, exactement comme la session locale de M1.

use std::collections::BTreeMap;

/// Valeur d'un contrôle.
#[derive(Clone, Debug, PartialEq)]
pub enum ControlValue {
    /// Curseur ou couleur (couleur encodée ARGB en `f64`).
    Number(f64),
    /// Choix parmi des options.
    Choice(String),
}

/// Magasin de dérogations de contrôles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlStore {
    values: BTreeMap<String, ControlValue>,
}

impl ControlStore {
    /// Magasin vide.
    pub fn new() -> Self {
        Self::default()
    }

    fn key(owner_id: &str, control_id: &str) -> String {
        format!("{owner_id}/{control_id}")
    }

    /// Valeur numérique explicite, si présente.
    pub fn number(&self, owner_id: &str, control_id: &str) -> Option<f64> {
        match self.values.get(&Self::key(owner_id, control_id)) {
            Some(ControlValue::Number(value)) => Some(*value),
            _ => None,
        }
    }

    /// Valeur de choix explicite, si présente.
    pub fn choice(&self, owner_id: &str, control_id: &str) -> Option<&str> {
        match self.values.get(&Self::key(owner_id, control_id)) {
            Some(ControlValue::Choice(value)) => Some(value.as_str()),
            _ => None,
        }
    }

    /// Enregistre une valeur numérique.
    pub fn set_number(&mut self, owner_id: &str, control_id: &str, value: f64) {
        self.values
            .insert(Self::key(owner_id, control_id), ControlValue::Number(value));
    }

    /// Enregistre une valeur de choix.
    pub fn set_choice(&mut self, owner_id: &str, control_id: &str, value: impl Into<String>) {
        self.values.insert(
            Self::key(owner_id, control_id),
            ControlValue::Choice(value.into()),
        );
    }

    /// Supprime toutes les dérogations d'un propriétaire.
    pub fn reset_owner(&mut self, owner_id: &str) {
        let prefix = format!("{owner_id}/");
        self.values.retain(|key, _| !key.starts_with(&prefix));
    }

    /// Dérogations, triées par clé (ordre déterministe pour les snapshots).
    pub fn entries(&self) -> impl Iterator<Item = (&str, &ControlValue)> {
        self.values.iter().map(|(key, value)| (key.as_str(), value))
    }

    /// Nombre de dérogations.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Vrai si aucune dérogation n'est stockée.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Vide le magasin.
    pub fn clear(&mut self) {
        self.values.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valeurs_par_defaut_absentes() {
        let store = ControlStore::new();
        assert_eq!(store.number("brush", "size"), None);
        assert_eq!(store.choice("brush", "mode"), None);
    }

    #[test]
    fn numerique_et_choix() {
        let mut store = ControlStore::new();
        store.set_number("brush", "size", 42.0);
        store.set_choice("brush", "mode", "Nouveau");
        assert_eq!(store.number("brush", "size"), Some(42.0));
        assert_eq!(store.choice("brush", "mode"), Some("Nouveau"));
        // Les types ne se mélangent pas.
        assert_eq!(store.number("brush", "mode"), None);
        assert_eq!(store.choice("brush", "size"), None);
    }

    #[test]
    fn reset_par_proprietaire() {
        let mut store = ControlStore::new();
        store.set_number("adj:a", "exposure", 1.0);
        store.set_number("adj:ab", "exposure", 2.0);
        store.set_number("brush", "size", 10.0);
        store.reset_owner("adj:a");
        assert_eq!(store.number("adj:a", "exposure"), None);
        // Le préfixe ne doit pas manger les propriétaires voisins.
        assert_eq!(store.number("adj:ab", "exposure"), Some(2.0));
        assert_eq!(store.number("brush", "size"), Some(10.0));
    }

    #[test]
    fn ordre_deterministe() {
        let mut store = ControlStore::new();
        store.set_number("b", "x", 1.0);
        store.set_number("a", "x", 2.0);
        let keys: Vec<_> = store.entries().map(|(key, _)| key).collect();
        assert_eq!(keys, ["a/x", "b/x"]);
    }
}
