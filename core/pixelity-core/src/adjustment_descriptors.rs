//! Descripteurs des 20 réglages du catalogue de l'interface.
//!
//! Chaque descripteur reprend l'identifiant, le nom, la catégorie, le résumé
//! et les contrôles de `ui/lib/domain/catalog.dart`. Le cœur s'en sert pour
//! résoudre les valeurs par défaut et pour piloter les panneaux générés.
//!
//! Seul ajout volontaire par rapport au catalogue M5 : le curseur `strength`
//! (« Courbe en S ») du réglage `curves`, défini par nous pour le parcours
//! canonique.

/// Nature d'un contrôle de réglage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControlKind {
    /// Curseur numérique borné.
    Slider,
    /// Interrupteur (0 ou 1).
    Toggle,
    /// Choix parmi des options.
    Choice,
    /// Couleur ARGB encodée en `f64`.
    Color,
    /// Action ponctuelle (sans valeur persistante).
    Action,
}

/// Descripteur d'un contrôle de réglage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlDescriptor {
    /// Identifiant stable du contrôle dans son propriétaire.
    pub id: &'static str,
    /// Libellé affiché.
    pub label: &'static str,
    /// Nature du contrôle.
    pub kind: ControlKind,
    /// Borne inférieure pour les curseurs (ou 0 pour les autres).
    pub min: f64,
    /// Borne supérieure pour les curseurs (ou borne ARGB pour les couleurs).
    pub max: f64,
    /// Valeur numérique par défaut (ou ARGB par défaut pour une couleur).
    pub default_number: f64,
    /// Pas d'incrémentation.
    pub step: f64,
    /// Unité affichée, si elle existe.
    pub unit: Option<&'static str>,
    /// Options pour un contrôle de choix, vide sinon.
    pub options: &'static [&'static str],
    /// Choix par défaut (première option pour un choix, vide sinon).
    pub default_choice: &'static str,
}

/// Descripteur d'un réglage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdjustmentDescriptor {
    /// Identifiant stable du réglage.
    pub id: &'static str,
    /// Nom affiché.
    pub name: &'static str,
    /// Catégorie affichée.
    pub category: &'static str,
    /// Résumé affiché (peut être vide).
    pub summary: &'static str,
    /// Contrôles du réglage, dans l'ordre d'affichage.
    pub controls: &'static [ControlDescriptor],
}

const fn slider(
    id: &'static str,
    label: &'static str,
    min: f64,
    max: f64,
    default_number: f64,
    step: f64,
    unit: Option<&'static str>,
) -> ControlDescriptor {
    ControlDescriptor {
        id,
        label,
        kind: ControlKind::Slider,
        min,
        max,
        default_number,
        step,
        unit,
        options: &[],
        default_choice: "",
    }
}

const fn toggle(id: &'static str, label: &'static str, default_number: f64) -> ControlDescriptor {
    ControlDescriptor {
        id,
        label,
        kind: ControlKind::Toggle,
        min: 0.0,
        max: 1.0,
        default_number,
        step: 1.0,
        unit: None,
        options: &[],
        default_choice: "",
    }
}

const fn choice(
    id: &'static str,
    label: &'static str,
    options: &'static [&'static str],
    default_choice: &'static str,
) -> ControlDescriptor {
    ControlDescriptor {
        id,
        label,
        kind: ControlKind::Choice,
        min: 0.0,
        max: 1.0,
        default_number: 0.0,
        step: 1.0,
        unit: None,
        options,
        default_choice,
    }
}

const fn color(id: &'static str, label: &'static str, default_number: f64) -> ControlDescriptor {
    ControlDescriptor {
        id,
        label,
        kind: ControlKind::Color,
        min: 0.0,
        max: 4_294_967_295.0,
        default_number,
        step: 1.0,
        unit: None,
        options: &[],
        default_choice: "",
    }
}

const fn action(id: &'static str, label: &'static str) -> ControlDescriptor {
    ControlDescriptor {
        id,
        label,
        kind: ControlKind::Action,
        min: 0.0,
        max: 1.0,
        default_number: 0.0,
        step: 1.0,
        unit: None,
        options: &[],
        default_choice: "",
    }
}

