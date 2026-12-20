//! ImagIN — rendu CPU déterministe (référence, viewport, goldens, export).
//!
//! L'adaptateur implémente le port [`imagin_app::ports::Renderer`] au-dessus du
//! compositeur pur de `imagin_core::render` :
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
//! La vérité colorimétrique reste dans `imagin-core` ; ce crate n'ajoute que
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
pub use styles::apply_styles_to_grid;
pub use text::{
    bundled_font_count, rasterize_text_tile, text_bounds, text_to_path, FontRegistry, TextError,
};
pub use vector::{
    boolean_operation, boolean_operation_with_fill_rules, merge_subpaths_with_fill_rule,
    rasterize_vector_tile, rasterize_vector_tile_transformed, rasterize_vector_tile_unbounded,
};

/// Rôle de l'adaptateur, utile aux tests d'architecture et aux diagnostics.
pub const ROLE: &str = "rendu de référence déterministe";

/// Version du contrat d'adaptateur.
pub const ADAPTER_VERSION: u32 = 2;

use std::collections::BTreeMap;
use std::sync::Arc;

use imagin_core::effects::{apply_effect_stack, has_active_effects};
use imagin_core::{
    Affine, ControlStore, ControlValue, DocModel, EffectInstance, LayerNode, LayerStyle, NodeId,
    NodeKind, Rect, TextData, TileGrid, TileId, VectorData, TILE_SIZE,
};

