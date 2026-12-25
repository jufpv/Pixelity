//! Modèle de rendu : arbre de calques immuable et contenu par calque.
//!
//! L'interface travaille sur une **vue aplatie** (`Vec<Layer>`, ordre du
//! panneau, indentation par `depth`) figée en M1. M3 ajoute un **arbre de
//! rendu** construit à partir de cette vue : les groupes y deviennent de vrais
//! nœuds parents, l'ordre de peinture est l'inverse de l'ordre d'affichage, et
//! chaque calque raster pointe vers ses tuiles par `Arc`.
//!
//! Le modèle est **immuable** : une commande produit une nouvelle valeur de
//! `DocModel` (les tuiles non modifiées sont partagées). L'historique conserve
//! ces valeurs et l'annulation n'est qu'un changement de pointeur.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::adjustments::AdjustmentOp;
use crate::blend::BlendMode;
use crate::color::ColorProfile;
use crate::controls::ControlStore;
use crate::geom::{Affine, Rect};
use crate::layer::{EffectInstance, Layer, LayerKind};
use crate::styles::LayerStyle;
use crate::text::TextData;
use crate::tile::TileGrid;
use crate::vector::{Fill, VectorData};

/// Identifiant d'un nœud (identique à l'identifiant du calque de la vue).
pub type NodeId = String;

/// Nature d'un nœud de l'arbre de rendu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeKind {
    /// Calque pixel.
    Raster,
    /// Groupe de calques.
    Group,
    /// Calque texte (façonné et rastérisé par `pixelity-render-cpu` en M7).
    Text,
    /// Calque vectoriel (forme ou tracé rastérisé en M7).
    Vector,
    /// Calque de réglage (appliqué en M5 ; traversant en M3).
    Adjustment,
    /// Calque de remplissage (couleur unie ou dégradé, forme vectorielle).
    Fill,
}

impl NodeKind {
    /// Depuis la nature de la vue.
    pub fn from_layer_kind(kind: LayerKind) -> Self {
        match kind {
            LayerKind::Raster => NodeKind::Raster,
            LayerKind::Group => NodeKind::Group,
            LayerKind::Text => NodeKind::Text,
            LayerKind::Vector => NodeKind::Vector,
            LayerKind::Adjustment => NodeKind::Adjustment,
            LayerKind::Fill => NodeKind::Fill,
        }
    }

    /// Libellé stable pour le format natif.
    pub const fn as_str(self) -> &'static str {
        match self {
            NodeKind::Raster => "raster",
            NodeKind::Group => "group",
            NodeKind::Text => "text",
            NodeKind::Vector => "vector",
            NodeKind::Adjustment => "adjustment",
            NodeKind::Fill => "fill",
        }
    }
}

/// Contenu raster d'un calque.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum LayerContent {
    /// Aucun pixel (calque neuf, texte, réglage).
    #[default]
    Empty,
    /// Tuiles sRGB 8 bits partagées.
    Raster(Arc<TileGrid>),
}

impl LayerContent {
    /// Grille de tuiles, si le calque a du contenu raster.
    pub fn tiles(&self) -> Option<&Arc<TileGrid>> {
        match self {
            LayerContent::Empty => None,
            LayerContent::Raster(tiles) => Some(tiles),
        }
    }

    /// Octets de tuiles retenus par ce contenu.
    pub fn byte_len(&self) -> usize {
        self.tiles().map_or(0, |tiles| tiles.byte_len())
    }
}

