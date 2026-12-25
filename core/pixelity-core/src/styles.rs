//! Styles de calque non destructifs (M7, LYR-08) : contours multiples, ombres
//! portées et internes, lueurs, biseau, satin et remplissage/dégradé.

use crate::color::Rgba8;
use crate::vector::Fill;

/// Position d'un contour de style de calque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StrokePosition {
    /// À l'extérieur du bord.
    Outside,
    /// Centré sur le bord.
    #[default]
    Center,
    /// À l'intérieur du bord.
    Inside,
}

impl StrokePosition {
    /// Libellé stable.
    pub fn as_str(self) -> &'static str {
        match self {
            StrokePosition::Outside => "outside",
            StrokePosition::Center => "center",
            StrokePosition::Inside => "inside",
        }
    }

    /// Parse.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "outside" => StrokePosition::Outside,
            "center" => StrokePosition::Center,
            "inside" => StrokePosition::Inside,
            _ => return None,
        })
    }
}

/// Contour de style de calque.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleStroke {
    /// Couleur du contour.
    pub color: Rgba8,
    /// Épaisseur en pixels.
    pub width: f32,
    /// Position par rapport au bord de la silhouette.
    pub position: StrokePosition,
}

impl StyleStroke {
    /// Vrai si l'épaisseur est finie et strictement positive.
    pub fn is_valid(&self) -> bool {
        self.width.is_finite() && self.width > 0.0
    }
}

/// Ombre portée externe d'un calque.
#[derive(Clone, Debug, PartialEq)]
pub struct DropShadow {
    /// Couleur de l'ombre (alpha inclus).
    pub color: Rgba8,
    /// Décalage horizontal en pixels.
    pub offset_x: f32,
    /// Décalage vertical en pixels.
    pub offset_y: f32,
    /// Rayon de flou en pixels.
    pub blur: f32,
    /// Dilatation de la silhouette avant flou.
    pub spread: f32,
}

impl DropShadow {
    /// Vrai si les décalages sont finis et si `blur`/`spread` sont finis et
    /// positifs ou nuls.
    pub fn is_valid(&self) -> bool {
        self.offset_x.is_finite()
            && self.offset_y.is_finite()
            && self.blur.is_finite()
            && self.blur >= 0.0
            && self.spread.is_finite()
            && self.spread >= 0.0
    }
}

/// Ombre interne d'un calque (à l'intérieur de la silhouette).
#[derive(Clone, Debug, PartialEq)]
pub struct InnerShadow {
    /// Couleur de l'ombre (alpha inclus).
    pub color: Rgba8,
    /// Décalage horizontal en pixels.
    pub offset_x: f32,
    /// Décalage vertical en pixels.
    pub offset_y: f32,
    /// Rayon de flou en pixels.
    pub blur: f32,
    /// Choke : étend l'ombre vers l'intérieur de la silhouette.
    pub spread: f32,
}

impl InnerShadow {
    /// Vrai si les décalages sont finis et si `blur`/`spread` sont finis et
    /// positifs ou nuls.
    pub fn is_valid(&self) -> bool {
        self.offset_x.is_finite()
            && self.offset_y.is_finite()
            && self.blur.is_finite()
            && self.blur >= 0.0
            && self.spread.is_finite()
            && self.spread >= 0.0
    }
}

/// Lueur (externe ou interne) d'un calque.
#[derive(Clone, Debug, PartialEq)]
pub struct Glow {
    /// Couleur de la lueur (alpha inclus).
    pub color: Rgba8,
    /// Rayon de flou en pixels.
    pub blur: f32,
    /// Dilatation (positive) ou contraction (négative) de la source avant flou.
    pub spread: f32,
}

impl Glow {
    /// Vrai si `blur` est fini et positif ou nul, et `spread` fini.
    pub fn is_valid(&self) -> bool {
        self.blur.is_finite() && self.blur >= 0.0 && self.spread.is_finite()
    }
}

/// Biseau / relief directionnel d'un calque.
#[derive(Clone, Debug, PartialEq)]
pub struct Bevel {
    /// Profondeur du biseau en pixels (largeur de transition du relief).
    pub size: f32,
    /// Angle de la lumière en degrés (0° = droite, 90° = haut).
    pub angle_degrees: f32,
    /// Altitude de la lumière en degrés (0° = rasante, 90° = zénithale).
    pub altitude: f32,
    /// Adoucissement supplémentaire du relief en pixels.
    pub soften: f32,
    /// Couleur de la face éclairée (alpha inclus).
    pub highlight_color: Rgba8,
    /// Couleur de la face ombrée (alpha inclus).
    pub shadow_color: Rgba8,
}

