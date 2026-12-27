//! Modèle vectoriel pur (M7) : tracés de Bézier, formes, remplissages et
//! contours.
//!
//! Aucun rendu ici : les types sont consommés par l'arbre de calques, la
//! session, le pont FFI et l'adaptateur `pixelity-render-cpu` qui rastérise via
//! `tiny-skia`/`lyon`.

use std::borrow::Cow;

use crate::color::Rgba8;
use crate::geom::{Affine, Rect};

/// Point flottant en pixels du document.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    /// Abscisse.
    pub x: f32,
    /// Ordonnée.
    pub y: f32,
}

impl Vec2 {
    /// Construit un point.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// Addition.
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, other: Vec2) -> Vec2 {
        Vec2::new(self.x + other.x, self.y + other.y)
    }

    /// Soustraction.
    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, other: Vec2) -> Vec2 {
        Vec2::new(self.x - other.x, self.y - other.y)
    }

    /// Multiplication scalaire.
    pub fn scale(self, factor: f32) -> Vec2 {
        Vec2::new(self.x * factor, self.y * factor)
    }

    /// Interpolation linéaire.
    pub fn lerp(self, other: Vec2, t: f32) -> Vec2 {
        Vec2::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
        )
    }

    /// Longueur euclidienne.
    pub fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    /// Vrai si les coordonnées sont finies.
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Nœud d'un tracé de Bézier : ancre et poignées de contrôle optionnelles.
#[derive(Clone, Debug, PartialEq)]
pub struct PathNode {
    /// Point d'ancrage.
    pub point: Vec2,
    /// Poignée entrante (tendance du segment précédent), relative à l'ancre.
    pub in_handle: Option<Vec2>,
    /// Poignée sortante (tendance du segment suivant), relative à l'ancre.
    pub out_handle: Option<Vec2>,
    /// Nœud lisse (poignées colinéaires).
    pub smooth: bool,
}

impl PathNode {
    /// Nœud angulaire sans poignées.
    pub fn corner(point: Vec2) -> Self {
        Self {
            point,
            in_handle: None,
            out_handle: None,
            smooth: false,
        }
    }

    /// Nœud lisse avec poignées symétriques.
    pub fn smooth(point: Vec2, handle: Vec2) -> Self {
        Self {
            point,
            in_handle: Some(handle.scale(-1.0)),
            out_handle: Some(handle),
            smooth: true,
        }
    }
}

/// Sous-tracé ouvert ou fermé.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Subpath {
    /// Nœuds dans l'ordre du tracé.
    pub nodes: Vec<PathNode>,
    /// Vrai si le dernier nœud se referme sur le premier.
    pub closed: bool,
}

/// Tracé vectoriel composé de sous-tracés.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VectorPath {
    /// Sous-tracés.
    pub subpaths: Vec<Subpath>,
}

/// Géométrie reconstruite d'un coin arrondi (paire de nœuds tangents).
#[derive(Clone, Copy, Debug)]
struct RoundedCornerGeometry {
    start_index: usize,
    end_index: usize,
    corner: Vec2,
    u: Vec2,
    v: Vec2,
    radius: f32,
    max_radius: f32,
    tan_half: f32,
    handle_len: f32,
}

fn rounded_corner_pair(sp: &Subpath, start_index: usize) -> Option<RoundedCornerGeometry> {
    let len = sp.nodes.len();
    if len < 3 || start_index + 1 >= len {
        return None;
    }
    let end_index = start_index + 1;
    let prev_index = if start_index > 0 {
        start_index - 1
    } else if sp.closed {
        len - 1
    } else {
        return None;
    };
    let next_index = if end_index + 1 < len {
        end_index + 1
    } else if sp.closed {
        0
    } else {
        return None;
    };
    if prev_index == end_index || next_index == start_index || prev_index == next_index {
        return None;
    }
    let valid_handle =
        |handle: Option<Vec2>| handle.is_some_and(|h| h.is_finite() && h.length() > LENGTH_EPSILON);
    let start = &sp.nodes[start_index];
    let end = &sp.nodes[end_index];
    let prev = &sp.nodes[prev_index];
    let next = &sp.nodes[next_index];
    if start.smooth
        || end.smooth
        || valid_handle(start.in_handle)
        || valid_handle(end.out_handle)
        || valid_handle(prev.out_handle)
        || valid_handle(next.in_handle)
    {
        return None;
    }
    let out_handle = start
        .out_handle
        .filter(|h| h.is_finite() && h.length() > LENGTH_EPSILON)?;
    let in_handle = end
        .in_handle
        .filter(|h| h.is_finite() && h.length() > LENGTH_EPSILON)?;
    let d1 = out_handle.scale(1.0 / out_handle.length());
    let d2 = in_handle.scale(1.0 / in_handle.length());
    let rhs = end.point.sub(start.point);
    let det = -d1.x * d2.y + d2.x * d1.y;
    if !det.is_finite() || det.abs() <= 1.0e-4 {
        return None;
    }
    let t = (-rhs.x * d2.y + d2.x * rhs.y) / det;
    let s = (d1.x * rhs.y - d1.y * rhs.x) / det;
    if !t.is_finite() || !s.is_finite() || t <= LENGTH_EPSILON || s <= LENGTH_EPSILON {
        return None;
    }
    let tolerance = 1.0e-2 * t.max(s).max(1.0);
    if (t - s).abs() > tolerance {
        return None;
    }
    let corner = start.point.add(d1.scale(t));
    if !corner.is_finite() {
        return None;
    }
    let u_vec = prev.point.sub(corner);
    let v_vec = next.point.sub(corner);
    let u_len = u_vec.length();
    let v_len = v_vec.length();
    if !u_vec.is_finite()
        || !v_vec.is_finite()
        || u_len <= LENGTH_EPSILON
        || v_len <= LENGTH_EPSILON
    {
        return None;
    }
    let u = u_vec.scale(1.0 / u_len);
    let v = v_vec.scale(1.0 / v_len);
    let start_vec = start.point.sub(corner);
    let end_vec = end.point.sub(corner);
    let start_len = start_vec.length();
    let end_len = end_vec.length();
    if start_len <= LENGTH_EPSILON || end_len <= LENGTH_EPSILON {
        return None;
    }
    // Les points tangents restent sur les rayons partant du coin et les
    // poignées pointent vers ce coin.
    if start_vec.scale(1.0 / start_len).sub(u).length() > 2.0e-2
        || end_vec.scale(1.0 / end_len).sub(v).length() > 2.0e-2
        || d1.add(u).length() > 2.0e-2
        || d2.add(v).length() > 2.0e-2
    {
        return None;
    }
    let cos_theta = (u.x * v.x + u.y * v.y).clamp(-1.0, 1.0);
    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
    if sin_theta < 0.05 {
        return None;
    }
    let tan_half = sin_theta / (1.0 + cos_theta).max(LENGTH_EPSILON);
    if !tan_half.is_finite() || tan_half <= LENGTH_EPSILON {
        return None;
    }
    let tangent = 0.5 * (start_len + end_len);
    let radius = tangent * tan_half;
    let theta = sin_theta.atan2(cos_theta).clamp(0.0, std::f32::consts::PI);
    let handle_len = (4.0 / 3.0) * (theta / 4.0).tan() * radius;
    if !handle_len.is_finite() {
        return None;
    }
    let handle_tolerance = 0.02 * handle_len.max(1.0) + LENGTH_EPSILON;
    if (out_handle.length() - handle_len).abs() > handle_tolerance
        || (in_handle.length() - handle_len).abs() > handle_tolerance
    {
        return None;
    }
    let max_radius = 0.5 * u_len.min(v_len) * tan_half;
    Some(RoundedCornerGeometry {
        start_index,
        end_index,
        corner,
        u,
        v,
        radius,
        max_radius,
        tan_half,
        handle_len,
    })
}

fn rounded_corner_at(sp: &Subpath, index: usize) -> Option<RoundedCornerGeometry> {
    if let Some(geometry) = rounded_corner_pair(sp, index) {
        return Some(geometry);
    }
    if index == 0 {
        return None;
    }
    rounded_corner_pair(sp, index - 1)
}

/// Formes prêtes à l'emploi (bibliothèque propre, VEC-01).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShapeKind {
    /// Rectangle.
    Rectangle,
    /// Rectangle arrondi (`corner_radius`).
    RoundedRectangle,
    /// Ellipse inscrite dans le rectangle.
    Ellipse,
    /// Segment entre deux coins du rectangle.
    Line,
    /// Triangle isocèle.
    Triangle,
    /// Losange.
    Diamond,
    /// Polygone régulier (`sides`).
    Pentagon,
    /// Étoile (`sides` branches, `inner_ratio`).
    Star,
    /// Flèche vers la droite.
    Arrow,
    /// Cœur.
    Heart,
}