/// Nœud de l'arbre de rendu.
///
/// Toutes les propriétés qui influencent la composition sont ici : visibilité,
/// opacité, mode de fusion, transformation, masque et enfants. L'ordre des
/// `children` est celui de l'affichage (haut de pile d'abord) ; la composition
/// parcourt la liste à l'envers.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerNode {
    /// Identifiant stable.
    pub id: NodeId,
    /// Nature.
    pub kind: NodeKind,
    /// Nom affiché.
    pub name: String,
    /// Sous-titre affiché (métadonnée d'interface, non composée).
    pub subtitle: Option<String>,
    /// Visibilité effective (le parent peut masquer).
    pub visible: bool,
    /// Verrouillage (sans effet sur le rendu).
    pub locked: bool,
    /// Opacité `[0, 1]`.
    pub opacity: f32,
    /// Opacité de remplissage distincte `[0, 1]`.
    pub fill_opacity: f32,
    /// Calque écrêté au calque de base inférieur.
    pub clipping: bool,
    /// Mode de fusion.
    pub blend: BlendMode,
    /// Transformation appliquée au contenu.
    pub transform: Affine,
    /// Contenu raster.
    pub content: LayerContent,
    /// Masque (canal alpha du masque, pleine résolution du calque).
    pub mask: Option<Arc<TileGrid>>,
    /// Densité du masque `[0, 1]`.
    pub mask_density: f32,
    /// Plume du masque en pixels.
    pub mask_feather: f32,
    /// Masque inversé.
    pub mask_inverted: bool,
    /// Enfants (groupes uniquement), ordre d'affichage.
    pub children: Vec<LayerNode>,
    /// État déplié (métadonnée d'interface).
    pub expanded: bool,
    /// Opérateur résolu pour un calque de réglage (`None` sinon ou si désactivé).
    pub adjustment: Option<AdjustmentOp>,
    /// Données vectorielles (calque `Vector`, M7).
    pub vector: Option<VectorData>,
    /// Données texte (calque `Text`, M7).
    pub text: Option<TextData>,
    /// Style de calque non destructif (M7).
    pub styles: Option<LayerStyle>,
    /// Contenu d'un calque de remplissage (couleur/dégradé).
    pub fill: Option<Fill>,
    /// Masque vectoriel attaché au calque.
    pub vector_mask: Option<VectorData>,
    /// Pile ordonnée d'effets non destructifs (M8), appliquée au contenu du
    /// calque avant opacité, masque, transformation et fusion.
    pub effects: Vec<EffectInstance>,
}

impl LayerNode {
    /// Nœud vide d'une nature donnée.
    pub fn new(id: impl Into<NodeId>, kind: NodeKind, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind,
            name: name.into(),
            subtitle: None,
            visible: true,
            locked: false,
            opacity: 1.0,
            fill_opacity: 1.0,
            clipping: false,
            blend: BlendMode::Normal,
            transform: Affine::IDENTITY,
            content: LayerContent::Empty,
            mask: None,
            mask_density: 1.0,
            mask_feather: 0.0,
            mask_inverted: false,
            children: Vec::new(),
            expanded: true,
            adjustment: None,
            vector: None,
            text: None,
            styles: None,
            fill: None,
            vector_mask: None,
            effects: Vec::new(),
        }
    }

    /// Vrai si le nœud est un groupe.
    pub fn is_group(&self) -> bool {
        self.kind == NodeKind::Group
    }

    /// Vrai si le nœud a du contenu peignable.
    pub fn has_pixels(&self) -> bool {
        matches!(&self.content, LayerContent::Raster(tiles) if !tiles.is_empty())
    }

    /// Vrai si `vector_mask` joue le rôle de **masque** (calques non-Fill).
    ///
    /// Pour un calque `Fill`, le masque vectoriel définit la forme du
    /// remplissage et n'est pas un masque séparé.
    pub fn vector_mask_applies(&self) -> bool {
        self.kind != NodeKind::Fill && self.vector_mask.is_some()
    }

    /// Grille de masque effective du nœud.
    ///
    /// `prepared` associe les masques vectoriels déjà rastérisés (et combinés
    /// au masque bitmap éventuel) par identifiant de nœud. Pour un calque
    /// non-Fill, une entrée préparée est prioritaire sur `self.mask` ; sinon le
    /// masque bitmap historique est utilisé. Un calque `Fill` ignore cette
    /// carte : son `vector_mask` est sa forme, seul `self.mask` est un masque.
    pub fn effective_mask<'a>(
        &'a self,
        prepared: Option<&'a BTreeMap<NodeId, Arc<TileGrid>>>,
    ) -> Option<&'a Arc<TileGrid>> {
        if self.kind != NodeKind::Fill {
            if let Some(mask) = prepared.and_then(|masks| masks.get(&self.id)) {
                return Some(mask);
            }
        }
        self.mask.as_ref()
    }

    /// Parcourt les nœuds en profondeur, parents avant enfants.
    pub fn walk(&self, visit: &mut impl FnMut(&LayerNode)) {
        visit(self);
        for child in &self.children {
            child.walk(visit);
        }
    }

    /// Nombre de nœuds du sous-arbre.
    pub fn node_count(&self) -> usize {
        1 + self
            .children
            .iter()
            .map(LayerNode::node_count)
            .sum::<usize>()
    }

    /// Octets de tuiles sources retenus par le sous-arbre (somme brute).
    pub fn source_bytes(&self) -> usize {
        let mut bytes = self.content.byte_len();
        if let Some(mask) = &self.mask {
            bytes += mask.byte_len();
        }
        bytes
            + self
                .children
                .iter()
                .map(LayerNode::source_bytes)
                .sum::<usize>()
    }

    /// Boîte englobante du contenu, en coordonnées du document.
    pub fn content_bounds(&self) -> Rect {
        let mut bounds = Rect::empty();
        if let Some(tiles) = self.content.tiles() {
            bounds = bounds.union(&tiles.content_rect());
        }
        for child in &self.children {
            bounds = bounds.union(&child.content_bounds());
        }
        if self.transform.is_identity() {
            bounds
        } else {
            self.transform.transform_rect(bounds)
        }
    }
}

