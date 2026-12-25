//! Calques, réglages appliqués et entrées d'historique.

use crate::geom::{Affine, Rect};
use crate::styles::LayerStyle;
use crate::text::TextData;
use crate::vector::{Fill, FillRule, PathNode, Subpath, Vec2, VectorData, VectorPath};

/// Nature d'un calque.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayerKind {
    /// Calque pixel.
    Raster,
    /// Groupe de calques.
    Group,
    /// Calque texte.
    Text,
    /// Calque vectoriel (forme ou tracé).
    Vector,
    /// Calque de réglage non destructif.
    Adjustment,
    /// Calque de remplissage (couleur unie ou dégradé, éventuellement
    /// masqué par un tracé vectoriel).
    Fill,
}

impl LayerKind {
    /// Identifiant stable côté interface (`raster`, `group`, `text`, `vector`, `adjustment`).
    pub fn as_str(self) -> &'static str {
        match self {
            LayerKind::Raster => "raster",
            LayerKind::Group => "group",
            LayerKind::Text => "text",
            LayerKind::Vector => "vector",
            LayerKind::Adjustment => "adjustment",
            LayerKind::Fill => "fill",
        }
    }

    /// Inverse de [`LayerKind::as_str`].
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "raster" => Some(LayerKind::Raster),
            "group" => Some(LayerKind::Group),
            "text" => Some(LayerKind::Text),
            "vector" => Some(LayerKind::Vector),
            "adjustment" => Some(LayerKind::Adjustment),
            "fill" => Some(LayerKind::Fill),
            _ => None,
        }
    }
}

/// Instance d'effet non destructif attachée à un calque (M8).
///
/// Les réglages de l'instance sont stockés dans le [`crate::controls::ControlStore`]
/// sous le propriétaire `effect:<id>` (voir [`EffectInstance::owner_id`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectInstance {
    /// Identifiant unique de l'instance (porté par les contrôles `effect:<id>`).
    pub id: String,
    /// Identifiant catalogue de l'effet (`gaussian`, `posterize`…).
    pub effect_id: String,
    /// Activation ; un effet désactivé est une identité exacte.
    pub enabled: bool,
}

impl EffectInstance {
    /// Construit une instance active.
    pub fn new(id: impl Into<String>, effect_id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            effect_id: effect_id.into(),
            enabled: true,
        }
    }

    /// Préfixe des clés de contrôles de cette instance (`effect:<id>`).
    pub fn owner_id(&self) -> String {
        format!("effect:{}", self.id)
    }
}

