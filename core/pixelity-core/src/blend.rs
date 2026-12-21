//! Modes de fusion et composition alpha.
//!
//! Les 27 modes du catalogue de l'interface (voir `ui/lib/domain/catalog.dart`)
//! sont implémentés selon les formules publiques du modèle de composition W3C
//! (`Compositing and Blending Level 1`) et de la spécification PDF, étendues
//! aux modes « Densité linéaire », « Soustraction », « Division », « Densité
//! couleur » et « Densité linéaire » propres aux éditeurs d'image.
//!
//! Toutes les opérations s'effectuent sur des [`LinRgba`] **prémultipliés en
//! linéaire**. La formule générale, pour un fond `Cb` d'alpha `ab` et une
//! source `Cs` d'alpha `as` :
//!
//! ```text
//! co = Cs·(1 − ab) + Cb·(1 − as) + as·ab·B(Cb/as, Cs/as)
//! ao = as + ab·(1 − as)
//! ```
//!
//! `B` est la fonction de fusion, évaluée sur les couleurs **non
//! prémultipliées**. `PassThrough` n'a de sens que pour un groupe : appliqué à
//! un calque, il se comporte comme `Normal`.

use crate::color::LinRgba;

/// Mode de fusion d'un calque.
///
/// L'ordre reprend celui du catalogue de l'interface ; `label()` renvoie le
/// libellé français affiché et constitue la clé stable échangée avec Flutter
/// en M2. `id()` fournit l'identifiant anglais destiné au format natif.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlendMode {
    /// Normal (source-over).
    #[default]
    Normal,
    /// Obscurcir.
    Darken,
    /// Produit.
    Multiply,
    /// Densité couleur −.
    ColorBurn,
    /// Densité linéaire −.
    LinearBurn,
    /// Couleur plus sombre.
    DarkerColor,
    /// Éclaircir.
    Lighten,
    /// Superposition (screen).
    Screen,
    /// Densité couleur +.
    ColorDodge,
    /// Densité linéaire +.
    LinearDodge,
    /// Couleur plus claire.
    LighterColor,
    /// Incrustation (overlay).
    Overlay,
    /// Lumière douce.
    SoftLight,
    /// Lumière crue.
    HardLight,
    /// Lumière vive.
    VividLight,
    /// Lumière linéaire.
    LinearLight,
    /// Lumière ponctuelle.
    PinLight,
    /// Mélange maximal (hard mix).
    HardMix,
    /// Différence.
    Difference,
    /// Exclusion.
    Exclusion,
    /// Soustraction.
    Subtract,
    /// Division.
    Divide,
    /// Teinte.
    Hue,
    /// Saturation.
    Saturation,
    /// Couleur.
    Color,
    /// Luminosité.
    Luminosity,
    /// Traversant (groupes uniquement).
    PassThrough,
}

impl BlendMode {
    /// Les 27 modes, dans l'ordre du catalogue.
    pub const ALL: [BlendMode; 27] = [
        BlendMode::Normal,
        BlendMode::Darken,
        BlendMode::Multiply,
        BlendMode::ColorBurn,
        BlendMode::LinearBurn,
        BlendMode::DarkerColor,
        BlendMode::Lighten,
        BlendMode::Screen,
        BlendMode::ColorDodge,
        BlendMode::LinearDodge,
        BlendMode::LighterColor,
        BlendMode::Overlay,
        BlendMode::SoftLight,
        BlendMode::HardLight,
        BlendMode::VividLight,
        BlendMode::LinearLight,
        BlendMode::PinLight,
        BlendMode::HardMix,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Subtract,
        BlendMode::Divide,
        BlendMode::Hue,
        BlendMode::Saturation,
        BlendMode::Color,
        BlendMode::Luminosity,
        BlendMode::PassThrough,
    ];