const LEVEL_CHANNELS: &[&str] = &["RVBA", "Rouge", "Vert", "Bleu"];
const CURVE_CHANNELS: &[&str] = &["RVB", "Rouge", "Vert", "Bleu"];
const CURVE_INTERPOLATIONS: &[&str] = &["Monotone", "Catmull-Rom", "Linéaire"];
const CLARITY_RANGES: &[&str] = &["Tons moyens", "Ombres", "Hautes lumières", "Tout"];
const HSL_BANDS: &[&str] = &[
    "Rouge", "Orange", "Jaune", "Vert", "Cyan", "Bleu", "Violet", "Magenta",
];
const TONE_RANGES: &[&str] = &["Ombres", "Tons moyens", "Hautes lumières"];
const MIXER_OUTPUTS: &[&str] = &["Rouge", "Vert", "Bleu"];
const INVERT_CHANNELS: &[&str] = &["RVB", "Rouge", "Vert", "Bleu", "Alpha"];
const LUT_INTERPOLATIONS: &[&str] = &["Trilinéaire", "Tétraédrique"];
const DENOISE_ENGINES: &[&str] = &["Rapide", "Qualité", "IA locale"];
const MATCH_METHODS: &[&str] = &["Statistiques", "Histogramme", "Points de contrôle"];
const SUPER_FACTORS: &[&str] = &["×1,5", "×2", "×3", "×4"];
const SUPER_ENGINES: &[&str] = &["Local (recommandé)", "Serveur"];

/// Les 27 modes de fusion du catalogue, dans l'ordre d'affichage.
const BLEND_MODES: &[&str] = &[
    "Normal",
    "Obscurcir",
    "Produit",
    "Densité couleur -",
    "Densité linéaire -",
    "Couleur plus sombre",
    "Éclaircir",
    "Superposition",
    "Densité couleur +",
    "Densité linéaire +",
    "Couleur plus claire",
    "Incrustation",
    "Lumière douce",
    "Lumière crue",
    "Lumière vive",
    "Lumière linéaire",
    "Lumière ponctuelle",
    "Mélange maximal",
    "Différence",
    "Exclusion",
    "Soustraction",
    "Division",
    "Teinte",
    "Saturation",
    "Couleur",
    "Luminosité",
    "Traversant",
];

const EXPOSURE_CONTROLS: &[ControlDescriptor] = &[
    slider("exposure", "Exposition", -4.0, 4.0, 0.0, 0.01, Some("EV")),
    slider("brightness", "Luminosité", -1.0, 1.0, 0.0, 0.01, Some("%")),
    slider("contrast", "Contraste", -1.0, 1.0, 0.0, 0.01, Some("%")),
    slider("blackPoint", "Point noir", -0.5, 0.5, 0.0, 0.01, None),
    slider("recovery", "Récupération", 0.0, 1.0, 0.0, 0.01, Some("%")),
    toggle("preserveLuminance", "Préserver la luminance", 1.0),
];

const WHITE_BALANCE_CONTROLS: &[ControlDescriptor] = &[
    slider(
        "temperature",
        "Température",
        2000.0,
        11000.0,
        6500.0,
        10.0,
        Some("K"),
    ),
    slider("tint", "Teinte", -100.0, 100.0, 0.0, 1.0, None),
    action("grayPoint", "Définir le point gris"),
    action("auto", "Balance automatique"),
];

const LEVELS_CONTROLS: &[ControlDescriptor] = &[
    choice("channel", "Canal", LEVEL_CHANNELS, "RVBA"),
    slider("inBlack", "Entrée noire", 0.0, 1.0, 0.0, 0.003, None),
    slider("gamma", "Gamma", 0.1, 4.0, 1.0, 0.01, None),
    slider("inWhite", "Entrée blanche", 0.0, 1.0, 1.0, 0.003, None),
    slider("outBlack", "Sortie noire", 0.0, 1.0, 0.0, 0.003, None),
    slider("outWhite", "Sortie blanche", 0.0, 1.0, 1.0, 0.003, None),
];

const CURVES_CONTROLS: &[ControlDescriptor] = &[
    choice("channel", "Canal", CURVE_CHANNELS, "RVB"),
    slider("blackPoint", "Point noir", 0.0, 1.0, 0.0, 0.003, None),
    slider("whitePoint", "Point blanc", 0.0, 1.0, 1.0, 0.003, None),
    choice(
        "interpolation",
        "Interpolation",
        CURVE_INTERPOLATIONS,
        "Monotone",
    ),
    action("smooth", "Lisser"),
    slider("strength", "Courbe en S", -1.0, 1.0, 0.0, 0.01, Some("%")),
];