/// Contenu par identifiant de calque (tuiles et masques).
///
/// Séparé de la vue pour deux raisons : la vue aplatie reste la vérité de
/// l'interface (parité M1), et le contenu peut être partagé sans copie quand
/// seule une propriété structurale change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContentMap {
    layers: BTreeMap<NodeId, LayerContent>,
    masks: BTreeMap<NodeId, Arc<TileGrid>>,
}

impl ContentMap {
    /// Carte vide.
    pub fn new() -> Self {
        Self::default()
    }

    /// Associe des tuiles raster à un calque.
    pub fn set_raster(&mut self, id: impl Into<NodeId>, tiles: Arc<TileGrid>) {
        self.layers.insert(id.into(), LayerContent::Raster(tiles));
    }

    /// Associe un masque à un calque.
    pub fn set_mask(&mut self, id: impl Into<NodeId>, mask: Arc<TileGrid>) {
        self.masks.insert(id.into(), mask);
    }

    /// Retire le masque d'un calque.
    pub fn remove_mask(&mut self, id: &str) -> bool {
        self.masks.remove(id).is_some()
    }

    /// Retire le contenu raster et le masque d'un calque supprimé.
    ///
    /// Les tuiles partagées restent retenues par les instantanés d'historique
    /// qui les référencent (COW) ; l'état courant, lui, ne les référence plus.
    pub fn clear_layer(&mut self, id: &str) -> bool {
        let raster = self.layers.remove(id).is_some();
        let mask = self.masks.remove(id).is_some();
        raster || mask
    }

    /// Contenu d'un calque.
    pub fn content(&self, id: &str) -> Option<&LayerContent> {
        self.layers.get(id)
    }

    /// Tuiles d'un calque.
    pub fn tiles(&self, id: &str) -> Option<&Arc<TileGrid>> {
        self.layers.get(id).and_then(LayerContent::tiles)
    }

    /// Masque d'un calque.
    pub fn mask(&self, id: &str) -> Option<&Arc<TileGrid>> {
        self.masks.get(id)
    }

    /// Calques raster présents, dans l'ordre déterministe des identifiants.
    ///
    /// Utilisé par la sérialisation `.imgn` (M6) sans exposer la carte interne.
    pub fn rasters(&self) -> impl Iterator<Item = (&str, &Arc<TileGrid>)> {
        self.layers
            .iter()
            .filter_map(|(id, content)| match content {
                LayerContent::Raster(tiles) => Some((id.as_str(), tiles)),
                LayerContent::Empty => None,
            })
    }

    /// Masques bitmap présents, dans l'ordre déterministe des identifiants.
    pub fn masks(&self) -> impl Iterator<Item = (&str, &Arc<TileGrid>)> {
        self.masks.iter().map(|(id, mask)| (id.as_str(), mask))
    }

