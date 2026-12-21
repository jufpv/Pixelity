//! Export : paramètres, résumé et simulation M2.
//!
//! L'encodage réel arrive en M6 ; d'ici là, le cœur produit le même libellé de
//! résultat que la session locale, ce qui permet de brancher l'écran d'export
//! sans changer son contrat.

use crate::document::Document;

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

/// Résultat d'export exposé à l'interface.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportResult {
    /// Message affiché (simulation M2, chemin réel en M6).
    pub message: String,
    /// Largeur effective en pixels.
    pub width: u32,
    /// Hauteur effective en pixels.
    pub height: u32,
}

impl ExportResult {
    /// Simule un export pour un document et des paramètres donnés.
    ///
    /// Reproduit mot pour mot le libellé de M1 afin de ne pas régresser l'UI.
    pub fn simulate(document: &Document, settings: &ExportSettings) -> Self {
        let width = ((document.width as f64 * settings.scale).round() as u32).max(1);
        let height = ((document.height as f64 * settings.scale).round() as u32).max(1);
        Self {
            message: format!(
                "Export simulé — {}.{} ({} px de large, {})",
                document.name,
                settings.format,
                width,
                settings.summary()
            ),
            width,
            height,
        }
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
    fn simulation_reprend_le_libelle_m1() {
        let doc = Document::new("Painted Hills", 5472, 2736);
        let result = ExportResult::simulate(&doc, &ExportSettings::default());
        assert_eq!(
            result.message,
            "Export simulé — Painted Hills.png (5472 px de large, PNG · qualité 90 % · taille d'origine · sRGB)"
        );
        assert_eq!(result.width, 5472);
        assert_eq!(result.height, 2736);
    }

    #[test]
    fn echelle_minimale_un_pixel() {
        let doc = Document::new("Petit", 10, 10);
        let settings = ExportSettings {
            scale: 0.01,
            ..ExportSettings::default()
        };
        let result = ExportResult::simulate(&doc, &settings);
        assert_eq!(result.width, 1);
        assert_eq!(result.height, 1);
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

    #[test]
    fn simulation_agrandit_les_deux_dimensions() {
        let doc = Document::new("Grand", 1920, 1080);
        let settings = ExportSettings {
            scale: 2.0,
            ..ExportSettings::default()
        };
        let result = ExportResult::simulate(&doc, &settings);
        assert_eq!((result.width, result.height), (3840, 2160));
        assert_eq!(
            result.message,
            "Export simulé — Grand.png (3840 px de large, PNG · qualité 90 % · 200 % · sRGB)"
        );
    }

    #[test]
    fn simulation_d_arrondi_la_largeur() {
        let doc = Document::new("Banc", 1001, 3);
        let settings = ExportSettings {
            format: "tiff".to_string(),
            scale: 0.5,
            ..ExportSettings::default()
        };
        let result = ExportResult::simulate(&doc, &settings);
        // 500,5 arrondit à 501 (au plus loin de zéro), 1,5 à 2.
        assert_eq!((result.width, result.height), (501, 2));
        assert!(result.message.contains(".tiff (501 px de large"));
    }
}
