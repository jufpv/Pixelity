//! Aperçu provisoire du canevas (avant le moteur de rendu de M3).
//!
//! Seuls quatre réglages sont traduits en filtre par l'interface ; le cœur
//! reproduit exactement le calcul de M1 pour ne pas modifier l'aperçu.

use crate::controls::ControlStore;
use crate::layer::AppliedAdjustment;

/// Paramètres d'aperçu consommés par le canevas Flutter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Preview {
    /// Exposition cumulée, en IL.
    pub exposure: f64,
    /// Contraste cumulé `[-1, 1]`.
    pub contrast: f64,
    /// Saturation cumulée `[-1, 1]`.
    pub saturation: f64,
    /// Température normalisée `[-1, 1]`.
    pub temperature: f64,
}

impl Preview {
    /// Vrai si aucun filtre n'est actif.
    pub fn is_neutral(&self) -> bool {
        self.exposure == 0.0
            && self.contrast == 0.0
            && self.saturation == 0.0
            && self.temperature == 0.0
    }

    /// Dérive l'aperçu des réglages actifs et de leurs dérogations.
    ///
    /// Les contrôles absents valent zéro : c'est sans effet observable, car les
    /// descripteurs qui les portent ont un défaut neutre (exposition 0,
    /// température 6500 K → 0).
    pub fn derive(applied: &[AppliedAdjustment], controls: &ControlStore) -> Self {
        let mut preview = Preview::default();
        for adjustment in applied.iter().filter(|item| item.enabled) {
            let owner = adjustment.owner_id();
            preview.exposure += controls.number(&owner, "exposure").unwrap_or(0.0);
            preview.contrast += controls.number(&owner, "contrast").unwrap_or(0.0);
            preview.saturation += controls.number(&owner, "saturation").unwrap_or(0.0);
            let kelvin = controls.number(&owner, "temperature").unwrap_or(0.0);
            if kelvin > 0.0 {
                preview.temperature += (kelvin - 6500.0) / 4500.0;
            }
        }
        preview.temperature = preview.temperature.clamp(-1.0, 1.0);
        preview
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::AdjustmentInfo;

    fn adjustment(instance: &str) -> AppliedAdjustment {
        AppliedAdjustment::new(
            instance,
            AdjustmentInfo::new("exposure", "Exposition", "Lumière", "—"),
        )
    }

    #[test]
    fn neutre_sans_reglage() {
        let preview = Preview::derive(&[], &ControlStore::new());
        assert!(preview.is_neutral());
    }

    #[test]
    fn cumule_les_reglages_actifs() {
        let mut controls = ControlStore::new();
        controls.set_number("adj:a", "exposure", 0.5);
        controls.set_number("adj:b", "exposure", -0.2);
        controls.set_number("adj:b", "contrast", 0.4);
        let preview = Preview::derive(&[adjustment("a"), adjustment("b")], &controls);
        assert!((preview.exposure - 0.3).abs() < 1e-9);
        assert!((preview.contrast - 0.4).abs() < 1e-9);
    }

    #[test]
    fn ignore_les_reglages_desactives() {
        let mut controls = ControlStore::new();
        controls.set_number("adj:a", "exposure", 2.0);
        let mut disabled = adjustment("a");
        disabled.enabled = false;
        let preview = Preview::derive(&[disabled], &controls);
        assert!(preview.is_neutral());
    }

    #[test]
    fn temperature_normalisee_et_bornee() {
        let mut controls = ControlStore::new();
        controls.set_number("adj:a", "temperature", 6500.0);
        let preview = Preview::derive(&[adjustment("a")], &controls);
        assert!((preview.temperature).abs() < 1e-9);

        controls.set_number("adj:a", "temperature", 11000.0);
        let preview = Preview::derive(&[adjustment("a")], &controls);
        assert!((preview.temperature - 1.0).abs() < 1e-9);

        controls.set_number("adj:a", "temperature", 2000.0);
        let preview = Preview::derive(&[adjustment("a")], &controls);
        assert!((preview.temperature + 1.0).abs() < 1e-9);
    }

    #[test]
    fn cumule_contraste_et_saturation() {
        let mut controls = ControlStore::new();
        controls.set_number("adj:a", "contrast", 0.2);
        controls.set_number("adj:a", "saturation", -0.1);
        controls.set_number("adj:b", "contrast", 0.15);
        controls.set_number("adj:b", "saturation", 0.4);
        let preview = Preview::derive(&[adjustment("a"), adjustment("b")], &controls);
        assert!((preview.contrast - 0.35).abs() < 1e-9);
        assert!((preview.saturation - 0.3).abs() < 1e-9);
        assert!((preview.exposure).abs() < 1e-9);
    }

    #[test]
    fn temperature_nulle_ou_negative_ignoree() {
        let mut controls = ControlStore::new();
        controls.set_number("adj:a", "temperature", 0.0);
        controls.set_number("adj:b", "temperature", -500.0);
        let preview = Preview::derive(&[adjustment("a"), adjustment("b")], &controls);
        assert!(preview.temperature.abs() < 1e-9);
    }

    #[test]
    fn temperature_cumulee_puis_bornee() {
        let mut controls = ControlStore::new();
        controls.set_number("adj:a", "temperature", 20000.0);
        controls.set_number("adj:b", "temperature", 12000.0);
        let preview = Preview::derive(&[adjustment("a"), adjustment("b")], &controls);
        assert!((preview.temperature - 1.0).abs() < 1e-9);
    }

    #[test]
    fn reglage_actif_sans_derogation_reste_neutre() {
        // Les contrôles absents valent zéro : les défauts neutres de M1.
        let preview = Preview::derive(&[adjustment("a")], &ControlStore::new());
        assert!(preview.is_neutral());
    }

    #[test]
    fn un_seul_reglage_desactive_parmi_deux() {
        let mut controls = ControlStore::new();
        controls.set_number("adj:a", "exposure", 1.0);
        controls.set_number("adj:b", "exposure", 2.0);
        let mut disabled = adjustment("a");
        disabled.enabled = false;
        let preview = Preview::derive(&[disabled, adjustment("b")], &controls);
        assert!((preview.exposure - 2.0).abs() < 1e-9);
    }
}