    /// Libellé français, identique au catalogue de l'interface.
    pub const fn label(self) -> &'static str {
        match self {
            BlendMode::Normal => "Normal",
            BlendMode::Darken => "Obscurcir",
            BlendMode::Multiply => "Produit",
            BlendMode::ColorBurn => "Densité couleur -",
            BlendMode::LinearBurn => "Densité linéaire -",
            BlendMode::DarkerColor => "Couleur plus sombre",
            BlendMode::Lighten => "Éclaircir",
            BlendMode::Screen => "Superposition",
            BlendMode::ColorDodge => "Densité couleur +",
            BlendMode::LinearDodge => "Densité linéaire +",
            BlendMode::LighterColor => "Couleur plus claire",
            BlendMode::Overlay => "Incrustation",
            BlendMode::SoftLight => "Lumière douce",
            BlendMode::HardLight => "Lumière crue",
            BlendMode::VividLight => "Lumière vive",
            BlendMode::LinearLight => "Lumière linéaire",
            BlendMode::PinLight => "Lumière ponctuelle",
            BlendMode::HardMix => "Mélange maximal",
            BlendMode::Difference => "Différence",
            BlendMode::Exclusion => "Exclusion",
            BlendMode::Subtract => "Soustraction",
            BlendMode::Divide => "Division",
            BlendMode::Hue => "Teinte",
            BlendMode::Saturation => "Saturation",
            BlendMode::Color => "Couleur",
            BlendMode::Luminosity => "Luminosité",
            BlendMode::PassThrough => "Traversant",
        }
    }

    /// Identifiant stable, indépendant de la langue (format natif, recettes).
    pub const fn id(self) -> &'static str {
        match self {
            BlendMode::Normal => "normal",
            BlendMode::Darken => "darken",
            BlendMode::Multiply => "multiply",
            BlendMode::ColorBurn => "color-burn",
            BlendMode::LinearBurn => "linear-burn",
            BlendMode::DarkerColor => "darker-color",
            BlendMode::Lighten => "lighten",
            BlendMode::Screen => "screen",
            BlendMode::ColorDodge => "color-dodge",
            BlendMode::LinearDodge => "linear-dodge",
            BlendMode::LighterColor => "lighter-color",
            BlendMode::Overlay => "overlay",
            BlendMode::SoftLight => "soft-light",
            BlendMode::HardLight => "hard-light",
            BlendMode::VividLight => "vivid-light",
            BlendMode::LinearLight => "linear-light",
            BlendMode::PinLight => "pin-light",
            BlendMode::HardMix => "hard-mix",
            BlendMode::Difference => "difference",
            BlendMode::Exclusion => "exclusion",
            BlendMode::Subtract => "subtract",
            BlendMode::Divide => "divide",
            BlendMode::Hue => "hue",
            BlendMode::Saturation => "saturation",
            BlendMode::Color => "color",
            BlendMode::Luminosity => "luminosity",
            BlendMode::PassThrough => "pass-through",
        }
    }

    /// Analyse un libellé français tel qu'envoyé par l'interface.
    pub fn parse_label(label: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|mode| mode.label() == label)
    }

    /// Analyse un identifiant stable.
    pub fn parse_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|mode| mode.id() == id)
    }

    /// Libellé inconnu → `Normal` (l'interface n'émet que des libellés du
    /// catalogue, mais un document importé peut en contenir d'autres).
    pub fn from_label_or_normal(label: &str) -> Self {
        Self::parse_label(label).unwrap_or(BlendMode::Normal)
    }

    /// Vrai pour les modes séparables (les quatre modes HSL ne le sont pas).
    pub fn is_separable(self) -> bool {
        !matches!(
            self,
            BlendMode::Hue | BlendMode::Saturation | BlendMode::Color | BlendMode::Luminosity
        )
    }

    /// Vrai pour le mode de groupe « Traversant ».
    pub fn is_pass_through(self) -> bool {
        self == BlendMode::PassThrough
    }

    /// Fonction de fusion `B(Cb, Cs)` sur des couleurs non prémultipliées.
    pub fn blend(self, backdrop: [f32; 3], source: [f32; 3]) -> [f32; 3] {
        match self {
            BlendMode::Normal | BlendMode::PassThrough => source,
            BlendMode::Multiply => {
                let mut out = [0.0; 3];
                for channel in 0..3 {
                    out[channel] = backdrop[channel] * source[channel];
                }
                out
            }
            BlendMode::Screen => {
                let mut out = [0.0; 3];
                for channel in 0..3 {
                    out[channel] = screen(backdrop[channel], source[channel]);
                }
                out
            }
            BlendMode::Overlay => {
                let mut out = [0.0; 3];
                for channel in 0..3 {
                    out[channel] = hard_light(source[channel], backdrop[channel]);
                }
                out
            }
            BlendMode::Darken => componentwise(backdrop, source, f32::min),
            BlendMode::Lighten => componentwise(backdrop, source, f32::max),
            BlendMode::ColorDodge => componentwise(backdrop, source, color_dodge),
            BlendMode::ColorBurn => componentwise(backdrop, source, color_burn),
            BlendMode::HardLight => componentwise(backdrop, source, hard_light),
            BlendMode::SoftLight => componentwise(backdrop, source, soft_light),
            BlendMode::Difference => componentwise(backdrop, source, |cb, cs| (cb - cs).abs()),
            BlendMode::Exclusion => {
                componentwise(backdrop, source, |cb, cs| cb + cs - 2.0 * cb * cs)
            }
            BlendMode::LinearBurn => {
                componentwise(backdrop, source, |cb, cs| (cb + cs - 1.0).clamp(0.0, 1.0))
            }
            BlendMode::LinearDodge => {
                componentwise(backdrop, source, |cb, cs| (cb + cs).clamp(0.0, 1.0))
            }
            BlendMode::LinearLight => componentwise(backdrop, source, |cb, cs| {
                (cb + 2.0 * cs - 1.0).clamp(0.0, 1.0)
            }),
            BlendMode::VividLight => componentwise(backdrop, source, |cb, cs| {
                if cs <= 0.5 {
                    color_burn(cb, 2.0 * cs)
                } else {
                    color_dodge(cb, 2.0 * (cs - 0.5))
                }
            }),
            BlendMode::PinLight => componentwise(backdrop, source, |cb, cs| {
                if cs <= 0.5 {
                    cb.min(2.0 * cs)
                } else {
                    cb.max(2.0 * (cs - 0.5))
                }
            }),
            BlendMode::HardMix => {
                componentwise(
                    backdrop,
                    source,
                    |cb, cs| {
                        if cb + cs >= 1.0 {
                            1.0
                        } else {
                            0.0
                        }
                    },
                )
            }
            BlendMode::Subtract => {
                componentwise(backdrop, source, |cb, cs| (cb - cs).clamp(0.0, 1.0))
            }
            BlendMode::Divide => componentwise(backdrop, source, |cb, cs| {
                if cs <= 0.0 {
                    1.0
                } else {
                    (cb / cs).clamp(0.0, 1.0)
                }
            }),
            BlendMode::DarkerColor => {
                if luma(backdrop) <= luma(source) {
                    backdrop
                } else {
                    source
                }
            }
            BlendMode::LighterColor => {
                if luma(backdrop) >= luma(source) {
                    backdrop
                } else {
                    source
                }
            }
            BlendMode::Hue => {
                set_luminosity(set_saturation(source, saturation(backdrop)), luma(backdrop))
            }
            BlendMode::Saturation => {
                set_luminosity(set_saturation(backdrop, saturation(source)), luma(backdrop))
            }
            BlendMode::Color => set_luminosity(source, luma(backdrop)),
            BlendMode::Luminosity => set_luminosity(backdrop, luma(source)),
        }
    }
}