impl ShapeKind {
    /// Libellé stable pour l'interface et le format natif.
    pub fn as_str(self) -> &'static str {
        match self {
            ShapeKind::Rectangle => "rectangle",
            ShapeKind::RoundedRectangle => "roundedRectangle",
            ShapeKind::Ellipse => "ellipse",
            ShapeKind::Line => "line",
            ShapeKind::Triangle => "triangle",
            ShapeKind::Diamond => "diamond",
            ShapeKind::Pentagon => "pentagon",
            ShapeKind::Star => "star",
            ShapeKind::Arrow => "arrow",
            ShapeKind::Heart => "heart",
        }
    }

    /// Inverse de [`ShapeKind::as_str`].
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "rectangle" => ShapeKind::Rectangle,
            "roundedRectangle" => ShapeKind::RoundedRectangle,
            "ellipse" => ShapeKind::Ellipse,
            "line" => ShapeKind::Line,
            "triangle" => ShapeKind::Triangle,
            "diamond" => ShapeKind::Diamond,
            "pentagon" => ShapeKind::Pentagon,
            "star" => ShapeKind::Star,
            "arrow" => ShapeKind::Arrow,
            "heart" => ShapeKind::Heart,
            _ => return None,
        })
    }

    /// Toutes les formes de la bibliothèque.
    pub const ALL: [ShapeKind; 10] = [
        ShapeKind::Rectangle,
        ShapeKind::RoundedRectangle,
        ShapeKind::Ellipse,
        ShapeKind::Line,
        ShapeKind::Triangle,
        ShapeKind::Diamond,
        ShapeKind::Pentagon,
        ShapeKind::Star,
        ShapeKind::Arrow,
        ShapeKind::Heart,
    ];
}

/// Géométrie d'une forme prête à l'emploi.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeGeometry {
    /// Nature de la forme.
    pub kind: ShapeKind,
    /// Boîte englobante dans le repère du document.
    pub rect: Rect,
    /// Rayon d'arrondi (rectangle arrondi).
    pub corner_radius: f32,
    /// Nombre de côtés/branches (polygone, étoile).
    pub sides: u32,
    /// Rapport du rayon interne (étoile).
    pub inner_ratio: f32,
}

impl ShapeGeometry {
    /// Vrai si tous les paramètres flottants de la forme sont finis et non
    /// négatifs pour les grandeurs qui l'exigent.
    pub fn is_valid(&self) -> bool {
        self.corner_radius.is_finite()
            && self.corner_radius >= 0.0
            && self.inner_ratio.is_finite()
            && self.rect.width >= 0
            && self.rect.height >= 0
    }

    /// Forme rectangulaire simple.
    pub fn new(kind: ShapeKind, rect: Rect) -> Self {
        Self {
            kind,
            rect,
            corner_radius: 0.0,
            sides: 5,
            inner_ratio: 0.5,
        }
    }

    /// Convertit la forme en tracé de Bézier.
    pub fn to_path(&self) -> VectorPath {
        VectorPath::from_shape(self)
    }
}

/// Règle de remplissage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FillRule {
    /// Non nul (par défaut).
    #[default]
    NonZero,
    /// Pair-impair.
    EvenOdd,
}

/// Arrêt de dégradé.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    /// Position `[0, 1]`.
    pub offset: f32,
    /// Couleur (alpha inclus).
    pub color: Rgba8,
}

impl GradientStop {
    /// Vrai si l'offset est fini et compris dans `[0, 1]`.
    pub fn is_valid(&self) -> bool {
        self.offset.is_finite() && (0.0..=1.0).contains(&self.offset)
    }

    /// Retourne l'arrêt avec un offset borné dans `[0, 1]` (0 si non fini).
    pub fn clamped(self) -> Self {
        let offset = if self.offset.is_finite() {
            self.offset.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            offset,
            color: self.color,
        }
    }
}

/// Remplissage d'un tracé ou d'un style de calque.
///
/// Les motifs (patterns) restent hors modèle : seuls les remplissages unis et
/// les dégradés linéaires/radiaux sont persistés et rendus. Un convertisseur
/// externe doit les remplacer par un proxy uni/dégradé et émettre un
/// avertissement.
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    /// Couleur unie.
    Solid(Rgba8),
    /// Dégradé linéaire.
    LinearGradient {
        /// Début du vecteur de dégradé.
        start: Vec2,
        /// Fin du vecteur de dégradé.
        end: Vec2,
        /// Arrêts triés par offset croissant.
        stops: Vec<GradientStop>,
    },
    /// Dégradé radial.
    RadialGradient {
        /// Centre.
        center: Vec2,
        /// Rayon.
        radius: f32,
        /// Arrêts.
        stops: Vec<GradientStop>,
    },
}

impl Fill {
    /// Vrai si la couleur ou au moins un arrêt est visible.
    pub fn has_visible_color(&self) -> bool {
        match self {
            Fill::Solid(color) => color.a > 0,
            Fill::LinearGradient { stops, .. } | Fill::RadialGradient { stops, .. } => {
                stops.iter().any(|stop| stop.color.a > 0)
            }
        }
    }

    /// Vrai pour un remplissage en couleur unie.
    pub fn is_solid(&self) -> bool {
        matches!(self, Fill::Solid(_))
    }

    /// Vrai pour un remplissage dégradé (linéaire ou radial).
    pub fn is_gradient(&self) -> bool {
        !self.is_solid()
    }

    /// Vrai si le remplissage respecte ses bornes : géométrie finie, rayon
    /// strictement positif pour le radial, au moins un arrêt et offsets finis
    /// dans `[0, 1]`.
    pub fn is_valid(&self) -> bool {
        match self {
            Fill::Solid(_) => true,
            Fill::LinearGradient { start, end, stops } => {
                start.is_finite()
                    && end.is_finite()
                    && !stops.is_empty()
                    && stops.iter().all(GradientStop::is_valid)
            }
            Fill::RadialGradient {
                center,
                radius,
                stops,
            } => {
                center.is_finite()
                    && radius.is_finite()
                    && *radius > 0.0
                    && !stops.is_empty()
                    && stops.iter().all(GradientStop::is_valid)
            }
        }
    }
}

/// Extrémité de contour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineCap {
    /// Tronquée.
    #[default]
    Butt,
    /// Arrondie.
    Round,
    /// Carrée.
    Square,
}

impl LineCap {
    /// Libellé stable.
    pub fn as_str(self) -> &'static str {
        match self {
            LineCap::Butt => "butt",
            LineCap::Round => "round",
            LineCap::Square => "square",
        }
    }

    /// Parse.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "butt" => LineCap::Butt,
            "round" => LineCap::Round,
            "square" => LineCap::Square,
            _ => return None,
        })
    }
}

/// Jonction de contour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineJoin {
    /// Ongle.
    #[default]
    Miter,
    /// Arrondie.
    Round,
    /// Biseau.
    Bevel,
}

impl LineJoin {
    /// Libellé stable.
    pub fn as_str(self) -> &'static str {
        match self {
            LineJoin::Miter => "miter",
            LineJoin::Round => "round",
            LineJoin::Bevel => "bevel",
        }
    }

    /// Parse.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "miter" => LineJoin::Miter,
            "round" => LineJoin::Round,
            "bevel" => LineJoin::Bevel,
            _ => return None,
        })
    }
}

/// Contour d'un tracé vectoriel.
#[derive(Clone, Debug, PartialEq)]
pub struct PathStroke {
    /// Couleur du contour.
    pub color: Rgba8,
    /// Épaisseur en pixels.
    pub width: f32,
    /// Extrémité.
    pub cap: LineCap,
    /// Jonction.
    pub join: LineJoin,
    /// Motif de tirets (longueurs en pixels), vide = continu.
    pub dash: Vec<f32>,
    /// Remplissage dégradé optionnel du contour (sinon `color` est utilisé).
    pub gradient: Option<Fill>,
    /// Opacité du contour dans `[0, 1]` (défaut `1.0`).
    pub opacity: f32,
}