impl Bevel {
    /// Vrai si `size` est fini et strictement positif, l'angle fini,
    /// l'altitude finie dans `[0, 90]` et `soften` fini et positif ou nul.
    pub fn is_valid(&self) -> bool {
        self.size.is_finite()
            && self.size > 0.0
            && self.angle_degrees.is_finite()
            && self.altitude.is_finite()
            && (0.0..=90.0).contains(&self.altitude)
            && self.soften.is_finite()
            && self.soften >= 0.0
    }
}

/// Satin : motif doux à l'intérieur de la silhouette.
#[derive(Clone, Debug, PartialEq)]
pub struct Satin {
    /// Couleur du satin (alpha inclus).
    pub color: Rgba8,
    /// Angle de l'axe du motif en degrés.
    pub angle_degrees: f32,
    /// Décalage du motif en pixels.
    pub distance: f32,
    /// Largeur caractéristique des bandes en pixels.
    pub size: f32,
    /// Rayon de flou en pixels.
    pub blur: f32,
}

impl Satin {
    /// Vrai si `angle` est fini, `distance`/`blur` finis et positifs ou nuls,
    /// et `size` fini et strictement positif.
    pub fn is_valid(&self) -> bool {
        self.angle_degrees.is_finite()
            && self.distance.is_finite()
            && self.distance >= 0.0
            && self.size.is_finite()
            && self.size > 0.0
            && self.blur.is_finite()
            && self.blur >= 0.0
    }
}

/// Style de calque non destructif.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerStyle {
    /// Contour historique (premier contour de la liste effective).
    ///
    /// Conservé pour la rétrocompatibilité des anciens manifestes et clients ;
    /// [`LayerStyle::stroke_list`] donne la liste effective sans doublon.
    pub stroke: Option<StyleStroke>,
    /// Contours multiples empilés (liste complète normalisée, ou contours
    /// additionnels si `stroke` diffère du premier).
    pub strokes: Vec<StyleStroke>,
    /// Ombres portées (empilées dans l'ordre).
    pub shadows: Vec<DropShadow>,
    /// Remplissage par-dessus la silhouette (couleur ou dégradé).
    pub fill: Option<Fill>,
    /// Ombres internes (empilées dans l'ordre).
    pub inner_shadows: Vec<InnerShadow>,
    /// Lueur externe autour de la silhouette.
    pub outer_glow: Option<Glow>,
    /// Lueur interne à l'intérieur de la silhouette.
    pub inner_glow: Option<Glow>,
    /// Biseau / relief directionnel.
    pub bevel: Option<Bevel>,
    /// Satin.
    pub satin: Option<Satin>,
}

impl LayerStyle {
    /// Liste effective des contours, sans doublon entre `stroke` et `strokes`.
    ///
    /// - Si `strokes` commence par le contour historique `stroke`, la liste
    ///   `strokes` est considérée comme complète (le doublon est ignoré).
    /// - Sinon `stroke` est placé en premier, suivi de `strokes`.
    pub fn stroke_list(&self) -> Vec<StyleStroke> {
        match (&self.stroke, self.strokes.first()) {
            (Some(legacy), Some(first)) if legacy == first => self.strokes.clone(),
            (Some(legacy), _) => {
                let mut out = Vec::with_capacity(1 + self.strokes.len());
                out.push(legacy.clone());
                out.extend(self.strokes.iter().cloned());
                out
            }
            (None, _) => self.strokes.clone(),
        }
    }

    /// Normalise la représentation des contours : `stroke` reflète le premier
    /// contour effectif et `strokes` ne contient la liste complète que
    /// lorsqu'il y a plusieurs contours. Un style à un seul contour reste
    /// ainsi sérialisé exactement comme dans les anciens manifestes.
    pub fn normalize_strokes(&mut self) {
        let effective = self.stroke_list();
        match effective.len() {
            0 => {
                self.stroke = None;
                self.strokes.clear();
            }
            1 => {
                self.stroke = Some(effective.into_iter().next().unwrap());
                self.strokes.clear();
            }
            _ => {
                self.stroke = Some(effective[0].clone());
                self.strokes = effective;
            }
        }
    }