    /// Vrai si la carte ne contient ni tuile ni masque.
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty() && self.masks.is_empty()
    }

    /// Nombre d'entrées raster.
    pub fn raster_count(&self) -> usize {
        self.layers
            .values()
            .filter(|content| matches!(content, LayerContent::Raster(_)))
            .count()
    }

    /// Octets de tuiles (somme brute, sans dédoublonnage des `Arc` partagés).
    pub fn byte_len(&self) -> usize {
        self.layers
            .values()
            .map(LayerContent::byte_len)
            .sum::<usize>()
            + self
                .masks
                .values()
                .map(|mask| mask.byte_len())
                .sum::<usize>()
    }

    /// Octets **nouveaux** par rapport à une carte antérieure.
    ///
    /// Les tuiles partagées (même `Arc`) ne sont pas recomptées : c'est la
    /// mémoire réellement retenue par un instantané d'historique.
    pub fn diff_bytes(&self, previous: &ContentMap) -> usize {
        let mut bytes = 0;
        for (id, content) in &self.layers {
            if let LayerContent::Raster(tiles) = content {
                match previous.layers.get(id).and_then(LayerContent::tiles) {
                    Some(old) if Arc::ptr_eq(old, tiles) => {}
                    _ => bytes += tiles.byte_len(),
                }
            }
        }
        for (id, mask) in &self.masks {
            match previous.masks.get(id) {
                Some(old) if Arc::ptr_eq(old, mask) => {}
                _ => bytes += mask.byte_len(),
            }
        }
        bytes
    }
}

/// Document prêt pour la composition.
///
/// `width`/`height` sont les dimensions de **sortie** (le canevas effectif
/// après recadrage), tandis que `source_width`/`source_height` décrivent
/// l'espace des tuiles et des contenus. [`DocModel::view`] mappe un point de
/// sortie vers la source : l'identité pour un document non recadré, une
/// translation/rotation pour un recadrage redressé.
///
/// `revision` identifie l'état du contenu et des propriétés : le cache de
/// rendu ne réutilise une frame que si la révision correspond (les changements
/// d'interface purs — outil actif, règles — n'incrémentent pas la révision).
#[derive(Clone, Debug, PartialEq)]
pub struct DocModel {
    /// Largeur du canevas de sortie en pixels.
    pub width: u32,
    /// Hauteur du canevas de sortie en pixels.
    pub height: u32,
    /// Largeur de l'espace des tuiles/contenus (document source).
    pub source_width: u32,
    /// Hauteur de l'espace des tuiles/contenus (document source).
    pub source_height: u32,
    /// Transformation sortie → source (identité par défaut).
    pub view: Affine,
    /// Profil colorimétrique d'interprétation des tuiles (sRGB par défaut).
    pub profile: ColorProfile,
    /// Dérogations de contrôles utilisées pour résoudre les effets de la pile
    /// (propriétaires `effect:<instance_id>`). Vide pour les constructeurs
    /// historiques M3-M7 : les effets y prennent leurs valeurs par défaut.
    pub effect_controls: ControlStore,
    /// Racine (groupe implicite, toujours visible et opaque).
    pub root: LayerNode,
    /// Révision de rendu.
    pub revision: u64,
}

impl DocModel {
    /// Document vide (aucun calque).
    pub fn empty(width: u32, height: u32, revision: u64) -> Self {
        let mut root = LayerNode::new("root", NodeKind::Group, "Document");
        root.blend = BlendMode::PassThrough;
        Self {
            width,
            height,
            source_width: width,
            source_height: height,
            view: Affine::IDENTITY,
            profile: ColorProfile::Srgb,
            effect_controls: ControlStore::new(),
            root,
            revision,
        }
    }

    /// Construit l'arbre de rendu depuis la vue aplatie et le contenu.
    ///
    /// Les `depth` de la vue décrivent l'imbrication : un calque de profondeur
    /// `d > 0` qui suit un groupe de profondeur `d - 1` devient son enfant. Un
    /// groupe sans enfant reste un groupe vide (comme dans l'interface M1).
    /// La source a les mêmes dimensions que la sortie et la vue est l'identité.
    pub fn from_layers(
        width: u32,
        height: u32,
        layers: &[Layer],
        content: &ContentMap,
        revision: u64,
    ) -> Self {
        Self::from_layers_with_view(
            width,
            height,
            width,
            height,
            Affine::IDENTITY,
            layers,
            content,
            revision,
        )
    }