const CLARITY_CONTROLS: &[ControlDescriptor] = &[
    slider("clarity", "Clarté", -1.0, 1.0, 0.0, 0.01, Some("%")),
    slider("texture", "Texture", -1.0, 1.0, 0.0, 0.01, Some("%")),
    choice("range", "Plage", CLARITY_RANGES, "Tons moyens"),
];

const HSL_CONTROLS: &[ControlDescriptor] = &[
    choice("band", "Bande", HSL_BANDS, "Rouge"),
    slider("hue", "Teinte", -180.0, 180.0, 0.0, 1.0, Some("°")),
    slider("saturation", "Saturation", -1.0, 1.0, 0.0, 0.01, Some("%")),
    slider("luminance", "Luminance", -1.0, 1.0, 0.0, 0.01, Some("%")),
    slider(
        "overlap",
        "Chevauchement des bandes",
        0.0,
        1.0,
        0.5,
        0.01,
        Some("%"),
    ),
];

const VIBRANCE_CONTROLS: &[ControlDescriptor] = &[
    slider("vibrance", "Vibrance", -1.0, 1.0, 0.0, 0.01, Some("%")),
    slider("saturation", "Saturation", -1.0, 1.0, 0.0, 0.01, Some("%")),
    toggle("skinProtect", "Protéger les tons de peau", 1.0),
];

const COLOR_BALANCE_CONTROLS: &[ControlDescriptor] = &[
    choice("range", "Plage", TONE_RANGES, "Ombres"),
    slider("hue", "Teinte", 0.0, 360.0, 180.0, 1.0, Some("°")),
    slider("amount", "Intensité", 0.0, 1.0, 0.0, 0.01, Some("%")),
    toggle("preserveLuminosity", "Préserver la luminosité", 1.0),
];

const CHANNEL_MIXER_CONTROLS: &[ControlDescriptor] = &[
    choice("output", "Canal de sortie", MIXER_OUTPUTS, "Rouge"),
    slider("red", "Rouge", -2.0, 2.0, 1.0, 0.01, Some("%")),
    slider("green", "Vert", -2.0, 2.0, 0.0, 0.01, Some("%")),
    slider("blue", "Bleu", -2.0, 2.0, 0.0, 0.01, Some("%")),
    toggle("monochrome", "Monochrome", 0.0),
];

const MONOCHROME_CONTROLS: &[ControlDescriptor] = &[
    slider("red", "Rouge", -1.0, 1.0, 0.0, 0.01, Some("%")),
    slider("green", "Vert", -1.0, 1.0, 0.0, 0.01, Some("%")),
    slider("blue", "Bleu", -1.0, 1.0, 0.0, 0.01, Some("%")),
    color("tone", "Virage", 0xFF80_8080u32 as f64),
    slider(
        "toning",
        "Intensité du virage",
        0.0,
        1.0,
        0.0,
        0.01,
        Some("%"),
    ),
];

const COLOR_REPLACE_CONTROLS: &[ControlDescriptor] = &[
    color("target", "Couleur cible", 0.0),
    color("replacement", "Remplacement", 0.0),
    slider("tolerance", "Tolérance", 0.0, 1.0, 0.2, 0.01, Some("%")),
    slider("softness", "Adoucissement", 0.0, 1.0, 0.3, 0.01, Some("%")),
];

const INVERT_CONTROLS: &[ControlDescriptor] = &[
    choice("channel", "Canal", INVERT_CHANNELS, "RVB"),
    choice("blend", "Mode de fusion", BLEND_MODES, "Normal"),
    slider("opacity", "Opacité", 0.0, 1.0, 1.0, 0.01, Some("%")),
];

const POSTERIZE_CONTROLS: &[ControlDescriptor] =
    &[slider("levels", "Niveaux", 2.0, 255.0, 4.0, 1.0, None)];

const THRESHOLD_CONTROLS: &[ControlDescriptor] =
    &[slider("threshold", "Seuil", 1.0, 255.0, 128.0, 1.0, None)];