impl PathStroke {
    /// Opacité effective bornée dans `[0, 1]` (`1.0` si non finie).
    pub fn clamped_opacity(&self) -> f32 {
        if self.opacity.is_finite() {
            self.opacity.clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    /// Vrai si l'épaisseur, les tirets, le dégradé éventuel et l'opacité sont
    /// finis et cohérents.
    pub fn is_valid(&self) -> bool {
        self.width.is_finite()
            && self.width >= 0.0
            && self
                .dash
                .iter()
                .all(|value| value.is_finite() && *value >= 0.0)
            && self.gradient.as_ref().is_none_or(Fill::is_valid)
            && self.opacity.is_finite()
            && (0.0..=1.0).contains(&self.opacity)
    }

    /// Vrai si le contour a une épaisseur valide, une opacité non nulle et une
    /// couleur visible (couleur unie ou dégradé comportant au moins un arrêt
    /// visible).
    pub fn is_visible(&self) -> bool {
        self.width.is_finite()
            && self.width > 0.0
            && self.opacity.is_finite()
            && self.opacity > 0.0
            && (self.color.a > 0 || self.gradient.as_ref().is_some_and(Fill::has_visible_color))
    }
}

/// Opération booléenne entre deux tracés (VEC-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BooleanOp {
    /// Union.
    Union,
    /// Soustraction (base − autre).
    Subtract,
    /// Intersection.
    Intersect,
    /// Exclusion (XOR).
    Exclude,
}

impl BooleanOp {
    /// Libellé stable.
    pub fn as_str(self) -> &'static str {
        match self {
            BooleanOp::Union => "union",
            BooleanOp::Subtract => "subtract",
            BooleanOp::Intersect => "intersect",
            BooleanOp::Exclude => "exclude",
        }
    }

    /// Parse.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "union" => BooleanOp::Union,
            "subtract" => BooleanOp::Subtract,
            "intersect" => BooleanOp::Intersect,
            "exclude" => BooleanOp::Exclude,
            _ => return None,
        })
    }
}

/// Données d'un calque vectoriel (forme et/ou tracé + styles de remplissage).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VectorData {
    /// Forme paramétrique d'origine (éditable via ses paramètres), si présente.
    pub shape: Option<ShapeGeometry>,
    /// Tracé résolu (toujours présent pour un calque vectoriel).
    pub path: VectorPath,
    /// Remplissage historique, `None` = pas de remplissage.
    ///
    /// Conservé pour la rétrocompatibilité ; [`VectorData::effective_fills`]
    /// donne la liste effective.
    pub fill: Option<Fill>,
    /// Contour historique, `None` = pas de contour.
    ///
    /// Conservé pour la rétrocompatibilité ; [`VectorData::effective_strokes`]
    /// donne la liste effective.
    pub stroke: Option<PathStroke>,
    /// Remplissages multiples empilés (liste complète normalisée, ou
    /// remplissages additionnels si `fill` diffère du premier).
    pub fills: Vec<Fill>,
    /// Contours multiples empilés (liste complète normalisée, ou contours
    /// additionnels si `stroke` diffère du premier).
    pub strokes: Vec<PathStroke>,
    /// Règle de remplissage.
    pub fill_rule: FillRule,
}

impl VectorData {
    /// Tracé effectif emprunté si possible : `path` s'il est renseigné, sinon
    /// conversion de `shape`. Point de passage unique pour toute lecture
    /// géométrique.
    pub fn effective_path(&self) -> Cow<'_, VectorPath> {
        if !self.path.subpaths.is_empty() {
            Cow::Borrowed(&self.path)
        } else if let Some(shape) = self.shape {
            Cow::Owned(shape.to_path())
        } else {
            Cow::Owned(VectorPath::new())
        }
    }

    /// Version possédée de [`VectorData::effective_path`].
    pub fn resolved_path(&self) -> VectorPath {
        self.effective_path().into_owned()
    }

    /// Liste effective des remplissages, sans doublon entre `fill` et `fills`.
    ///
    /// Si `fills` est non vide, il fait foi ; sinon on retombe sur le
    /// remplissage historique `fill`. Un ancien calque à remplissage unique
    /// garde donc exactement le même rendu.
    pub fn effective_fills(&self) -> Vec<&Fill> {
        if self.fills.is_empty() {
            self.fill.iter().collect()
        } else {
            self.fills.iter().collect()
        }
    }

    /// Liste effective des contours, sans doublon entre `stroke` et `strokes`.
    ///
    /// Si `strokes` est non vide, il fait foi ; sinon on retombe sur le
    /// contour historique `stroke`.
    pub fn effective_strokes(&self) -> Vec<&PathStroke> {
        if self.strokes.is_empty() {
            self.stroke.iter().collect()
        } else {
            self.strokes.iter().collect()
        }
    }

    /// Normalise `fill`/`fills` et `stroke`/`strokes` : les champs historiques
    /// reflètent le premier élément effectif et les listes ne portent la liste
    /// complète que lorsqu'il y a plusieurs éléments. Un calque à un seul
    /// remplissage/contour reste ainsi sérialisé exactement comme avant.
    pub fn normalize_fills_strokes(&mut self) {
        let fills: Vec<Fill> = self.effective_fills().into_iter().cloned().collect();
        match fills.len() {
            0 => {
                self.fill = None;
                self.fills.clear();
            }
            1 => {
                self.fill = Some(fills.into_iter().next().unwrap());
                self.fills.clear();
            }
            _ => {
                self.fill = Some(fills[0].clone());
                self.fills = fills;
            }
        }
        let strokes: Vec<PathStroke> = self.effective_strokes().into_iter().cloned().collect();
        match strokes.len() {
            0 => {
                self.stroke = None;
                self.strokes.clear();
            }
            1 => {
                self.stroke = Some(strokes.into_iter().next().unwrap());
                self.strokes.clear();
            }
            _ => {
                self.stroke = Some(strokes[0].clone());
                self.strokes = strokes;
            }
        }
    }

    /// Matérialise `path` depuis `shape` s'il est vide, sans toucher au reste.
    pub fn normalize_geometry(&mut self) {
        if self.path.subpaths.is_empty() {
            if let Some(shape) = self.shape {
                self.path = shape.to_path();
            }
        }
    }

    /// Bornes d'encre locales : ancres et poignées du tracé effectif,
    /// élargies du demi-contour visible et d'une marge d'anticrénelage.
    ///
    /// Complément de `effective_path().bounds()` (bornes géométriques strictes
    /// des ancres) pour les caches de rastérisation et la dirty-rect.
    pub fn ink_bounds(&self) -> Rect {
        let resolved = self.effective_path();
        let Some((min_x, min_y, max_x, max_y)) = vector_path_extents(&resolved) else {
            return Rect::empty();
        };
        let mut padding = 1.0f32;
        for stroke in self.effective_strokes() {
            if stroke.is_visible() {
                padding = padding.max(stroke.width * 0.5 + 1.0);
            }
        }
        let x = (min_x - padding).floor() as i32;
        let y = (min_y - padding).floor() as i32;
        let right = (max_x + padding).ceil() as i32;
        let bottom = (max_y + padding).ceil() as i32;
        Rect::new(x, y, (right - x).max(0), (bottom - y).max(0))
    }

    /// Vrai si la géométrie, les remplissages et les contours respectent les
    /// invariants finis du domaine. Les commandes de session refusent toute
    /// donnée qui échoue à ce contrôle.
    pub fn is_valid(&self) -> bool {
        self.shape.as_ref().is_none_or(ShapeGeometry::is_valid)
            && self.path.is_finite()
            && self.fill.as_ref().is_none_or(Fill::is_valid)
            && self.stroke.as_ref().is_none_or(PathStroke::is_valid)
            && self.fills.iter().all(Fill::is_valid)
            && self.strokes.iter().all(PathStroke::is_valid)
    }

    /// Vue résolue dans le repère monde fourni.
    pub fn resolve_in(
        &self,
        frame: crate::geometry::LayerFrame,
    ) -> crate::geometry::ResolvedVector<'_> {
        crate::geometry::ResolvedVector::new(self, frame)
    }
}

impl VectorPath {
    /// Tracé vide.
    pub fn new() -> Self {
        Self::default()
    }

    /// Vrai si tous les points et poignées du tracé sont finis.
    pub fn is_finite(&self) -> bool {
        self.subpaths.iter().all(|subpath| {
            subpath.nodes.iter().all(|node| {
                node.point.is_finite()
                    && node.in_handle.is_none_or(Vec2::is_finite)
                    && node.out_handle.is_none_or(Vec2::is_finite)
            })
        })
    }