/// Clé d'un asset préparé pour un calque (source + style + effets).
#[derive(Clone, Debug)]
struct PreparedKey {
    kind: PreparedKind,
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
    affines: BTreeMap<NodeId, Affine>,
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
        self.affines.clear();
    }

    /// Transformations grille → repère local des assets pré-transformés
    /// (vecteurs trop grands pour une grille locale non bornée).
    pub fn content_affines(&self) -> &BTreeMap<NodeId, Affine> {
        &self.affines
    }

    /// Prépare les grilles finales (style + effets compris) des calques du
    /// document et retourne la carte `NodeId → grille`.
    pub fn prepare(&mut self, doc: &DocModel) -> &BTreeMap<NodeId, Arc<TileGrid>> {
        self.prepare_with_affines(doc).0
    }

    /// Variante retournant aussi les transformations grille → local des
    /// assets pré-transformés dans l'espace source.
    pub fn prepare_with_affines(
        &mut self,
        doc: &DocModel,
    ) -> (&BTreeMap<NodeId, Arc<TileGrid>>, &BTreeMap<NodeId, Affine>) {
        if doc.source_width == 0 || doc.source_height == 0 {
            self.keys.clear();
            self.assets.clear();
            self.affines.clear();
            self.width = doc.source_width;
            self.height = doc.source_height;
            return (&self.assets, &self.affines);
        }
        if self.width != doc.source_width || self.height != doc.source_height {
            self.keys.clear();
            self.assets.clear();
            self.affines.clear();
            self.width = doc.source_width;
            self.height = doc.source_height;
        }
        let old_assets = std::mem::take(&mut self.assets);
        let old_keys = std::mem::take(&mut self.keys);
        let old_affines = std::mem::take(&mut self.affines);
        let mut assets = BTreeMap::new();
        let mut keys = BTreeMap::new();
        let mut affines = BTreeMap::new();
        let mut built = 0u64;
        prepare_node(
            &doc.root,
            doc,
            Affine::IDENTITY,
            &old_assets,
            &old_keys,
            &old_affines,
            &mut assets,
            &mut keys,
            &mut affines,
            &mut built,
        );
        self.assets = assets;
        self.keys = keys;
        self.affines = affines;
        self.built = self.built.saturating_add(built);
        (&self.assets, &self.affines)
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare_node(
    node: &LayerNode,
    doc: &DocModel,
    parent_transform: Affine,
    old_assets: &BTreeMap<NodeId, Arc<TileGrid>>,
    old_keys: &BTreeMap<NodeId, PreparedKey>,
    old_affines: &BTreeMap<NodeId, Affine>,
    assets: &mut BTreeMap<NodeId, Arc<TileGrid>>,
    keys: &mut BTreeMap<NodeId, PreparedKey>,
    affines: &mut BTreeMap<NodeId, Affine>,
    built: &mut u64,
) {
    let active_effects = has_active_effects(&node.effects);
    let world_transform = parent_transform * node.transform;
    let effect_controls = prepared_effect_controls(&node.effects, &doc.effect_controls);
    let width = doc.source_width;
    let height = doc.source_height;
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
                    node.mask.is_some(),
                    active_effects,
                    world_transform,
                );
                let key = PreparedKey {
                    kind: PreparedKind::Vector {
                        data: data.clone(),
                        styles: node.styles.clone(),
                        mapping,
                    },
                    effects: node.effects.clone(),
                    effect_controls,
                };
                if old_keys.get(&node.id) == Some(&key) {
                    if let Some(existing) = old_assets.get(&node.id) {
                        assets.insert(node.id.clone(), Arc::clone(existing));
                    }
                    if let Some(affine) = old_affines.get(&node.id) {
                        affines.insert(node.id.clone(), *affine);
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
                    let styled = match &node.styles {
                        Some(style) => apply_styles_to_grid(&grid, style, width, height),
                        None => Arc::new(grid),
                    };
                    let finished = finish_effects(styled);
                    if !finished.is_empty() {
                        if let VectorAssetMapping::Baked(affine) = mapping {
                            affines.insert(node.id.clone(), affine);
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
                    let bounds = text_bounds(text, path_ref, fonts);
                    let mut grid = TileGrid::new(width, height);
                    if !bounds.is_empty() {
                        let halo = node.styles.as_ref().map_or(0, styles::style_halo);
                        let expanded = Rect::new(
                            bounds.x - halo,
                            bounds.y - halo,
                            bounds.width + halo * 2,
                            bounds.height + halo * 2,
                        )
                        .clip(width, height);
                        if !expanded.is_empty() {
                            let first_x = expanded.x.div_euclid(TILE_SIZE as i32).max(0) as u32;
                            let first_y = expanded.y.div_euclid(TILE_SIZE as i32).max(0) as u32;
                            let last_x =
                                (expanded.right() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
                            let last_y =
                                (expanded.bottom() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
                            for tile_y in first_y..=last_y {
                                for tile_x in first_x..=last_x {
                                    let id = TileId::new(tile_x, tile_y);
                                    if let Some(tile) = rasterize_text_tile(
                                        text, path_ref, id, width, height, fonts,
                                    ) {
                                        grid.set_tile(id, Arc::new(tile));
                                    }
                                }
                            }
                        }
                    }
                    let styled = match &node.styles {
                        Some(style) => apply_styles_to_grid(&grid, style, width, height),
                        None => Arc::new(grid),
                    };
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
                    let styled = match &node.styles {
                        Some(style) => apply_styles_to_grid(&base_grid, style, width, height),
                        None => base_grid,
                    };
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
            old_affines,
            assets,
            keys,
            affines,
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
    /// transformation monde ; la valeur stockée est l'affine grille → local.
    Baked(Affine),
}

/// Détermine si un calque vectoriel doit être pré-transformé dans l'espace
/// source (tracé trop grand pour une grille locale non bornée) ou rester en
/// repère local. Un masque ou des effets plein calque imposent le repère local.
pub(crate) fn vector_asset_mapping(
    data: &VectorData,
    has_mask: bool,
    active_effects: bool,
    world_transform: Affine,
) -> VectorAssetMapping {
    // Un masque de calque est échantillonné dans le repère local : on garde
    // alors la grille locale. Sinon, un tracé trop grand pour le budget ou
    // porteur d'effets (qui bornent la grille au document source) est
    // rastérisé directement dans l'espace source.
    if has_mask {
        return VectorAssetMapping::Local;
    }
    if !active_effects && vector_bounds_within_budget(data.ink_bounds()) {
        return VectorAssetMapping::Local;
    }
    match world_transform.inverse() {
        Some(affine) => VectorAssetMapping::Baked(affine),
        None => VectorAssetMapping::Local,
    }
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