/// Calque tel que manipulé par les cas d'usage de M2/M4.
///
/// La vue aplatie porte aussi la transformation géométrique du calque : elle
/// est recopiée dans le nœud de l'arbre de rendu, qui l'applique au contenu
/// (déplacement, échelle, rotation, miroir). Les pixels (tuiles), tracés et
/// blocs texte suivent le même chemin ; les propriétés observables par
/// l'interface restent modélisées ici.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// Identifiant stable.
    pub id: String,
    /// Nom affiché.
    pub name: String,
    /// Nature.
    pub kind: LayerKind,
    /// Opacité `[0, 1]`.
    pub opacity: f32,
    /// Opacité de remplissage `[0, 1]` distincte de l'opacité du calque
    /// (sémantique PSD : atténue le contenu sans masquer les styles/effets).
    pub fill_opacity: f32,
    /// Mode de fusion (libellé du catalogue, 27 modes en M1).
    pub blend: String,
    /// Visibilité.
    pub visible: bool,
    /// Verrouillage global (interface).
    pub locked: bool,
    /// Verrouillage de la transparence (sémantique PSD).
    pub lock_transparency: bool,
    /// Verrouillage de la position (sémantique PSD).
    pub lock_position: bool,
    /// Présence d'un masque.
    pub has_mask: bool,
    /// Masque écrêté au calque de base situé en dessous (sémantique PSD).
    pub clipping: bool,
    /// Densité du masque `[0, 1]` (0 = masque neutralisé, 1 = normal).
    pub mask_density: f32,
    /// Plume du masque en pixels (0 = bord net).
    pub mask_feather: f32,
    /// Inverse la lecture du masque.
    pub mask_inverted: bool,
    /// Masque lié au calque (déplacements/transformations solidaires).
    pub mask_linked: bool,
    /// Masque désactivé pour le rendu.
    pub mask_disabled: bool,
    /// Profondeur d'indentation dans le panneau.
    pub depth: u32,
    /// Sous-titre affiché (taille, police, résumé de réglage…).
    pub subtitle: Option<String>,
    /// État déplié d'un groupe.
    pub expanded: bool,
    /// Transformation appliquée au contenu du calque (identité par défaut).
    pub transform: Affine,
    /// Instance de réglage liée quand `kind == Adjustment` (`adj:<id>` côté
    /// contrôles), `None` pour les autres calques.
    pub adjustment_instance: Option<String>,
    /// Données vectorielles pour un calque `Vector` (M7).
    pub vector: Option<VectorData>,
    /// Données typographiques pour un calque `Text` (M7).
    pub text: Option<TextData>,
    /// Style de calque non destructif (contour, ombres, remplissage) (M7).
    pub styles: Option<LayerStyle>,
    /// Contenu d'un calque de remplissage (couleur unie ou dégradé).
    pub fill: Option<Fill>,
    /// Masque vectoriel attaché au calque (tracé définissant la forme d'un
    /// calque de remplissage ou le masque d'un calque).
    pub vector_mask: Option<VectorData>,
    /// Pile ordonnée d'effets non destructifs (M8) ; l'ordre d'ajout est
    /// l'ordre d'application. Vide par défaut (chemin rapide).
    pub effects: Vec<EffectInstance>,
    /// Boîte englobante du contenu du calque, dans son repère local (avant
    /// transformation).
    ///
    /// Un calque vide a par défaut une taille nulle (`Rect::empty()`). La
    /// dimension est dérivée du contenu (tuiles raster, tracé vectoriel,
    /// texte ou union des enfants d'un groupe) et recalculée dans les
    /// instantanés de session.
    pub bounds: Rect,
}