    /// Convertit une forme de la bibliothèque en tracé.
    ///
    /// Toutes les coordonnées sont exprimées dans `shape.rect`. Un rectangle
    /// vide ou dégénéré produit un tracé vide. Les conventions par forme :
    /// - `Rectangle` : 4 nœuds angulaires fermés ;
    /// - `RoundedRectangle` : rayon borné à `min(largeur, hauteur) / 2`,
    ///   rayon nul = rectangle, sinon 8 nœuds avec arcs de Bézier cubiques
    ///   (`kappa ≈ 0,5522848`) et arêtes droites sans poignées ;
    /// - `Ellipse` : 4 nœuds cubiques lisses inscrits dans le rectangle ;
    /// - `Line` : segment ouvert du coin haut-gauche au coin bas-droit ;
    /// - `Triangle`, `Diamond`, `Arrow` (7 nœuds, pointe à droite) et
    ///   `Heart` (6 nœuds cubiques) : sous-tracés fermés ;
    /// - `Pentagon` / polygone régulier : `sides` borné dans `3..=64`, pointe
    ///   en haut, sommets répartis dans le sens horaire à l'écran puis
    ///   normalisés pour occuper la boîte `rect` ;
    /// - `Star` : `sides` borné dans `3..=64`, `inner_ratio` borné dans
    ///   `0.05..=0.95`, `2 × sides` nœuds alternant rayon externe/interne,
    ///   pointe en haut, normalisés dans `rect`.
    pub fn from_shape(shape: &ShapeGeometry) -> Self {
        let rect = shape.rect;
        if rect.is_empty() {
            return Self::new();
        }
        let left = rect.x as f32;
        let top = rect.y as f32;
        let right = rect.right() as f32;
        let bottom = rect.bottom() as f32;
        let width = right - left;
        let height = bottom - top;
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return Self::new();
        }
        let subpath = match shape.kind {
            ShapeKind::Rectangle => rectangle_subpath(left, top, right, bottom),
            ShapeKind::RoundedRectangle => {
                let max_radius = width.min(height) * 0.5;
                let radius = if shape.corner_radius.is_finite() {
                    shape.corner_radius.clamp(0.0, max_radius)
                } else {
                    0.0
                };
                if radius <= f32::EPSILON {
                    rectangle_subpath(left, top, right, bottom)
                } else {
                    rounded_rectangle_subpath(left, top, right, bottom, radius)
                }
            }
            ShapeKind::Ellipse => ellipse_subpath(left, top, right, bottom),
            ShapeKind::Line => Subpath {
                nodes: vec![
                    PathNode::corner(Vec2::new(left, top)),
                    PathNode::corner(Vec2::new(right, bottom)),
                ],
                closed: false,
            },
            ShapeKind::Triangle => {
                let cx = left + width * 0.5;
                polygon_subpath(&[
                    Vec2::new(cx, top),
                    Vec2::new(right, bottom),
                    Vec2::new(left, bottom),
                ])
            }
            ShapeKind::Diamond => {
                let cx = left + width * 0.5;
                let cy = top + height * 0.5;
                polygon_subpath(&[
                    Vec2::new(cx, top),
                    Vec2::new(right, cy),
                    Vec2::new(cx, bottom),
                    Vec2::new(left, cy),
                ])
            }
            ShapeKind::Pentagon => regular_polygon_subpath(left, top, right, bottom, shape.sides),
            ShapeKind::Star => {
                star_subpath(left, top, right, bottom, shape.sides, shape.inner_ratio)
            }
            ShapeKind::Arrow => arrow_subpath(left, top, right, bottom),
            ShapeKind::Heart => heart_subpath(left, top, right, bottom),
        };
        Self {
            subpaths: vec![subpath],
        }
    }

    /// Boîte englobante entière du tracé, courbes de Bézier comprises.
    ///
    /// Les ancres et les extrema réels des segments cubiques sont inclus : un
    /// nœud rendu lisse dont les poignées font dépasser la courbe au-delà des
    /// ancres élargit donc correctement le cadre de sélection.
    pub fn bounds(&self) -> Rect {
        let Some((min_x, min_y, max_x, max_y)) = vector_path_extents(self) else {
            return Rect::empty();
        };
        let x = min_x.floor() as i32;
        let y = min_y.floor() as i32;
        let right = max_x.ceil() as i32;
        let bottom = max_y.ceil() as i32;
        Rect::new(x, y, (right - x).max(0), (bottom - y).max(0))
    }

    /// Applique une transformation affine aux points et poignées.
    ///
    /// Les ancres subissent l'affine complet (partie linéaire + translation).
    /// Les poignées étant stockées relativement à leur ancre, seule la partie
    /// linéaire de l'affine leur est appliquée (la translation est ignorée).
    /// Le drapeau `smooth` est préservé.
    pub fn transformed(&self, affine: Affine) -> Self {
        let transform_point = |point: Vec2| {
            let (x, y) = affine.apply(point.x, point.y);
            Vec2::new(x, y)
        };
        let transform_handle = |handle: Vec2| {
            Vec2::new(
                affine.a * handle.x + affine.c * handle.y,
                affine.b * handle.x + affine.d * handle.y,
            )
        };
        Self {
            subpaths: self
                .subpaths
                .iter()
                .map(|subpath| Subpath {
                    nodes: subpath
                        .nodes
                        .iter()
                        .map(|node| PathNode {
                            point: transform_point(node.point),
                            in_handle: node.in_handle.map(transform_handle),
                            out_handle: node.out_handle.map(transform_handle),
                            smooth: node.smooth,
                        })
                        .collect(),
                    closed: subpath.closed,
                })
                .collect(),
        }
    }

    /// Retourne une copie translatée de `(dx, dy)` pixels.
    pub fn translated(&self, dx: f32, dy: f32) -> Self {
        self.transformed(Affine::translation(dx, dy))
    }

    /// Retourne une copie mise à l'échelle `(sx, sy)` autour de l'origine.
    pub fn scaled(&self, sx: f32, sy: f32) -> Self {
        self.transformed(Affine::scale_xy(sx, sy))
    }

    /// Aplatit chaque sous-tracé en polyligne (tolérance en pixels).
    ///
    /// La tolérance est bornée à `0.05` pixels minimum (les valeurs non finies
    /// retombent sur ce minimum). Chaque segment est une ligne droite si le
    /// nœud courant n'a pas de poignée sortante et le nœud suivant pas de
    /// poignée entrante ; sinon c'est un Bézier cubique dont les poignées
    /// manquantes sont ramenées au point d'ancrage correspondant. La
    /// subdivision de Casteljau est adaptative et bornée en profondeur.
    ///
    /// Un sous-tracé fermé inclut le segment de fermeture et se termine donc
    /// par un point égal au premier. Un sous-tracé à 0 ou 1 nœud produit
    /// respectivement une polyligne vide ou réduite à ce point.
    pub fn flatten(&self, tolerance: f32) -> Vec<Vec<Vec2>> {
        let tolerance = if tolerance.is_finite() {
            tolerance.clamp(MIN_FLATTEN_TOLERANCE, 1.0e6)
        } else {
            MIN_FLATTEN_TOLERANCE
        };
        self.subpaths
            .iter()
            .map(|subpath| flatten_subpath(subpath, tolerance))
            .collect()
    }

    /// Échantillonne un point et sa tangente à la fraction `t` du tracé total.
    ///
    /// Le paramètre `t` est borné dans `[0, 1]` (une valeur non finie vaut 0)
    /// et réparti selon la longueur d'arc cumulée de tous les sous-tracés,
    /// fermeture incluse. La tangente retournée est unitaire ; pour un tracé
    /// réduit à un point ou un segment dégénéré, une tangente de secours
    /// `(1, 0)` est renvoyée. Retourne `None` si le tracé ne contient aucun
    /// point.
    pub fn sample_at(&self, t: f32) -> Option<(Vec2, Vec2)> {
        let polylines = self.flatten(SAMPLE_FLATTEN_TOLERANCE);
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut total = 0.0_f32;
        let mut fallback_point = None;
        for line in &polylines {
            if fallback_point.is_none() {
                fallback_point = line.first().copied();
            }
            for pair in line.windows(2) {
                let length = pair[1].sub(pair[0]).length();
                if length.is_finite() && length > LENGTH_EPSILON {
                    total += length;
                }
            }
        }
        let first = fallback_point?;
        let fallback_tangent = Vec2::new(1.0, 0.0);
        if !total.is_finite() || total <= LENGTH_EPSILON {
            return Some((first, fallback_tangent));
        }
        let mut remaining = t * total;
        let mut last = (first, fallback_tangent);
        for line in &polylines {
            for pair in line.windows(2) {
                let delta = pair[1].sub(pair[0]);
                let length = delta.length();
                if !length.is_finite() || length <= LENGTH_EPSILON {
                    continue;
                }
                let tangent = Vec2::new(delta.x / length, delta.y / length);
                if remaining <= length || (remaining - length).abs() <= LENGTH_EPSILON {
                    let local = (remaining / length).clamp(0.0, 1.0);
                    return Some((pair[0].lerp(pair[1], local), tangent));
                }
                remaining -= length;
                last = (pair[1], tangent);
            }
        }
        Some(last)
    }

    /// Déplace un nœud et ses poignées (deltas en pixels).
    ///
    /// Seule l'ancre est déplacée : les poignées, relatives à l'ancre, sont
    /// conservées.
    pub fn move_node(&mut self, subpath: usize, index: usize, delta: Vec2) {
        if !delta.is_finite() {
            return;
        }
        if let Some(node) = self
            .subpaths
            .get_mut(subpath)
            .and_then(|sp| sp.nodes.get_mut(index))
        {
            node.point = node.point.add(delta);
        }
    }

    /// Positionne l'ancre d'un nœud en coordonnées locales.
    ///
    /// Retourne `false` sans mutation si le nœud n'existe pas ou si `point`
    /// n'est pas fini.
    pub fn set_node_position(&mut self, subpath: usize, index: usize, point: Vec2) -> bool {
        if !point.is_finite() {
            return false;
        }
        let Some(node) = self
            .subpaths
            .get_mut(subpath)
            .and_then(|sp| sp.nodes.get_mut(index))
        else {
            return false;
        };
        node.point = point;
        true
    }

    /// Modifie une poignée d'un nœud (coordonnées relatives à l'ancre).
    ///
    /// `incoming = true` désigne la poignée entrante, `false` la sortante.
    /// Si le nœud est lisse, la poignée opposée est symétrisée (`-handle`).
    /// Retourne `false` si le nœud n'existe pas ou si `handle` n'est pas fini.
    pub fn move_handle(
        &mut self,
        subpath: usize,
        index: usize,
        handle: Vec2,
        incoming: bool,
    ) -> bool {
        if !handle.is_finite() {
            return false;
        }
        let Some(node) = self
            .subpaths
            .get_mut(subpath)
            .and_then(|sp| sp.nodes.get_mut(index))
        else {
            return false;
        };
        if incoming {
            node.in_handle = Some(handle);
            if node.smooth {
                node.out_handle = Some(handle.scale(-1.0));
            }
        } else {
            node.out_handle = Some(handle);
            if node.smooth {
                node.in_handle = Some(handle.scale(-1.0));
            }
        }
        true
    }

    /// Insère un nœud angulaire à l'index donné d'un sous-tracé.
    ///
    /// L'index est borné à la longueur du sous-tracé. Retourne `false` si le
    /// sous-tracé n'existe pas ou si `point` n'est pas fini.
    pub fn insert_node(&mut self, subpath: usize, index: usize, point: Vec2) -> bool {
        if !point.is_finite() {
            return false;
        }
        let Some(sp) = self.subpaths.get_mut(subpath) else {
            return false;
        };
        let index = index.min(sp.nodes.len());
        sp.nodes.insert(index, PathNode::corner(point));
        true
    }

    /// Retire un nœud d'un sous-tracé.
    ///
    /// Refuse l'opération si le sous-tracé contiendrait moins de deux nœuds
    /// après suppression (un tracé éditable conserve au moins une arête).
    /// Retourne `true` si le nœud a été retiré.
    pub fn remove_node(&mut self, subpath: usize, index: usize) -> bool {
        let Some(sp) = self.subpaths.get_mut(subpath) else {
            return false;
        };
        if sp.nodes.len() <= 2 || index >= sp.nodes.len() {
            return false;
        }
        sp.nodes.remove(index);
        true
    }

    /// Fait tourner un nœud entre les trois types disponibles :
    /// coin sans poignées → lisse symétrique → poignées indépendantes → coin.
    ///
    /// En passant à lisse, des poignées symétriques de longueur `12` pixels
    /// sont créées si aucune n'existe ; des poignées existantes sont
    /// conservées et rendues colinéaires. Retourne `false` si le nœud n'existe
    /// pas.
    pub fn toggle_smooth(&mut self, subpath: usize, index: usize) -> bool {
        let Some(node) = self
            .subpaths
            .get_mut(subpath)
            .and_then(|sp| sp.nodes.get_mut(index))
        else {
            return false;
        };
        let valid_nonzero = |handle: Vec2| handle.is_finite() && handle.length() > LENGTH_EPSILON;
        let has_handles =
            node.in_handle.is_some_and(valid_nonzero) || node.out_handle.is_some_and(valid_nonzero);
        if node.smooth {
            // Lisse symétrique → poignées indépendantes (non contraintes).
            node.smooth = false;
            return true;
        }
        if has_handles {
            // Poignées indépendantes → coin net sans poignées.
            node.in_handle = None;
            node.out_handle = None;
            node.smooth = false;
            return true;
        }
        let out = Vec2::new(DEFAULT_HANDLE_LENGTH, 0.0);
        node.out_handle = Some(out);
        node.in_handle = Some(out.scale(-1.0));
        node.smooth = true;
        true
    }

    /// Convertit un nœud angulaire en coin arrondi : le nœud est remplacé par
    /// deux nœuds tangents portant chacun une poignée de Bézier vers l'arc.
    ///
    /// `radius` est le rayon du congé, borné pour que les points tangents
    /// restent au milieu de chaque segment adjacent au maximum. Les segments
    /// adjacents doivent être droits et le nœud sans poignées ; un sous-tracé
    /// ouvert exige un nœud intérieur. Retourne `false` sans mutation sinon.
    pub fn round_corner(&mut self, subpath: usize, index: usize, radius: f32) -> bool {
        if !radius.is_finite() || radius <= 0.0 {
            return false;
        }
        let Some(sp) = self.subpaths.get(subpath) else {
            return false;
        };
        let len = sp.nodes.len();
        if len < 3 || index >= len {
            return false;
        }
        let prev_index = if index > 0 {
            index - 1
        } else if sp.closed {
            len - 1
        } else {
            return false;
        };
        let next_index = if index + 1 < len {
            index + 1
        } else if sp.closed {
            0
        } else {
            return false;
        };
        if prev_index == next_index {
            return false;
        }
        let valid_handle = |handle: Option<Vec2>| {
            handle.is_some_and(|h| h.is_finite() && h.length() > LENGTH_EPSILON)
        };
        let corner = &sp.nodes[index];
        let prev = &sp.nodes[prev_index];
        let next = &sp.nodes[next_index];
        if corner.smooth
            || valid_handle(corner.in_handle)
            || valid_handle(corner.out_handle)
            || valid_handle(prev.out_handle)
            || valid_handle(next.in_handle)
        {
            return false;
        }
        let u_vec = prev.point.sub(corner.point);
        let v_vec = next.point.sub(corner.point);
        let u_len = u_vec.length();
        let v_len = v_vec.length();
        if !u_vec.is_finite()
            || !v_vec.is_finite()
            || u_len <= LENGTH_EPSILON
            || v_len <= LENGTH_EPSILON
        {
            return false;
        }
        let u = u_vec.scale(1.0 / u_len);
        let v = v_vec.scale(1.0 / v_len);
        let cos_theta = (u.x * v.x + u.y * v.y).clamp(-1.0, 1.0);
        let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
        // Refuse les segments colinéaires (angle plat) ou confondus.
        if sin_theta < 0.05 {
            return false;
        }
        let tan_half = sin_theta / (1.0 + cos_theta).max(LENGTH_EPSILON);
        if !tan_half.is_finite() || tan_half <= LENGTH_EPSILON {
            return false;
        }
        let max_tangent = 0.5 * u_len.min(v_len);
        let max_radius = max_tangent * tan_half;
        let radius = radius.min(max_radius);
        if !radius.is_finite() || radius <= LENGTH_EPSILON {
            return false;
        }
        let tangent = (radius / tan_half).min(max_tangent);
        let theta = sin_theta.atan2(cos_theta).clamp(0.0, std::f32::consts::PI);
        let handle_len = (4.0 / 3.0) * (theta / 4.0).tan() * radius;
        if !tangent.is_finite() || !handle_len.is_finite() {
            return false;
        }
        let start = PathNode {
            point: corner.point.add(u.scale(tangent)),
            in_handle: None,
            out_handle: Some(u.scale(-handle_len)),
            smooth: false,
        };
        let end = PathNode {
            point: corner.point.add(v.scale(tangent)),
            in_handle: Some(v.scale(-handle_len)),
            out_handle: None,
            smooth: false,
        };
        let Some(sp) = self.subpaths.get_mut(subpath) else {
            return false;
        };
        let mut nodes = Vec::with_capacity(len + 1);
        nodes.extend_from_slice(&sp.nodes[..index]);
        nodes.push(start);
        nodes.push(end);
        nodes.extend_from_slice(&sp.nodes[index + 1..]);
        sp.nodes = nodes;
        true
    }

    /// Ajuste le rayon d'un coin déjà arrondi (paire de nœuds tangents).
    ///
    /// `index` peut désigner l'un ou l'autre des deux nœuds de la paire.
    /// Le rayon est borné comme dans [`VectorPath::round_corner`]. Un rayon
    /// nul (ou négligeable) restaure le coin angulaire d'origine sur le
    /// premier nœud de la paire. Retourne `false` sans mutation si la paire
    /// n'est pas reconnue ou si `radius` n'est pas fini.
    pub fn adjust_rounded_corner(&mut self, subpath: usize, index: usize, radius: f32) -> bool {
        if !radius.is_finite() || radius < 0.0 {
            return false;
        }
        let Some(sp) = self.subpaths.get(subpath) else {
            return false;
        };
        let Some(geometry) = rounded_corner_at(sp, index) else {
            return false;
        };
        let Some(sp) = self.subpaths.get_mut(subpath) else {
            return false;
        };
        let radius = radius.min(geometry.max_radius);
        if radius <= LENGTH_EPSILON {
            if geometry.start_index >= sp.nodes.len() || geometry.end_index >= sp.nodes.len() {
                return false;
            }
            let mut nodes = Vec::with_capacity(sp.nodes.len() - 1);
            nodes.extend_from_slice(&sp.nodes[..geometry.start_index]);
            nodes.push(PathNode::corner(geometry.corner));
            nodes.extend_from_slice(&sp.nodes[geometry.end_index + 1..]);
            sp.nodes = nodes;
            return true;
        }
        let tangent = radius / geometry.tan_half;
        let handle_len = geometry.handle_len * (radius / geometry.radius.max(LENGTH_EPSILON));
        if !tangent.is_finite() || !handle_len.is_finite() {
            return false;
        }
        let start = PathNode {
            point: geometry.corner.add(geometry.u.scale(tangent)),
            in_handle: None,
            out_handle: Some(geometry.u.scale(-handle_len)),
            smooth: false,
        };
        let end = PathNode {
            point: geometry.corner.add(geometry.v.scale(tangent)),
            in_handle: Some(geometry.v.scale(-handle_len)),
            out_handle: None,
            smooth: false,
        };
        sp.nodes[geometry.start_index] = start;
        sp.nodes[geometry.end_index] = end;
        true
    }

    /// Définit le rayon d'un coin : arrondit un coin angulaire ou ajuste un
    /// arrondi existant (un rayon nul restaure le coin angulaire).
    pub fn set_corner_radius(&mut self, subpath: usize, index: usize, radius: f32) -> bool {
        if !radius.is_finite() || radius < 0.0 {
            return false;
        }
        if radius > LENGTH_EPSILON && self.round_corner(subpath, index, radius) {
            return true;
        }
        self.adjust_rounded_corner(subpath, index, radius)
    }

    /// Retourne le nœud le plus proche de `point` dans le rayon `radius`.
    ///
    /// Le résultat est `(sous-tracé, index du nœud)`. Les distances sont en
    /// pixels et le bord du rayon est inclus.
    pub fn hit_test_node(&self, point: Vec2, radius: f32) -> Option<(usize, usize)> {
        if !point.is_finite() || !radius.is_finite() || radius < 0.0 {
            return None;
        }
        let max_sq = radius * radius;
        let mut best: Option<(usize, usize)> = None;
        let mut best_sq = f32::INFINITY;
        for (subpath_index, subpath) in self.subpaths.iter().enumerate() {
            for (node_index, node) in subpath.nodes.iter().enumerate() {
                if !node.point.is_finite() {
                    continue;
                }
                let delta = node.point.sub(point);
                let dist_sq = delta.x * delta.x + delta.y * delta.y;
                if dist_sq <= max_sq && dist_sq < best_sq {
                    best_sq = dist_sq;
                    best = Some((subpath_index, node_index));
                }
            }
        }
        best
    }

    /// Retourne la poignée la plus proche de `point` dans le rayon `radius`.
    ///
    /// Le booléen vaut `true` pour la poignée entrante et `false` pour la
    /// sortante ; les poignées sont testées à leur position absolue
    /// (`ancre + poignée`). Le bord du rayon est inclus.
    pub fn hit_test_handle(&self, point: Vec2, radius: f32) -> Option<(usize, usize, bool)> {
        if !point.is_finite() || !radius.is_finite() || radius < 0.0 {
            return None;
        }
        let max_sq = radius * radius;
        let mut best: Option<(usize, usize, bool)> = None;
        let mut best_sq = f32::INFINITY;
        for (subpath_index, subpath) in self.subpaths.iter().enumerate() {
            for (node_index, node) in subpath.nodes.iter().enumerate() {
                if !node.point.is_finite() {
                    continue;
                }
                for (incoming, handle) in [(true, node.in_handle), (false, node.out_handle)] {
                    let Some(handle) = handle.filter(|handle| handle.is_finite()) else {
                        continue;
                    };
                    let absolute = node.point.add(handle);
                    let delta = absolute.sub(point);
                    let dist_sq = delta.x * delta.x + delta.y * delta.y;
                    if dist_sq <= max_sq && dist_sq < best_sq {
                        best_sq = dist_sq;
                        best = Some((subpath_index, node_index, incoming));
                    }
                }
            }
        }
        best
    }

    /// Retourne le point du tracé le plus proche de `point`.
    ///
    /// `samples` contrôle le nombre de segments d'approximation par courbe
    /// cubique (`0` utilise 32, la valeur est bornée à `4096`). Le résultat
    /// est `(point_le_plus_proche, distance, sous-tracé, segment)` où
    /// `segment` indexe le segment d'origine dans le sous-tracé (le segment de
    /// fermeture est inclus). Pour un tracé vide, retourne
    /// `(Vec2::default(), f32::INFINITY, usize::MAX, usize::MAX)`.
    pub fn closest_point_on_path(&self, point: Vec2, samples: usize) -> (Vec2, f32, usize, usize) {
        if !point.is_finite() {
            return (Vec2::default(), f32::INFINITY, usize::MAX, usize::MAX);
        }
        let mut best_point = Vec2::default();
        let mut best_dist_sq = f32::INFINITY;
        let mut best_subpath = usize::MAX;
        let mut best_segment = usize::MAX;
        let mut consider = |candidate: Vec2, dist_sq: f32, subpath: usize, segment: usize| {
            if dist_sq.is_finite() && dist_sq < best_dist_sq {
                best_dist_sq = dist_sq;
                best_point = candidate;
                best_subpath = subpath;
                best_segment = segment;
            }
        };
        let subdivisions = if samples == 0 {
            DEFAULT_CURVE_SAMPLES
        } else {
            samples.clamp(1, MAX_CURVE_SAMPLES)
        };
        for (subpath_index, subpath) in self.subpaths.iter().enumerate() {
            let nodes = &subpath.nodes;
            if nodes.is_empty() {
                continue;
            }
            if nodes.len() == 1 {
                let anchor = finite_point(nodes[0].point);
                let delta = point.sub(anchor);
                consider(
                    anchor,
                    delta.x * delta.x + delta.y * delta.y,
                    subpath_index,
                    0,
                );
                continue;
            }
            let segment_count = if subpath.closed {
                nodes.len()
            } else {
                nodes.len() - 1
            };
            for (segment_index, node) in nodes.iter().enumerate().take(segment_count) {
                let next = &nodes[(segment_index + 1) % nodes.len()];
                let p0 = finite_point(node.point);
                let p1 = finite_point(next.point);
                let out = valid_handle(node.out_handle);
                let incoming = valid_handle(next.in_handle);
                if out.is_none() && incoming.is_none() {
                    let (candidate, dist_sq) = closest_on_segment(point, p0, p1);
                    consider(candidate, dist_sq, subpath_index, segment_index);
                } else {
                    let c1 = p0.add(out.unwrap_or_default());
                    let c2 = p1.add(incoming.unwrap_or_default());
                    let mut previous = p0;
                    for step in 1..=subdivisions {
                        let current = if step == subdivisions {
                            p1
                        } else {
                            finite_point(cubic_point(
                                p0,
                                c1,
                                c2,
                                p1,
                                step as f32 / subdivisions as f32,
                            ))
                        };
                        let (candidate, dist_sq) = closest_on_segment(point, previous, current);
                        consider(candidate, dist_sq, subpath_index, segment_index);
                        previous = current;
                    }
                }
            }
        }
        if best_dist_sq.is_finite() {
            (best_point, best_dist_sq.sqrt(), best_subpath, best_segment)
        } else {
            (Vec2::default(), f32::INFINITY, usize::MAX, usize::MAX)
        }
    }

    /// Vrai si `point` est à une distance inférieure ou égale à `width / 2`
    /// du tracé (contour centré d'épaisseur totale `width`).
    ///
    /// Une largeur nulle, négative ou non finie donne `false`.
    pub fn hit_test_stroke(&self, point: Vec2, width: f32) -> bool {
        if !point.is_finite() || !width.is_finite() || width <= 0.0 {
            return false;
        }
        let (_, distance, _, _) = self.closest_point_on_path(point, DEFAULT_CURVE_SAMPLES);
        distance.is_finite() && distance <= width * 0.5
    }

    /// Test d'appartenance d'un point au remplissage (règle donnée).
    ///
    /// Le test s'appuie sur les polylignes aplaties (tolérance 0,25 px). Les
    /// sous-tracés ouverts sont refermés implicitement. La règle `NonZero`
    /// compte le nombre de enroulements signés, `EvenOdd` leur parité. Un
    /// point situé sur un bord (à `1e-4` px près) est considéré comme inclus
    /// pour les deux règles.
    pub fn hit_test_fill(&self, point: Vec2, rule: FillRule) -> bool {
        if !point.is_finite() {
            return false;
        }
        let polylines = self.flatten(FILL_FLATTEN_TOLERANCE);
        let mut winding = 0i32;
        for line in &polylines {
            let count = line.len();
            if count < 2 {
                continue;
            }
            for (index, a) in line.iter().enumerate() {
                let b = &line[(index + 1) % count];
                if point_on_segment(point, *a, *b) {
                    return true;
                }
                let cross = (b.x - a.x) * (point.y - a.y) - (b.y - a.y) * (point.x - a.x);
                if a.y <= point.y {
                    if b.y > point.y && cross > 0.0 {
                        winding += 1;
                    }
                } else if b.y <= point.y && cross < 0.0 {
                    winding -= 1;
                }
            }
        }
        match rule {
            FillRule::NonZero => winding != 0,
            FillRule::EvenOdd => winding % 2 != 0,
        }
    }
}