const LUT_CONTROLS: &[ControlDescriptor] = &[
    action("file", "Fichier .cube / .3dl"),
    slider("intensity", "Intensité", 0.0, 1.0, 1.0, 0.01, Some("%")),
    choice(
        "interpolation",
        "Interpolation",
        LUT_INTERPOLATIONS,
        "Trilinéaire",
    ),
];

const SHARPEN_CONTROLS: &[ControlDescriptor] = &[
    slider("amount", "Intensité", 0.0, 2.0, 0.4, 0.01, Some("%")),
    slider("radius", "Rayon", 0.2, 50.0, 1.2, 0.1, Some("px")),
    slider("threshold", "Seuil", 0.0, 1.0, 0.05, 0.01, Some("%")),
    toggle("halo", "Réduire les halos", 1.0),
];

const DENOISE_CONTROLS: &[ControlDescriptor] = &[
    slider(
        "luminance",
        "Bruit de luminance",
        0.0,
        1.0,
        0.2,
        0.01,
        Some("%"),
    ),
    slider("chroma", "Bruit de couleur", 0.0, 1.0, 0.3, 0.01, Some("%")),
    slider(
        "detail",
        "Préserver les détails",
        0.0,
        1.0,
        0.7,
        0.01,
        Some("%"),
    ),
    choice("engine", "Moteur", DENOISE_ENGINES, "Rapide"),
];

const DEBAND_CONTROLS: &[ControlDescriptor] = &[
    slider("strength", "Intensité", 0.0, 1.0, 0.5, 0.01, Some("%")),
    slider(
        "preserveDetail",
        "Préserver les détails",
        0.0,
        1.0,
        0.6,
        0.01,
        Some("%"),
    ),
];

const COLOR_MATCH_CONTROLS: &[ControlDescriptor] = &[
    action("source", "Image source"),
    slider("strength", "Intensité", 0.0, 1.0, 0.7, 0.01, Some("%")),
    choice("method", "Méthode", MATCH_METHODS, "Statistiques"),
];

const SUPER_RESOLUTION_CONTROLS: &[ControlDescriptor] = &[
    choice("factor", "Facteur", SUPER_FACTORS, "×1,5"),
    toggle("denoise", "Réduire le bruit", 1.0),
    toggle("face", "Améliorer les visages", 1.0),
    choice("engine", "Moteur", SUPER_ENGINES, "Local (recommandé)"),
];

/// Catalogue des 20 réglages, dans l'ordre du catalogue de l'interface.
pub static DESCRIPTORS: &[AdjustmentDescriptor] = &[
    AdjustmentDescriptor {
        id: "exposure",
        name: "Exposition",
        category: "Lumière et couleur",
        summary: "Luminosité globale, contraste et point noir",
        controls: EXPOSURE_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "whiteBalance",
        name: "Balance des blancs",
        category: "Lumière et couleur",
        summary: "Température, teinte et point gris",
        controls: WHITE_BALANCE_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "levels",
        name: "Niveaux",
        category: "Lumière et couleur",
        summary: "",
        controls: LEVELS_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "curves",
        name: "Courbes",
        category: "Lumière et couleur",
        summary: "Courbe tonale par canal",
        controls: CURVES_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "clarity",
        name: "Clarté et texture",
        category: "Lumière et couleur",
        summary: "Micro-contraste par plage tonale",
        controls: CLARITY_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "hsl",
        name: "Teinte, saturation, luminance",
        category: "Couleur",
        summary: "Huit bandes de couleur",
        controls: HSL_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "vibrance",
        name: "Vibrance",
        category: "Couleur",
        summary: "",
        controls: VIBRANCE_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "colorBalance",
        name: "Étalonnage",
        category: "Couleur",
        summary: "Roues lift / gamma / gain",
        controls: COLOR_BALANCE_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "channelMixer",
        name: "Mélangeur de canaux",
        category: "Couleur",
        summary: "",
        controls: CHANNEL_MIXER_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "monochrome",
        name: "Noir et blanc",
        category: "Couleur",
        summary: "",
        controls: MONOCHROME_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "colorReplace",
        name: "Remplacement de couleur",
        category: "Couleur",
        summary: "",
        controls: COLOR_REPLACE_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "invert",
        name: "Inversion",
        category: "Couleur",
        summary: "",
        controls: INVERT_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "posterize",
        name: "Postérisation",
        category: "Couleur",
        summary: "Réduction du nombre de niveaux par canal",
        controls: POSTERIZE_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "threshold",
        name: "Seuil",
        category: "Lumière et couleur",
        summary: "Binarisation selon la luminance",
        controls: THRESHOLD_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "lut",
        name: "LUT",
        category: "Couleur",
        summary: "",
        controls: LUT_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "sharpen",
        name: "Netteté",
        category: "Détail",
        summary: "",
        controls: SHARPEN_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "denoise",
        name: "Débruitage",
        category: "Détail",
        summary: "",
        controls: DENOISE_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "deband",
        name: "Débanding",
        category: "Détail",
        summary: "",
        controls: DEBAND_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "colorMatch",
        name: "Correspondance de couleurs",
        category: "Automatique",
        summary: "",
        controls: COLOR_MATCH_CONTROLS,
    },
    AdjustmentDescriptor {
        id: "superResolution",
        name: "Super résolution",
        category: "Automatique",
        summary: "",
        controls: SUPER_RESOLUTION_CONTROLS,
    },
];

