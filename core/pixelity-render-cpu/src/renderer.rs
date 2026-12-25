//! Implémentation du port [`Renderer`] : composition parallèle par tuile,
//! cache LRU et rendu de viewport.
//!
//! Le rendu est **déterministe** : chaque tuile est composée indépendamment par
//! le compositeur pur de `pixelity_core::render`, le parallélisme ne change que
//! l'ordre de calcul, jamais les valeurs. Aucune accumulation flottante n'est
//! partagée entre tuiles : les résultats sont collectés dans l'ordre des
//! identifiants de tuile avant d'entrer dans le cache.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use pixelity_app::ports::{Frame, PortResult, RenderRequest, Renderer};
use pixelity_core::effects::{
    apply_effect_stack, apply_effect_tile, effect_halo, has_active_effects, is_known_effect,
};
use pixelity_core::render::{compose_tile_with_effect_source_and_source_space, EffectTileSource};
use pixelity_core::{
    Affine, ControlStore, ControlValue, DirtyRegion, DocModel, EffectInstance, LayerNode,
    LayerStyle, NodeId, NodeKind, Rect, TextData, Tile, TileGrid, TileId, VectorData, Viewport,
    TILE_SIZE,
};
use rayon::prelude::*;

use crate::cache::{TileCache, DEFAULT_CACHE_BUDGET};
use crate::text::{rasterize_text_grid, FontRegistry};
use crate::{
    fill_layer_vector, prepare_styled_grid, rasterize_vector_asset,
    rasterize_vector_grid_transformed, vector_asset_mapping, VectorAssetMapping, VectorMaskAssets,
};

/// Compteurs de diagnostic du renderer.
///
/// Les champs historiques (`tiles_composed`, `tiles_cached`, `tiles_empty`,
/// `cache_bytes`) gardent leur sens ; les champs suivants précisent le coût de
/// la frame sans changer la sémantique du rendu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderStats {
    /// Tuiles composées (non vides) lors du dernier rendu.
    pub tiles_composed: u64,
    /// Tuiles réutilisées sans recomposition (cache LRU ou tuile vide
    /// mémorisée).
    pub tiles_cached: u64,
    /// Tuiles composées lors du dernier rendu qui se sont révélées
    /// transparentes.
    pub tiles_empty: u64,
    /// Octets occupés par le cache après le rendu.
    pub cache_bytes: usize,
    /// Tuiles nécessaires à la frame (composées, en cache ou vides mémorisées).
    pub tiles_requested: u64,
    /// Tuiles transparentes mémorisées réutilisées lors de la frame.
    pub tiles_empty_cached: u64,
    /// Nombre de tuiles composées actuellement dans le cache.
    pub cache_tiles: usize,
}

/// Signature des données source d'un asset (M7 + effets M8) pour ne pas le
/// reconstruire quand un autre calque change.
#[derive(Clone, Debug)]
struct AssetKey {
    kind: AssetKind,
    /// Opacité de remplissage PSD intégrée au contenu de base préparé ;
    /// sa modification invalide l'asset.
    fill_opacity: f32,
    /// Pile d'effets (ordre et activation compris) appliquée au contenu.
    effects: Vec<EffectInstance>,
    /// Dérogations de contrôles pertinentes pour les seules instances de ce
    /// calque (`effect:<id>/…`), afin qu'un contrôle d'outil ou de réglage
    /// n'invalide pas les assets.
    effect_controls: ControlStore,
}