const KAPPA: f32 = 0.552_284_8;
const MIN_FLATTEN_TOLERANCE: f32 = 0.05;
const MAX_FLATTEN_DEPTH: u32 = 16;
const SAMPLE_FLATTEN_TOLERANCE: f32 = 0.25;
const FILL_FLATTEN_TOLERANCE: f32 = 0.25;
const LENGTH_EPSILON: f32 = 1.0e-6;
const DEFAULT_HANDLE_LENGTH: f32 = 12.0;
const DEFAULT_CURVE_SAMPLES: usize = 32;
const MAX_CURVE_SAMPLES: usize = 4096;
const BOUNDARY_TOLERANCE: f32 = 1.0e-4;

/// Bornes exactes (non arrondies) d'un tracé, extrema des cubiques compris.
fn vector_path_extents(path: &VectorPath) -> Option<(f32, f32, f32, f32)> {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut include = |x: f32, y: f32| {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };
    let cubic_value = |p0: f32, p1: f32, p2: f32, p3: f32, t: f32| -> f32 {
        let u = 1.0 - t;
        u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3
    };
    let extrema_params = |p0: f32, p1: f32, p2: f32, p3: f32| -> Vec<f32> {
        let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
        let b = 2.0 * (p2 - 2.0 * p1 + p0);
        let c = p1 - p0;
        let eps = 1e-7;
        let mut ts = Vec::with_capacity(2);
        if a.abs() <= eps {
            if b.abs() > eps {
                ts.push(-c / b);
            }
        } else {
            let disc = b * b - 4.0 * a * c;
            if disc >= 0.0 {
                let root = disc.sqrt();
                ts.push((-b - root) / (2.0 * a));
                ts.push((-b + root) / (2.0 * a));
            }
        }
        ts.retain(|t| t.is_finite() && *t > eps && *t < 1.0 - eps);
        ts
    };
    for subpath in &path.subpaths {
        if subpath.nodes.is_empty() {
            continue;
        }
        for node in &subpath.nodes {
            include(node.point.x, node.point.y);
        }
        let segments = if subpath.closed {
            subpath.nodes.len()
        } else {
            subpath.nodes.len().saturating_sub(1)
        };
        for index in 0..segments {
            let from = &subpath.nodes[index];
            let to = &subpath.nodes[(index + 1) % subpath.nodes.len()];
            if from.out_handle.is_none() && to.in_handle.is_none() {
                continue;
            }
            let p0 = from.point;
            let out = from.out_handle.unwrap_or(Vec2::new(0.0, 0.0));
            let inn = to.in_handle.unwrap_or(Vec2::new(0.0, 0.0));
            let p1 = Vec2::new(p0.x + out.x, p0.y + out.y);
            let p2 = Vec2::new(to.point.x + inn.x, to.point.y + inn.y);
            let p3 = to.point;
            for t in extrema_params(p0.x, p1.x, p2.x, p3.x) {
                include(cubic_value(p0.x, p1.x, p2.x, p3.x, t), p0.y);
            }
            for t in extrema_params(p0.y, p1.y, p2.y, p3.y) {
                include(p0.x, cubic_value(p0.y, p1.y, p2.y, p3.y, t));
            }
        }
    }
    min_x.is_finite().then_some((min_x, min_y, max_x, max_y))
}