/// Recherche un descripteur par identifiant stable.
pub fn descriptor(id: &str) -> Option<&'static AdjustmentDescriptor> {
    DESCRIPTORS.iter().find(|descriptor| descriptor.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_de_vingt_reglages() {
        assert_eq!(DESCRIPTORS.len(), 20);
        let ids: Vec<_> = DESCRIPTORS.iter().map(|item| item.id).collect();
        let expected = [
            "exposure",
            "whiteBalance",
            "levels",
            "curves",
            "clarity",
            "hsl",
            "vibrance",
            "colorBalance",
            "channelMixer",
            "monochrome",
            "colorReplace",
            "invert",
            "posterize",
            "threshold",
            "lut",
            "sharpen",
            "denoise",
            "deband",
            "colorMatch",
            "superResolution",
        ];
        assert_eq!(ids, expected);
        for id in expected {
            assert_eq!(descriptor(id).map(|item| item.id), Some(id));
        }
        assert!(descriptor("inconnu").is_none());
    }

    #[test]
    fn controles_coherents() {
        for adjustment in DESCRIPTORS {
            assert!(!adjustment.name.is_empty());
            assert!(!adjustment.category.is_empty());
            for control in adjustment.controls {
                assert!(!control.id.is_empty());
                assert!(!control.label.is_empty());
                match control.kind {
                    ControlKind::Slider => {
                        assert!(
                            control.min < control.max,
                            "{}/{}",
                            adjustment.id,
                            control.id
                        );
                        assert!(control.default_number >= control.min);
                        assert!(control.default_number <= control.max);
                        assert!(control.step > 0.0);
                        assert!(control.options.is_empty());
                    }
                    ControlKind::Toggle => {
                        assert!(control.default_number == 0.0 || control.default_number == 1.0);
                        assert!(control.options.is_empty());
                    }
                    ControlKind::Choice => {
                        assert!(!control.options.is_empty());
                        assert!(control.options.contains(&control.default_choice));
                    }
                    ControlKind::Color => {
                        assert!(control.default_number >= 0.0);
                        assert!(control.default_number <= 4_294_967_295.0);
                    }
                    ControlKind::Action => {
                        assert!(control.options.is_empty());
                    }
                }
            }
        }
    }

    #[test]
    fn courbe_en_s_ajoutee_uniquement_aux_courbes() {
        let curves = descriptor("curves").expect("curves");
        let strength = curves
            .controls
            .iter()
            .find(|control| control.id == "strength")
            .expect("strength");
        assert_eq!(strength.kind, ControlKind::Slider);
        assert_eq!(strength.label, "Courbe en S");
        assert_eq!(strength.min, -1.0);
        assert_eq!(strength.max, 1.0);
        assert_eq!(strength.default_number, 0.0);
        assert_eq!(strength.step, 0.01);
        assert_eq!(strength.unit, Some("%"));
        // Le catalogue M5 ne comptait pas ce contrôle dans `curves` : le
        // réglage en compte désormais six.
        assert_eq!(curves.controls.len(), 6);
    }
}