    /// Vrai si le style n'ajoute rien (ni contour, ni ombre, ni remplissage,
    /// ni lueur, ni biseau, ni satin).
    pub fn is_empty(&self) -> bool {
        self.stroke.is_none()
            && self.strokes.is_empty()
            && self.shadows.is_empty()
            && self.fill.is_none()
            && self.inner_shadows.is_empty()
            && self.outer_glow.is_none()
            && self.inner_glow.is_none()
            && self.bevel.is_none()
            && self.satin.is_none()
    }

    /// Vrai si tous les éléments présents sont valides (bornes finies).
    pub fn is_valid(&self) -> bool {
        self.stroke.as_ref().is_none_or(StyleStroke::is_valid)
            && self.strokes.iter().all(StyleStroke::is_valid)
            && self.shadows.iter().all(DropShadow::is_valid)
            && self.fill.as_ref().is_none_or(Fill::is_valid)
            && self.inner_shadows.iter().all(InnerShadow::is_valid)
            && self.outer_glow.as_ref().is_none_or(Glow::is_valid)
            && self.inner_glow.as_ref().is_none_or(Glow::is_valid)
            && self.bevel.as_ref().is_none_or(Bevel::is_valid)
            && self.satin.as_ref().is_none_or(Satin::is_valid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::{GradientStop, Vec2};

    fn stroke(color: Rgba8, width: f32) -> StyleStroke {
        StyleStroke {
            color,
            width,
            position: StrokePosition::Outside,
        }
    }

    #[test]
    fn libelles_et_parse_position_contour() {
        for position in [
            StrokePosition::Outside,
            StrokePosition::Center,
            StrokePosition::Inside,
        ] {
            assert_eq!(StrokePosition::parse(position.as_str()), Some(position));
        }
        assert_eq!(StrokePosition::parse("inconnu"), None);
        assert_eq!(StrokePosition::default(), StrokePosition::Center);
    }

    #[test]
    fn style_vide_et_validite() {
        let empty = LayerStyle::default();
        assert!(empty.is_empty());
        assert!(empty.is_valid());

        let mut style = LayerStyle {
            stroke: Some(StyleStroke {
                color: Rgba8::BLACK,
                width: 2.0,
                position: StrokePosition::Inside,
            }),
            ..LayerStyle::default()
        };
        assert!(!style.is_empty());
        assert!(style.is_valid());

        style.shadows.push(DropShadow {
            color: Rgba8::new(0, 0, 0, 128),
            offset_x: 2.0,
            offset_y: -3.0,
            blur: 4.0,
            spread: 1.0,
        });
        assert!(style.is_valid());

        style.fill = Some(Fill::Solid(Rgba8::WHITE));
        assert!(style.is_valid());
    }

    #[test]
    fn contours_multiples_sans_doublon() {
        let a = stroke(Rgba8::BLACK, 2.0);
        let mut b = stroke(Rgba8::WHITE, 4.0);
        b.position = StrokePosition::Inside;

        // Legacy seul.
        let mut style = LayerStyle {
            stroke: Some(a.clone()),
            ..LayerStyle::default()
        };
        assert_eq!(style.stroke_list(), vec![a.clone()]);

        // Legacy + contour additionnel distinct.
        style.strokes = vec![b.clone()];
        assert_eq!(style.stroke_list(), vec![a.clone(), b.clone()]);
        style.normalize_strokes();
        assert_eq!(style.stroke, Some(a.clone()));
        assert_eq!(style.strokes, vec![a.clone(), b.clone()]);
        assert_eq!(style.stroke_list(), vec![a.clone(), b.clone()]);

        // Liste complète commençant par le legacy : pas de doublon.
        style.stroke = Some(a.clone());
        style.strokes = vec![a.clone(), b.clone()];
        assert_eq!(style.stroke_list(), vec![a.clone(), b.clone()]);

        // Un seul contour : normalisation vers le champ historique uniquement.
        style.strokes = vec![a.clone()];
        style.normalize_strokes();
        assert_eq!(style.stroke, Some(a));
        assert!(style.strokes.is_empty());
    }

    #[test]
    fn validation_des_bornes() {
        let invalid_stroke = StyleStroke {
            color: Rgba8::BLACK,
            width: 0.0,
            position: StrokePosition::Center,
        };
        assert!(!invalid_stroke.is_valid());
        let nan_stroke = StyleStroke {
            width: f32::NAN,
            ..invalid_stroke.clone()
        };
        assert!(!nan_stroke.is_valid());

        let valid_shadow = DropShadow {
            color: Rgba8::BLACK,
            offset_x: 1.0,
            offset_y: 2.0,
            blur: 0.0,
            spread: 0.0,
        };
        assert!(valid_shadow.is_valid());
        let mut bad_shadow = valid_shadow.clone();
        bad_shadow.blur = -1.0;
        assert!(!bad_shadow.is_valid());
        bad_shadow = valid_shadow.clone();
        bad_shadow.spread = f32::INFINITY;
        assert!(!bad_shadow.is_valid());

        let mut style = LayerStyle {
            shadows: vec![valid_shadow],
            ..LayerStyle::default()
        };
        assert!(style.is_valid());
        style.shadows[0].blur = f32::NAN;
        assert!(!style.is_valid());
        style.shadows.clear();
        style.fill = Some(Fill::LinearGradient {
            start: Vec2::new(0.0, 0.0),
            end: Vec2::new(10.0, 0.0),
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: Rgba8::BLACK,
                },
                GradientStop {
                    offset: 1.0,
                    color: Rgba8::WHITE,
                },
            ],
        });
        assert!(style.is_valid());
        style.fill = Some(Fill::RadialGradient {
            center: Vec2::new(5.0, 5.0),
            radius: 0.0,
            stops: vec![GradientStop {
                offset: 0.0,
                color: Rgba8::WHITE,
            }],
        });
        assert!(!style.is_valid());
    }