fn polygon_subpath(points: &[Vec2]) -> Subpath {
    Subpath {
        nodes: points.iter().copied().map(PathNode::corner).collect(),
        closed: true,
    }
}

fn rectangle_subpath(left: f32, top: f32, right: f32, bottom: f32) -> Subpath {
    polygon_subpath(&[
        Vec2::new(left, top),
        Vec2::new(right, top),
        Vec2::new(right, bottom),
        Vec2::new(left, bottom),
    ])
}

fn rounded_rectangle_subpath(left: f32, top: f32, right: f32, bottom: f32, radius: f32) -> Subpath {
    let k = radius * KAPPA;
    let node = |point: Vec2, in_handle: Option<Vec2>, out_handle: Option<Vec2>| PathNode {
        point,
        in_handle,
        out_handle,
        smooth: false,
    };
    let nodes = vec![
        node(
            Vec2::new(left + radius, top),
            Some(Vec2::new(-k, 0.0)),
            None,
        ),
        node(
            Vec2::new(right - radius, top),
            None,
            Some(Vec2::new(k, 0.0)),
        ),
        node(
            Vec2::new(right, top + radius),
            Some(Vec2::new(0.0, -k)),
            None,
        ),
        node(
            Vec2::new(right, bottom - radius),
            None,
            Some(Vec2::new(0.0, k)),
        ),
        node(
            Vec2::new(right - radius, bottom),
            Some(Vec2::new(k, 0.0)),
            None,
        ),
        node(
            Vec2::new(left + radius, bottom),
            None,
            Some(Vec2::new(-k, 0.0)),
        ),
        node(
            Vec2::new(left, bottom - radius),
            Some(Vec2::new(0.0, k)),
            None,
        ),
        node(
            Vec2::new(left, top + radius),
            None,
            Some(Vec2::new(0.0, -k)),
        ),
    ];
    Subpath {
        nodes,
        closed: true,
    }
}