impl Layer {
    /// Calque aux valeurs par défaut de l'interface.
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: LayerKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            opacity: 1.0,
            fill_opacity: 1.0,
            blend: "Normal".to_string(),
            visible: true,
            locked: false,
            lock_transparency: false,
            lock_position: false,
            has_mask: false,
            clipping: false,
            mask_density: 1.0,
            mask_feather: 0.0,
            mask_inverted: false,
            mask_linked: true,
            mask_disabled: false,
            depth: 0,
            subtitle: None,
            expanded: true,
            transform: Affine::IDENTITY,
            adjustment_instance: None,
            vector: None,
            text: None,
            styles: None,
            fill: None,
            vector_mask: None,
            effects: Vec::new(),
            bounds: Rect::empty(),
        }
    }

    /// Largeur de la boîte englobante du contenu (0 si le calque est vide).
    pub fn width(&self) -> u32 {
        self.bounds.width.max(0) as u32
    }

    /// Hauteur de la boîte englobante du contenu (0 si le calque est vide).
    pub fn height(&self) -> u32 {
        self.bounds.height.max(0) as u32
    }

    /// Renseigne explicitement la boîte englobante (utilisé par les tests et
    /// les instantanés dérivés du contenu).
    pub fn with_bounds(mut self, bounds: Rect) -> Self {
        self.bounds = bounds;
        self
    }

    /// Renseigne le sous-titre.
    pub fn with_subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Renseigne la profondeur d'indentation.
    pub fn with_depth(mut self, depth: u32) -> Self {
        self.depth = depth;
        self
    }

    /// Renseigne la transformation géométrique du calque.
    pub fn with_transform(mut self, transform: Affine) -> Self {
        self.transform = transform;
        self
    }

    /// Lie ce calque de réglage à une instance appliquée (`adj-…`).
    pub fn with_adjustment_instance(mut self, instance: impl Into<String>) -> Self {
        self.adjustment_instance = Some(instance.into());
        self
    }

    /// Renseigne l'opacité de remplissage distincte.
    pub fn with_fill_opacity(mut self, fill_opacity: f32) -> Self {
        self.fill_opacity = fill_opacity;
        self
    }

    /// Marque ce calque comme écrêté au calque de base inférieur.
    pub fn with_clipping(mut self, clipping: bool) -> Self {
        self.clipping = clipping;
        self
    }

    /// Renseigne les paramètres du masque bitmap.
    pub fn with_mask_settings(mut self, density: f32, feather: f32, inverted: bool) -> Self {
        self.mask_density = density;
        self.mask_feather = feather;
        self.mask_inverted = inverted;
        self
    }

    /// Renseigne les données vectorielles du calque.
    pub fn with_vector(mut self, vector: VectorData) -> Self {
        self.vector = Some(vector);
        self
    }

    /// Renseigne les données texte du calque.
    pub fn with_text(mut self, text: TextData) -> Self {
        self.text = Some(text);
        self
    }

    /// Renseigne le style de calque.
    pub fn with_styles(mut self, styles: LayerStyle) -> Self {
        self.styles = Some(styles);
        self
    }

    /// Renseigne le contenu d'un calque de remplissage.
    pub fn with_fill(mut self, fill: Fill) -> Self {
        self.fill = Some(fill);
        self
    }

    /// Renseigne le masque vectoriel du calque.
    pub fn with_vector_mask(mut self, vector_mask: VectorData) -> Self {
        self.vector_mask = Some(vector_mask);
        self
    }

    /// Contenu vectoriel effectif d'un calque de remplissage : le masque
    /// vectoriel fournit le tracé (ou un rectangle plein canevas si absent) et
    /// `fill` fournit la couleur ou le dégradé.
    pub fn fill_vector_data(&self, width: u32, height: u32) -> Option<VectorData> {
        let fill = self.fill.clone()?;
        let (path, fill_rule) = match &self.vector_mask {
            Some(mask) => (mask.resolved_path(), mask.fill_rule),
            None => {
                let path = if width == 0 || height == 0 {
                    VectorPath::new()
                } else {
                    VectorPath {
                        subpaths: vec![Subpath {
                            nodes: vec![
                                PathNode::corner(Vec2::new(0.0, 0.0)),
                                PathNode::corner(Vec2::new(width as f32, 0.0)),
                                PathNode::corner(Vec2::new(width as f32, height as f32)),
                                PathNode::corner(Vec2::new(0.0, height as f32)),
                            ],
                            closed: true,
                        }],
                    }
                };
                (path, FillRule::NonZero)
            }
        };
        Some(VectorData {
            shape: None,
            path,
            fill: Some(fill),
            stroke: None,
            fill_rule,

            fills: Vec::new(),
            strokes: Vec::new(),
        })
    }

    /// Renseigne la pile d'effets non destructifs du calque.
    pub fn with_effects(mut self, effects: Vec<EffectInstance>) -> Self {
        self.effects = effects;
        self
    }
}

/// Entrée de l'historique (undo/redo).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Libellé affiché (« Pinceau — 4 traits »).
    pub label: String,
    /// Nom d'icône stable, résolu côté Flutter.
    pub icon: String,
}

impl HistoryEntry {
    /// Construit une entrée.
    pub fn new(label: impl Into<String>, icon: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: icon.into(),
        }
    }
}

/// Métadonnées d'un réglage appliqué (le catalogue complet reste côté UI en M2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdjustmentInfo {
    /// Identifiant du réglage (`exposure`, `colorBalance`…).
    pub id: String,
    /// Nom affiché.
    pub name: String,
    /// Catégorie affichée.
    pub category: String,
    /// Résumé affiché.
    pub summary: String,
}

impl AdjustmentInfo {
    /// Construit les métadonnées d'un réglage.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        category: impl Into<String>,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            category: category.into(),
            summary: summary.into(),
        }
    }
}