#[derive(Clone, Debug)]
enum AssetKind {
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

impl PartialEq for AssetKey {
    fn eq(&self, other: &Self) -> bool {
        if self.fill_opacity.to_bits() != other.fill_opacity.to_bits()
            || self.effects != other.effects
            || self.effect_controls != other.effect_controls
        {
            return false;
        }
        match (&self.kind, &other.kind) {
            (
                AssetKind::Vector {
                    data,
                    styles,
                    mapping,
                },
                AssetKind::Vector {
                    data: other_data,
                    styles: other_styles,
                    mapping: other_mapping,
                },
            ) => data == other_data && styles == other_styles && mapping == other_mapping,
            (
                AssetKind::Text { text, styles, path },
                AssetKind::Text {
                    text: other_text,
                    styles: other_styles,
                    path: other_path,
                },
            ) => text == other_text && styles == other_styles && path == other_path,
            (
                AssetKind::Raster { base, styles },
                AssetKind::Raster {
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

/// Extrait les dérogations de contrôles des instances d'effets d'un calque.
fn effect_controls_for(effects: &[EffectInstance], controls: &ControlStore) -> ControlStore {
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

/// Applique la pile d'effets à une grille de contenu déjà stylée.
fn with_effects(
    grid: Arc<TileGrid>,
    node: &LayerNode,
    doc: &DocModel,
    active: bool,
) -> Arc<TileGrid> {
    if active {
        Arc::new(apply_effect_stack(
            &node.effects,
            &doc.effect_controls,
            &grid,
            doc.source_width,
            doc.source_height,
        ))
    } else {
        grid
    }
}

/// Cache par tuile des effets d'un calque évalués à la demande avec halo.
///
/// Un seul effet actif à halo fini est pris en charge par tuile ; les piles
/// multiples ou les remappages globaux (`effect_halo == None`) conservent la
/// prépass plein calque mise en cache dans `assets`.
struct EffectLayer {
    effect_id: String,
    owner: String,
    controls: ControlStore,
    width: u32,
    height: u32,
    tiles: Mutex<HashMap<TileId, Option<Arc<Tile>>>>,
}

impl EffectLayer {
    fn tile(&self, base: &TileGrid, id: TileId) -> Option<Arc<Tile>> {
        if let Ok(cache) = self.tiles.lock() {
            if let Some(cached) = cache.get(&id) {
                return cached.clone();
            }
        }
        let result = apply_effect_tile(
            &self.effect_id,
            &self.controls,
            &self.owner,
            base,
            self.width,
            self.height,
            id.x,
            id.y,
            TILE_SIZE,
        )
        .ok();
        let tile = result.and_then(|grid| grid.tile(TileId::new(0, 0)).cloned());
        if let Ok(mut cache) = self.tiles.lock() {
            cache.insert(id, tile.clone());
        }
        tile
    }
}

/// Sélectionne l'effet unique évaluable par tuile avec halo, s'il existe.
fn tiled_effect(
    effects: &[EffectInstance],
    controls: &ControlStore,
    width: u32,
    height: u32,
) -> Option<(String, String)> {
    let mut active = effects
        .iter()
        .filter(|effect| effect.enabled && is_known_effect(&effect.effect_id));
    let effect = active.next()?;
    if active.next().is_some() {
        return None;
    }
    let owner = effect.owner_id();
    match effect_halo(&effect.effect_id, controls, &owner, width, height) {
        Ok(Some(_)) => Some((effect.effect_id.clone(), owner)),
        _ => None,
    }
}

/// Construit le cache d'effets par tuile d'un calque.
fn make_effect_layer(
    node: &LayerNode,
    controls: &ControlStore,
    width: u32,
    height: u32,
) -> Option<Arc<EffectLayer>> {
    let (effect_id, owner) = tiled_effect(&node.effects, controls, width, height)?;
    Some(Arc::new(EffectLayer {
        effect_id,
        owner,
        controls: controls.clone(),
        width,
        height,
        tiles: Mutex::new(HashMap::new()),
    }))
}

/// Adaptateur exposant les caches d'effets par tuile au compositeur.
struct EffectTileProvider<'a> {
    layers: &'a BTreeMap<NodeId, Arc<EffectLayer>>,
    masks: &'a BTreeMap<NodeId, Arc<TileGrid>>,
    fill_attenuated: &'a BTreeSet<NodeId>,
}

impl EffectTileSource for EffectTileProvider<'_> {
    fn has_effects(&self, node_id: &NodeId) -> bool {
        self.layers.contains_key(node_id)
    }

    fn effect_tile(&self, node_id: &NodeId, base: &TileGrid, tile: TileId) -> Option<Arc<Tile>> {
        self.layers
            .get(node_id)
            .and_then(|layer| layer.tile(base, tile))
    }

    fn masks(&self) -> Option<&BTreeMap<NodeId, Arc<TileGrid>>> {
        Some(self.masks)
    }

    fn fill_opacity_applied(&self, node_id: &NodeId) -> bool {
        self.fill_attenuated.contains(node_id)
    }
}

/// Dernière frame échantillonnée, conservée pour les mises à jour partielles
/// pendant un geste (même viewport, seules les zones sales sont rééchantillonnées).
#[derive(Clone, Debug)]
struct LastFrame {
    viewport: Viewport,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

/// Rendu CPU de référence avec cache de tuiles.
pub struct CpuRenderer {
    cache: TileCache,
    dirty: DirtyRegion,
    stats: RenderStats,
    /// Contenus préparés (vecteurs, texte, calques stylés) pour les calques
    /// dont les données source n'ont pas changé.
    assets: BTreeMap<NodeId, Arc<TileGrid>>,
    /// Calques dont l'asset vectoriel est déjà rastérisé dans le repère source.
    source_space: BTreeSet<NodeId>,
    /// Masques vectoriels effectifs (rastérisés, combinés au bitmap éventuel).
    vector_masks: VectorMaskAssets,
    /// Nœuds dont l'asset préparé a déjà intégré `fill_opacity` (contenu de
    /// base atténué avant styles/effets).
    fill_attenuated: BTreeSet<NodeId>,
    asset_keys: BTreeMap<NodeId, AssetKey>,
    /// Caches par tuile des effets évalués paresseusement avec halo.
    effect_layers: BTreeMap<NodeId, Arc<EffectLayer>>,
    last_frame: Option<LastFrame>,
}

impl Default for CpuRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuRenderer {
    /// Renderer avec le budget de cache par défaut (256 Mio, ~1 024 tuiles).
    pub fn new() -> Self {
        Self::with_budget(DEFAULT_CACHE_BUDGET)
    }

    /// Renderer avec un budget de cache explicite.
    pub fn with_budget(budget: usize) -> Self {
        Self {
            cache: TileCache::new(budget),
            dirty: DirtyRegion::new(),
            stats: RenderStats::default(),
            assets: BTreeMap::new(),
            source_space: BTreeSet::new(),
            vector_masks: VectorMaskAssets::default(),
            fill_attenuated: BTreeSet::new(),
            asset_keys: BTreeMap::new(),
            effect_layers: BTreeMap::new(),
            last_frame: None,
        }
    }

    /// Compteurs du dernier rendu.
    pub fn stats(&self) -> RenderStats {
        self.stats
    }

    /// Cache sous-jacent (diagnostic, tests).
    pub fn cache(&self) -> &TileCache {
        &self.cache
    }

    /// Zones sales accumulées.
    pub fn dirty(&self) -> &[Rect] {
        self.dirty.rects()
    }

    /// Marque un rectangle du document comme modifié et invalide les tuiles
    /// composées qu'il touche.
    pub fn mark_dirty(&mut self, rect: Rect) {
        self.dirty.add(rect);
        self.cache.invalidate_rect(rect);
    }

    /// Vide le cache (changement de document) et fixe la révision.
    pub fn reset(&mut self, revision: u64) {
        self.cache.reset(revision);
        self.dirty.clear();
        self.stats = RenderStats::default();
        self.assets.clear();
        self.source_space.clear();
        self.vector_masks.clear();
        self.fill_attenuated.clear();
        self.asset_keys.clear();
        self.effect_layers.clear();
        self.last_frame = None;
    }

    /// Prépare les contenus M7 (vecteurs, texte, calques stylés) en ne
    /// reconstruisant que les calques dont la source a changé.
    ///
    /// Auparavant le cache était indexé sur `doc.revision`, qui change à chaque
    /// dab de pinceau : tous les calques vectoriels/texte/stylés étaient
    /// re-rasterisés à chaque frame. Ici la clé est propre au calque (données
    /// vectorielles/texte/styles ou pointeur de grille raster stylée).
    fn prepare_assets(&mut self, doc: &DocModel) {
        if doc.source_width == 0 || doc.source_height == 0 {
            self.assets.clear();
            self.source_space.clear();
            self.vector_masks.clear();
            self.fill_attenuated.clear();
            self.asset_keys.clear();
            self.effect_layers.clear();
            return;
        }
        self.vector_masks
            .prepare(&doc.root, doc.source_width, doc.source_height);
        let old_assets = std::mem::take(&mut self.assets);
        let old_source_space = std::mem::take(&mut self.source_space);
        let old_keys = std::mem::take(&mut self.asset_keys);
        let old_effect_layers = std::mem::take(&mut self.effect_layers);
        self.fill_attenuated.clear();
        collect_assets(
            &doc.root,
            doc,
            Affine::IDENTITY,
            &old_assets,
            &old_source_space,
            &old_keys,
            &old_effect_layers,
            &mut self.assets,
            &mut self.source_space,
            &mut self.asset_keys,
            &mut self.effect_layers,
            &mut self.fill_attenuated,
        );
    }

    /// Classe les tuiles nécessaires en « en cache », « vide mémorisée » et
    /// « à composer ».
    fn missing_tiles(&self, doc: &DocModel, rects: &[Rect]) -> MissingTiles {
        let mut missing = Vec::new();
        let mut cached = 0u64;
        let mut empty_cached = 0u64;
        for id in tile_ids(rects, doc.canvas_rect()) {
            if self.cache.is_known_empty(doc.revision, id) {
                empty_cached += 1;
            } else if self.cache.peek(doc.revision, id).is_some() {
                cached += 1;
            } else {
                missing.push(id);
            }
        }
        MissingTiles {
            missing,
            cached,
            empty_cached,
        }
    }

    /// Compose les tuiles manquantes en parallèle puis les range dans le cache
    /// dans l'ordre déterministe des identifiants.
    fn compose_missing(&mut self, doc: &DocModel, ids: Vec<TileId>) {
        self.stats.tiles_composed = 0;
        self.stats.tiles_empty = 0;
        if ids.is_empty() {
            return;
        }
        let composed: Vec<(TileId, Option<Tile>)> = {
            let assets = &self.assets;
            let source_space = &self.source_space;
            let effects = EffectTileProvider {
                layers: &self.effect_layers,
                masks: self.vector_masks.masks(),
                fill_attenuated: &self.fill_attenuated,
            };
            ids.into_par_iter()
                .map(|id| {
                    (
                        id,
                        compose_tile_with_effect_source_and_source_space(
                            doc,
                            id,
                            assets,
                            source_space,
                            &effects,
                        )
                        .filter(|tile| !tile.is_empty()),
                    )
                })
                .collect()
        };
        let mut created = 0u64;
        let mut empty = 0u64;
        for (id, tile) in composed {
            match tile {
                Some(tile) => {
                    self.cache.insert(doc.revision, id, tile);
                    created += 1;
                }
                None => {
                    // Une tuile transparente n'alloue pas 256 Kio : seul son
                    // identifiant est mémorisé pour les frames suivantes.
                    self.cache.mark_empty(doc.revision, id);
                    empty += 1;
                }
            }
        }
        self.stats.tiles_composed = created;
        self.stats.tiles_empty = empty;
    }

    /// Calcule les rectangles sales en coordonnées écran, bornés à la sortie.
    fn screen_dirty_rects(
        &self,
        request: &RenderRequest,
        out_width: u32,
        out_height: u32,
    ) -> Vec<Rect> {
        let output = Rect::from_size(out_width, out_height);
        if request.dirty.is_empty() {
            return vec![output];
        }
        let mut region = DirtyRegion::new();
        for rect in &request.dirty {
            region.add(doc_rect_to_screen(request, *rect));
        }
        region
            .take()
            .into_iter()
            .filter_map(|rect| {
                let clipped = rect.intersection(&output);
                (!clipped.is_empty()).then_some(clipped)
            })
            .collect()
    }

    /// Rééchantillonne les tuiles composées dans [pixels] (aucune composition).
    ///
    /// Seuls les segments de [dirty_screen] (coordonnées écran) sont écrits ;
    /// le reste de [pixels] est conservé. Un segment plein cadre sert au rendu
    /// complet, ce qui évite deux chemins d'échantillonnage divergents.
    ///
    /// Le cache n'est lu qu'en lecture (`peek`) pendant l'échantillonnage :
    /// l'âge LRU est mis à jour une seule fois par tuile visible, pas par
    /// pixel. Les lignes de sortie sont réparties sur le pool `rayon`.
    fn sample_pixels(
        &mut self,
        doc: &DocModel,
        request: &RenderRequest,
        visible: Rect,
        pixels: &mut [u8],
        dirty_screen: &[Rect],
    ) {
        let (out_width, out_height) = request.viewport.output_size();
        let row_bytes = out_width as usize * 4;
        if pixels.len() != row_bytes * out_height as usize {
            return;
        }
        for id in tile_ids(&[visible], doc.canvas_rect()) {
            let _ = self.cache.get(doc.revision, id);
        }
        let output = Rect::from_size(out_width, out_height);
        let segments: Vec<Rect> = dirty_screen
            .iter()
            .filter_map(|rect| {
                let clipped = rect.intersection(&output);
                (!clipped.is_empty()).then_some(clipped)
            })
            .collect();
        if segments.is_empty() {
            return;
        }
        let sampler = RowSampler {
            cache: &self.cache,
            revision: doc.revision,
            origin_x: request.viewport.x,
            origin_y: request.viewport.y,
            step_x: request.viewport.step_x(),
            step_y: request.viewport.step_y(),
            doc_width: doc.width as f64,
            doc_height: doc.height as f64,
            out_width: out_width as usize,
        };
        pixels
            .par_chunks_mut(row_bytes)
            .enumerate()
            .for_each(|(y, row)| sampler.sample_row(y, row, &segments));
    }

    /// Échantillonne toute la frame (rendu complet sans frame précédente
    /// réutilisable) et renvoie le tampon avec sa zone sale plein cadre.
    fn sample(
        &mut self,
        doc: &DocModel,
        request: &RenderRequest,
        visible: Rect,
    ) -> (Vec<u8>, Vec<Rect>) {
        let (out_width, out_height) = request.viewport.output_size();
        let mut pixels = vec![0u8; out_width as usize * out_height as usize * 4];
        let dirty_screen = vec![Rect::from_size(out_width, out_height)];
        self.sample_pixels(doc, request, visible, &mut pixels, &dirty_screen);
        (pixels, dirty_screen)
    }
}

/// Échantillonne des lignes de sortie depuis les tuiles composées.
struct RowSampler<'a> {
    cache: &'a TileCache,
    revision: u64,
    origin_x: f64,
    origin_y: f64,
    step_x: f64,
    step_y: f64,
    doc_width: f64,
    doc_height: f64,
    out_width: usize,
}

impl RowSampler<'_> {
    fn sample_row(&self, y: usize, row: &mut [u8], segments: &[Rect]) {
        let y_i32 = y as i32;
        let doc_y = self.origin_y + (y as f64 + 0.5) * self.step_y;
        let inside_y = doc_y >= 0.0 && doc_y < self.doc_height;
        let pixel_y = if inside_y { doc_y as u32 } else { 0 };
        let tile_y = pixel_y / TILE_SIZE;
        let local_y = pixel_y % TILE_SIZE;
        for rect in segments {
            if y_i32 < rect.y || y_i32 >= rect.bottom() {
                continue;
            }
            let x0 = rect.x.max(0) as usize;
            let x1 = (rect.right().max(0) as usize).min(self.out_width);
            if x0 >= x1 {
                continue;
            }
            if !inside_y {
                row[x0 * 4..x1 * 4].fill(0);
                continue;
            }
            // Une même tuile couvre plusieurs pixels consécutifs d'une ligne :
            // on ne refait la lecture du cache qu'au changement de tuile.
            let mut current: Option<(TileId, &Tile)> = None;
            for x in x0..x1 {
                let slot = &mut row[x * 4..x * 4 + 4];
                let doc_x = self.origin_x + (x as f64 + 0.5) * self.step_x;
                if doc_x < 0.0 || doc_x >= self.doc_width {
                    slot.fill(0);
                    continue;
                }
                let pixel_x = doc_x as u32;
                let id = TileId::new(pixel_x / TILE_SIZE, tile_y);
                if current.map(|(current_id, _)| current_id) != Some(id) {
                    current = self.cache.peek(self.revision, id).map(|tile| (id, tile));
                }
                let Some((_, tile)) = current else {
                    slot.fill(0);
                    continue;
                };
                let color = tile.get(pixel_x % TILE_SIZE, local_y);
                slot.copy_from_slice(&[color.r, color.g, color.b, color.a]);
            }
        }
    }
}

impl Renderer for CpuRenderer {
    fn render_viewport(&mut self, doc: &DocModel, request: &RenderRequest) -> PortResult<Frame> {
        let (out_width, out_height) = request.viewport.output_size();
        let previous_revision = self.cache.revision();
        let revision_changed =
            previous_revision.is_some() && previous_revision != Some(doc.revision);
        if revision_changed && request.dirty.is_empty() {
            // Changement de révision sans dirty-rect : par prudence, aucune
            // tuile de l'ancienne révision n'est réutilisée.
            self.cache.reset(doc.revision);
        } else {
            // Sinon les tuiles hors zones sales restent valides : un trait de
            // pinceau ou un changement local ne recompose que les tuiles
            // touchées, même si la révision a changé.
            self.cache.sync_revision(doc.revision);
        }
        self.cache.reset_stats();
        self.stats = RenderStats {
            cache_bytes: self.cache.used(),
            cache_tiles: self.cache.len(),
            ..RenderStats::default()
        };

        let visible = request.viewport.doc_rect().clip(doc.width, doc.height);
        if visible.is_empty() {
            self.dirty.clear();
            return Ok(Frame {
                width: out_width,
                height: out_height,
                pixels: vec![0; out_width as usize * out_height as usize * 4],
                revision: doc.revision,
                dirty: vec![Rect::from_size(out_width, out_height)],
                premultiplied: false,
            });
        }

        // Invalide les tuiles touchées par les zones sales, puis compose la
        // zone visible *et* les zones sales qui la recouvrent. Une zone sale
        // hors champ est invalidée sans être recomposée immédiatement.
        let mut regions = Vec::with_capacity(1 + request.dirty.len());
        regions.push(visible);
        for rect in &request.dirty {
            self.cache.invalidate_rect(*rect);
            let clipped = rect.clip(doc.width, doc.height).intersection(&visible);
            if !clipped.is_empty() {
                regions.push(clipped);
            }
        }

        let missing = self.missing_tiles(doc, &regions);
        self.stats.tiles_requested =
            missing.missing.len() as u64 + missing.cached + missing.empty_cached;
        self.stats.tiles_cached = missing.cached + missing.empty_cached;
        self.stats.tiles_empty_cached = missing.empty_cached;
        self.prepare_assets(doc);
        self.compose_missing(doc, missing.missing);

        let dirty_screen = self.screen_dirty_rects(request, out_width, out_height);
        let can_incremental = !request.dirty.is_empty()
            && self.last_frame.as_ref().is_some_and(|frame| {
                frame.viewport == request.viewport
                    && frame.width == out_width
                    && frame.height == out_height
                    && frame.pixels.len() == out_width as usize * out_height as usize * 4
            });
        let (pixels, dirty) = if can_incremental {
            let mut pixels = self
                .last_frame
                .take()
                .map(|frame| frame.pixels)
                .unwrap_or_else(|| vec![0; out_width as usize * out_height as usize * 4]);
            self.sample_pixels(doc, request, visible, &mut pixels, &dirty_screen);
            (pixels, dirty_screen)
        } else {
            self.sample(doc, request, visible)
        };
        self.stats.cache_bytes = self.cache.used();
        self.stats.cache_tiles = self.cache.len();
        self.last_frame = Some(LastFrame {
            viewport: request.viewport,
            width: out_width,
            height: out_height,
            pixels: pixels.clone(),
        });
        self.dirty.clear();
        Ok(Frame {
            width: out_width,
            height: out_height,
            pixels,
            revision: doc.revision,
            dirty,
            premultiplied: false,
        })
    }

    fn render_document(&mut self, doc: &DocModel) -> PortResult<Frame> {
        let width = doc.width;
        let height = doc.height;
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        self.stats = RenderStats {
            cache_bytes: self.cache.used(),
            cache_tiles: self.cache.len(),
            ..RenderStats::default()
        };
        if width == 0 || height == 0 {
            return Ok(Frame {
                width,
                height,
                pixels,
                revision: doc.revision,
                dirty: Vec::new(),
                premultiplied: false,
            });
        }

        let row_bytes = width as usize * 4;
        let columns = width.div_ceil(TILE_SIZE);
        let rows = height.div_ceil(TILE_SIZE);
        let composed = AtomicU64::new(0);
        let empty = AtomicU64::new(0);
        self.prepare_assets(doc);
        // Une bande de tuiles complète par tâche : chaque tuile est composée
        // exactement une fois et écrite dans une tranche disjointe de la frame.
        let chunk_rows = TILE_SIZE as usize * row_bytes;
        {
            let assets = &self.assets;
            let source_space = &self.source_space;
            let effects = EffectTileProvider {
                layers: &self.effect_layers,
                masks: self.vector_masks.masks(),
                fill_attenuated: &self.fill_attenuated,
            };
            pixels
                .par_chunks_mut(chunk_rows)
                .enumerate()
                .for_each(|(row, block)| {
                    let tile_y = row as u32;
                    let y0 = tile_y * TILE_SIZE;
                    if y0 >= height {
                        return;
                    }
                    let usable_height = (height - y0).min(TILE_SIZE);
                    for column in 0..columns {
                        let id = TileId::new(column, tile_y);
                        let Some(tile) = compose_tile_with_effect_source_and_source_space(
                            doc,
                            id,
                            assets,
                            source_space,
                            &effects,
                        ) else {
                            empty.fetch_add(1, Ordering::Relaxed);
                            continue;
                        };
                        if tile.is_empty() {
                            empty.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                        composed.fetch_add(1, Ordering::Relaxed);
                        let x0 = column * TILE_SIZE;
                        let usable_width = (width - x0).min(TILE_SIZE);
                        let length = usable_width as usize * 4;
                        for local_y in 0..usable_height {
                            let destination = local_y as usize * row_bytes + x0 as usize * 4;
                            let source = (local_y * TILE_SIZE) as usize * 4;
                            block[destination..destination + length]
                                .copy_from_slice(&tile.as_bytes()[source..source + length]);
                        }
                    }
                });
        }

        self.stats.tiles_composed = composed.load(Ordering::Relaxed);
        self.stats.tiles_empty = empty.load(Ordering::Relaxed);
        self.stats.tiles_requested = u64::from(rows) * u64::from(columns);
        self.stats.cache_bytes = self.cache.used();
        self.stats.cache_tiles = self.cache.len();

        Ok(Frame {
            width,
            height,
            pixels,
            revision: doc.revision,
            dirty: vec![Rect::from_size(width, height)],
            premultiplied: false,
        })
    }
}

/// Réutilise l'asset et le cache d'effets par tuile d'un calque si sa clé n'a
/// pas changé.
#[allow(clippy::too_many_arguments)]
fn reuse_asset(
    node: &LayerNode,
    key: &AssetKey,
    old_assets: &BTreeMap<NodeId, Arc<TileGrid>>,
    old_source_space: &BTreeSet<NodeId>,
    old_keys: &BTreeMap<NodeId, AssetKey>,
    old_effect_layers: &BTreeMap<NodeId, Arc<EffectLayer>>,
    assets: &mut BTreeMap<NodeId, Arc<TileGrid>>,
    source_space: &mut BTreeSet<NodeId>,
    keys: &mut BTreeMap<NodeId, AssetKey>,
    effect_layers: &mut BTreeMap<NodeId, Arc<EffectLayer>>,
    fill_attenuated: &mut BTreeSet<NodeId>,
) -> bool {
    if old_keys.get(&node.id) == Some(key) {
        if let Some(existing) = old_assets.get(&node.id) {
            assets.insert(node.id.clone(), Arc::clone(existing));
            fill_attenuated.insert(node.id.clone());
            if old_source_space.contains(&node.id) {
                source_space.insert(node.id.clone());
            }
            keys.insert(node.id.clone(), key.clone());
            if let Some(layer) = old_effect_layers.get(&node.id) {
                effect_layers.insert(node.id.clone(), Arc::clone(layer));
            }
            return true;
        }
    }
    false
}

/// Range une grille stylée : grille de base + cache d'effets par tuile pour
/// un effet unique à halo, ou grille finale prétraitée en plein calque sinon.
#[allow(clippy::too_many_arguments)]
fn store_styled(
    node: &LayerNode,
    doc: &DocModel,
    active_effects: bool,
    tiled: bool,
    effect_controls: &ControlStore,
    styled: Arc<TileGrid>,
    assets: &mut BTreeMap<NodeId, Arc<TileGrid>>,
    effect_layers: &mut BTreeMap<NodeId, Arc<EffectLayer>>,
    fill_attenuated: &mut BTreeSet<NodeId>,
) {
    if tiled {
        assets.insert(node.id.clone(), styled);
        fill_attenuated.insert(node.id.clone());
        if let Some(layer) =
            make_effect_layer(node, effect_controls, doc.source_width, doc.source_height)
        {
            effect_layers.insert(node.id.clone(), layer);
        }
    } else {
        let styled = with_effects(styled, node, doc, active_effects);
        if !styled.is_empty() {
            assets.insert(node.id.clone(), styled);
            fill_attenuated.insert(node.id.clone());
        }
    }
}

/// Parcourt l'arbre et prépare les assets des calques M7/M8 (vecteurs, texte,
/// styles et effets non destructifs) en réutilisant ceux dont la source, la
/// pile d'effets et les contrôles d'effets n'ont pas changé.
///
/// Pour un effet unique à halo fini, l'asset stocké est la grille **de base**
/// (stylée, sans effet) et les effets sont évalués paresseusement par tuile
/// dans `effect_layers` ; les autres piles d'effets restent prétraitées en
/// plein calque et mises en cache dans `assets`.
#[allow(clippy::too_many_arguments)]
fn collect_assets(
    node: &LayerNode,
    doc: &DocModel,
    parent_transform: Affine,
    old_assets: &BTreeMap<NodeId, Arc<TileGrid>>,
    old_source_space: &BTreeSet<NodeId>,
    old_keys: &BTreeMap<NodeId, AssetKey>,
    old_effect_layers: &BTreeMap<NodeId, Arc<EffectLayer>>,
    assets: &mut BTreeMap<NodeId, Arc<TileGrid>>,
    source_space: &mut BTreeSet<NodeId>,
    keys: &mut BTreeMap<NodeId, AssetKey>,
    effect_layers: &mut BTreeMap<NodeId, Arc<EffectLayer>>,
    fill_attenuated: &mut BTreeSet<NodeId>,
) {
    let active_effects = has_active_effects(&node.effects);
    let world_transform = parent_transform * node.transform;
    let effect_controls = effect_controls_for(&node.effects, &doc.effect_controls);
    let effects_signature = node.effects.clone();
    let fill_opacity = if node.fill_opacity.is_finite() {
        node.fill_opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let tiled = active_effects
        && tiled_effect(
            &node.effects,
            &effect_controls,
            doc.source_width,
            doc.source_height,
        )
        .is_some();
    match node.kind {
        NodeKind::Vector => {
            if let Some(data) = &node.vector {
                let mapping = vector_asset_mapping(
                    data,
                    node.mask.is_some() || node.vector_mask_applies(),
                    world_transform,
                );
                let key = AssetKey {
                    kind: AssetKind::Vector {
                        data: data.clone(),
                        styles: node.styles.clone(),
                        mapping,
                    },
                    fill_opacity,
                    effects: effects_signature,
                    effect_controls: effect_controls.clone(),
                };
                if !reuse_asset(
                    node,
                    &key,
                    old_assets,
                    old_source_space,
                    old_keys,
                    old_effect_layers,
                    assets,
                    source_space,
                    keys,
                    effect_layers,
                    fill_attenuated,
                ) {
                    let grid = match mapping {
                        VectorAssetMapping::Local => rasterize_vector_asset(
                            data,
                            doc.source_width,
                            doc.source_height,
                            !active_effects,
                        ),
                        VectorAssetMapping::Baked(_) => rasterize_vector_grid_transformed(
                            data,
                            world_transform,
                            doc.source_width,
                            doc.source_height,
                        ),
                    };
                    let styled = prepare_styled_grid(
                        &grid,
                        node.styles.as_ref(),
                        doc.source_width,
                        doc.source_height,
                        fill_opacity,
                    );
                    if matches!(mapping, VectorAssetMapping::Baked(_)) {
                        source_space.insert(node.id.clone());
                    }
                    store_styled(
                        node,
                        doc,
                        active_effects,
                        tiled,
                        &effect_controls,
                        styled,
                        assets,
                        effect_layers,
                        fill_attenuated,
                    );
                    keys.insert(node.id.clone(), key);
                }
            }
        }
        NodeKind::Fill => {
            if let Some(data) = fill_layer_vector(node, doc.source_width, doc.source_height) {
                let data = &data;
                let mapping = vector_asset_mapping(data, node.mask.is_some(), world_transform);
                let key = AssetKey {
                    kind: AssetKind::Vector {
                        data: data.clone(),
                        styles: node.styles.clone(),
                        mapping,
                    },
                    fill_opacity,
                    effects: effects_signature,
                    effect_controls: effect_controls.clone(),
                };
                if !reuse_asset(
                    node,
                    &key,
                    old_assets,
                    old_source_space,
                    old_keys,
                    old_effect_layers,
                    assets,
                    source_space,
                    keys,
                    effect_layers,
                    fill_attenuated,
                ) {
                    let grid = match mapping {
                        VectorAssetMapping::Local => rasterize_vector_asset(
                            data,
                            doc.source_width,
                            doc.source_height,
                            !active_effects,
                        ),
                        VectorAssetMapping::Baked(_) => rasterize_vector_grid_transformed(
                            data,
                            world_transform,
                            doc.source_width,
                            doc.source_height,
                        ),
                    };
                    let styled = prepare_styled_grid(
                        &grid,
                        node.styles.as_ref(),
                        doc.source_width,
                        doc.source_height,
                        fill_opacity,
                    );
                    if matches!(mapping, VectorAssetMapping::Baked(_)) {
                        source_space.insert(node.id.clone());
                    }
                    store_styled(
                        node,
                        doc,
                        active_effects,
                        tiled,
                        &effect_controls,
                        styled,
                        assets,
                        effect_layers,
                        fill_attenuated,
                    );
                    keys.insert(node.id.clone(), key);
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
                let resolved_path = path_vector.as_ref().map(VectorData::resolved_path);
                let path_ref = resolved_path.as_ref();
                let key = AssetKey {
                    kind: AssetKind::Text {
                        text: text.clone(),
                        styles: node.styles.clone(),
                        path: path_vector.clone(),
                    },
                    fill_opacity,
                    effects: effects_signature,
                    effect_controls: effect_controls.clone(),
                };
                if !reuse_asset(
                    node,
                    &key,
                    old_assets,
                    old_source_space,
                    old_keys,
                    old_effect_layers,
                    assets,
                    source_space,
                    keys,
                    effect_layers,
                    fill_attenuated,
                ) {
                    let fonts = FontRegistry::bundled();
                    let grid = rasterize_text_grid(
                        text,
                        path_ref,
                        doc.source_width,
                        doc.source_height,
                        fonts,
                    );
                    let styled = prepare_styled_grid(
                        &grid,
                        node.styles.as_ref(),
                        doc.source_width,
                        doc.source_height,
                        fill_opacity,
                    );
                    store_styled(
                        node,
                        doc,
                        active_effects,
                        tiled,
                        &effect_controls,
                        styled,
                        assets,
                        effect_layers,
                        fill_attenuated,
                    );
                    keys.insert(node.id.clone(), key);
                }
            }
        }
        NodeKind::Raster => {
            let has_style = node.styles.is_some();
            let base = node.content.tiles().cloned();
            // Chemin rapide : ni style ni effet actif ⇒ aucune prépass ni
            // entrée de cache, le compositeur lit directement le contenu raster.
            if has_style || active_effects {
                let base_for_key = node.content.tiles().cloned();
                let key = AssetKey {
                    kind: AssetKind::Raster {
                        base: base_for_key,
                        styles: node.styles.clone(),
                    },
                    fill_opacity,
                    effects: effects_signature,
                    effect_controls: effect_controls.clone(),
                };
                if !reuse_asset(
                    node,
                    &key,
                    old_assets,
                    old_source_space,
                    old_keys,
                    old_effect_layers,
                    assets,
                    source_space,
                    keys,
                    effect_layers,
                    fill_attenuated,
                ) {
                    let base_grid = base.unwrap_or_else(|| {
                        Arc::new(TileGrid::new(doc.source_width, doc.source_height))
                    });
                    let styled = prepare_styled_grid(
                        &base_grid,
                        node.styles.as_ref(),
                        doc.source_width,
                        doc.source_height,
                        fill_opacity,
                    );
                    store_styled(
                        node,
                        doc,
                        active_effects,
                        tiled,
                        &effect_controls,
                        styled,
                        assets,
                        effect_layers,
                        fill_attenuated,
                    );
                    keys.insert(node.id.clone(), key);
                }
            }
        }
        NodeKind::Group | NodeKind::Adjustment => {}
    }
    for child in &node.children {
        collect_assets(
            child,
            doc,
            world_transform,
            old_assets,
            old_source_space,
            old_keys,
            old_effect_layers,
            assets,
            source_space,
            keys,
            effect_layers,
            fill_attenuated,
        );
    }
}

/// Bilan d'un [`CpuRenderer::missing_tiles`].
struct MissingTiles {
    missing: Vec<TileId>,
    cached: u64,
    empty_cached: u64,
}

/// Identifiants des tuiles touchées par des rectangles, bornés au canevas,
/// triés et dédupliqués (ordre déterministe).
fn tile_ids(rects: &[Rect], canvas: Rect) -> Vec<TileId> {
    let mut ids = Vec::new();
    for rect in rects {
        let rect = rect.intersection(&canvas);
        if rect.is_empty() {
            continue;
        }
        let first_x = rect.x.div_euclid(TILE_SIZE as i32).max(0) as u32;
        let first_y = rect.y.div_euclid(TILE_SIZE as i32).max(0) as u32;
        let last_x = (rect.right() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
        let last_y = (rect.bottom() - 1).div_euclid(TILE_SIZE as i32).max(0) as u32;
        for y in first_y..=last_y {
            for x in first_x..=last_x {
                ids.push(TileId::new(x, y));
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn doc_rect_to_screen(request: &RenderRequest, rect: Rect) -> Rect {
    let step_x = request.viewport.step_x();
    let step_y = request.viewport.step_y();
    if step_x <= 0.0 || step_y <= 0.0 {
        return Rect::from_size(
            request.viewport.output_size().0,
            request.viewport.output_size().1,
        );
    }
    let x0 = ((rect.x as f64 - request.viewport.x) / step_x).floor() as i32;
    let y0 = ((rect.y as f64 - request.viewport.y) / step_y).floor() as i32;
    let x1 = ((rect.right() as f64 - request.viewport.x) / step_x).ceil() as i32;
    let y1 = ((rect.bottom() as f64 - request.viewport.y) / step_y).ceil() as i32;
    Rect::new(x0, y0, x1 - x0, y1 - y0).clip(
        request.viewport.output_size().0,
        request.viewport.output_size().1,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelity_core::{
        compose_document, ContentMap, Layer, LayerKind, Rgba8, TileGrid, Viewport, TILE_BYTES,
    };
    use std::sync::Arc;

    fn doc_with(layers: Vec<Layer>, content: &ContentMap, revision: u64) -> DocModel {
        DocModel::from_layers(512, 512, &layers, content, revision)
    }

    fn solid(color: Rgba8) -> Arc<TileGrid> {
        Arc::new(TileGrid::from_fn(512, 512, |_, _| color))
    }

    fn request() -> RenderRequest {
        RenderRequest {
            viewport: Viewport::fit(512, 512, 256, 256),
            dirty: Vec::new(),
        }
    }

    fn full_request(doc: &DocModel) -> RenderRequest {
        RenderRequest {
            viewport: Viewport::fit(doc.width, doc.height, doc.width, doc.height),
            dirty: Vec::new(),
        }
    }

    fn pixel(frame: &Frame, x: u32, y: u32) -> Rgba8 {
        let offset = ((y * frame.width + x) as usize) * 4;
        Rgba8::new(
            frame.pixels[offset],
            frame.pixels[offset + 1],
            frame.pixels[offset + 2],
            frame.pixels[offset + 3],
        )
    }

    /// Document de test varié : plusieurs calques, masque, groupe isolé et
    /// modes de fusion (le tout dépasse une tuile).
    fn rich_doc() -> DocModel {
        let mut content = ContentMap::new();
        content.set_raster(
            "bg",
            Arc::new(TileGrid::from_fn(768, 640, |x, y| {
                Rgba8::rgb((x % 251) as u8, (y % 241) as u8, 90)
            })),
        );
        content.set_raster(
            "top",
            Arc::new(TileGrid::from_fn(768, 640, |x, y| {
                if (x / 32 + y / 32) % 2 == 0 {
                    Rgba8::new(230, 40, 60, 200)
                } else {
                    Rgba8::TRANSPARENT
                }
            })),
        );
        content.set_raster(
            "ga",
            Arc::new(TileGrid::from_fn(768, 640, |_, _| {
                Rgba8::new(0, 180, 90, 180)
            })),
        );
        content.set_raster(
            "gb",
            Arc::new(TileGrid::from_fn(768, 640, |_, y| {
                Rgba8::new(30, 60, 220, (y % 200) as u8)
            })),
        );
        content.set_mask(
            "top",
            Arc::new(TileGrid::from_fn(768, 640, |x, _| {
                if x < 400 {
                    Rgba8::WHITE
                } else {
                    Rgba8::BLACK
                }
            })),
        );

        let mut top = Layer::new("top", "Haut", LayerKind::Raster);
        top.blend = "Produit".to_string();
        top.opacity = 0.8;
        let mut group = Layer::new("g", "Groupe", LayerKind::Group);
        group.opacity = 0.5;
        let mut screen = Layer::new("gb", "B", LayerKind::Raster).with_depth(1);
        screen.blend = "Superposition".to_string();
        let layers = vec![
            top,
            group,
            Layer::new("ga", "A", LayerKind::Raster).with_depth(1),
            screen,
            Layer::new("bg", "Fond", LayerKind::Raster),
        ];
        DocModel::from_layers(768, 640, &layers, &content, 7)
    }

    #[test]
    fn parallele_pixel_identique_au_sequentiel() {
        let doc = rich_doc();
        let reference = compose_document(&doc);
        let mut renderer = CpuRenderer::new();

        // `render_document` est parallèle par bande de tuiles.
        let frame = renderer.render_document(&doc).expect("rendu complet");
        assert_eq!((frame.width, frame.height), (doc.width, doc.height));
        assert_eq!(frame.revision, doc.revision);
        assert_eq!(frame.pixels, reference.pixels);
        assert_eq!(frame.dirty, vec![Rect::from_size(doc.width, doc.height)]);

        // Le viewport 1:1 passe par la composition parallèle par tuile, puis
        // par l'échantillonnage depuis le cache : même résultat.
        let request = full_request(&doc);
        let first = renderer
            .render_viewport(&doc, &request)
            .expect("rendu viewport");
        assert_eq!(first.pixels, reference.pixels);

        // Deuxième frame : uniquement des lectures de cache.
        let second = renderer
            .render_viewport(&doc, &request)
            .expect("rendu viewport");
        assert_eq!(second.pixels, reference.pixels);
        assert_eq!(renderer.stats().tiles_composed, 0);
        assert!(renderer.stats().tiles_cached > 0);
    }

    #[test]
    fn viewport_compose_et_echantillonne() {
        let mut content = pixelity_core::ContentMap::new();
        content.set_raster("l", solid(Rgba8::rgb(10, 20, 30)));
        let doc = doc_with(vec![Layer::new("l", "L", LayerKind::Raster)], &content, 1);
        let mut renderer = CpuRenderer::new();
        let frame = renderer.render_viewport(&doc, &request()).expect("rendu");
        assert_eq!((frame.width, frame.height), (256, 256));
        assert_eq!(frame.pixels.len(), 256 * 256 * 4);
        assert_eq!(&frame.pixels[0..4], &[10, 20, 30, 255]);
        assert!(renderer.stats().tiles_composed > 0);
    }

    #[test]
    fn cache_reutilise_les_tuiles() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(Rgba8::WHITE));
        let doc = doc_with(vec![Layer::new("l", "L", LayerKind::Raster)], &content, 1);
        let mut renderer = CpuRenderer::new();
        renderer.render_viewport(&doc, &request()).expect("rendu");
        assert_eq!(renderer.stats().tiles_composed, 4);

        renderer.render_viewport(&doc, &request()).expect("rendu");
        assert_eq!(renderer.stats().tiles_composed, 0);
        assert!(renderer.stats().tiles_cached > 0);
    }

    #[test]
    fn revision_invalide_le_cache() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(Rgba8::WHITE));
        let layers = vec![Layer::new("l", "L", LayerKind::Raster)];
        let mut renderer = CpuRenderer::new();
        renderer
            .render_viewport(&doc_with(layers.clone(), &content, 1), &request())
            .expect("rendu");
        renderer
            .render_viewport(&doc_with(layers, &content, 2), &request())
            .expect("rendu");
        assert_eq!(renderer.stats().tiles_composed, 4);
    }

    #[test]
    fn revision_avec_zone_sale_conserve_les_tuiles_hors_zone() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(Rgba8::WHITE));
        let layers = vec![Layer::new("l", "L", LayerKind::Raster)];
        let mut renderer = CpuRenderer::new();
        renderer
            .render_viewport(&doc_with(layers.clone(), &content, 1), &request())
            .expect("rendu");
        let dirty = RenderRequest {
            viewport: Viewport::fit(512, 512, 512, 512),
            dirty: vec![Rect::new(0, 0, 256, 256)],
        };
        renderer
            .render_viewport(&doc_with(layers, &content, 2), &dirty)
            .expect("rendu");
        assert_eq!(renderer.stats().tiles_composed, 1);
        assert!(renderer.cache().peek(2, TileId::new(1, 0)).is_some());
        assert!(renderer.cache().peek(2, TileId::new(0, 1)).is_some());
    }

    #[test]
    fn zone_sale_ne_recompose_que_les_tuiles_touchees() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(Rgba8::WHITE));
        let layers = vec![Layer::new("l", "L", LayerKind::Raster)];
        let doc = doc_with(layers, &content, 1);
        let mut renderer = CpuRenderer::new();
        renderer.render_viewport(&doc, &request()).expect("rendu");

        let dirty = RenderRequest {
            viewport: Viewport::fit(512, 512, 512, 512),
            dirty: vec![Rect::new(0, 0, 256, 256)],
        };
        renderer.render_viewport(&doc, &dirty).expect("rendu");
        assert_eq!(renderer.stats().tiles_composed, 1);
        // Les tuiles hors de la zone sale restent en cache.
        assert!(renderer.cache().peek(1, TileId::new(1, 0)).is_some());
        assert!(renderer.cache().peek(1, TileId::new(0, 1)).is_some());
    }

    #[test]
    fn invalidation_ciblee_par_mark_dirty() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(Rgba8::WHITE));
        let doc = doc_with(vec![Layer::new("l", "L", LayerKind::Raster)], &content, 1);
        let mut renderer = CpuRenderer::new();
        renderer.render_viewport(&doc, &request()).expect("rendu");
        assert_eq!(renderer.cache().len(), 4);

        renderer.mark_dirty(Rect::new(300, 10, 10, 10));
        assert_eq!(renderer.dirty(), &[Rect::new(300, 10, 10, 10)]);
        // Seule la tuile (1, 0) est invalidée.
        assert!(renderer.cache().peek(1, TileId::new(1, 0)).is_none());
        assert!(renderer.cache().peek(1, TileId::new(0, 0)).is_some());

        renderer.render_viewport(&doc, &request()).expect("rendu");
        assert_eq!(renderer.stats().tiles_composed, 1);
        assert_eq!(renderer.stats().tiles_cached, 3);
    }

    #[test]
    fn dirty_partiel_sur_cache_froid_reste_complet() {
        let doc = rich_doc();
        let reference = compose_document(&doc);
        let mut renderer = CpuRenderer::new();
        // Une zone sale partielle ne doit pas laisser de trous : la zone
        // visible entière est composée.
        let request = RenderRequest {
            viewport: Viewport::fit(doc.width, doc.height, doc.width, doc.height),
            dirty: vec![Rect::new(0, 0, 64, 64)],
        };
        let frame = renderer.render_viewport(&doc, &request).expect("rendu");
        assert_eq!(frame.pixels, reference.pixels);
    }

    #[test]
    fn budget_de_cache_evince_des_tuiles() {
        let mut content = ContentMap::new();
        content.set_raster("l", solid(Rgba8::WHITE));
        let doc = doc_with(vec![Layer::new("l", "L", LayerKind::Raster)], &content, 1);
        let mut renderer = CpuRenderer::with_budget(TILE_BYTES * 2);
        renderer.render_viewport(&doc, &request()).expect("rendu");
        assert_eq!(renderer.stats().tiles_composed, 4);
        assert_eq!(renderer.cache().len(), 2);
        assert!(renderer.cache().used() <= TILE_BYTES * 2);
        assert!(renderer.stats().cache_bytes <= TILE_BYTES * 2);

        // Les deux tuiles évincées sont recomposées à la frame suivante.
        renderer.render_viewport(&doc, &request()).expect("rendu");
        assert_eq!(renderer.stats().tiles_composed, 2);
        assert_eq!(renderer.stats().tiles_cached, 2);
    }

    #[test]
    fn tuile_transparente_memoisee_sans_pixels() {
        let doc = DocModel::empty(512, 512, 1);
        let mut renderer = CpuRenderer::new();
        renderer.render_viewport(&doc, &request()).expect("rendu");
        assert_eq!(renderer.stats().tiles_composed, 0);
        assert_eq!(renderer.stats().tiles_empty, 4);
        assert_eq!(renderer.cache().used(), 0);
        assert_eq!(renderer.cache().empty_len(), 4);

        let frame = renderer.render_viewport(&doc, &request()).expect("rendu");
        assert!(frame.pixels.iter().all(|value| *value == 0));
        assert_eq!(renderer.stats().tiles_composed, 0);
        assert_eq!(renderer.stats().tiles_empty, 0);
        assert_eq!(renderer.stats().tiles_empty_cached, 4);
        assert_eq!(renderer.stats().tiles_cached, 4);
        assert_eq!(renderer.cache().used(), 0);
    }

    #[test]
    fn tuile_composee_transparente_memoisee_sans_pixels() {
        let mut content = ContentMap::new();
        content.set_raster(
            "l",
            Arc::new(TileGrid::from_fn(300, 200, |x, y| {
                if x < 32 && y < 32 {
                    Rgba8::rgb(20, 40, 200)
                } else {
                    Rgba8::TRANSPARENT
                }
            })),
        );
        let doc = DocModel::from_layers(
            300,
            200,
            &[Layer::new("l", "L", LayerKind::Raster)],
            &content,
            1,
        );
        let request = RenderRequest {
            viewport: Viewport::fit(300, 200, 300, 200),
            dirty: Vec::new(),
        };
        let mut renderer = CpuRenderer::new();
        let frame = renderer.render_viewport(&doc, &request).expect("rendu");
        assert_eq!(pixel(&frame, 0, 0), Rgba8::rgb(20, 40, 200));
        assert_eq!(pixel(&frame, 299, 0).a, 0);
        assert_eq!(renderer.stats().tiles_requested, 2);
        assert_eq!(renderer.stats().tiles_composed, 1);
        assert_eq!(renderer.stats().tiles_empty, 1);
        // La tuile transparente n'occupe aucun octet de cache.
        assert_eq!(renderer.cache().empty_len(), 1);
        assert_eq!(renderer.cache().used(), TILE_BYTES);

        renderer.render_viewport(&doc, &request).expect("rendu");
        assert_eq!(renderer.stats().tiles_composed, 0);
        assert_eq!(renderer.stats().tiles_empty, 0);
        assert_eq!(renderer.stats().tiles_empty_cached, 1);
        assert_eq!(renderer.stats().tiles_cached, 2);
    }

    #[test]
    fn viewport_a_cheval_sur_le_bord_du_canevas() {
        let mut content = ContentMap::new();
        content.set_raster(
            "l",
            Arc::new(TileGrid::from_fn(300, 200, |_, _| Rgba8::WHITE)),
        );
        let doc = DocModel::from_layers(
            300,
            200,
            &[Layer::new("l", "L", LayerKind::Raster)],
            &content,
            1,
        );
        let mut renderer = CpuRenderer::new();

        // Coin haut-gauche hors canevas : la partie négative reste transparente.
        let top_left = RenderRequest {
            viewport: Viewport {
                x: -64.0,
                y: -32.0,
                width: 200.0,
                height: 200.0,
                out_width: 200,
                out_height: 200,
            },
            dirty: Vec::new(),
        };
        let frame = renderer.render_viewport(&doc, &top_left).expect("rendu");
        assert_eq!(pixel(&frame, 0, 0), Rgba8::TRANSPARENT);
        assert_eq!(pixel(&frame, 63, 31), Rgba8::TRANSPARENT);
        assert_eq!(pixel(&frame, 64, 32), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 199, 199), Rgba8::WHITE);

        // Coin bas-droit : au-delà du canevas, transparent.
        let bottom_right = RenderRequest {
            viewport: Viewport {
                x: 200.0,
                y: 100.0,
                width: 200.0,
                height: 200.0,
                out_width: 200,
                out_height: 200,
            },
            dirty: Vec::new(),
        };
        let frame = renderer
            .render_viewport(&doc, &bottom_right)
            .expect("rendu");
        assert_eq!(pixel(&frame, 0, 0), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 99, 99), Rgba8::WHITE);
        assert_eq!(pixel(&frame, 100, 0), Rgba8::TRANSPARENT);
        assert_eq!(pixel(&frame, 0, 100), Rgba8::TRANSPARENT);
        assert_eq!(pixel(&frame, 199, 199), Rgba8::TRANSPARENT);
    }

