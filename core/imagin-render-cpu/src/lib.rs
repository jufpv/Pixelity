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
pub use vector::{boolean_operation, rasterize_vector_tile};

/// Rôle de l'adaptateur, utile aux tests d'architecture et aux diagnostics.
pub const ROLE: &str = "rendu de référence déterministe";

/// Version du contrat d'adaptateur.
pub const ADAPTER_VERSION: u32 = 2;

use std::collections::BTreeMap;
use std::sync::Arc;

use imagin_core::effects::{apply_effect_stack, has_active_effects};
use imagin_core::{
    ControlStore, ControlValue, DocModel, EffectInstance, LayerNode, LayerStyle, NodeId, NodeKind,
    Rect, TextData, TileGrid, TileId, VectorData, TILE_SIZE,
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
                PreparedKind::Vector { data, styles },
                PreparedKind::Vector {
                    data: other_data,
                    styles: other_styles,
                },
            ) => data == other_data && styles == other_styles,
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
    }

    /// Prépare les grilles finales (style + effets compris) des calques du
    /// document et retourne la carte `NodeId → grille`.
    pub fn prepare(&mut self, doc: &DocModel) -> &BTreeMap<NodeId, Arc<TileGrid>> {
        if doc.source_width == 0 || doc.source_height == 0 {
            self.keys.clear();
            self.assets.clear();
            self.width = doc.source_width;
            self.height = doc.source_height;
            return &self.assets;
        }
        if self.width != doc.source_width || self.height != doc.source_height {
            self.keys.clear();
            self.assets.clear();
            self.width = doc.source_width;
            self.height = doc.source_height;
        }
        let old_assets = std::mem::take(&mut self.assets);
        let old_keys = std::mem::take(&mut self.keys);
        let mut assets = BTreeMap::new();
        let mut keys = BTreeMap::new();
        let mut built = 0u64;
        prepare_node(
            &doc.root,
            doc,
            &old_assets,
            &old_keys,
            &mut assets,
            &mut keys,
            &mut built,
        );
        self.assets = assets;
        self.keys = keys;
        self.built = self.built.saturating_add(built);
        &self.assets
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare_node(
    node: &LayerNode,
    doc: &DocModel,
    old_assets: &BTreeMap<NodeId, Arc<TileGrid>>,
    old_keys: &BTreeMap<NodeId, PreparedKey>,
    assets: &mut BTreeMap<NodeId, Arc<TileGrid>>,
    keys: &mut BTreeMap<NodeId, PreparedKey>,
    built: &mut u64,
) {
    let active_effects = has_active_effects(&node.effects);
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
                let key = PreparedKey {
                    kind: PreparedKind::Vector {
                        data: data.clone(),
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
                    let grid = rasterize_vector_grid(data, width, height);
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
                    let path_ref = path_vector.as_ref().map(|vector| &vector.path);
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
        prepare_node(child, doc, old_assets, old_keys, assets, keys, built);
    }
}

/// Rastérise un calque vectoriel sur les tuiles touchant ses bornes élargies.
fn rasterize_vector_grid(data: &VectorData, width: u32, height: u32) -> TileGrid {
    let mut grid = TileGrid::new(width, height);
    if width == 0 || height == 0 {
        return grid;
    }
    let bounds = prepared_vector_bounds(data).clip(width, height);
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

fn prepared_vector_bounds(data: &VectorData) -> Rect {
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
    for subpath in &data.path.subpaths {
        for node in &subpath.nodes {
            include(node.point.x, node.point.y);
            if let Some(handle) = node.in_handle {
                include(node.point.x + handle.x, node.point.y + handle.y);
            }
            if let Some(handle) = node.out_handle {
                include(node.point.x + handle.x, node.point.y + handle.y);
            }
        }
    }
    if !min_x.is_finite() {
        return Rect::empty();
    }
    let mut padding = 1.0f32;
    if let Some(stroke) = &data.stroke {
        if stroke.width.is_finite() && stroke.width > 0.0 && stroke.color.a > 0 {
            padding = padding.max(stroke.width * 0.5 + 1.0);
        }
    }
    let x = (min_x - padding).floor() as i32;
    let y = (min_y - padding).floor() as i32;
    let right = (max_x + padding).ceil() as i32;
    let bottom = (max_y + padding).ceil() as i32;
    Rect::new(x, y, (right - x).max(0), (bottom - y).max(0))
}
