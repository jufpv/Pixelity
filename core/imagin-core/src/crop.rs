//! Recadrage et redressement non destructifs (lot M4 géométrie).
//!
//! Un [`CropSpec`] décrit la fenêtre de sortie d'un document dans l'espace de
//! son **document source** : coin haut-gauche à angle nul, dimensions de sortie
//! en pixels et angle de redressement. La transformation [`CropSpec::output_to_source`]
//! est l'application affine qui permet au compositeur de lire la source pour
//! chaque pixel de sortie, sans jamais réécrire les tuiles.
//!
//! ```text
//! source = T(cx, cy) · R(angle) · T(−width/2, −height/2) · sortie
//! ```
//!
//! avec `(cx, cy) = (x + width/2, y + height/2)` le centre de la fenêtre dans
//! le document source. `R` tourne dans le sens horaire à l'écran (comme
//! [`crate::geom::Affine::rotation`]) : un angle positif redresse l'image dans
//! le sens des aiguilles d'une montre.
//!
//! Les spécifications sont **immuables** ; [`CropSpec::compose`] permet
//! d'enchaîner plusieurs recadrages (par exemple un redressement puis un
//! rognage) en une seule transformation équivalente dans la source.

use crate::geom::{Affine, Rect};

/// Fenêtre de recadrage/redressement d'un document, non destructive.
///
/// Les coordonnées `x`, `y` sont exprimées dans le document source à angle
/// nul ; `width` et `height` sont les dimensions de la sortie ; `angle_degrees`
/// est le redressement, positif dans le sens horaire écran.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropSpec {
    /// Abscisse du coin haut-gauche de la fenêtre dans la source (angle 0).
    pub x: f32,
    /// Ordonnée du coin haut-gauche de la fenêtre dans la source (angle 0).
    pub y: f32,
    /// Largeur de sortie en pixels (au moins 1).
    pub width: u32,
    /// Hauteur de sortie en pixels (au moins 1).
    pub height: u32,
    /// Redressement en degrés, sens horaire écran (typiquement `[-45, 45]`).
    pub angle_degrees: f32,
}

impl CropSpec {
    /// Construit une fenêtre de recadrage.
    ///
    /// `width` et `height` sont bornés à au moins un pixel. `x`, `y` et
    /// `angle_degrees` non finis sont ramenés à zéro : une spécification créée
    /// par cette fonction est toujours exploitable par le compositeur.
    pub fn new(x: f32, y: f32, width: u32, height: u32, angle_degrees: f32) -> Self {
        Self {
            x: if x.is_finite() { x } else { 0.0 },
            y: if y.is_finite() { y } else { 0.0 },
            width: width.max(1),
            height: height.max(1),
            angle_degrees: if angle_degrees.is_finite() {
                angle_degrees
            } else {
                0.0
            },
        }
    }

    /// Dimensions de sortie en pixels.
    pub fn output_size(&self) -> (u32, u32) {
        (self.width.max(1), self.height.max(1))
    }

    /// Transformation qui mappe un point de sortie vers la source.
    ///
    /// Pour un angle nul elle vaut la translation `(x, y)` : le coin supérieur
    /// gauche de sortie `(0, 0)` lit la source `(x, y)`.
    pub fn output_to_source(&self) -> Affine {
        let (width, height) = self.output_size();
        let center_x = self.x + width as f32 * 0.5;
        let center_y = self.y + height as f32 * 0.5;
        Affine::translation(center_x, center_y)
            * Affine::rotation(self.angle_degrees.to_radians())
            * Affine::translation(-(width as f32) * 0.5, -(height as f32) * 0.5)
    }

    /// Transformation inverse, de la source vers la sortie, si elle existe.
    ///
    /// Une [`CropSpec`] construite par [`CropSpec::new`] est toujours
    /// inversible (rotation et translation) ; `None` n'est possible que pour
    /// une valeur forgée à la main avec des coefficients dégénérés.
    pub fn source_to_output(&self) -> Option<Affine> {
        self.output_to_source().inverse()
    }

