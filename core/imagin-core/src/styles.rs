//! Styles de calque non destructifs (M7, LYR-08) : contour, ombres portées et
//! remplissage/dégradé.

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

/// Style de calque non destructif.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerStyle {
    /// Contour ajouté autour de la silhouette.
    pub stroke: Option<StyleStroke>,
    /// Ombres portées (empilées dans l'ordre).
    pub shadows: Vec<DropShadow>,
    /// Remplissage par-dessus la silhouette (couleur ou dégradé).
    pub fill: Option<Fill>,
}

impl LayerStyle {
    /// Vrai si le style n'ajoute rien (ni contour, ni ombre, ni remplissage).
    pub fn is_empty(&self) -> bool {
        self.stroke.is_none() && self.shadows.is_empty() && self.fill.is_none()
    }

    /// Vrai si tous les éléments présents sont valides (bornes finies).
    pub fn is_valid(&self) -> bool {
        self.stroke.as_ref().is_none_or(StyleStroke::is_valid)
            && self.shadows.iter().all(DropShadow::is_valid)
            && self.fill.as_ref().is_none_or(Fill::is_valid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::{GradientStop, Vec2};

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
        };
        assert_eq!(style.clone(), style);
        let mut other = style.clone();
        other.fill = None;
        assert_ne!(style, other);
    }
}