    fn striped_doc() -> DocModel {
        let mut content = ContentMap::new();
        content.set_raster(
            "l",
            Arc::new(TileGrid::from_fn(512, 512, |x, _| {
                if (x / 16) % 2 == 0 {
                    Rgba8::rgb(255, 0, 0)
                } else {
                    Rgba8::rgb(0, 0, 255)
                }
            })),
        );
        DocModel::from_layers(
            512,
            512,
            &[Layer::new("l", "L", LayerKind::Raster)],
            &content,
            1,
        )
    }

    #[test]
    fn zoom_arriere_et_avant() {
        let doc = striped_doc();
        let mut renderer = CpuRenderer::new();

        // Zoom arrière : step = 4, un pixel de sortie tous les quatre pixels.
        let zoom_out = RenderRequest {
            viewport: Viewport {
                x: 0.0,
                y: 0.0,
                width: 1024.0,
                height: 1024.0,
                out_width: 256,
                out_height: 256,
            },
            dirty: Vec::new(),
        };
        let frame = renderer.render_viewport(&doc, &zoom_out).expect("rendu");
        assert_eq!((frame.width, frame.height), (256, 256));
        // Pixel 59 → x = 238 (rayure 14, rouge) ; pixel 60 → x = 242
        // (rayure 15, bleue).
        assert_eq!(pixel(&frame, 0, 0), Rgba8::rgb(255, 0, 0));
        assert_eq!(pixel(&frame, 59, 0), Rgba8::rgb(255, 0, 0));
        assert_eq!(pixel(&frame, 60, 0), Rgba8::rgb(0, 0, 255));
        assert_eq!(pixel(&frame, 63, 0), Rgba8::rgb(0, 0, 255));

        // Zoom avant : step = 0.5, deux pixels de sortie par pixel document.
        let zoom_in = RenderRequest {
            viewport: Viewport {
                x: 0.0,
                y: 0.0,
                width: 128.0,
                height: 128.0,
                out_width: 256,
                out_height: 256,
            },
            dirty: Vec::new(),
        };
        let frame = renderer.render_viewport(&doc, &zoom_in).expect("rendu");
        assert_eq!((frame.width, frame.height), (256, 256));
        assert_eq!(pixel(&frame, 0, 0), Rgba8::rgb(255, 0, 0));
        assert_eq!(pixel(&frame, 31, 0), Rgba8::rgb(255, 0, 0));
        assert_eq!(pixel(&frame, 32, 0), Rgba8::rgb(0, 0, 255));
        // Dernier pixel : x document 127 (rayure bleue), y document 63.
        assert_eq!(pixel(&frame, 255, 255), Rgba8::rgb(0, 0, 255));
    }