/// Compose une source sur un fond pour un mode de fusion donné.
pub fn composite(backdrop: LinRgba, source: LinRgba, mode: BlendMode) -> LinRgba {
    if source.a <= 0.0 {
        return backdrop;
    }
    if backdrop.a <= 0.0 {
        return source;
    }
    let alpha_b = backdrop.a.min(1.0);
    let alpha_s = source.a.min(1.0);
    let blended = mode.blend(backdrop.straight(), source.straight());
    let weight_b = 1.0 - alpha_s;
    let weight_s = 1.0 - alpha_b;
    let weight_blend = alpha_s * alpha_b;
    let mut out = LinRgba {
        r: source.r * weight_s + backdrop.r * weight_b + blended[0] * weight_blend,
        g: source.g * weight_s + backdrop.g * weight_b + blended[1] * weight_blend,
        b: source.b * weight_s + backdrop.b * weight_b + blended[2] * weight_blend,
        a: alpha_s + alpha_b * (1.0 - alpha_s),
    };
    out.r = out.r.clamp(0.0, out.a);
    out.g = out.g.clamp(0.0, out.a);
    out.b = out.b.clamp(0.0, out.a);
    out
}

// --- fonctions de fusion séparables ---------------------------------------

fn componentwise(
    backdrop: [f32; 3],
    source: [f32; 3],
    function: impl Fn(f32, f32) -> f32,
) -> [f32; 3] {
    [
        function(backdrop[0], source[0]).clamp(0.0, 1.0),
        function(backdrop[1], source[1]).clamp(0.0, 1.0),
        function(backdrop[2], source[2]).clamp(0.0, 1.0),
    ]
}

fn screen(backdrop: f32, source: f32) -> f32 {
    backdrop + source - backdrop * source
}

fn hard_light(backdrop: f32, source: f32) -> f32 {
    if source <= 0.5 {
        backdrop * (2.0 * source)
    } else {
        screen(backdrop, 2.0 * source - 1.0)
    }
}

