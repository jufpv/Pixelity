//! Géométrie entière et transformations affines.
//!
//! Le domaine travaille en **pixels du document**, origine en haut à gauche
//! (convention de `docs/ARCHITECTURE.md` §3.1). Les rectangles sont entiers,
//! `Rect::empty()` désigne la région vide et toutes les opérations de
//! composition bornent leurs résultats au canevas.

/// Rectangle aligné sur la grille de pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    /// Abscisse du coin haut-gauche.
    pub x: i32,
    /// Ordonnée du coin haut-gauche.
    pub y: i32,
    /// Largeur (jamais négative pour un rectangle construit par l'API).
    pub width: i32,
    /// Hauteur (jamais négative pour un rectangle construit par l'API).
    pub height: i32,
}

impl Rect {
    /// Rectangle vide (`0 × 0` en `0, 0`).
    pub const fn empty() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        }
    }

    /// Construit un rectangle à partir de ses bornes.
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width: if width < 0 { 0 } else { width },
            height: if height < 0 { 0 } else { height },
        }
    }

    /// Rectangle couvrant une taille, à l'origine.
    pub const fn from_size(width: u32, height: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            width: width as i32,
            height: height as i32,
        }
    }

    /// Bord droit (exclu).
    pub const fn right(&self) -> i32 {
        self.x + self.width
    }

    /// Bord bas (exclu).
    pub const fn bottom(&self) -> i32 {
        self.y + self.height
    }

    /// Vrai si le rectangle ne contient aucun pixel.
    pub const fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// Nombre de pixels couverts.
    pub const fn area(&self) -> i64 {
        self.width as i64 * self.height as i64
    }

    /// Vrai si le point appartient au rectangle (bord droit/bas exclus).
    pub const fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    /// Intersection, ou rectangle vide si les deux ne se recouvrent pas.
    pub fn intersection(&self, other: &Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= x || bottom <= y {
            Rect::empty()
        } else {
            Rect::new(x, y, right - x, bottom - y)
        }
    }

    /// Plus petit rectangle contenant les deux opérandes.
    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Rect::new(x, y, right - x, bottom - y)
    }

    /// Vrai si les deux rectangles partagent au moins un pixel.
    pub fn intersects(&self, other: &Rect) -> bool {
        !self.intersection(other).is_empty()
    }

    /// Vrai si `other` est entièrement contenu dans `self`.
    pub fn covers(&self, other: &Rect) -> bool {
        !other.is_empty()
            && other.x >= self.x
            && other.y >= self.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }

    /// Intersection avec le rectangle `[0, 0, width, height]`.
    pub fn clip(&self, width: u32, height: u32) -> Rect {
        self.intersection(&Rect::from_size(width, height))
    }

    /// Translate le rectangle.
    pub const fn translated(&self, dx: i32, dy: i32) -> Rect {
        Rect {
            x: self.x + dx,
            y: self.y + dy,
            width: self.width,
            height: self.height,
        }
    }
}

/// Transformation affine 2D (`x' = a·x + c·y + e`, `y' = b·x + d·y + f`).
///
/// Les calques portent une transformation, et les documents une vue
/// (recadrage/redressement). La composition M4 échantillonne le contenu de
/// façon bilinéaire dès que la transformation combinée n'est pas une
/// translation entière ; le modèle reste complet pour les outils de
/// transformation libre (déplacement, échelle, rotation, miroir).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    /// Coefficient `x·x`.
    pub a: f32,
    /// Coefficient `x·y`.
    pub b: f32,
    /// Coefficient `y·x`.
    pub c: f32,
    /// Coefficient `y·y`.
    pub d: f32,
    /// Translation horizontale.
    pub e: f32,
    /// Translation verticale.
    pub f: f32,
}

impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine {
    /// Transformation identité.
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// Translation pure.
    pub const fn translation(dx: f32, dy: f32) -> Self {
        Self {
            e: dx,
            f: dy,
            ..Self::IDENTITY
        }
    }

    /// Homothétie uniforme.
    pub const fn scale(factor: f32) -> Self {
        Self {
            a: factor,
            d: factor,
            ..Self::IDENTITY
        }
    }

    /// Échelle indépendante sur chaque axe.
    pub const fn scale_xy(sx: f32, sy: f32) -> Self {
        Self {
            a: sx,
            d: sy,
            ..Self::IDENTITY
        }
    }

    /// Applique `linear` autour du point `(pivot_x, pivot_y)`.
    ///
    /// C'est la composition `T(pivot) · linear · T(−pivot)` : le pivot reste
    /// fixe, ce qui permet de tourner, redimensionner ou retourner une couche
    /// autour de son centre sans translation parasite.
    pub fn around(pivot_x: f32, pivot_y: f32, linear: Affine) -> Self {
        Affine::translation(pivot_x, pivot_y) * linear * Affine::translation(-pivot_x, -pivot_y)
    }

    /// Réflexion horizontale et/ou verticale autour d'un pivot.
    ///
    /// `horizontal` retourne l'axe des abscisses (miroir gauche/droite),
    /// `vertical` l'axe des ordonnées (miroir haut/bas). Les deux à `false`
    /// donnent l'identité. Le pivot reste fixe.
    pub fn flip(horizontal: bool, vertical: bool, pivot_x: f32, pivot_y: f32) -> Self {
        let sx = if horizontal { -1.0 } else { 1.0 };
        let sy = if vertical { -1.0 } else { 1.0 };
        Self::around(pivot_x, pivot_y, Self::scale_xy(sx, sy))
    }

    /// Rotation d'angle `theta` (radians, sens horaire à l'écran).
    pub fn rotation(theta: f32) -> Self {
        let (sin, cos) = theta.sin_cos();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        }
    }

    /// Vrai si la transformation ne déplace ni ne déforme rien.
    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// Vrai si la transformation est une translation entière.
    pub fn is_integer_translation(&self) -> bool {
        self.a == 1.0
            && self.b == 0.0
            && self.c == 0.0
            && self.d == 1.0
            && self.e.fract() == 0.0
            && self.f.fract() == 0.0
    }

    /// Applique la transformation à un point.
    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// Inverse de la transformation, si elle est inversible.
    pub fn inverse(&self) -> Option<Affine> {
        let determinant = self.a * self.d - self.b * self.c;
        if determinant.abs() <= f32::EPSILON {
            return None;
        }
        let inverse = 1.0 / determinant;
        Some(Affine {
            a: self.d * inverse,
            b: -self.b * inverse,
            c: -self.c * inverse,
            d: self.a * inverse,
            e: (self.c * self.f - self.d * self.e) * inverse,
            f: (self.b * self.e - self.a * self.f) * inverse,
        })
    }

    /// Applique la transformation aux quatre coins puis renvoie la boîte
    /// englobante entière.
    pub fn transform_rect(&self, rect: Rect) -> Rect {
        if rect.is_empty() {
            return rect;
        }
        let corners = [
            self.apply(rect.x as f32, rect.y as f32),
            self.apply(rect.right() as f32, rect.y as f32),
            self.apply(rect.x as f32, rect.bottom() as f32),
            self.apply(rect.right() as f32, rect.bottom() as f32),
        ];
        let min_x = corners
            .iter()
            .map(|(x, _)| *x)
            .fold(f32::INFINITY, f32::min)
            .floor();
        let min_y = corners
            .iter()
            .map(|(_, y)| *y)
            .fold(f32::INFINITY, f32::min)
            .floor();
        let max_x = corners
            .iter()
            .map(|(x, _)| *x)
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil();
        let max_y = corners
            .iter()
            .map(|(_, y)| *y)
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil();
        Rect::new(
            min_x as i32,
            min_y as i32,
            (max_x - min_x) as i32,
            (max_y - min_y) as i32,
        )
    }
}

impl std::ops::Mul for Affine {
    type Output = Affine;