    #[test]
    fn validation_des_effets_etendus() {
        let inner = InnerShadow {
            color: Rgba8::new(0, 0, 0, 180),
            offset_x: 2.0,
            offset_y: 3.0,
            blur: 4.0,
            spread: 1.0,
        };
        assert!(inner.is_valid());
        let mut style = LayerStyle {
            inner_shadows: vec![inner],
            ..LayerStyle::default()
        };
        assert!(!style.is_empty());
        assert!(style.is_valid());
        style.inner_shadows[0].spread = -1.0;
        assert!(!style.is_valid());
        style.inner_shadows.clear();

        let glow = Glow {
            color: Rgba8::rgb(255, 200, 0),
            blur: 8.0,
            spread: 2.0,
        };
        assert!(glow.is_valid());
        assert!(!Glow {
            blur: -1.0,
            ..glow.clone()
        }
        .is_valid());
        assert!(Glow {
            spread: -2.0,
            ..glow.clone()
        }
        .is_valid());
        style.outer_glow = Some(glow.clone());
        style.inner_glow = Some(glow);
        assert!(style.is_valid());
        style.outer_glow = None;
        style.inner_glow = None;

        let bevel = Bevel {
            size: 6.0,
            angle_degrees: 135.0,
            altitude: 45.0,
            soften: 1.0,
            highlight_color: Rgba8::WHITE,
            shadow_color: Rgba8::BLACK,
        };
        assert!(bevel.is_valid());
        assert!(!Bevel {
            size: 0.0,
            ..bevel.clone()
        }
        .is_valid());
        assert!(!Bevel {
            altitude: 100.0,
            ..bevel
        }
        .is_valid());
        style.bevel = Some(bevel);
        assert!(style.is_valid());

        let satin = Satin {
            color: Rgba8::new(255, 255, 255, 200),
            angle_degrees: 45.0,
            distance: 6.0,
            size: 10.0,
            blur: 4.0,
        };
        assert!(satin.is_valid());
        assert!(!Satin {
            size: 0.0,
            ..satin.clone()
        }
        .is_valid());
        assert!(!Satin {
            blur: -1.0,
            ..satin
        }
        .is_valid());
        style.satin = Some(satin);
        assert!(style.is_valid());
        assert!(!style.is_empty());
    }

    #[test]
    fn egalite_et_clone_des_styles() {
        let style = LayerStyle {
            stroke: Some(StyleStroke {
                color: Rgba8::new(10, 20, 30, 255),
                width: 3.5,
                position: StrokePosition::Outside,
            }),
            shadows: vec![DropShadow {
                color: Rgba8::new(0, 0, 0, 64),
                offset_x: 3.0,
                offset_y: 4.0,
                blur: 8.0,
                spread: 2.0,
            }],
            fill: Some(Fill::Solid(Rgba8::WHITE)),
            ..LayerStyle::default()
        };
        assert_eq!(style.clone(), style);
        let mut other = style.clone();
        other.fill = None;
        assert_ne!(style, other);
    }
}