    /// Borne la fenêtre au document source de dimensions données.
    ///
    /// Les dimensions de sortie sont limitées à celles de la source, puis le
    /// centre est ramené dans le document de sorte que la fenêtre y tienne
    /// entièrement ; `x` et `y` sont recalculés. L'angle est conservé. Si une
    /// dimension source est nulle, la fenêtre dégénère en `1 × 1`.
    pub fn clamped(self, source_width: u32, source_height: u32) -> Self {
        if source_width == 0 || source_height == 0 {
            return Self {
                x: 0.0,
                y: 0.0,
                width: 1,
                height: 1,
                angle_degrees: self.angle_degrees,
            };
        }
        let width = self.width.clamp(1, source_width);
        let height = self.height.clamp(1, source_height);
        let half_width = width as f32 * 0.5;
        let half_height = height as f32 * 0.5;
        let center_x =
            (self.x + self.width as f32 * 0.5).clamp(half_width, source_width as f32 - half_width);
        let center_y = (self.y + self.height as f32 * 0.5)
            .clamp(half_height, source_height as f32 - half_height);
        Self {
            x: center_x - half_width,
            y: center_y - half_height,
            width,
            height,
            angle_degrees: self.angle_degrees,
        }
    }

    /// Enchaîne un recadrage exprimé dans l'espace de sortie courant.
    ///
    /// Le résultat est la spécification équivalente dans le document source :
    /// son centre est l'image du centre de `next` par [`CropSpec::output_to_source`],
    /// ses dimensions sont celles de `next` et les deux angles s'additionnent.
    pub fn compose(&self, next: &CropSpec) -> CropSpec {
        let (next_width, next_height) = next.output_size();
        let next_center_x = next.x + next_width as f32 * 0.5;
        let next_center_y = next.y + next_height as f32 * 0.5;
        let (center_x, center_y) = self.output_to_source().apply(next_center_x, next_center_y);
        CropSpec {
            x: center_x - next_width as f32 * 0.5,
            y: center_y - next_height as f32 * 0.5,
            width: next_width,
            height: next_height,
            angle_degrees: self.angle_degrees + next.angle_degrees,
        }
    }

    /// Transforme un rectangle de sortie en boîte englobante dans la source.
    ///
    /// Le résultat n'est pas borné au document source : c'est la boîte
    /// entière des quatre coins transformés.
    pub fn output_rect_to_source(&self, rect: Rect) -> Rect {
        self.output_to_source().transform_rect(rect)
    }

    /// Transforme un rectangle source en boîte englobante de sortie.
    ///
    /// Si la transformation inverse n'existe pas (spécification forgée
    /// dégénérée), renvoie le rectangle complet de sortie : c'est la région
    /// que le compositeur devra considérer comme potentiellement couverte.
    pub fn source_rect_to_output(&self, rect: Rect) -> Rect {
        match self.source_to_output() {
            Some(inverse) => inverse.transform_rect(rect),
            None => Rect::from_size(self.width, self.height),
        }
    }

    /// Vrai si la fenêtre couvre exactement tout le document sans rotation.
    ///
    /// C'est le cas neutre du compositeur : `x == 0`, `y == 0`, dimensions
    /// égales à celles de la source et angle nul.
    pub fn is_identity_transform(&self, source_width: u32, source_height: u32) -> bool {
        self.x == 0.0
            && self.y == 0.0
            && self.width == source_width
            && self.height == source_height
            && self.angle_degrees == 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: (f32, f32), expected: (f32, f32)) {
        assert!(
            (actual.0 - expected.0).abs() < 1e-4 && (actual.1 - expected.1).abs() < 1e-4,
            "{actual:?} != {expected:?}"
        );
    }

    #[test]
    fn identite() {
        let crop = CropSpec::new(0.0, 0.0, 100, 50, 0.0);
        assert!(crop.is_identity_transform(100, 50));
        assert!(!crop.is_identity_transform(99, 50));
        assert_eq!(crop.output_size(), (100, 50));
        close(crop.output_to_source().apply(0.0, 0.0), (0.0, 0.0));
        close(crop.output_to_source().apply(100.0, 50.0), (100.0, 50.0));
    }

    #[test]
    fn translation_entiere() {
        let crop = CropSpec::new(10.0, 20.0, 64, 32, 0.0);
        close(crop.output_to_source().apply(0.0, 0.0), (10.0, 20.0));
        close(crop.output_to_source().apply(64.0, 32.0), (74.0, 52.0));
        assert!(!crop.is_identity_transform(64, 32));
        assert_eq!(
            crop.output_rect_to_source(Rect::new(0, 0, 10, 10)),
            Rect::new(10, 20, 10, 10)
        );
    }