fn ellipse_subpath(left: f32, top: f32, right: f32, bottom: f32) -> Subpath {
    let cx = (left + right) * 0.5;
    let cy = (top + bottom) * 0.5;
    let rx = (right - left) * 0.5;
    let ry = (bottom - top) * 0.5;
    let kx = rx * KAPPA;
    let ky = ry * KAPPA;
    let node = |point: Vec2, in_handle: Vec2, out_handle: Vec2| PathNode {
        point,
        in_handle: Some(in_handle),
        out_handle: Some(out_handle),
        smooth: true,
    };
    let nodes = vec![
        node(
            Vec2::new(cx + rx, cy),
            Vec2::new(0.0, -ky),
            Vec2::new(0.0, ky),
        ),
        node(
            Vec2::new(cx, cy + ry),
            Vec2::new(kx, 0.0),
            Vec2::new(-kx, 0.0),
        ),
        node(
            Vec2::new(cx - rx, cy),
            Vec2::new(0.0, ky),
            Vec2::new(0.0, -ky),
        ),
        node(
            Vec2::new(cx, cy - ry),
            Vec2::new(-kx, 0.0),
            Vec2::new(kx, 0.0),
        ),
    ];
    Subpath {
        nodes,
        closed: true,
    }
}

fn clamp_sides(sides: u32) -> usize {
    sides.clamp(3, 64) as usize
}

fn map_to_rect(point: Vec2, min: Vec2, max: Vec2, rect_bounds: (f32, f32, f32, f32)) -> Vec2 {
    let (left, top, right, bottom) = rect_bounds;
    let span_x = max.x - min.x;
    let span_y = max.y - min.y;
    let u = if span_x.abs() > f32::EPSILON {
        (point.x - min.x) / span_x
    } else {
        0.5
    };
    let v = if span_y.abs() > f32::EPSILON {
        (point.y - min.y) / span_y
    } else {
        0.5
    };
    Vec2::new(left + u * (right - left), top + v * (bottom - top))
}

