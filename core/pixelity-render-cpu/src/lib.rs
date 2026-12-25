//! Pixelity — rendu CPU déterministe (référence, viewport, goldens, export).
//!
//! L'adaptateur implémente le port [`pixelity_app::ports::Renderer`] au-dessus du
//! compositeur pur de `pixelity_core::render` :
//!
//! - composition **parallèle par tuile** (`rayon`) — le résultat est identique
//!   au rendu séquentiel, tuile par tuile, sans accumulation flottante ;
//! - **cache LRU** des tuiles composées, borné par un budget d'octets
//!   (`256 Mio` par défaut, soit ~1 024 tuiles de 256 Kio) ; les tuiles
//!   transparentes ne sont mémorisées que par leur identifiant ;
//! - **dirty-rect** : seules les tuiles touchées par une commande sont
//!   recomposées ;
//! - **viewport** : rééchantillonnage parallèle au plus proche voisin des
//!   tuiles composées, borné par la taille de sortie.
//!
//! La vérité colorimétrique reste dans `pixelity-core` ; ce crate n'ajoute que
//! l'ordonnancement et la mémoire.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod cache;
pub mod fonts;
pub mod renderer;
pub mod styles;
pub mod text;
pub mod vector;

pub use cache::{TileCache, DEFAULT_CACHE_BUDGET};
pub use renderer::{CpuRenderer, RenderStats};
pub use styles::{apply_styles_to_grid, apply_styles_to_grid_with_fill_opacity};
pub use text::{
    bundled_font_count, rasterize_text_grid, rasterize_text_tile, text_bounds, text_to_path,
    FontRegistry, TextError,
};
pub use vector::{
    boolean_operation, boolean_operation_with_fill_rules, merge_subpaths_with_fill_rule,
    rasterize_vector_tile, rasterize_vector_tile_transformed, rasterize_vector_tile_unbounded,
};

/// Rôle de l'adaptateur, utile aux tests d'architecture et aux diagnostics.
pub const ROLE: &str = "rendu de référence déterministe";

/// Version du contrat d'adaptateur.
pub const ADAPTER_VERSION: u32 = 2;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use pixelity_core::effects::{apply_effect_stack, has_active_effects};
use pixelity_core::render::attenuate_grid_alpha;
use pixelity_core::{
    Affine, ControlStore, ControlValue, DocModel, EffectInstance, Fill, FillRule, LayerNode,
    LayerStyle, NodeId, NodeKind, PathNode, Rect, Rgba8, Subpath, TextData, Tile, TileGrid, TileId,
    Vec2, VectorData, VectorPath, TILE_SIZE,
};