    #[test]
    fn rotation_autour_du_centre() {
        let crop = CropSpec::new(0.0, 0.0, 100, 100, 90.0);
        let map = crop.output_to_source();
        // Le centre de la fenêtre est fixe.
        close(map.apply(50.0, 50.0), (50.0, 50.0));
        // Sens horaire écran : le coin haut-gauche de sortie vient du coin
        // haut-droit de la source.
        close(map.apply(0.0, 0.0), (100.0, 0.0));
        close(map.apply(100.0, 0.0), (100.0, 100.0));
    }

    #[test]
    fn inversion_aller_retour() {
        let crop = CropSpec::new(-12.5, 8.25, 73, 41, 17.0);
        let forward = crop.output_to_source();
        let backward = crop.source_to_output().expect("inversible");
        let (mapped_x, mapped_y) = forward.apply(3.0, 7.0);
        close(backward.apply(mapped_x, mapped_y), (3.0, 7.0));
        let (mapped_x, mapped_y) = backward.apply(40.0, 20.0);
        close(forward.apply(mapped_x, mapped_y), (40.0, 20.0));
        // Sans rotation, le rectangle de sortie se retrouve exactement.
        let translation = CropSpec::new(-12.0, 8.0, 73, 41, 0.0);
        let rect = Rect::new(0, 0, 73, 41);
        assert_eq!(
            translation.source_rect_to_output(translation.output_rect_to_source(rect)),
            rect
        );
    }

    #[test]
    fn clamp_dans_la_source() {
        let clamped = CropSpec::new(-10.0, -10.0, 200, 200, 0.0).clamped(100, 80);
        assert_eq!((clamped.width, clamped.height), (100, 80));
        assert!(clamped.x.abs() < 1e-4);
        assert!(clamped.y.abs() < 1e-4);
        assert!(clamped.is_identity_transform(100, 80));

        let shifted = CropSpec::new(40.0, 30.0, 30, 20, 5.0).clamped(100, 80);
        assert_eq!((shifted.width, shifted.height), (30, 20));
        assert!(shifted.x >= 0.0 && shifted.x + 30.0 <= 100.0 + 1e-4);
        assert!(shifted.y >= 0.0 && shifted.y + 20.0 <= 80.0 + 1e-4);
        assert_eq!(shifted.angle_degrees, 5.0);

        let degenerate = CropSpec::new(5.0, 5.0, 10, 10, 0.0).clamped(0, 0);
        assert_eq!((degenerate.width, degenerate.height), (1, 1));
    }

    #[test]
    fn compose_translation_et_rotation() {
        let outer = CropSpec::new(10.0, 20.0, 100, 50, 0.0);
        let inner = CropSpec::new(5.0, 7.0, 40, 20, 30.0);
        let composed = outer.compose(&inner);
        assert_eq!((composed.width, composed.height), (40, 20));
        assert_eq!(composed.angle_degrees, 30.0);
        assert!((composed.x - 15.0).abs() < 1e-4);
        assert!((composed.y - 27.0).abs() < 1e-4);
        // Le centre de `inner` dans la sortie de `outer` devient le centre du
        // résultat dans la source.
        let (center_x, center_y) = outer.output_to_source().apply(25.0, 17.0);
        close(
            composed.output_to_source().apply(20.0, 10.0),
            (center_x, center_y),
        );
    }

    #[test]
    fn rectangles_transformes() {
        let crop = CropSpec::new(10.0, 20.0, 100, 50, 90.0);
        let source = crop.output_rect_to_source(Rect::new(0, 0, 10, 20));
        // Rotation de 90° : la largeur et la hauteur s'échangent (la boîte
        // englobante peut gagner un pixel à cause de l'arrondi du cosinus).
        assert_eq!(source.width, 20);
        assert!((10..=11).contains(&source.height));
        let back = crop.source_rect_to_output(source);
        // La boîte englobante inverse couvre au moins le rectangle d'origine.
        assert!(back.covers(&Rect::new(0, 0, 10, 20)));
    }

    #[test]
    fn valeurs_non_finies_et_dimensions_nulles() {
        let crop = CropSpec::new(f32::NAN, f32::INFINITY, 0, 0, f32::NEG_INFINITY);
        assert_eq!(crop.x, 0.0);
        assert_eq!(crop.y, 0.0);
        assert_eq!(crop.angle_degrees, 0.0);
        assert_eq!((crop.width, crop.height), (1, 1));
        assert!(crop.output_to_source().is_identity());
        assert!(crop.is_identity_transform(1, 1));
    }
}
