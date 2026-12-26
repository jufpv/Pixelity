//! Document : toile, profil colorimétrique et graine d'aperçu.

/// Document ouvert dans une session.
///
/// Le seed ne sert qu'à l'aperçu déterministe de M2 (aucun pixel n'est encore
/// produit par le cœur) ; il disparaîtra au profit des tuiles en M3.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// Nom affiché (sans extension).
    pub name: String,
    /// Largeur en pixels.
    pub width: u32,
    /// Hauteur en pixels.
    pub height: u32,
    /// Résolution en points par pouce.
    pub resolution: f32,
    /// Espace colorimétrique de travail (libellé de profil).
    pub color_space: String,
    /// Profondeur de bits déclarée à l'import.
    pub bit_depth: u8,
    /// Profil ICC brut associé au document (source ou profil arbitraire).
    /// `None` signifie que seul le libellé `color_space` du catalogue est connu.
    pub icc_profile: Option<Vec<u8>>,
    /// Vrai dès qu'une commande a modifié le document.
    pub dirty: bool,
    /// Graine de l'aperçu provisoire.
    pub seed: u32,
}

impl Document {
    /// Document neuf avec les valeurs par défaut de l'application.
    pub fn new(name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            name: name.into(),
            width,
            height,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            icc_profile: None,
            dirty: false,
            seed: 1,
        }
    }

    /// Libellé de taille affiché dans l'interface (« 5472 × 2736 px »).
    pub fn size_label(&self) -> String {
        format!("{} × {} px", self.width, self.height)
    }
}

/// Spécification de création d'un document.
#[derive(Clone, Debug, PartialEq)]
pub struct NewDocumentSpec {
    /// Nom du document.
    pub name: String,
    /// Largeur en pixels.
    pub width: u32,
    /// Hauteur en pixels.
    pub height: u32,
    /// Résolution en points par pouce.
    pub resolution: f32,
    /// Espace colorimétrique.
    pub color_space: String,
    /// Profondeur de bits.
    pub bit_depth: u8,
    /// Fond : `Transparent`, `Blanc`, `Noir` ou `Couleur personnalisée`.
    pub background: String,
}

impl NewDocumentSpec {
    /// Document carré transparent, pratique pour les tests.
    pub fn square(name: impl Into<String>, side: u32) -> Self {
        Self {
            name: name.into(),
            width: side,
            height: side,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            background: "Transparent".to_string(),
        }
    }
}

/// Entrée de la liste des documents récents.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentDocument {
    /// Nom du document.
    pub name: String,
    /// Taille affichée (« 2480 × 3508 px »).
    pub size: String,
    /// Ancienneté affichée (« hier », « lundi »…).
    pub age: String,
    /// Graine de l'aperçu.
    pub seed: u32,
    /// Emplacement système du fichier (URI SAF ou chemin), absent pour un
    /// projet temporaire non enregistré.
    pub location: Option<String>,
    /// Vrai si le projet n'a pas encore été enregistré dans le système de
    /// fichiers ; il reste conservé dans le stockage interne avec un
    /// avertissement dans la liste des récents.
    pub temporary: bool,
}

impl RecentDocument {
    /// Construit une entrée récente temporaire (sans emplacement système).
    pub fn new(
        name: impl Into<String>,
        size: impl Into<String>,
        age: impl Into<String>,
        seed: u32,
    ) -> Self {
        Self {
            name: name.into(),
            size: size.into(),
            age: age.into(),
            seed,
            location: None,
            temporary: true,
        }
    }

    /// Associe un emplacement système à l'entrée et la marque comme enregistrée.
    pub fn with_location(mut self, location: Option<String>) -> Self {
        self.temporary = location.is_none();
        self.location = location;
        self
    }

    /// Construit une entrée récente enregistrée à un emplacement système.
    pub fn saved(
        name: impl Into<String>,
        size: impl Into<String>,
        age: impl Into<String>,
        seed: u32,
        location: impl Into<String>,
    ) -> Self {
        Self::new(name, size, age, seed).with_location(Some(location.into()))
    }

    /// Extrait `(largeur, hauteur)` du libellé de taille.
    ///
    /// Tolère les espaces autour du séparateur `×` et l'absence du suffixe
    /// `px`. Retourne `(3000, 2000)` si le libellé n'est pas exploitable,
    /// exactement comme la session locale de M1.
    pub fn dimensions(&self) -> (u32, u32) {
        let cleaned = self.size.replace(" px", "");
        let mut parts = cleaned.split('×');
        let width = parts
            .next()
            .and_then(|value| value.trim().parse::<u32>().ok())
            .unwrap_or(3000);
        let height = parts
            .next()
            .and_then(|value| value.trim().parse::<u32>().ok())
            .unwrap_or(2000);
        (width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taille_lisible() {
        let doc = Document::new("Test", 1920, 1080);
        assert_eq!(doc.size_label(), "1920 × 1080 px");
    }

    #[test]
    fn dimensions_recentes() {
        let recent = RecentDocument::new("A", "2480 × 3508 px", "hier", 7);
        assert_eq!(recent.dimensions(), (2480, 3508));
    }

    #[test]
    fn dimensions_tolerantes() {
        let recent = RecentDocument::new("A", " 640× 480 ", "hier", 7);
        assert_eq!(recent.dimensions(), (640, 480));
        let broken = RecentDocument::new("B", "illisible", "hier", 7);
        assert_eq!(broken.dimensions(), (3000, 2000));
    }

    #[test]
    fn valeurs_par_defaut() {
        let doc = Document::new("Sans nom", 800, 600);
        assert_eq!(doc.resolution, 72.0);
        assert_eq!(doc.color_space, "sRGB");
        assert_eq!(doc.bit_depth, 8);
        assert!(!doc.dirty);
        assert_eq!(doc.seed, 1);
    }

    #[test]
    fn spec_carree_transparente() {
        let spec = NewDocumentSpec::square("Carre", 512);
        assert_eq!(spec.name, "Carre");
        assert_eq!((spec.width, spec.height), (512, 512));
        assert_eq!(spec.resolution, 72.0);
        assert_eq!(spec.color_space, "sRGB");
        assert_eq!(spec.bit_depth, 8);
        assert_eq!(spec.background, "Transparent");
    }

    #[test]
    fn dimensions_sans_suffixe_px() {
        let recent = RecentDocument::new("A", "1920×1080", "hier", 1);
        assert_eq!(recent.dimensions(), (1920, 1080));
    }

    #[test]
    fn dimensions_partiellement_illisibles() {
        let hauteur_seule = RecentDocument::new("A", "× 480 px", "hier", 1);
        assert_eq!(hauteur_seule.dimensions(), (3000, 480));
        let largeur_seule = RecentDocument::new("B", "640", "hier", 1);
        assert_eq!(largeur_seule.dimensions(), (640, 2000));
        let negatif = RecentDocument::new("C", "-20 × 40 px", "hier", 1);
        assert_eq!(negatif.dimensions(), (3000, 40));
    }
}