/// Prépare la grille de contenu d'un calque avant les effets : applique
/// `fill_opacity` au contenu de base (sémantique PSD, styles/effets conservent
/// leur pleine force) puis le style de calque éventuel.
///
/// Avec un style, [`apply_styles_to_grid_with_fill_opacity`] calcule la
/// silhouette des ombres/contours depuis le contenu non atténué et n'atténue
/// que le contenu composé. Sans style, la grille est directement atténuée si
/// `fill_opacity < 1`.
pub(crate) fn prepare_styled_grid(
    grid: &TileGrid,
    styles: Option<&LayerStyle>,
    width: u32,
    height: u32,
    fill_opacity: f32,
) -> Arc<TileGrid> {
    let fill_opacity = if fill_opacity.is_finite() {
        fill_opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    match styles {
        Some(style) => {
            apply_styles_to_grid_with_fill_opacity(grid, style, width, height, fill_opacity)
        }
        None => {
            if fill_opacity < 1.0 {
                Arc::new(attenuate_grid_alpha(grid, fill_opacity))
            } else {
                Arc::new(grid.clone())
            }
        }
    }
}

/// Construit le contenu vectoriel d'un calque de remplissage : son tracé
/// provient du masque vectoriel (ou d'un rectangle plein canevas par défaut)
/// et son remplissage de `node.fill`.
pub(crate) fn fill_layer_vector(node: &LayerNode, width: u32, height: u32) -> Option<VectorData> {
    let fill = node.fill.clone()?;
    let (path, fill_rule) = match &node.vector_mask {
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

/// Rastérise le masque vectoriel d'un calque non-Fill dans la grille bornée
/// `width × height` (repère local du calque, même géométrie qu'un masque
/// bitmap). Seul le tracé rempli compte : le remplissage est forcé blanc
/// opaque sans contour, puis son canal alpha (couverture anti-aliasée) est
/// recopié en niveaux de gris (`r = g = b = alpha`, `a = 255`) pour être lu
/// comme un masque PSD par le compositeur et le shader GPU.
pub(crate) fn rasterize_vector_mask_grid(mask: &VectorData, width: u32, height: u32) -> TileGrid {
    let data = VectorData {
        shape: None,
        path: mask.resolved_path(),
        fill: Some(Fill::Solid(Rgba8::WHITE)),
        stroke: None,
        fill_rule: mask.fill_rule,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let rendered = rasterize_vector_grid(&data, width, height);
    let mut coverage = TileGrid::new(width, height);
    for (id, tile) in rendered.iter_tiles() {
        let source = tile.as_bytes();
        let mut out = Tile::transparent();
        let mut any = false;
        {
            let destination = out.as_bytes_mut();
            for (src, dst) in source.chunks_exact(4).zip(destination.chunks_exact_mut(4)) {
                let alpha = src[3];
                if alpha > 0 {
                    dst[0] = alpha;
                    dst[1] = alpha;
                    dst[2] = alpha;
                    dst[3] = 255;
                    any = true;
                }
            }
        }
        if any {
            coverage.set_tile(id, Arc::new(out));
        }
    }
    coverage
}

/// Combine deux masques bruts en multipliant leurs couvertures (canal rouge).
///
/// Utilisé lorsqu'un même calque porte à la fois un masque bitmap et un
/// masque vectoriel : la zone visible est l'intersection des deux, puis les
/// paramètres PSD (densité, inversion, plume) s'appliquent au produit.
fn combine_mask_grids(bitmap: &TileGrid, vector: &TileGrid) -> TileGrid {
    let width = bitmap.width().max(vector.width());
    let height = bitmap.height().max(vector.height());
    let mut combined = TileGrid::new(width, height);
    let mut ids = BTreeSet::new();
    for (id, _) in bitmap.iter_tiles() {
        ids.insert(id);
    }
    for (id, _) in vector.iter_tiles() {
        ids.insert(id);
    }
    for id in ids {
        let (Some(bitmap_tile), Some(vector_tile)) = (bitmap.tile(id), vector.tile(id)) else {
            // Absence de tuile dans l'un des masques = couverture nulle.
            continue;
        };
        let left = bitmap_tile.as_bytes();
        let right = vector_tile.as_bytes();
        let mut out = Tile::transparent();
        let mut any = false;
        {
            let destination = out.as_bytes_mut();
            for ((a, b), dst) in left
                .chunks_exact(4)
                .zip(right.chunks_exact(4))
                .zip(destination.chunks_exact_mut(4))
            {
                let product = (u16::from(a[0]) * u16::from(b[0]) + 127) / 255;
                let value = product as u8;
                if value > 0 {
                    dst[0] = value;
                    dst[1] = value;
                    dst[2] = value;
                    dst[3] = 255;
                    any = true;
                }
            }
        }
        if any {
            combined.set_tile(id, Arc::new(out));
        }
    }
    combined
}

/// Clé de cache d'un masque effectif (susceptible d'être combiné).
#[derive(Clone, Debug)]
struct MaskCacheKey {
    vector: VectorData,
    bitmap: Option<Arc<TileGrid>>,
}

impl PartialEq for MaskCacheKey {
    fn eq(&self, other: &Self) -> bool {
        self.vector == other.vector
            && match (&self.bitmap, &other.bitmap) {
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                (None, None) => true,
                _ => false,
            }
    }
}

/// Cache incrémental des masques vectoriels rastérisés (éventuellement
/// combinés au masque bitmap du même calque).
#[derive(Default)]
pub(crate) struct VectorMaskAssets {
    width: u32,
    height: u32,
    keys: BTreeMap<NodeId, MaskCacheKey>,
    masks: BTreeMap<NodeId, Arc<TileGrid>>,
    built: u64,
}

impl VectorMaskAssets {
    /// Vide le cache.
    pub fn clear(&mut self) {
        self.width = 0;
        self.height = 0;
        self.keys.clear();
        self.masks.clear();
    }

    /// Grilles effectives par identifiant de nœud.
    pub fn masks(&self) -> &BTreeMap<NodeId, Arc<TileGrid>> {
        &self.masks
    }

    /// Nombre de masques effectifs construits depuis la création.
    pub fn built_count(&self) -> u64 {
        self.built
    }

    /// Prépare les masques effectifs des nœuds du sous-arbre, en réutilisant
    /// les `Arc` dont la source (données vectorielles et pointeur du masque
    /// bitmap) est inchangée.
    pub fn prepare(&mut self, root: &LayerNode, width: u32, height: u32) {
        if width == 0 || height == 0 {
            self.clear();
            return;
        }
        if self.width != width || self.height != height {
            self.keys.clear();
            self.masks.clear();
            self.width = width;
            self.height = height;
        }
        let old_keys = std::mem::take(&mut self.keys);
        let old_masks = std::mem::take(&mut self.masks);
        let mut keys = BTreeMap::new();
        let mut masks = BTreeMap::new();
        let mut built = 0u64;
        prepare_mask_node(
            root, width, height, &old_keys, &old_masks, &mut keys, &mut masks, &mut built,
        );
        self.keys = keys;
        self.masks = masks;
        self.built = self.built.saturating_add(built);
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare_mask_node(
    node: &LayerNode,
    width: u32,
    height: u32,
    old_keys: &BTreeMap<NodeId, MaskCacheKey>,
    old_masks: &BTreeMap<NodeId, Arc<TileGrid>>,
    keys: &mut BTreeMap<NodeId, MaskCacheKey>,
    masks: &mut BTreeMap<NodeId, Arc<TileGrid>>,
    built: &mut u64,
) {
    if node.vector_mask_applies() {
        if let Some(vector) = &node.vector_mask {
            let key = MaskCacheKey {
                vector: vector.clone(),
                bitmap: node.mask.clone(),
            };
            let reused = (old_keys.get(&node.id) == Some(&key))
                .then(|| old_masks.get(&node.id).cloned())
                .flatten();
            let effective = match reused {
                Some(mask) => mask,
                None => {
                    let vector_grid = Arc::new(rasterize_vector_mask_grid(vector, width, height));
                    let effective = match &node.mask {
                        Some(bitmap) => Arc::new(combine_mask_grids(bitmap, &vector_grid)),
                        None => vector_grid,
                    };
                    *built += 1;
                    effective
                }
            };
            masks.insert(node.id.clone(), effective);
            keys.insert(node.id.clone(), key);
        }
    }
    for child in &node.children {
        prepare_mask_node(
            child, width, height, old_keys, old_masks, keys, masks, built,
        );
    }
}

/// Clé d'un asset préparé pour un calque (source + style + effets).
#[derive(Clone, Debug)]
struct PreparedKey {
    kind: PreparedKind,
    /// Opacité de remplissage PSD intégrée au contenu de base lors de la
    /// préparation ; sa modification invalide l'asset.
    fill_opacity: f32,
    effects: Vec<EffectInstance>,
    effect_controls: ControlStore,
}

#[derive(Clone, Debug)]
enum PreparedKind {
    Vector {
        data: VectorData,
        styles: Option<LayerStyle>,
        mapping: VectorAssetMapping,
    },
    Text {
        text: TextData,
        styles: Option<LayerStyle>,
        path: Option<VectorData>,
    },
    Raster {
        base: Option<Arc<TileGrid>>,
        styles: Option<LayerStyle>,
    },
}

impl PartialEq for PreparedKind {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                PreparedKind::Vector {
                    data,
                    styles,
                    mapping,
                },
                PreparedKind::Vector {
                    data: other_data,
                    styles: other_styles,
                    mapping: other_mapping,
                },
            ) => data == other_data && styles == other_styles && mapping == other_mapping,
            (
                PreparedKind::Text { text, styles, path },
                PreparedKind::Text {
                    text: other_text,
                    styles: other_styles,
                    path: other_path,
                },
            ) => text == other_text && styles == other_styles && path == other_path,
            (
                PreparedKind::Raster { base, styles },
                PreparedKind::Raster {
                    base: other_base,
                    styles: other_styles,
                },
            ) => {
                styles == other_styles
                    && match (base, other_base) {
                        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                        (None, None) => true,
                        _ => false,
                    }
            }
            _ => false,
        }
    }
}

impl PartialEq for PreparedKey {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.fill_opacity.to_bits() == other.fill_opacity.to_bits()
            && self.effects == other.effects
            && self.effect_controls == other.effect_controls
    }
}

/// Extrait les dérogations de contrôles propres aux effets d'un calque.
fn prepared_effect_controls(effects: &[EffectInstance], controls: &ControlStore) -> ControlStore {
    let mut filtered = ControlStore::new();
    if effects.is_empty() {
        return filtered;
    }
    for (key, value) in controls.entries() {
        let Some((owner_id, control_id)) = key.split_once('/') else {
            continue;
        };
        let Some(instance_id) = owner_id.strip_prefix("effect:") else {
            continue;
        };
        if !effects.iter().any(|effect| effect.id == instance_id) {
            continue;
        }
        match value {
            ControlValue::Number(number) => {
                filtered.set_number(owner_id, control_id, *number);
            }
            ControlValue::Choice(choice) => {
                filtered.set_choice(owner_id, control_id, choice.clone());
            }
        }
    }
    filtered
}

/// Cache de préparation CPU des contenus de calques (texte, vecteur, styles,
/// effets non destructifs).
///
/// Les grilles finales sont mises en cache par calque et réutilisées tant que
/// la source du calque (données, style, pile d'effets et contrôles associés)
/// n'a pas changé. Une transformation, un changement d'opacité, de masque ou
/// de mode de fusion ne déclenche donc aucune rastérisation ni aucun effet :
/// c'est la base d'un prépass statique partagé avec le rendu GPU.
#[derive(Default)]
pub struct CpuAssetCache {
    width: u32,
    height: u32,
    keys: BTreeMap<NodeId, PreparedKey>,
    assets: BTreeMap<NodeId, Arc<TileGrid>>,
    source_space: BTreeSet<NodeId>,
    masks: VectorMaskAssets,
    built: u64,
}

impl CpuAssetCache {
    /// Cache vide.
    pub fn new() -> Self {
        Self::default()
    }

    /// Nombre total de grilles effectivement rastérisées/préparées depuis la
    /// création du cache (diagnostic, tests de non-recalcul).
    pub fn built_count(&self) -> u64 {
        self.built
    }

    /// Nombre de calques portant un asset préparé.
    pub fn len(&self) -> usize {
        self.assets.len()
    }

    /// Vrai si aucun asset n'est préparé.
    pub fn is_empty(&self) -> bool {
        self.assets.is_empty()
    }

    /// Vide le cache.
    pub fn clear(&mut self) {
        self.keys.clear();
        self.assets.clear();
        self.source_space.clear();
        self.masks.clear();
    }

    /// Calques dont l'asset est déjà rastérisé dans le repère source (leur
    /// grille se lit directement via la vue du document, sans transformation
    /// locale supplémentaire).
    pub fn source_space_nodes(&self) -> &BTreeSet<NodeId> {
        &self.source_space
    }

    /// Masques vectoriels effectifs déjà préparés (rastérisés, et combinés au
    /// masque bitmap éventuel), par identifiant de nœud.
    pub fn effective_masks(&self) -> &BTreeMap<NodeId, Arc<TileGrid>> {
        self.masks.masks()
    }

    /// Nombre de masques effectifs construits depuis la création du cache.
    pub fn masks_built_count(&self) -> u64 {
        self.masks.built_count()
    }

    /// Prépare les grilles finales (style + effets compris) des calques du
    /// document et retourne la carte `NodeId → grille`.
    pub fn prepare(&mut self, doc: &DocModel) -> &BTreeMap<NodeId, Arc<TileGrid>> {
        self.prepare_with_source_space(doc).0
    }

    /// Variante retournant aussi les calques dont l'asset est dans le repère
    /// source (grands vecteurs pré-transformés).
    pub fn prepare_with_source_space(
        &mut self,
        doc: &DocModel,
    ) -> (&BTreeMap<NodeId, Arc<TileGrid>>, &BTreeSet<NodeId>) {
        if doc.source_width == 0 || doc.source_height == 0 {
            self.keys.clear();
            self.assets.clear();
            self.source_space.clear();
            self.masks.clear();
            self.width = doc.source_width;
            self.height = doc.source_height;
            return (&self.assets, &self.source_space);
        }
        if self.width != doc.source_width || self.height != doc.source_height {
            self.keys.clear();
            self.assets.clear();
            self.source_space.clear();
            self.masks.clear();
            self.width = doc.source_width;
            self.height = doc.source_height;
        }
        let old_assets = std::mem::take(&mut self.assets);
        let old_keys = std::mem::take(&mut self.keys);
        let old_source_space = std::mem::take(&mut self.source_space);
        let mut assets = BTreeMap::new();
        let mut keys = BTreeMap::new();
        let mut source_space = BTreeSet::new();
        let mut built = 0u64;
        prepare_node(
            &doc.root,
            doc,
            Affine::IDENTITY,
            &old_assets,
            &old_keys,
            &old_source_space,
            &mut assets,
            &mut keys,
            &mut source_space,
            &mut built,
        );
        self.assets = assets;
        self.keys = keys;
        self.source_space = source_space;
        self.masks
            .prepare(&doc.root, doc.source_width, doc.source_height);
        self.built = self.built.saturating_add(built);
        (&self.assets, &self.source_space)
    }

    /// Variante préparant aussi les masques vectoriels effectifs et retournant
    /// les trois cartes (assets, repère source, masques) en un seul emprunt.
    #[allow(clippy::type_complexity)]
    pub fn prepare_with_source_space_and_masks(
        &mut self,
        doc: &DocModel,
    ) -> (
        &BTreeMap<NodeId, Arc<TileGrid>>,
        &BTreeSet<NodeId>,
        &BTreeMap<NodeId, Arc<TileGrid>>,
    ) {
        let _ = self.prepare_with_source_space(doc);
        (&self.assets, &self.source_space, self.masks.masks())
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare_node(
    node: &LayerNode,
    doc: &DocModel,
    parent_transform: Affine,
    old_assets: &BTreeMap<NodeId, Arc<TileGrid>>,
    old_keys: &BTreeMap<NodeId, PreparedKey>,
    old_source_space: &BTreeSet<NodeId>,
    assets: &mut BTreeMap<NodeId, Arc<TileGrid>>,
    keys: &mut BTreeMap<NodeId, PreparedKey>,
    source_space: &mut BTreeSet<NodeId>,
    built: &mut u64,
) {
    let active_effects = has_active_effects(&node.effects);
    let world_transform = parent_transform * node.transform;
    let effect_controls = prepared_effect_controls(&node.effects, &doc.effect_controls);
    let width = doc.source_width;
    let height = doc.source_height;
    let fill_opacity = if node.fill_opacity.is_finite() {
        node.fill_opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let finish_effects = |grid: Arc<TileGrid>| -> Arc<TileGrid> {
        if active_effects {
            Arc::new(apply_effect_stack(
                &node.effects,
                &doc.effect_controls,
                &grid,
                width,
                height,
            ))
        } else {
            grid
        }
    };
    match node.kind {
        NodeKind::Vector => {
            if let Some(data) = &node.vector {
                let mapping = vector_asset_mapping(
                    data,
                    node.mask.is_some() || node.vector_mask_applies(),
                    world_transform,
                );
                let key = PreparedKey {
                    kind: PreparedKind::Vector {
                        data: data.clone(),
                        styles: node.styles.clone(),
                        mapping,
                    },
                    fill_opacity,
                    effects: node.effects.clone(),
                    effect_controls,
                };
                if old_keys.get(&node.id) == Some(&key) {
                    if let Some(existing) = old_assets.get(&node.id) {
                        assets.insert(node.id.clone(), Arc::clone(existing));
                    }
                    if old_source_space.contains(&node.id) {
                        source_space.insert(node.id.clone());
                    }
                    keys.insert(node.id.clone(), key);
                } else {
                    let grid = match mapping {
                        VectorAssetMapping::Local => {
                            rasterize_vector_asset(data, width, height, !active_effects)
                        }
                        VectorAssetMapping::Baked(_) => {
                            rasterize_vector_grid_transformed(data, world_transform, width, height)
                        }
                    };
                    let styled = prepare_styled_grid(
                        &grid,
                        node.styles.as_ref(),
                        width,
                        height,
                        fill_opacity,
                    );
                    let finished = finish_effects(styled);
                    if !finished.is_empty() {
                        if matches!(mapping, VectorAssetMapping::Baked(_)) {
                            source_space.insert(node.id.clone());
                        }
                        assets.insert(node.id.clone(), finished);
                    }
                    keys.insert(node.id.clone(), key);
                    *built += 1;
                }
            }
        }
        NodeKind::Fill => {
            if let Some(data) = fill_layer_vector(node, width, height) {
                let data = &data;
                let mapping = vector_asset_mapping(data, node.mask.is_some(), world_transform);
                let key = PreparedKey {
                    kind: PreparedKind::Vector {
                        data: data.clone(),
                        styles: node.styles.clone(),
                        mapping,
                    },
                    fill_opacity,
                    effects: node.effects.clone(),
                    effect_controls,
                };
                if old_keys.get(&node.id) == Some(&key) {
                    if let Some(existing) = old_assets.get(&node.id) {
                        assets.insert(node.id.clone(), Arc::clone(existing));
                    }
                    if old_source_space.contains(&node.id) {
                        source_space.insert(node.id.clone());
                    }
                    keys.insert(node.id.clone(), key);
                } else {
                    let grid = match mapping {
                        VectorAssetMapping::Local => {
                            rasterize_vector_asset(data, width, height, !active_effects)
                        }
                        VectorAssetMapping::Baked(_) => {
                            rasterize_vector_grid_transformed(data, world_transform, width, height)
                        }
                    };
                    let styled = prepare_styled_grid(
                        &grid,
                        node.styles.as_ref(),
                        width,
                        height,
                        fill_opacity,
                    );
                    let finished = finish_effects(styled);
                    if !finished.is_empty() {
                        if matches!(mapping, VectorAssetMapping::Baked(_)) {
                            source_space.insert(node.id.clone());
                        }
                        assets.insert(node.id.clone(), finished);
                    }
                    keys.insert(node.id.clone(), key);
                    *built += 1;
                }
            }
        }
        NodeKind::Text => {
            if let Some(text) = &node.text {
                let path_vector = text
                    .path_layer_id
                    .as_deref()
                    .and_then(|id| doc.find(id))
                    .and_then(|source| source.vector.clone());
                let key = PreparedKey {
                    kind: PreparedKind::Text {
                        text: text.clone(),
                        styles: node.styles.clone(),
                        path: path_vector.clone(),
                    },
                    fill_opacity,
                    effects: node.effects.clone(),
                    effect_controls,
                };
                if old_keys.get(&node.id) == Some(&key) {
                    if let Some(existing) = old_assets.get(&node.id) {
                        assets.insert(node.id.clone(), Arc::clone(existing));
                    }
                    keys.insert(node.id.clone(), key);
                } else {
                    let resolved_path = path_vector.as_ref().map(VectorData::resolved_path);
                    let path_ref = resolved_path.as_ref();
                    let fonts = FontRegistry::bundled();
                    let grid = rasterize_text_grid(text, path_ref, width, height, fonts);
                    let styled = prepare_styled_grid(
                        &grid,
                        node.styles.as_ref(),
                        width,
                        height,
                        fill_opacity,
                    );
                    let finished = finish_effects(styled);
                    if !finished.is_empty() {
                        assets.insert(node.id.clone(), finished);
                    }
                    keys.insert(node.id.clone(), key);
                    *built += 1;
                }
            }
        }
        NodeKind::Raster => {
            if node.styles.is_some() || active_effects {
                let base = node.content.tiles().cloned();
                let key = PreparedKey {
                    kind: PreparedKind::Raster {
                        base: base.clone(),
                        styles: node.styles.clone(),
                    },
                    fill_opacity,
                    effects: node.effects.clone(),
                    effect_controls,
                };
                if old_keys.get(&node.id) == Some(&key) {
                    if let Some(existing) = old_assets.get(&node.id) {
                        assets.insert(node.id.clone(), Arc::clone(existing));
                    }
                    keys.insert(node.id.clone(), key);
                } else {
                    let base_grid = base.unwrap_or_else(|| Arc::new(TileGrid::new(width, height)));
                    let styled = prepare_styled_grid(
                        &base_grid,
                        node.styles.as_ref(),
                        width,
                        height,
                        fill_opacity,
                    );
                    let finished = finish_effects(styled);
                    if !finished.is_empty() {
                        assets.insert(node.id.clone(), finished);
                    }
                    keys.insert(node.id.clone(), key);
                    *built += 1;
                }
            }
        }
        NodeKind::Group | NodeKind::Adjustment => {}
    }
    for child in &node.children {
        prepare_node(
            child,
            doc,
            world_transform,
            old_assets,
            old_keys,
            old_source_space,
            assets,
            keys,
            source_space,
            built,
        );
    }
}

/// Convertit les bornes d'encre en plage de tuiles signée `(x0, y0, x1, y1)`.
fn vector_tile_bounds(bounds: Rect) -> Option<(i32, i32, i32, i32)> {
    if bounds.width <= 0 || bounds.height <= 0 {
        return None;
    }
    let right = i64::from(bounds.x) + i64::from(bounds.width);
    let bottom = i64::from(bounds.y) + i64::from(bounds.height);
    let tile = i64::from(TILE_SIZE as i32);
    let first_x = i64::from(bounds.x).div_euclid(tile);
    let first_y = i64::from(bounds.y).div_euclid(tile);
    let last_x = (right - 1).div_euclid(tile);
    let last_y = (bottom - 1).div_euclid(tile);
    if first_x < i64::from(i32::MIN)
        || first_y < i64::from(i32::MIN)
        || last_x > i64::from(i32::MAX)
        || last_y > i64::from(i32::MAX)
        || last_x < first_x
        || last_y < first_y
    {
        return None;
    }
    Some((first_x as i32, first_y as i32, last_x as i32, last_y as i32))
}

/// Garde-fou d'allocation pour les grilles vectorielles non bornées :
/// 32 tuiles de côté (8192 px) et 512 tuiles au total au plus.
const MAX_UNBOUNDED_VECTOR_SIDE_TILES: i64 = 32;
const MAX_UNBOUNDED_VECTOR_TILES: i64 = 512;

fn vector_bounds_within_budget(bounds: Rect) -> bool {
    let Some((x0, y0, x1, y1)) = vector_tile_bounds(bounds) else {
        return false;
    };
    let columns = i64::from(x1) - i64::from(x0) + 1;
    let rows = i64::from(y1) - i64::from(y0) + 1;
    columns > 0
        && rows > 0
        && columns <= MAX_UNBOUNDED_VECTOR_SIDE_TILES
        && rows <= MAX_UNBOUNDED_VECTOR_SIDE_TILES
        && columns.saturating_mul(rows) <= MAX_UNBOUNDED_VECTOR_TILES
}

/// Rastérise un calque vectoriel dans une grille **non bornée** couvrant
/// toutes les tuiles de ses bornes d'encre, coordonnées négatives et contenu
/// hors document compris.
///
/// Le calque vectoriel n'a pas de limite documentaire propre : c'est son
/// contenu qui définit son emprise, pas la grille du document.
pub fn rasterize_vector_content(data: &VectorData) -> TileGrid {
    let mut grid = TileGrid::new_unbounded();
    let bounds = data.ink_bounds();
    let Some((first_x, first_y, last_x, last_y)) = vector_tile_bounds(bounds) else {
        return grid;
    };
    for tile_y in first_y..=last_y {
        for tile_x in first_x..=last_x {
            let id = TileId::from_signed(tile_x, tile_y);
            if let Some(tile) = rasterize_vector_tile_unbounded(data, id) {
                grid.set_tile(id, Arc::new(tile));
            }
        }
    }
    grid
}

/// Choix de repère de la grille d'un calque vectoriel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum VectorAssetMapping {
    /// Grille non bornée dans le repère local du calque (transformation
    /// appliquée à l'échantillonnage).
    Local,
    /// Grille rastérisée dans le repère source après application de la
    /// transformation monde du calque (`local -> source`).
    Baked(Affine),
}

/// Détermine si un calque vectoriel doit être pré-transformé dans l'espace
/// source (tracé trop grand pour une grille locale non bornée) ou rester en
/// repère local. Un masque de calque impose le repère local (il est
/// échantillonné dans les coordonnées locales du calque).
pub(crate) fn vector_asset_mapping(
    data: &VectorData,
    has_mask: bool,
    world_transform: Affine,
) -> VectorAssetMapping {
    if has_mask || vector_bounds_within_budget(data.ink_bounds()) {
        return VectorAssetMapping::Local;
    }
    VectorAssetMapping::Baked(world_transform)
}

/// Rastérise un calque vectoriel dans une grille bornée au document après
/// application de `transform` (local → source). Le tracé, les dégradés et le
/// contour sont transformés par tiny-skia avant écrêtage : aucune limite de
/// taille locale n'est imposée au tracé.
pub fn rasterize_vector_grid_transformed(
    data: &VectorData,
    transform: Affine,
    width: u32,
    height: u32,
) -> TileGrid {
    let mut grid = TileGrid::new(width, height);
    if width == 0 || height == 0 {
        return grid;
    }
    let local_bounds = data.ink_bounds();
    if local_bounds.is_empty() {
        return grid;
    }
    let transformed = transform.transform_rect(local_bounds);
    let padded = Rect::new(
        transformed.x.saturating_sub(2),
        transformed.y.saturating_sub(2),
        transformed.width.saturating_add(4),
        transformed.height.saturating_add(4),
    );
    let clipped = padded.clip(width, height);
    if clipped.is_empty() {
        return grid;
    }
    let first_x = clipped.x.div_euclid(TILE_SIZE as i32).max(0) as u32;
    let first_y = clipped.y.div_euclid(TILE_SIZE as i32).max(0) as u32;
    let last_x = (clipped.right() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
    let last_y = (clipped.bottom() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
    for tile_y in first_y..=last_y {
        for tile_x in first_x..=last_x {
            let id = TileId::new(tile_x, tile_y);
            if let Some(tile) =
                rasterize_vector_tile_transformed(data, id, width, height, transform)
            {
                grid.set_tile(id, Arc::new(tile));
            }
        }
    }
    grid
}

/// Choisit la grille d'asset d'un calque vectoriel : non bornée si elle tient
/// dans le budget mémoire et si aucun effet plein calque n'impose la grille
/// documentaire historique, sinon grille bornée au document.
pub(crate) fn rasterize_vector_asset(
    data: &VectorData,
    width: u32,
    height: u32,
    allow_unbounded: bool,
) -> TileGrid {
    if allow_unbounded && vector_bounds_within_budget(data.ink_bounds()) {
        return rasterize_vector_content(data);
    }
    rasterize_vector_grid(data, width, height)
}

/// Rastérise un calque vectoriel sur les tuiles touchant ses bornes élargies.
pub fn rasterize_vector_grid(data: &VectorData, width: u32, height: u32) -> TileGrid {
    let mut grid = TileGrid::new(width, height);
    if width == 0 || height == 0 {
        return grid;
    }
    let bounds = data.ink_bounds().clip(width, height);
    if bounds.is_empty() {
        return grid;
    }
    let first_x = bounds.x.div_euclid(TILE_SIZE as i32).max(0) as u32;
    let first_y = bounds.y.div_euclid(TILE_SIZE as i32).max(0) as u32;
    let last_x = (bounds.right() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
    let last_y = (bounds.bottom() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
    for tile_y in first_y..=last_y {
        for tile_x in first_x..=last_x {
            let id = TileId::new(tile_x, tile_y);
            if let Some(tile) = rasterize_vector_tile(data, id, width, height) {
                grid.set_tile(id, Arc::new(tile));
            }
        }
    }
    grid
}
