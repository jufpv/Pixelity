//! Export : paramètres et résumé.

/// Paramètres d'export choisis dans l'interface.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportSettings {
    /// Format (`png`, `jpeg`, `webp`, `tiff`, `heic`, `pdf`, `svg`, `psd`).
    pub format: String,
    /// Qualité `[0, 1]`.
    pub quality: f64,
    /// Échelle `[0.01, 4]`.
    pub scale: f64,
    /// Profil colorimétrique de sortie.
    pub profile: String,
    /// Conserver les métadonnées.
    pub keep_metadata: bool,
    /// Conserver la transparence.
    pub transparent: bool,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            format: "png".to_string(),
            quality: 0.9,
            scale: 1.0,
            profile: "sRGB".to_string(),
            keep_metadata: true,
            transparent: true,
        }
    }
}

impl ExportSettings {
    /// Résumé lisible affiché dans la feuille d'export.
    pub fn summary(&self) -> String {
        let percent = (self.scale * 100.0).round() as i64;
        let scale_label = if percent == 100 {
            "taille d'origine".to_string()
        } else {
            format!("{percent} %")
        };
        format!(
            "{} · qualité {} % · {} · {}",
            self.format.to_uppercase(),
            (self.quality * 100.0).round() as i64,
            scale_label,
            self.profile
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_par_defaut() {
        let settings = ExportSettings::default();
        assert_eq!(
            settings.summary(),
            "PNG · qualité 90 % · taille d'origine · sRGB"
        );
    }

    #[test]
    fn resume_avec_echelle() {
        let settings = ExportSettings {
            format: "jpeg".into(),
            quality: 0.8,
            scale: 0.5,
            ..ExportSettings::default()
        };
        assert_eq!(settings.summary(), "JPEG · qualité 80 % · 50 % · sRGB");
    }

    #[test]
    fn resume_arrondit_la_qualite() {
        let settings = ExportSettings {
            quality: 0.905,
            ..ExportSettings::default()
        };
        assert_eq!(
            settings.summary(),
            "PNG · qualité 91 % · taille d'origine · sRGB"
        );

        let settings = ExportSettings {
            quality: 0.0,
            ..ExportSettings::default()
        };
        assert_eq!(
            settings.summary(),
            "PNG · qualité 0 % · taille d'origine · sRGB"
        );
    }

    #[test]
    fn resume_majuscule_le_format_et_gere_l_echelle() {
        let settings = ExportSettings {
            format: "webp".to_string(),
            scale: 2.0,
            profile: "Display P3".to_string(),
            ..ExportSettings::default()
        };
        assert_eq!(
            settings.summary(),
            "WEBP · qualité 90 % · 200 % · Display P3"
        );

        let settings = ExportSettings {
            scale: 0.333,
            ..ExportSettings::default()
        };
        assert_eq!(settings.summary(), "PNG · qualité 90 % · 33 % · sRGB");
    }
}