    /// Composition : `self` appliqué après `rhs`.
    fn mul(self, rhs: Affine) -> Affine {
        Affine {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            e: self.a * rhs.e + self.c * rhs.f + self.e,
            f: self.b * rhs.e + self.d * rhs.f + self.f,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangle_vide() {
        let rect = Rect::empty();
        assert!(rect.is_empty());
        assert_eq!(rect.area(), 0);
        assert!(!rect.contains(0, 0));
        assert_eq!(rect.union(&Rect::new(1, 2, 3, 4)), Rect::new(1, 2, 3, 4));
        assert_eq!(Rect::new(1, 2, 3, 4).union(&rect), Rect::new(1, 2, 3, 4));
    }

    #[test]
    fn intersection_et_union() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        assert_eq!(a.intersection(&b), Rect::new(5, 5, 5, 5));
        assert_eq!(a.union(&b), Rect::new(0, 0, 15, 15));
        assert!(a.intersects(&b));
        assert!(!a.intersects(&Rect::new(20, 20, 1, 1)));
        assert_eq!(a.intersection(&Rect::new(20, 20, 1, 1)), Rect::empty());
    }

    #[test]
    fn bornes_exclues() {
        let rect = Rect::new(0, 0, 10, 10);
        assert!(rect.contains(0, 0));
        assert!(rect.contains(9, 9));
        assert!(!rect.contains(10, 9));
        assert!(!rect.contains(-1, 0));
        assert_eq!((rect.right(), rect.bottom()), (10, 10));
    }

    #[test]
    fn couverture_et_decoupe() {
        let full = Rect::from_size(100, 50);
        assert!(full.covers(&Rect::new(10, 10, 10, 10)));
        assert!(!full.covers(&Rect::new(95, 45, 10, 10)));
        assert_eq!(
            Rect::new(-10, -10, 30, 30).clip(100, 50),
            Rect::new(0, 0, 20, 20)
        );
        assert_eq!(Rect::new(200, 200, 10, 10).clip(100, 50), Rect::empty());
    }

    #[test]
    fn affectation_et_translation() {
        let rect = Rect::new(3, 4, 5, 6);
        assert_eq!(rect.translated(-3, 2), Rect::new(0, 6, 5, 6));
        assert_eq!(Rect::from_size(7, 8), Rect::new(0, 0, 7, 8));
    }

    #[test]
    fn affines() {
        let identity = Affine::IDENTITY;
        assert!(identity.is_identity());
        assert_eq!(identity.apply(3.0, 4.0), (3.0, 4.0));
        assert!(Affine::translation(5.0, -2.0).is_integer_translation());
        assert!(!Affine::translation(0.5, 0.0).is_integer_translation());

        let moved = Affine::translation(10.0, 20.0) * Affine::scale(2.0);
        assert_eq!(moved.apply(1.0, 1.0), (12.0, 22.0));
        assert_eq!(
            Affine::translation(1.0, 0.0).transform_rect(Rect::new(0, 0, 2, 2)),
            Rect::new(1, 0, 2, 2)
        );
    }

    #[test]
    fn rotation_et_boite_englobante() {
        let rotated = Affine::rotation(std::f32::consts::FRAC_PI_2);
        let (x, y) = rotated.apply(1.0, 0.0);
        assert!((x - 0.0).abs() < 1e-6 && (y - 1.0).abs() < 1e-6);
        let rect = rotated.transform_rect(Rect::new(0, 0, 10, 20));
        // La boîte englobante d'un rectangle tourné de 90° est transposée.
        assert!(rect.width >= 20 && rect.height >= 10);
    }

    #[test]
    fn echelle_et_rotation_autour_d_un_pivot() {
        let scaled = Affine::around(10.0, 20.0, Affine::scale_xy(2.0, 3.0));
        assert_eq!(scaled.apply(10.0, 20.0), (10.0, 20.0));
        assert_eq!(scaled.apply(11.0, 21.0), (12.0, 23.0));

        let quarter = Affine::around(5.0, 5.0, Affine::rotation(std::f32::consts::FRAC_PI_2));
        let (x, y) = quarter.apply(5.0, 4.0);
        assert!((x - 6.0).abs() < 1e-5 && (y - 5.0).abs() < 1e-5);
        assert!(Affine::around(0.0, 0.0, Affine::IDENTITY).is_identity());
    }

    #[test]
    fn miroirs_autour_d_un_pivot() {
        let horizontal = Affine::flip(true, false, 4.0, 8.0);
        assert_eq!(horizontal.apply(4.0, 8.0), (4.0, 8.0));
        assert_eq!(horizontal.apply(1.0, 2.0), (7.0, 2.0));
        assert_eq!(horizontal.apply(7.0, 2.0), (1.0, 2.0));

        let vertical = Affine::flip(false, true, 4.0, 8.0);
        assert_eq!(vertical.apply(1.0, 2.0), (1.0, 14.0));

        let both = Affine::flip(true, true, 4.0, 8.0);
        assert_eq!(both.apply(1.0, 2.0), (7.0, 14.0));
        assert!(Affine::flip(false, false, 4.0, 8.0).is_identity());
        // Deux réflexions identiques se composent en identité.
        assert!((horizontal * horizontal).is_identity());
    }
}