    #[test]
    fn render_document_complet_multituiles() {
        let mut content = ContentMap::new();
        content.set_raster(
            "l",
            Arc::new(TileGrid::from_fn(300, 200, |x, y| {
                if x < 40 && y < 40 {
                    Rgba8::rgb(10, 200, 30)
                } else {
                    Rgba8::TRANSPARENT
                }
            })),
        );
        let doc = DocModel::from_layers(
            300,
            200,
            &[Layer::new("l", "L", LayerKind::Raster)],
            &content,
            3,
        );
        let mut renderer = CpuRenderer::new();
        let frame = renderer.render_document(&doc).expect("rendu complet");
        let reference = compose_document(&doc);
        assert_eq!(frame.pixels, reference.pixels);
        assert_eq!((frame.width, frame.height), (300, 200));
        assert_eq!(frame.revision, 3);
        assert_eq!(frame.dirty, vec![Rect::from_size(300, 200)]);
        assert!(renderer.stats().tiles_composed > 0);
        assert!(renderer.stats().tiles_empty > 0);
    }

    #[test]
    fn document_vide_et_viewport_degenere() {
        let doc = DocModel::empty(512, 512, 3);
        let mut renderer = CpuRenderer::new();
        let frame = renderer.render_viewport(&doc, &request()).expect("rendu");
        assert!(frame.pixels.iter().all(|value| *value == 0));

        // Viewport 0×0 : la taille de sortie est bornée à 1×1.
        let degenerate = RenderRequest {
            viewport: Viewport {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
                out_width: 0,
                out_height: 0,
            },
            dirty: Vec::new(),
        };
        let frame = renderer
            .render_viewport(&doc, &degenerate)
            .expect("rendu dégénéré");
        assert_eq!((frame.width, frame.height), (1, 1));
        assert_eq!(frame.pixels, vec![0, 0, 0, 0]);

        // Document 0×0 : frame vide, sans panique.
        let empty = DocModel::empty(0, 0, 4);
        let frame = renderer.render_document(&empty).expect("document vide");
        assert_eq!((frame.width, frame.height), (0, 0));
        assert!(frame.pixels.is_empty());
        assert!(frame.dirty.is_empty());
    }