fn color_dodge(backdrop: f32, source: f32) -> f32 {
    if backdrop <= 0.0 {
        0.0
    } else if source >= 1.0 {
        1.0
    } else {
        (backdrop / (1.0 - source)).min(1.0)
    }
}

fn color_burn(backdrop: f32, source: f32) -> f32 {
    if backdrop >= 1.0 {
        1.0
    } else if source <= 0.0 {
        0.0
    } else {
        1.0 - ((1.0 - backdrop) / source).min(1.0)
    }
}

fn soft_light(backdrop: f32, source: f32) -> f32 {
    if source <= 0.5 {
        backdrop - (1.0 - 2.0 * source) * backdrop * (1.0 - backdrop)
    } else {
        let d = if backdrop <= 0.25 {
            ((16.0 * backdrop - 12.0) * backdrop + 4.0) * backdrop
        } else {
            backdrop.sqrt()
        };
        backdrop + (2.0 * source - 1.0) * (d - backdrop)
    }
}

// --- fonctions non séparables (HSL) ---------------------------------------

fn luma(color: [f32; 3]) -> f32 {
    0.3 * color[0] + 0.59 * color[1] + 0.11 * color[2]
}

fn saturation(color: [f32; 3]) -> f32 {
    let max = color[0].max(color[1]).max(color[2]);
    let min = color[0].min(color[1]).min(color[2]);
    max - min
}

fn set_luminosity(color: [f32; 3], target: f32) -> [f32; 3] {
    let delta = target - luma(color);
    clip_color([color[0] + delta, color[1] + delta, color[2] + delta])
}

fn clip_color(color: [f32; 3]) -> [f32; 3] {
    let lum = luma(color);
    let min = color[0].min(color[1]).min(color[2]);
    let max = color[0].max(color[1]).max(color[2]);
    let mut out = color;
    if min < 0.0 && (lum - min).abs() > f32::EPSILON {
        for channel in &mut out {
            *channel = lum + (*channel - lum) * lum / (lum - min);
        }
    }
    if max > 1.0 && (max - lum).abs() > f32::EPSILON {
        for channel in &mut out {
            *channel = lum + (*channel - lum) * (1.0 - lum) / (max - lum);
        }
    }
    [
        out[0].clamp(0.0, 1.0),
        out[1].clamp(0.0, 1.0),
        out[2].clamp(0.0, 1.0),
    ]
}