fn raw_bounds(points: &[Vec2]) -> (Vec2, Vec2) {
    let mut min = Vec2::new(f32::INFINITY, f32::INFINITY);
    let mut max = Vec2::new(f32::NEG_INFINITY, f32::NEG_INFINITY);
    for point in points {
        min.x = min.x.min(point.x);
        min.y = min.y.min(point.y);
        max.x = max.x.max(point.x);
        max.y = max.y.max(point.y);
    }
    if !min.x.is_finite() || !min.y.is_finite() || !max.x.is_finite() || !max.y.is_finite() {
        (Vec2::new(-1.0, -1.0), Vec2::new(1.0, 1.0))
    } else {
        (min, max)
    }
}

fn regular_polygon_subpath(left: f32, top: f32, right: f32, bottom: f32, sides: u32) -> Subpath {
    let count = clamp_sides(sides);
    let raw: Vec<Vec2> = (0..count)
        .map(|index| {
            let angle =
                -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * index as f32 / count as f32;
            Vec2::new(angle.cos(), angle.sin())
        })
        .collect();
    let (min, max) = raw_bounds(&raw);
    let bounds = (left, top, right, bottom);
    let points: Vec<Vec2> = raw
        .into_iter()
        .map(|point| map_to_rect(point, min, max, bounds))
        .collect();
    polygon_subpath(&points)
}

fn star_subpath(
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    sides: u32,
    inner_ratio: f32,
) -> Subpath {
    let branches = clamp_sides(sides);
    let ratio = if inner_ratio.is_finite() {
        inner_ratio.clamp(0.05, 0.95)
    } else {
        0.5
    };
    let step = std::f32::consts::PI / branches as f32;
    let raw: Vec<Vec2> = (0..branches * 2)
        .map(|index| {
            let angle = -std::f32::consts::FRAC_PI_2 + step * index as f32;
            let radius = if index % 2 == 0 { 1.0 } else { ratio };
            Vec2::new(angle.cos() * radius, angle.sin() * radius)
        })
        .collect();
    let (min, max) = raw_bounds(&raw);
    let bounds = (left, top, right, bottom);
    let points: Vec<Vec2> = raw
        .into_iter()
        .map(|point| map_to_rect(point, min, max, bounds))
        .collect();
    polygon_subpath(&points)
}

fn arrow_subpath(left: f32, top: f32, right: f32, bottom: f32) -> Subpath {
    let width = right - left;
    let height = bottom - top;
    let cy = (top + bottom) * 0.5;
    let shaft_half = height * 0.25;
    let head_base = left + width * 0.6;
    polygon_subpath(&[
        Vec2::new(left, cy - shaft_half),
        Vec2::new(head_base, cy - shaft_half),
        Vec2::new(head_base, top),
        Vec2::new(right, cy),
        Vec2::new(head_base, bottom),
        Vec2::new(head_base, cy + shaft_half),
        Vec2::new(left, cy + shaft_half),
    ])
}

fn heart_subpath(left: f32, top: f32, right: f32, bottom: f32) -> Subpath {
    let width = right - left;
    let height = bottom - top;
    let point = |u: f32, v: f32| Vec2::new(left + u * width, top + v * height);
    let handle = |u: f32, v: f32| Vec2::new(u * width, v * height);
    let node =
        |u: f32, v: f32, in_handle: (f32, f32), out_handle: (f32, f32), smooth: bool| PathNode {
            point: point(u, v),
            in_handle: Some(handle(in_handle.0, in_handle.1)),
            out_handle: Some(handle(out_handle.0, out_handle.1)),
            smooth,
        };
    let nodes = vec![
        node(
            0.5,
            1.0,
            (0.333_333_3, -0.277_777_8),
            (-0.333_333_3, -0.277_777_8),
            false,
        ),
        node(0.0, 0.277_777_8, (0.0, 0.166_666_7), (0.0, -0.2), true),
        node(
            0.277_777_8,
            0.0,
            (-0.133_333_3, 0.0),
            (0.111_111_1, 0.0),
            true,
        ),
        node(
            0.5,
            0.188_888_9,
            (-0.033_333_33, -0.111_111_1),
            (0.033_333_33, -0.111_111_1),
            false,
        ),
        node(
            0.722_222_2,
            0.0,
            (-0.111_111_1, 0.0),
            (0.133_333_3, 0.0),
            true,
        ),
        node(1.0, 0.277_777_8, (0.0, -0.2), (0.0, 0.166_666_7), true),
    ];
    Subpath {
        nodes,
        closed: true,
    }
}

fn finite_point(point: Vec2) -> Vec2 {
    if point.is_finite() {
        point
    } else {
        Vec2::new(0.0, 0.0)
    }
}

fn valid_handle(handle: Option<Vec2>) -> Option<Vec2> {
    handle.filter(|handle| handle.is_finite())
}

fn flatten_subpath(subpath: &Subpath, tolerance: f32) -> Vec<Vec2> {
    let nodes = &subpath.nodes;
    if nodes.is_empty() {
        return Vec::new();
    }
    let first = finite_point(nodes[0].point);
    if nodes.len() == 1 {
        return vec![first];
    }
    let segment_count = if subpath.closed {
        nodes.len()
    } else {
        nodes.len() - 1
    };
    let mut points = vec![first];
    for (segment_index, node) in nodes.iter().enumerate().take(segment_count) {
        let next = &nodes[(segment_index + 1) % nodes.len()];
        let p0 = finite_point(node.point);
        let p1 = finite_point(next.point);
        let out = valid_handle(node.out_handle);
        let incoming = valid_handle(next.in_handle);
        if out.is_none() && incoming.is_none() {
            points.push(p1);
        } else {
            let c1 = p0.add(out.unwrap_or_default());
            let c2 = p1.add(incoming.unwrap_or_default());
            flatten_cubic(p0, c1, c2, p1, tolerance, 0, &mut points);
        }
    }
    points
}

fn cubic_flat_enough(p0: Vec2, c1: Vec2, c2: Vec2, p1: Vec2, tolerance: f32) -> bool {
    let chord = p1.sub(p0);
    let chord_length = chord.length();
    let (d1, d2) = if chord_length > LENGTH_EPSILON && chord_length.is_finite() {
        let inverse = 1.0 / chord_length;
        let d1 = (chord.x * (c1.y - p0.y) - chord.y * (c1.x - p0.x)).abs() * inverse;
        let d2 = (chord.x * (c2.y - p0.y) - chord.y * (c2.x - p0.x)).abs() * inverse;
        (d1, d2)
    } else {
        (c1.sub(p0).length(), c2.sub(p0).length())
    };
    d1.max(d2) <= tolerance
}

fn flatten_cubic(
    p0: Vec2,
    c1: Vec2,
    c2: Vec2,
    p1: Vec2,
    tolerance: f32,
    depth: u32,
    out: &mut Vec<Vec2>,
) {
    if depth >= MAX_FLATTEN_DEPTH || cubic_flat_enough(p0, c1, c2, p1, tolerance) {
        out.push(p1);
        return;
    }
    let p01 = p0.lerp(c1, 0.5);
    let p12 = c1.lerp(c2, 0.5);
    let p23 = c2.lerp(p1, 0.5);
    let p012 = p01.lerp(p12, 0.5);
    let p123 = p12.lerp(p23, 0.5);
    let mid = p012.lerp(p123, 0.5);
    flatten_cubic(p0, p01, p012, mid, tolerance, depth + 1, out);
    flatten_cubic(mid, p123, p23, p1, tolerance, depth + 1, out);
}

fn cubic_point(p0: Vec2, c1: Vec2, c2: Vec2, p1: Vec2, t: f32) -> Vec2 {
    let a = p0.lerp(c1, t);
    let b = c1.lerp(c2, t);
    let c = c2.lerp(p1, t);
    let d = a.lerp(b, t);
    let e = b.lerp(c, t);
    d.lerp(e, t)
}

fn closest_on_segment(point: Vec2, a: Vec2, b: Vec2) -> (Vec2, f32) {
    let ab = b.sub(a);
    let len_sq = ab.x * ab.x + ab.y * ab.y;
    let closest = if !len_sq.is_finite() || len_sq <= LENGTH_EPSILON * LENGTH_EPSILON {
        a
    } else {
        let t = point.sub(a);
        let projection = (t.x * ab.x + t.y * ab.y) / len_sq;
        let clamped = if projection.is_finite() {
            projection.clamp(0.0, 1.0)
        } else {
            0.0
        };
        a.add(ab.scale(clamped))
    };
    let delta = point.sub(closest);
    (closest, delta.x * delta.x + delta.y * delta.y)
}

fn point_on_segment(point: Vec2, a: Vec2, b: Vec2) -> bool {
    let ab = b.sub(a);
    if ab.x * ab.x + ab.y * ab.y <= LENGTH_EPSILON * LENGTH_EPSILON {
        return false;
    }
    let (_, dist_sq) = closest_on_segment(point, a, b);
    dist_sq.is_finite() && dist_sq <= BOUNDARY_TOLERANCE * BOUNDARY_TOLERANCE
}