    /// Construit l'arbre de rendu d'un document recadré/redressé.
    ///
    /// `width`/`height` sont les dimensions de sortie, `source_width` et
    /// `source_height` celles de l'espace des tuiles, et `view` la
    /// transformation sortie → source (voir [`DocModel::view`]).
    #[allow(clippy::too_many_arguments)]
    pub fn from_layers_with_view(
        width: u32,
        height: u32,
        source_width: u32,
        source_height: u32,
        view: Affine,
        layers: &[Layer],
        content: &ContentMap,
        revision: u64,
    ) -> Self {
        Self::from_layers_with_render(
            width,
            height,
            source_width,
            source_height,
            view,
            ColorProfile::Srgb,
            layers,
            content,
            &[],
            revision,
        )
    }

    /// Construit l'arbre de rendu avec profil colorimétrique et réglages
    /// résolus par identifiant de calque.
    ///
    /// `adjustments` associe l'identifiant d'un calque `LayerKind::Adjustment`
    /// à son opérateur résolu ; un calque désactivé ou contourné n'y figure
    /// pas. Les constructeurs M3/M4 délèguent ici avec un profil sRGB et une
    /// liste vide, ce qui conserve leur comportement exact.
    #[allow(clippy::too_many_arguments)]
    pub fn from_layers_with_render(
        width: u32,
        height: u32,
        source_width: u32,
        source_height: u32,
        view: Affine,
        profile: ColorProfile,
        layers: &[Layer],
        content: &ContentMap,
        adjustments: &[(String, AdjustmentOp)],
        revision: u64,
    ) -> Self {
        let mut cursor = 0;
        let children = Self::parse_children(layers, &mut cursor, 0, content, adjustments);
        let mut root = LayerNode::new("root", NodeKind::Group, "Document");
        root.blend = BlendMode::PassThrough;
        root.children = children;
        Self {
            width,
            height,
            source_width,
            source_height,
            view,
            profile,
            effect_controls: ControlStore::new(),
            root,
            revision,
        }
    }

    /// Attache le magasin de contrôles résolvant les effets de la pile.
    ///
    /// Les clés attendues sont `effect:<instance_id>/<contrôle>`. Ce
    /// constructeur par composition garde la compatibilité des signatures
    /// M3-M7 tout en permettant aux appelants (session) de transmettre leurs
    /// dérogations sans dupliquer le constructeur complet.
    pub fn with_effect_controls(mut self, controls: ControlStore) -> Self {
        self.effect_controls = controls;
        self
    }

    fn parse_children(
        layers: &[Layer],
        cursor: &mut usize,
        depth: u32,
        content: &ContentMap,
        adjustments: &[(String, AdjustmentOp)],
    ) -> Vec<LayerNode> {
        let mut nodes = Vec::new();
        while *cursor < layers.len() {
            let layer = &layers[*cursor];
            if layer.depth < depth {
                break;
            }
            *cursor += 1;
            let mut node = Self::node_from_layer(layer, content);
            if node.kind == NodeKind::Adjustment {
                node.adjustment = adjustments
                    .iter()
                    .find(|(id, _)| id == &layer.id)
                    .map(|(_, op)| op.clone());
            }
            if node.kind == NodeKind::Group {
                node.children =
                    Self::parse_children(layers, cursor, layer.depth + 1, content, adjustments);
            }
            nodes.push(node);
        }
        nodes
    }