fn set_saturation(color: [f32; 3], target: f32) -> [f32; 3] {
    let mut indices = [0usize, 1usize, 2usize];
    indices.sort_by(|a, b| {
        color[*a]
            .partial_cmp(&color[*b])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let (min_i, mid_i, max_i) = (indices[0], indices[1], indices[2]);
    let mut out = [0.0f32; 3];
    if color[max_i] > color[min_i] {
        out[mid_i] = (color[mid_i] - color[min_i]) * target / (color[max_i] - color[min_i]);
        out[max_i] = target;
    } else {
        out[mid_i] = 0.0;
        out[max_i] = 0.0;
    }
    out[min_i] = 0.0;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn straight(r: f32, g: f32, b: f32) -> LinRgba {
        LinRgba::from_straight(r, g, b, 1.0)
    }

    #[test]
    fn catalogue_complet_et_stable() {
        assert_eq!(BlendMode::ALL.len(), 27);
        for mode in BlendMode::ALL {
            assert_eq!(BlendMode::parse_label(mode.label()), Some(mode));
            assert_eq!(BlendMode::parse_id(mode.id()), Some(mode));
        }
        assert_eq!(BlendMode::parse_label("Inconnu"), None);
        assert_eq!(
            BlendMode::from_label_or_normal("inconnu"),
            BlendMode::Normal
        );
        assert_eq!(BlendMode::default(), BlendMode::Normal);
        assert_eq!(BlendMode::Hue.label(), "Teinte");
        assert_eq!(BlendMode::PassThrough.id(), "pass-through");
        assert!(!BlendMode::Hue.is_separable());
        assert!(BlendMode::PassThrough.is_pass_through());
    }

    #[test]
    fn normal_est_la_formule_source_over() {
        let red = straight(1.0, 0.0, 0.0);
        let blue = straight(0.0, 0.0, 1.0);
        assert_eq!(composite(red, blue, BlendMode::Normal), blue);
        let half_blue = LinRgba::from_straight(0.0, 0.0, 1.0, 0.5);
        let out = composite(red, half_blue, BlendMode::Normal);
        assert!((out.r - 0.5).abs() < 1e-6);
        assert!((out.b - 0.5).abs() < 1e-6);
        assert!((out.a - 1.0).abs() < 1e-6);
    }

    #[test]
    fn source_transparente_ou_fond_vide() {
        let red = straight(1.0, 0.0, 0.0);
        assert_eq!(
            composite(red, LinRgba::TRANSPARENT, BlendMode::Multiply),
            red
        );
        let green = straight(0.0, 1.0, 0.0);
        assert_eq!(
            composite(LinRgba::TRANSPARENT, green, BlendMode::Multiply),
            green
        );
    }

    #[test]
    fn modes_separables_de_reference() {
        let cb = [0.4, 0.5, 0.6];
        let cs = [0.5, 0.25, 0.75];
        let close = |actual: [f32; 3], expected: [f32; 3]| {
            for channel in 0..3 {
                assert!(
                    (actual[channel] - expected[channel]).abs() < 1e-6,
                    "{actual:?} != {expected:?}"
                );
            }
        };
        close(BlendMode::Multiply.blend(cb, cs), [0.2, 0.125, 0.45]);
        close(BlendMode::Screen.blend(cb, cs), [0.7, 0.625, 0.9]);
        close(BlendMode::Darken.blend(cb, cs), [0.4, 0.25, 0.6]);
        close(BlendMode::Lighten.blend(cb, cs), [0.5, 0.5, 0.75]);
        close(BlendMode::Difference.blend(cb, cs), [0.1, 0.25, 0.15]);
        close(BlendMode::Subtract.blend(cb, cs), [0.0, 0.25, 0.0]);
        close(BlendMode::Divide.blend(cb, cs), [0.8, 1.0, 0.8]);
        close(
            BlendMode::LinearDodge.blend([0.2, 0.5, 0.9], cs),
            [0.7, 0.75, 1.0],
        );
        close(
            BlendMode::LinearBurn.blend([0.2, 0.5, 0.9], cs),
            [0.0, 0.0, 0.65],
        );
        close(
            BlendMode::HardMix.blend([0.4, 0.8, 0.1], cs),
            [0.0, 1.0, 0.0],
        );
    }

    #[test]
    fn modes_hsl_aux_extremes() {
        // Mélanger une couleur avec elle-même ne change rien (hue, saturation,
        // couleur, luminosité).
        let color = [0.2, 0.6, 0.35];
        for mode in [
            BlendMode::Hue,
            BlendMode::Saturation,
            BlendMode::Color,
            BlendMode::Luminosity,
        ] {
            let out = mode.blend(color, color);
            for channel in 0..3 {
                assert!(
                    (out[channel] - color[channel]).abs() < 1e-4,
                    "{mode:?} ne conserve pas sa couleur : {out:?}"
                );
            }
        }
    }

    #[test]
    fn luminosite_et_couleur() {
        let blue = [0.0, 0.0, 1.0];
        let green = [0.0, 1.0, 0.0];
        let color = BlendMode::Color.blend(blue, green);
        // La couleur prend la teinte/saturation de la source et la luminosité
        // du fond : résultat vert, mais assombri.
        assert!(color[1] > color[0] && color[1] > color[2]);
        let luminosity = BlendMode::Luminosity.blend(blue, green);
        assert!(luminosity[2] >= luminosity[0]);
    }

    #[test]
    fn alpha_partiel_conserve_la_couverture() {
        let backdrop = LinRgba::from_straight(0.0, 0.0, 1.0, 0.4);
        let source = LinRgba::from_straight(1.0, 0.0, 0.0, 0.5);
        let out = composite(backdrop, source, BlendMode::Multiply);
        assert!((out.a - 0.7).abs() < 1e-6);
        // Les composantes restent bornées par l'alpha de sortie.
        assert!(out.r <= out.a + 1e-6 && out.g <= out.a + 1e-6 && out.b <= out.a + 1e-6);
    }

    #[test]
    fn densites_bornees() {
        for mode in BlendMode::ALL {
            for cb in [0.0, 0.25, 0.5, 1.0] {
                for cs in [0.0, 0.3, 0.7, 1.0] {
                    let out = mode.blend([cb, cb, cb], [cs, cs, cs]);
                    for channel in out {
                        assert!(
                            channel.is_finite() && (0.0..=1.0).contains(&channel),
                            "{mode:?}({cb}, {cs}) = {out:?}"
                        );
                    }
                }
            }
        }
    }
}