    #[test]
    fn echantillonnage_incremental_identique_au_rendu_complet() {
        let layers = vec![Layer::new("l", "L", LayerKind::Raster)];
        let content_v1 = ContentMap::new();
        let mut content_v1 = content_v1;
        content_v1.set_raster(
            "l",
            Arc::new(TileGrid::from_fn(512, 512, |x, y| {
                Rgba8::rgb((x % 251) as u8, (y % 241) as u8, 90)
            })),
        );
        let mut renderer = CpuRenderer::new();
        let viewport = Viewport::fit(512, 512, 512, 512);
        let first = renderer
            .render_viewport(
                &doc_with(layers.clone(), &content_v1, 1),
                &RenderRequest {
                    viewport,
                    dirty: Vec::new(),
                },
            )
            .unwrap();
        assert_eq!(first.width, 512);
        let mut content_v2 = ContentMap::new();
        content_v2.set_raster(
            "l",
            Arc::new(TileGrid::from_fn(512, 512, |x, y| {
                if (20..60).contains(&x) && (20..60).contains(&y) {
                    Rgba8::rgb(250, 10, 20)
                } else {
                    Rgba8::rgb((x % 251) as u8, (y % 241) as u8, 90)
                }
            })),
        );
        let doc_v2 = doc_with(layers, &content_v2, 2);
        let dirty_rect = Rect::new(20, 20, 40, 40);
        let partial = renderer
            .render_viewport(
                &doc_v2,
                &RenderRequest {
                    viewport,
                    dirty: vec![dirty_rect],
                },
            )
            .unwrap();
        let mut reference = CpuRenderer::new();
        let full = reference
            .render_viewport(
                &doc_v2,
                &RenderRequest {
                    viewport,
                    dirty: Vec::new(),
                },
            )
            .unwrap();
        assert_eq!(partial.pixels, full.pixels);
        assert_eq!(partial.revision, 2);

        // Une zone sale couvrant plus de la moitié de la frame reste
        // incrémentale et doit produire exactement le même résultat.
        let mut content_v3 = ContentMap::new();
        content_v3.set_raster(
            "l",
            Arc::new(TileGrid::from_fn(512, 512, |x, y| {
                if (20..420).contains(&x) && (20..420).contains(&y) {
                    Rgba8::rgb(15, 220, 80)
                } else {
                    Rgba8::rgb((x % 251) as u8, (y % 241) as u8, 90)
                }
            })),
        );
        let doc_v3 = doc_with(
            vec![Layer::new("l", "L", LayerKind::Raster)],
            &content_v3,
            3,
        );
        let large_partial = renderer
            .render_viewport(
                &doc_v3,
                &RenderRequest {
                    viewport,
                    dirty: vec![Rect::new(20, 20, 400, 400)],
                },
            )
            .unwrap();
        let mut reference_v3 = CpuRenderer::new();
        let full_v3 = reference_v3
            .render_viewport(
                &doc_v3,
                &RenderRequest {
                    viewport,
                    dirty: Vec::new(),
                },
            )
            .unwrap();
        assert_eq!(large_partial.pixels, full_v3.pixels);
        assert_eq!(large_partial.revision, 3);
    }
}