    fn node_from_layer(layer: &Layer, content: &ContentMap) -> LayerNode {
        let mut node = LayerNode::new(
            layer.id.clone(),
            NodeKind::from_layer_kind(layer.kind),
            &layer.name,
        );
        node.subtitle = layer.subtitle.clone();
        node.visible = layer.visible;
        node.locked = layer.locked;
        node.opacity = layer.opacity.clamp(0.0, 1.0);
        node.fill_opacity = if layer.fill_opacity.is_finite() {
            layer.fill_opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        node.clipping = layer.clipping;
        node.mask_density = if layer.mask_density.is_finite() {
            layer.mask_density.clamp(0.0, 1.0)
        } else {
            1.0
        };
        node.mask_feather = if layer.mask_feather.is_finite() {
            layer.mask_feather.max(0.0)
        } else {
            0.0
        };
        node.mask_inverted = layer.mask_inverted;
        node.blend = BlendMode::from_label_or_normal(&layer.blend);
        node.expanded = layer.expanded;
        node.transform = layer.transform;
        node.vector = layer.vector.clone();
        node.text = layer.text.clone();
        node.styles = layer.styles.clone();
        node.fill = layer.fill.clone();
        // Un masque désactivé l'emporte aussi sur le masque vectoriel des
        // calques non-Fill ; pour un calque de remplissage, le masque
        // vectoriel reste la forme du contenu.
        node.vector_mask = if layer.mask_disabled && layer.kind != LayerKind::Fill {
            None
        } else {
            layer.vector_mask.clone()
        };
        node.effects = layer.effects.clone();
        if let Some(LayerContent::Raster(tiles)) = content.content(&layer.id) {
            node.content = LayerContent::Raster(Arc::clone(tiles));
        }
        node.mask = if layer.mask_disabled {
            None
        } else {
            content.mask(&layer.id).cloned()
        };
        node
    }

    /// Rectangle du canevas de sortie.
    pub fn canvas_rect(&self) -> Rect {
        Rect::from_size(self.width, self.height)
    }

    /// Rectangle de l'espace source (tuiles et contenus).
    pub fn source_rect(&self) -> Rect {
        Rect::from_size(self.source_width, self.source_height)
    }

    /// Recherche un nœud par identifiant.
    pub fn find(&self, id: &str) -> Option<&LayerNode> {
        fn search<'a>(node: &'a LayerNode, id: &str) -> Option<&'a LayerNode> {
            if node.id == id {
                return Some(node);
            }
            node.children.iter().find_map(|child| search(child, id))
        }
        search(&self.root, id)
    }

    /// Nombre de nœuds.
    pub fn node_count(&self) -> usize {
        self.root.node_count()
    }

    /// Octets de tuiles sources.
    pub fn source_bytes(&self) -> usize {
        self.root.source_bytes()
    }

    /// Boîte englobante du contenu visible, en coordonnées de sortie.
    ///
    /// Les bornes des nœuds sont d'abord calculées dans l'espace source puis
    /// ramenées en sortie par l'inverse de la vue (l'identité si elle n'est
    /// pas inversible), et enfin bornées au canevas de sortie.
    pub fn content_bounds(&self) -> Rect {
        let source = self.root.content_bounds();
        let output = match self.view.inverse() {
            Some(inverse) => inverse.transform_rect(source),
            None => source,
        };
        output.clip(self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba8;
    use crate::layer::LayerKind;

    fn raster_layer(id: &str, depth: u32) -> Layer {
        Layer::new(id, format!("Calque {id}"), LayerKind::Raster).with_depth(depth)
    }

    fn group_layer(id: &str, depth: u32) -> Layer {
        Layer::new(id, format!("Groupe {id}"), LayerKind::Group).with_depth(depth)
    }

    #[test]
    fn arbre_imbrique_les_groupes() {
        let layers = vec![
            raster_layer("a", 0),
            group_layer("g", 0),
            raster_layer("b", 1),
            group_layer("h", 1),
            raster_layer("c", 2),
            raster_layer("d", 0),
        ];
        let model = DocModel::from_layers(100, 100, &layers, &ContentMap::new(), 1);
        assert_eq!(model.root.children.len(), 3);
        assert_eq!(model.root.children[0].id, "a");
        assert_eq!(model.root.children[1].id, "g");
        assert_eq!(model.root.children[1].children.len(), 2);
        assert_eq!(model.root.children[1].children[0].id, "b");
        assert_eq!(model.root.children[1].children[1].id, "h");
        assert_eq!(model.root.children[1].children[1].children[0].id, "c");
        assert_eq!(model.root.children[2].id, "d");
        assert_eq!(model.node_count(), 7);
        assert!(model.find("c").is_some());
        assert!(model.find("inconnu").is_none());
    }

    #[test]
    fn contenu_et_masque_associes() {
        let tiles = Arc::new(TileGrid::from_fn(300, 300, |x, y| {
            if x < 10 && y < 10 {
                Rgba8::WHITE
            } else {
                Rgba8::TRANSPARENT
            }
        }));
        let mut content = ContentMap::new();
        content.set_raster("l", Arc::clone(&tiles));
        content.set_mask("l", Arc::clone(&tiles));
        let layers = vec![raster_layer("l", 0)];
        let model = DocModel::from_layers(300, 300, &layers, &content, 7);
        let node = model.find("l").expect("calque");
        assert!(node.has_pixels());
        assert!(node.mask.is_some());
        // Le contenu est borné à la tuile, pas au pixel près.
        assert_eq!(node.content_bounds(), Rect::new(0, 0, 256, 256));
        assert_eq!(model.revision, 7);
        assert_eq!(content.diff_bytes(&content), 0);
        assert!(content.byte_len() > 0);
        assert_eq!(content.raster_count(), 1);
        assert!(!content.is_empty());
    }

    #[test]
    fn copie_sur_ecriture_du_contenu() {
        let mut first = ContentMap::new();
        first.set_raster("l", Arc::new(TileGrid::from_fn(4, 4, |_, _| Rgba8::WHITE)));
        let second = first.clone();
        assert_eq!(second.diff_bytes(&first), 0);

        first.set_raster("l", Arc::new(TileGrid::from_fn(4, 4, |_, _| Rgba8::BLACK)));
        assert_eq!(first.diff_bytes(&second), crate::tile::TILE_BYTES);
        assert!(!first.remove_mask("l"));
    }

    #[test]
    fn proprietes_issues_de_la_vue() {
        let mut layer = raster_layer("l", 0);
        layer.opacity = 0.4;
        layer.blend = "Produit".to_string();
        layer.visible = false;
        layer.locked = true;
        layer.expanded = false;
        let model = DocModel::from_layers(10, 10, &[layer], &ContentMap::new(), 0);
        let node = &model.root.children[0];
        assert!((node.opacity - 0.4).abs() < 1e-6);
        assert_eq!(node.blend, BlendMode::Multiply);
        assert!(!node.visible);
        assert!(node.locked);
        assert!(!node.expanded);
        assert!(!node.has_pixels());
    }

    #[test]
    fn mode_de_fusion_inconnu_retombe_sur_normal() {
        let mut layer = raster_layer("l", 0);
        layer.blend = "Inconnu".to_string();
        let model = DocModel::from_layers(10, 10, &[layer], &ContentMap::new(), 0);
        assert_eq!(model.root.children[0].blend, BlendMode::Normal);
    }

    #[test]
    fn transformation_recopiee_dans_le_noeud() {
        let transform = Affine::around(32.0, 32.0, Affine::rotation(0.5));
        let layer = raster_layer("l", 0).with_transform(transform);
        let model = DocModel::from_layers(64, 64, &[layer], &ContentMap::new(), 0);
        assert_eq!(model.root.children[0].transform, transform);
        assert_eq!(model.source_rect(), Rect::from_size(64, 64));
        assert_eq!(model.canvas_rect(), Rect::from_size(64, 64));
        assert!(model.view.is_identity());
    }

    #[test]
    fn source_et_vue_personnalisees() {
        let view = Affine::translation(32.0, 16.0);
        let model = DocModel::from_layers_with_view(
            64,
            64,
            128,
            96,
            view,
            &[raster_layer("l", 0)],
            &ContentMap::new(),
            3,
        );
        assert_eq!((model.width, model.height), (64, 64));
        assert_eq!((model.source_width, model.source_height), (128, 96));
        assert_eq!(model.view, view);
        assert_eq!(model.source_rect(), Rect::from_size(128, 96));
        assert_eq!(model.canvas_rect(), Rect::from_size(64, 64));
        assert_eq!(model.revision, 3);
    }

    #[test]
    fn bornes_de_contenu_ramenees_en_sortie() {
        let tiles = Arc::new(TileGrid::from_fn(128, 128, |_, _| Rgba8::WHITE));
        let mut content = ContentMap::new();
        content.set_raster("l", tiles);
        let layers = vec![raster_layer("l", 0)];
        let model = DocModel::from_layers(128, 128, &layers, &content, 0);
        assert_eq!(model.content_bounds(), Rect::new(0, 0, 128, 128));

        let shifted = DocModel::from_layers_with_view(
            64,
            64,
            128,
            128,
            Affine::translation(32.0, 16.0),
            &layers,
            &content,
            0,
        );
        // La source est vue par la fenêtre (32, 16) → (96, 80).
        let bounds = shifted.content_bounds();
        assert!(bounds.x <= 0 && bounds.y <= 0);
        assert!(bounds.right() >= 64 && bounds.bottom() >= 64);
    }
}