/// Réglage appliqué à la pile du document.
#[derive(Clone, Debug, PartialEq)]
pub struct AppliedAdjustment {
    /// Identifiant d'instance (plusieurs instances d'un même réglage possible).
    pub instance_id: String,
    /// Métadonnées du réglage.
    pub info: AdjustmentInfo,
    /// Activation.
    pub enabled: bool,
}

impl AppliedAdjustment {
    /// Construit un réglage actif.
    pub fn new(instance_id: impl Into<String>, info: AdjustmentInfo) -> Self {
        Self {
            instance_id: instance_id.into(),
            info,
            enabled: true,
        }
    }

    /// Préfixe des clés de contrôles de cette instance (`adj:<id>`).
    pub fn owner_id(&self) -> String {
        format!("adj:{}", self.instance_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_va_et_vient() {
        for kind in [
            LayerKind::Raster,
            LayerKind::Group,
            LayerKind::Text,
            LayerKind::Vector,
            LayerKind::Adjustment,
        ] {
            assert_eq!(LayerKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(LayerKind::parse("inconnu"), None);
    }

    #[test]
    fn valeurs_par_defaut() {
        let layer = Layer::new("l-1", "Calque", LayerKind::Raster);
        assert_eq!(layer.opacity, 1.0);
        assert_eq!(layer.blend, "Normal");
        assert!(layer.visible);
        assert!(layer.expanded);
        assert!(!layer.has_mask);
        assert!(!layer.locked);
        assert_eq!(layer.depth, 0);
        assert!(layer.subtitle.is_none());
        assert!(layer.transform.is_identity());
        assert_eq!(layer.width(), 0);
        assert_eq!(layer.height(), 0);
        assert!(layer.bounds.is_empty());
        assert!(layer.effects.is_empty());
    }

    #[test]
    fn constructeurs_de_sous_titre_et_de_profondeur() {
        let layer = Layer::new("l-2", "Titre", LayerKind::Text)
            .with_subtitle("Archivo · 96 px")
            .with_depth(2);
        assert_eq!(layer.subtitle.as_deref(), Some("Archivo · 96 px"));
        assert_eq!(layer.depth, 2);
        assert_eq!(layer.kind, LayerKind::Text);
    }

    #[test]
    fn transformation_portee_par_la_vue() {
        let transform = Affine::translation(4.0, -2.0);
        let layer = Layer::new("l-3", "Calque", LayerKind::Raster).with_transform(transform);
        assert_eq!(layer.transform, transform);
        assert_eq!(layer.transform.apply(1.0, 1.0), (5.0, -1.0));
    }

    #[test]
    fn proprietaire_d_un_reglage() {
        let applied = AppliedAdjustment::new(
            "adj-1",
            AdjustmentInfo::new("exposure", "Exposition", "Lumière", "Luminosité globale"),
        );
        assert_eq!(applied.owner_id(), "adj:adj-1");
        assert!(applied.enabled);
        assert_eq!(applied.info.id, "exposure");
        assert_eq!(applied.info.category, "Lumière");
        assert_eq!(applied.info.summary, "Luminosité globale");
    }

    #[test]
    fn analyse_des_types_sensible_a_la_casse() {
        assert_eq!(LayerKind::parse("Raster"), None);
        assert_eq!(LayerKind::parse(""), None);
        assert_eq!(LayerKind::parse("adjustment"), Some(LayerKind::Adjustment));
    }

    #[test]
    fn instance_d_effet_et_proprietaire() {
        let effect = EffectInstance::new("fx-1", "gaussian");
        assert_eq!(effect.id, "fx-1");
        assert_eq!(effect.effect_id, "gaussian");
        assert!(effect.enabled);
        assert_eq!(effect.owner_id(), "effect:fx-1");
    }

    #[test]
    fn entree_d_historique() {
        let entry = HistoryEntry::new("Pinceau — 4 traits", "brush");
        assert_eq!(entry.label, "Pinceau — 4 traits");
        assert_eq!(entry.icon, "brush");
    }
}
