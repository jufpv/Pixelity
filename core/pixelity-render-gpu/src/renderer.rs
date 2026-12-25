//! Renderer GPU headless (`wgpu`) au-dessus du port `Renderer`.
//!
//! ## Cycle d'une frame
//!
//! 1. **Préparation statique** : les contenus texte/vecteur/stylés/effets sont
//!    rastérisés et prépassés par [`CpuAssetCache`] (cache par calque, clé sur
//!    la source, le style, la pile d'effets et les contrôles d'effets). Une
//!    translation ou un changement d'opacité/masque/fusion/ordre ne
//!    reconstruit aucun asset.
//! 2. **Collecte** : l'arbre est aplati en un plan de rendu ordonné (bas →
//!    haut). Les groupes isolés deviennent des sous-plans ; les calques de
//!    réglage ponctuels référencent une LUT 3D en cache (précalculée une fois
//!    par opérateur via `AdjustmentOp::apply_pixel`).
//! 3. **Textures** : chaque contenu/masque (`Arc<TileGrid>`) est résident dans
//!    une texture GPU indexée par l'identité stable du nœud et son slot
//!    (contenu/masque). Une nouvelle grille pour la même identité ne
//!    ré-uploade que les tuiles dont le pointeur `Arc<Tile>` a changé, ou
//!    efface les tuiles retirées (rectangles 256×256).
//! 4. **Composition** : passes plein écran ping-pong dans une cible linéaire
//!    prémultipliée (`Rgba16Float` si l'adaptateur sait y rendre, sinon
//!    `Rgba8Unorm`). Chaque passe lit le tampon accumulé et écrit la fusion
//!    complète (les 27 modes sont évalués dans le shader). Les groupes isolés
//!    composent leurs enfants dans une cible dédiée avant fusion sur le fond.
//! 5. **Résolution** : linéaire prémultiplié → `Rgba8UnormSrgb` droit.
//! 6. **Readback** : copie texture → tampon aligné 256 octets → `Frame`.
//!
//! ## Périmètre GPU actuel
//!
//! Sont couverts : calques raster, texte, vectoriels, stylés et à effets
//! (via la préparation CPU mise en cache), groupes isolés (opacité, masque,
//! mode de fusion), calques écrêtés (`clipping`, grappes écrêtées sur l'alpha
//! isolé du calque de base, y compris dans les groupes et groupes aplatis),
//! les 27 modes de fusion (séparables et HSL), les calques de réglage
//! ponctuels (exposition, balance des blancs, niveaux, courbes, HSL, vibrance,
//! étalonnage `colorBalance`, mélangeur de canaux, monochrome, remplacement
//! de couleur, inversion RVB, LUT/correspondance neutres), transformations
//! affines, masques alpha, vue de document, viewport et profils sRGB.
//!
//! Limites restantes (erreur typée `gpu_unsupported`) : profils
//! colorimétriques non sRGB, masque racine, réglages spatiaux (clarté,
//! netteté, débruitage, débanding, super-résolution locale) et inversion du
//! canal alpha. Côté hôte l'intégrateur peut retomber sur le rendu CPU pour
//! cette frame ; sur Android en mode strict zéro-copie, l'erreur typée remonte
//! sans repli CPU et le renderer GPU reste actif. Voir la documentation du
//! crate.
//!
//! ## Présentation directe
//!
//! Sur Android, la surface native est présentée sans readback
//! ([`GpuRenderer::try_present_viewport`]) : le canevas résident mipmappé est
//! affiché par le pipeline d'affichage (damier de transparence compris) ; les
//! frames Legacy (drag, édition, document hors budget) composent directement
//! dans la surface puis affichent la cible composée via le même pipeline
//! d'affichage avec damier, tandis qu'un document vide/transparent passe par le
//! pipeline de damier dédié. Une panique de construction du canevas résident
//! est rattrapée et bascule sur cette composition directe Legacy.

use std::fmt::Write as _;
use std::sync::Arc;

use bytemuck::bytes_of;
use pixelity_app::ports::{
    Frame, PortResult, RenderRequest, Renderer, RendererCapabilities, RendererDiagnostics,
    ViewportPresent, ViewportSurfaceTarget,
};
use pixelity_app::session::SessionError;
use pixelity_core::{
    AdjustmentOp, Affine, BlendMode, ColorProfile, ControlStore, ControlValue, DocModel,
    LayerContent, LayerNode, NodeId, NodeKind, Rect, TileGrid, Viewport,
};
use pixelity_render_cpu::CpuAssetCache;

use crate::canvas_cache::{
    canvas_eligible, CachedCanvas, CanvasCache, CanvasMetadata, DisplayFilter, DisplayOptions,
};
use crate::error::GpuError;
use crate::lut::{AdjustmentLutCache, LUT_SEGMENTS};
use crate::pipeline::{
    blend_code, create_adjustment_bind_group, create_composition_bind_group,
    create_display_bind_group, create_group_bind_group, create_resolve_bind_group,
    create_uniform_buffer, AdjustmentUniforms, CheckerUniforms, DisplayUniforms, GpuPipelines,
    GroupUniforms, LayerUniforms,
};
use crate::surface::{configure_surface, ProviderWindow};
use crate::texture::{create_dummy_mask, OutputTarget, PingPongTargets, TextureCache, TextureSlot};

/// Taille d'un chunk de sortie (pixels écran) pour l'invalidation
/// incrémentale et la grille du cache GPU.
pub const CACHE_CHUNK_SIZE: u32 = 512;

/// Budget mémoire par défaut du cache de checkpoints GPU (256 Mio).
const DEFAULT_CACHE_BUDGET_BYTES: usize = 256 * 1024 * 1024;

/// Nombre maximal de textures de calques/masques résidentes (LRU + budget
/// mémoire interne au cache de textures).
const MAX_RESIDENT_LAYER_TEXTURES: usize = 32;

/// Taille de case du damier de surface (composition directe et document vide).
const SURFACE_CHECKER_SIZE: f32 = 24.0;
/// Gris clair linéaire du damier de transparence.
const CHECKER_LIGHT: f32 = 0.9;
/// Gris foncé linéaire du damier de transparence.
const CHECKER_DARK: f32 = 0.62;

/// Options de création du renderer GPU.
#[derive(Clone, Debug)]
pub struct GpuOptions {
    /// Backends wgpu essayés (Vulkan, Metal, GLES, DX12…).
    pub backends: wgpu::Backends,
    /// Préférence de puissance de l'adaptateur.
    pub power_preference: wgpu::PowerPreference,
    /// Force un adaptateur logiciel de repli (fallback).
    pub force_fallback_adapter: bool,
}

impl Default for GpuOptions {
    fn default() -> Self {
        Self {
            // Vulkan/Metal/DX12 prioritaires, GL/GLES en repli (Android,
            // machines sans pilote Vulkan). Noop et WebGPU exclus du chemin
            // headless natif.
            backends: wgpu::Backends::PRIMARY | wgpu::Backends::GL | wgpu::Backends::DX12,
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
        }
    }
}

/// Informations sur l'adaptateur et le format retenus (diagnostic, UI).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuCapabilities {
    /// Backend effectivement sélectionné (`Vulkan`, `Metal`, `Gl`…).
    pub backend: wgpu::Backend,
    /// Nom de l'adaptateur.
    pub adapter_name: String,
    /// Nom du pilote.
    pub driver: String,
    /// Description du pilote.
    pub driver_info: String,
    /// Type d'appareil (GPU intégré, discret, logiciel…).
    pub device_type: wgpu::DeviceType,
    /// Dimension maximale d'une texture 2D (borne des calques et de la sortie).
    pub max_texture_dimension_2d: u32,
    /// Format de la cible intermédiaire de composition.
    pub intermediate_format: wgpu::TextureFormat,
    /// Modes de fusion disposant d'un pipeline GPU.
    pub blend_modes: Vec<BlendMode>,
    /// Format des pixels de sortie (`Frame::pixels`).
    pub output_format: &'static str,
}

impl GpuCapabilities {
    /// Vrai si un mode de fusion est pris en charge par le pipeline GPU.
    pub fn supports_blend(&self, mode: BlendMode) -> bool {
        self.blend_modes.contains(&mode)
    }
}

/// Rendu GPU headless (readback `Frame`) et présentation directe sur surface.
///
/// ```no_run
/// use pixelity_app::ports::{RenderRequest, Renderer};
/// use pixelity_core::{DocModel, Viewport};
/// use pixelity_render_gpu::GpuRenderer;
///
/// let mut renderer = match GpuRenderer::new() {
///     Ok(renderer) => renderer,
///     Err(error) if error.is_unavailable() => {
///         // Repli : CpuRenderer ou NullRenderer.
///         return;
///     }
///     Err(error) => panic!("{error}"),
/// };
/// let doc = DocModel::empty(64, 64, 1);
/// let request = RenderRequest {
///     viewport: Viewport::fit(64, 64, 64, 64),
///     dirty: Vec::new(),
/// };
/// let frame = renderer.render_viewport(&doc, &request).expect("frame");
/// assert_eq!(frame.width, 64);
/// ```
pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    capabilities: GpuCapabilities,
    pipelines: GpuPipelines,
    texture_cache: TextureCache,
    asset_cache: CpuAssetCache,
    lut_cache: AdjustmentLutCache,
    dummy_mask_view: wgpu::TextureView,
    targets: Vec<PingPongTargets>,
    output_target: Option<OutputTarget>,
    readback: Option<(u32, u32, wgpu::Buffer)>,
    last_draw_count: usize,
    /// Calque en cours de déplacement Disposition (optimisation des passes).
    moving_layer: Option<NodeId>,
    /// Cache borné de checkpoints de préfixe/suffixe alignés sur chunks.
    cache: RenderCache,
    /// Nombre de constructions du cache de fond pendant un drag (diagnostic).
    drag_cache_builds: u64,
    /// Nombre de constructions du cache supérieur pendant un drag (diagnostic).
    suffix_cache_builds: u64,
    /// Vrai si la dernière frame a réutilisé un cache de la pile.
    last_drag_cache_hit: bool,
    /// Vrai si la dernière frame a été mise à jour en incrémental par chunks.
    last_incremental: bool,
    /// Nombre de chunks mis à jour lors de la dernière frame.
    last_updated_chunks: usize,
    /// Canevas composite résident (linéaire prémultiplié + mipmaps).
    canvas_cache: CanvasCache,
    /// Vrai si la dernière frame de viewport a été affichée depuis le canevas
    /// résident (construction ou hit).
    last_frame_used_canvas_cache: bool,
    /// Vrai si la passe de résolution produit directement du RGBA8 sRGB
    /// prémultiplié (transport FFI GPU sans prémultiplication CPU).
    premultiplied_output: bool,
    /// Surface de présentation directe optionnelle (Android zéro-copie).
    surface: Option<AttachedSurface>,
    /// Pipeline d'affichage compilé pour le format de surface courant.
    surface_display: Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    /// Pipeline de damier seul compilé pour le format de surface.
    surface_checker: Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    /// Ressources persistantes de la passe d'affichage (tampon uniforme et
    /// bind group) liées à la vue du canevas résident courant.
    display_resources: Option<DisplayResources>,
    /// Nombre de frames présentées directement depuis le canevas résident.
    present_cache_hits: u64,
    /// Nombre de frames de viewport servies par le chemin rapide sans
    /// reconstruction du plan canonique ni préparation d'assets.
    present_fast_plan_skips: u64,
    /// Nombre de créations du bind group d'affichage.
    display_bind_group_builds: u64,
    /// Nombre de réutilisations du bind group d'affichage courant.
    display_bind_group_reuses: u64,
}

/// Ressources de la passe d'affichage réutilisées tant que la vue du canevas
/// résident ne change pas (mise à jour des uniformes par `write_buffer`).
struct DisplayResources {
    canvas_id: u64,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

/// Surface de présentation attachée et sa configuration courante.
struct AttachedSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// Reconfigurer avant la prochaine acquisition (suboptimal, resize…).
    needs_configure: bool,
}

/// Résultat de la préparation du canevas résident pour une frame.
enum ResidentCanvasState {
    Ready,
    Transparent,
    Legacy,
}

/// Contexte exact (non-calque) dont dépend un checkpoint GPU.
#[derive(Clone, PartialEq)]
struct CacheContext {
    output_width: u32,
    output_height: u32,
    format: wgpu::TextureFormat,
    viewport: Viewport,
    view: Affine,
    document_width: u32,
    document_height: u32,
    source_width: u32,
    source_height: u32,
    profile: ColorProfile,
    effect_controls: ControlStore,
    root_opacity: f32,
    root_visible: bool,
    root_transform: Affine,
    root_blend: BlendMode,
}

impl CacheContext {
    fn new(
        document: &DocModel,
        viewport: &Viewport,
        format: wgpu::TextureFormat,
        output_width: u32,
        output_height: u32,
    ) -> Self {
        Self {
            output_width,
            output_height,
            format,
            viewport: *viewport,
            view: document.view,
            document_width: document.width,
            document_height: document.height,
            source_width: document.source_width,
            source_height: document.source_height,
            profile: document.profile,
            effect_controls: document.effect_controls.clone(),
            root_opacity: document.root.opacity,
            root_visible: document.root.visible,
            root_transform: document.root.transform,
            root_blend: document.root.blend,
        }
    }
}

/// Surface GPU intermédiaire (texture + vue) comptabilisée dans le budget.
#[derive(Clone)]
struct CachedSurface {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    bytes: usize,
    last_used: u64,
}

impl CachedSurface {
    fn new(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        label: &str,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bytes = width as usize * height as usize * texture_format_bytes(format);
        Self {
            texture,
            view,
            width,
            height,
            format,
            bytes,
            last_used: 0,
        }
    }
}

fn texture_format_bytes(format: wgpu::TextureFormat) -> usize {
    match format {
        wgpu::TextureFormat::Rgba16Float => 8,
        _ => 4,
    }
}

struct PrefixCheckpoint {
    context: CacheContext,
    nodes: Vec<RenderNode>,
    surface: CachedSurface,
}

struct SuffixCheckpoint {
    context: CacheContext,
    nodes: Vec<RenderNode>,
    surface: CachedSurface,
}

/// Cache LRU borné en octets de checkpoints de préfixe et de suffixe.
struct RenderCache {
    context: Option<CacheContext>,
    last_nodes: Vec<RenderNode>,
    prefixes: Vec<PrefixCheckpoint>,
    suffixes: Vec<SuffixCheckpoint>,
    budget_bytes: usize,
    used_bytes: usize,
    tick: u64,
    prefix_builds: u64,
    prefix_hits: u64,
    suffix_hits: u64,
    evictions: u64,
    output_valid: bool,
    output_context: Option<CacheContext>,
    transparent_seed: Option<CachedSurface>,
}

impl RenderCache {
    fn new() -> Self {
        Self {
            context: None,
            last_nodes: Vec::new(),
            prefixes: Vec::new(),
            suffixes: Vec::new(),
            budget_bytes: DEFAULT_CACHE_BUDGET_BYTES,
            used_bytes: 0,
            tick: 0,
            prefix_builds: 0,
            prefix_hits: 0,
            suffix_hits: 0,
            evictions: 0,
            output_valid: false,
            output_context: None,
            transparent_seed: None,
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.saturating_add(1);
        self.tick
    }

    fn record_empty(&mut self) {
        self.context = None;
        self.last_nodes.clear();
        self.output_valid = false;
        self.output_context = None;
    }

    /// Invalide les checkpoints d'un autre contexte (document, vue, viewport,
    /// format, contrôles d'effets, propriétés racine).
    fn invalidate_context(&mut self, context: &CacheContext) {
        let mut keep = Vec::with_capacity(self.prefixes.len());
        for entry in self.prefixes.drain(..) {
            if entry.context == *context {
                keep.push(entry);
            } else {
                self.used_bytes = self.used_bytes.saturating_sub(entry.surface.bytes);
            }
        }
        self.prefixes = keep;
        let mut keep = Vec::with_capacity(self.suffixes.len());
        for entry in self.suffixes.drain(..) {
            if entry.context == *context {
                keep.push(entry);
            } else {
                self.used_bytes = self.used_bytes.saturating_sub(entry.surface.bytes);
            }
        }
        self.suffixes = keep;
        self.last_nodes.clear();
        self.output_valid = false;
        self.output_context = None;
    }

    fn has_prefix(&self, context: &CacheContext, nodes: &[RenderNode]) -> bool {
        self.prefixes.iter().any(|entry| {
            entry.context == *context
                && entry.nodes.len() == nodes.len()
                && same_render_nodes(&entry.nodes, nodes)
        })
    }

    fn find_prefix_best(
        &mut self,
        context: &CacheContext,
        nodes: &[RenderNode],
    ) -> Option<(usize, CachedSurface)> {
        let tick = self.next_tick();
        let mut best: Option<usize> = None;
        for (index, entry) in self.prefixes.iter().enumerate() {
            if entry.context != *context || entry.nodes.len() > nodes.len() {
                continue;
            }
            if best.is_some_and(|current| self.prefixes[current].nodes.len() >= entry.nodes.len()) {
                continue;
            }
            if same_render_nodes(&entry.nodes, &nodes[..entry.nodes.len()]) {
                best = Some(index);
            }
        }
        let index = best?;
        self.prefix_hits = self.prefix_hits.saturating_add(1);
        self.prefixes[index].surface.last_used = tick;
        let surface = self.prefixes[index].surface.clone();
        Some((self.prefixes[index].nodes.len(), surface))
    }

    /// Checkpoint de préfixe correspondant exactement au dernier plan mis en
    /// cache, sans cloner `last_nodes`.
    fn find_last_prefix_exact(&mut self, context: &CacheContext) -> Option<CachedSurface> {
        let tick = self.next_tick();
        let index = {
            let last_nodes = &self.last_nodes;
            self.prefixes.iter().position(|entry| {
                entry.context == *context
                    && entry.nodes.len() == last_nodes.len()
                    && same_render_nodes(&entry.nodes, last_nodes)
            })?
        };
        self.prefixes[index].surface.last_used = tick;
        Some(self.prefixes[index].surface.clone())
    }

    fn find_suffix(
        &mut self,
        context: &CacheContext,
        nodes: &[RenderNode],
    ) -> Option<CachedSurface> {
        let tick = self.next_tick();
        let index = self.suffixes.iter().position(|entry| {
            entry.context == *context
                && entry.nodes.len() == nodes.len()
                && same_render_nodes(&entry.nodes, nodes)
        })?;
        self.suffix_hits = self.suffix_hits.saturating_add(1);
        self.suffixes[index].surface.last_used = tick;
        Some(self.suffixes[index].surface.clone())
    }

    fn insert_prefix(
        &mut self,
        context: &CacheContext,
        nodes: &[RenderNode],
        mut surface: CachedSurface,
    ) {
        surface.last_used = self.next_tick();
        self.used_bytes = self.used_bytes.saturating_add(surface.bytes);
        self.prefixes.push(PrefixCheckpoint {
            context: context.clone(),
            nodes: nodes.to_vec(),
            surface,
        });
        self.evict();
    }

    fn insert_suffix(
        &mut self,
        context: &CacheContext,
        nodes: &[RenderNode],
        mut surface: CachedSurface,
    ) {
        surface.last_used = self.next_tick();
        self.used_bytes = self.used_bytes.saturating_add(surface.bytes);
        self.suffixes.push(SuffixCheckpoint {
            context: context.clone(),
            nodes: nodes.to_vec(),
            surface,
        });
        self.evict();
    }

    fn set_budget(&mut self, bytes: usize) {
        self.budget_bytes = bytes;
        self.evict();
    }

    fn evict(&mut self) {
        while self.used_bytes > self.budget_bytes {
            let prefix_oldest = self
                .prefixes
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.surface.last_used)
                .map(|(index, entry)| (index, entry.surface.last_used));
            let suffix_oldest = self
                .suffixes
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.surface.last_used)
                .map(|(index, entry)| (index, entry.surface.last_used));
            let remove_prefix = match (prefix_oldest, suffix_oldest) {
                (Some((_, prefix_tick)), Some((_, suffix_tick))) => prefix_tick <= suffix_tick,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => break,
            };
            if remove_prefix {
                if let Some((index, _)) = prefix_oldest {
                    let removed = self.prefixes.swap_remove(index);
                    self.used_bytes = self.used_bytes.saturating_sub(removed.surface.bytes);
                    self.evictions = self.evictions.saturating_add(1);
                }
            } else if let Some((index, _)) = suffix_oldest {
                let removed = self.suffixes.swap_remove(index);
                self.used_bytes = self.used_bytes.saturating_sub(removed.surface.bytes);
                self.evictions = self.evictions.saturating_add(1);
            } else {
                break;
            }
        }
    }

    fn entry_count(&self) -> usize {
        self.prefixes.len() + self.suffixes.len()
    }

    fn ensure_transparent_seed(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> CachedSurface {
        let reusable = self.transparent_seed.as_ref().is_some_and(|seed| {
            seed.width == width && seed.height == height && seed.format == format
        });
        if !reusable {
            let seed =
                CachedSurface::new(device, width, height, format, "pixelity transparent seed");
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pixelity clear transparent seed"),
            });
            clear_target(&mut encoder, &seed.view, "pixelity clear transparent seed");
            queue.submit(std::iter::once(encoder.finish()));
            self.transparent_seed = Some(seed);
        }
        self.transparent_seed
            .as_ref()
            .expect("graine transparente")
            .clone()
    }
}

/// Grille de chunks alignée sur [`CACHE_CHUNK_SIZE`] dans l'espace de sortie.
struct ChunkGrid {
    width: u32,
    height: u32,
    cols: u32,
    rows: u32,
}

impl ChunkGrid {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            cols: width.div_ceil(CACHE_CHUNK_SIZE).max(1),
            rows: height.div_ceil(CACHE_CHUNK_SIZE).max(1),
        }
    }

    fn total(&self) -> usize {
        self.cols as usize * self.rows as usize
    }

    /// Rectangles de chunks sales fusionnés par ligne, et nombre de chunks.
    fn dirty_chunks(&self, dirty: &[Rect]) -> (Vec<Rect>, usize) {
        let total = self.total();
        let output = Rect::from_size(self.width, self.height);
        let mut marked = vec![false; total];
        for rect in dirty {
            let clipped = rect.intersection(&output);
            if clipped.is_empty() {
                continue;
            }
            let cx0 = (clipped.x.max(0) as u32) / CACHE_CHUNK_SIZE;
            let cy0 = (clipped.y.max(0) as u32) / CACHE_CHUNK_SIZE;
            let cx1 = ((clipped.right() - 1).max(0) as u32) / CACHE_CHUNK_SIZE;
            let cy1 = ((clipped.bottom() - 1).max(0) as u32) / CACHE_CHUNK_SIZE;
            for cy in cy0..=cy1.min(self.rows - 1) {
                for cx in cx0..=cx1.min(self.cols - 1) {
                    marked[(cy * self.cols + cx) as usize] = true;
                }
            }
        }
        let mut count = 0usize;
        let mut rects = Vec::new();
        for cy in 0..self.rows {
            let mut cx = 0u32;
            while cx < self.cols {
                if !marked[(cy * self.cols + cx) as usize] {
                    cx += 1;
                    continue;
                }
                let start = cx;
                while cx < self.cols && marked[(cy * self.cols + cx) as usize] {
                    cx += 1;
                }
                count += (cx - start) as usize;
                let x = start * CACHE_CHUNK_SIZE;
                let y = cy * CACHE_CHUNK_SIZE;
                let width = (cx * CACHE_CHUNK_SIZE).min(self.width) - x;
                let height = ((cy + 1) * CACHE_CHUNK_SIZE).min(self.height) - y;
                rects.push(Rect::new(x as i32, y as i32, width as i32, height as i32));
            }
        }
        if rects.is_empty() {
            for cy in 0..self.rows {
                for cx in 0..self.cols {
                    let x = cx * CACHE_CHUNK_SIZE;
                    let y = cy * CACHE_CHUNK_SIZE;
                    let width = (x + CACHE_CHUNK_SIZE).min(self.width) - x;
                    let height = (y + CACHE_CHUNK_SIZE).min(self.height) - y;
                    rects.push(Rect::new(x as i32, y as i32, width as i32, height as i32));
                }
            }
            count = total;
        }
        (rects, count)
    }
}

impl GpuRenderer {
    /// Crée le renderer headless avec les options par défaut.
    ///
    /// Retourne [`GpuError::NoAdapter`] ou [`GpuError::DeviceRequest`] si aucun
    /// GPU exploitable n'est disponible — l'appelant peut alors basculer sur
    /// `CpuRenderer`/`NullRenderer`.
    pub fn new() -> Result<Self, GpuError> {
        Self::with_options(GpuOptions::default())
    }

    /// Crée le renderer headless avec des options explicites.
    pub fn with_options(options: GpuOptions) -> Result<Self, GpuError> {
        let backends = options.backends.with_env();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: options.power_preference,
            force_fallback_adapter: options.force_fallback_adapter,
            compatible_surface: None,
            ..Default::default()
        }))
        .map_err(|error| GpuError::NoAdapter {
            detail: format!("{backends:?} : {error}"),
        })?;

        let info = adapter.get_info();
        let adapter_limits = adapter.limits();
        let supported_blend_modes = BlendMode::ALL.to_vec();
        let half_float_renderable = adapter
            .get_texture_format_features(wgpu::TextureFormat::Rgba16Float)
            .allowed_usages
            .contains(wgpu::TextureUsages::RENDER_ATTACHMENT);
        let intermediate_format = if half_float_renderable {
            wgpu::TextureFormat::Rgba16Float
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };

        let descriptor = wgpu::DeviceDescriptor {
            label: Some("pixelity gpu device"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter_limits.clone(),
            ..Default::default()
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&descriptor)).map_err(|error| {
                GpuError::DeviceRequest {
                    detail: error.to_string(),
                }
            })?;

        let pipelines = GpuPipelines::new(&device, intermediate_format);
        let dummy_mask_view = create_dummy_mask(&device, &queue);
        let max_texture_dimension_2d = adapter_limits.max_texture_dimension_2d;
        let capabilities = GpuCapabilities {
            backend: info.backend,
            adapter_name: info.name,
            driver: info.driver,
            driver_info: info.driver_info,
            device_type: info.device_type,
            max_texture_dimension_2d,
            intermediate_format,
            blend_modes: supported_blend_modes,
            output_format: "RGBA8 sRGB non prémultiplié",
        };

        Ok(Self {
            device,
            queue,
            instance,
            adapter,
            capabilities,
            pipelines,
            texture_cache: TextureCache::new(),
            asset_cache: CpuAssetCache::new(),
            lut_cache: AdjustmentLutCache::new(),
            dummy_mask_view,
            targets: Vec::new(),
            output_target: None,
            readback: None,
            last_draw_count: 0,
            moving_layer: None,
            cache: RenderCache::new(),
            drag_cache_builds: 0,
            suffix_cache_builds: 0,
            last_drag_cache_hit: false,
            last_incremental: false,
            last_updated_chunks: 0,
            canvas_cache: CanvasCache::new(),
            last_frame_used_canvas_cache: false,
            premultiplied_output: false,
            surface: None,
            surface_display: None,
            surface_checker: None,
            display_resources: None,
            present_cache_hits: 0,
            present_fast_plan_skips: 0,
            display_bind_group_builds: 0,
            display_bind_group_reuses: 0,
        })
    }

    /// Capacités de l'adaptateur et formats retenus.
    pub fn capabilities(&self) -> &GpuCapabilities {
        &self.capabilities
    }

    /// Nombre de calques effectivement soumis au GPU lors du dernier rendu.
    pub fn last_draw_count(&self) -> usize {
        self.last_draw_count
    }

    /// Nombre d'allocations/updates complets de textures de calques ou masques
    /// depuis la création du renderer (diagnostic/tests).
    pub fn texture_full_uploads(&self) -> u64 {
        self.texture_cache.full_uploads()
    }

    /// Nombre de rectangles de tuiles mis à jour ou effacés de façon
    /// incrémentale dans les textures résidentes depuis la création.
    pub fn texture_incremental_updates(&self) -> u64 {
        self.texture_cache.incremental_updates()
    }

    /// Total d'octets CPU→GPU écrits dans les textures de calques/masques
    /// depuis la création (diagnostic/tests).
    pub fn texture_uploaded_bytes(&self) -> u64 {
        self.texture_cache.uploaded_bytes()
    }

    /// Nombre de textures de calques/masques actuellement retenues par le
    /// cache résident.
    pub fn texture_cache_entries(&self) -> usize {
        self.texture_cache.len()
    }

    /// Nombre de grilles d'assets (texte/vecteur/styles/effets) rastérisées ou
    /// prépassées par le cache CPU depuis la création du renderer.
    ///
    /// Une translation de calque ne l'incrémente pas : c'est le garant du
    /// prépass statique par calque.
    pub fn prepared_asset_builds(&self) -> u64 {
        self.asset_cache.built_count()
    }

    /// Vrai si la dernière frame a réutilisé le cache des calques sous le
    /// calque déplacé (réduction du nombre de passes GPU).
    pub fn used_drag_cache(&self) -> bool {
        self.last_drag_cache_hit
    }

    /// Nombre de constructions du cache de fond (diagnostic/tests).
    pub fn drag_cache_builds(&self) -> u64 {
        self.drag_cache_builds
    }

    /// Nombre de constructions du cache supérieur (diagnostic/tests).
    pub fn suffix_cache_builds(&self) -> u64 {
        self.suffix_cache_builds
    }

    /// Nombre de checkpoints de préfixe construits depuis la création.
    pub fn prefix_cache_builds(&self) -> u64 {
        self.cache.prefix_builds
    }

    /// Nombre de réutilisations d'un checkpoint de préfixe.
    pub fn prefix_cache_hits(&self) -> u64 {
        self.cache.prefix_hits
    }

    /// Nombre de réutilisations d'un composite de suffixe Normal.
    pub fn suffix_cache_hits(&self) -> u64 {
        self.cache.suffix_hits
    }

    /// Nombre d'entrées (préfixes et suffixes) retenues par le cache.
    pub fn cache_entries(&self) -> usize {
        self.cache.entry_count()
    }

    /// Octets GPU actuellement retenus par les checkpoints du cache.
    pub fn cache_bytes(&self) -> usize {
        self.cache.used_bytes
    }

    /// Budget mémoire du cache en octets.
    pub fn cache_budget_bytes(&self) -> usize {
        self.cache.budget_bytes
    }

    /// Ajuste le budget mémoire du cache et évince immédiatement le surplus.
    pub fn set_cache_memory_budget(&mut self, bytes: usize) {
        self.cache.set_budget(bytes);
    }

    /// Nombre total d'évictions LRU effectuées par le cache.
    pub fn cache_evictions(&self) -> u64 {
        self.cache.evictions
    }

    /// Vrai si la dernière frame a mis à jour uniquement des chunks sales.
    pub fn last_incremental(&self) -> bool {
        self.last_incremental
    }

    /// Nombre de chunks écran mis à jour lors de la dernière frame.
    pub fn last_updated_chunks(&self) -> usize {
        self.last_updated_chunks
    }

    /// Nombre de constructions du canevas composite résident (diagnostic).
    pub fn canvas_cache_builds(&self) -> u64 {
        self.canvas_cache.builds()
    }

    /// Nombre de frames de viewport servies sans recomposition depuis le
    /// canevas résident (diagnostic/tests).
    pub fn canvas_cache_hits(&self) -> u64 {
        self.canvas_cache.hits()
    }

    /// Nombre de niveaux de mip générés sur GPU (diagnostic/tests).
    pub fn canvas_mip_updates(&self) -> u64 {
        self.canvas_cache.mip_updates()
    }

    /// Nombre de mises à jour partielles par tuiles/mips du canevas résident.
    pub fn canvas_partial_updates(&self) -> u64 {
        self.canvas_cache.partial_updates()
    }

    /// Nombre d'entrées du canevas résident abandonnées (changement de
    /// document, de taille ou erreur de rendu).
    pub fn canvas_cache_drops(&self) -> u64 {
        self.canvas_cache.drops()
    }

    /// Vrai si la dernière frame de viewport a été affichée depuis le canevas
    /// résident (première construction ou réutilisation en un seul passage).
    pub fn last_frame_used_canvas_cache(&self) -> bool {
        self.last_frame_used_canvas_cache
    }

    /// Nombre de frames présentées directement sur la surface depuis le
    /// canevas résident (diagnostic/tests).
    pub fn present_cache_hits(&self) -> u64 {
        self.present_cache_hits
    }

    /// Nombre de frames de viewport ayant emprunté le chemin rapide sans
    /// préparation d'assets ni reconstruction du plan canonique
    /// (diagnostic/tests).
    pub fn present_fast_plan_skips(&self) -> u64 {
        self.present_fast_plan_skips
    }

    /// Alias de [`Self::present_fast_plan_skips`] pour le chemin headless.
    pub fn canvas_fast_plan_skips(&self) -> u64 {
        self.present_fast_plan_skips
    }

    /// Nombre de créations du bind group d'affichage (tampon uniforme +
    /// échantillonnage du canevas résident), diagnostic/tests.
    pub fn display_bind_group_builds(&self) -> u64 {
        self.display_bind_group_builds
    }

    /// Nombre de réutilisations du bind group d'affichage courant.
    pub fn display_bind_group_reuses(&self) -> u64 {
        self.display_bind_group_reuses
    }

    /// Invalide le canevas résident courant et libère le bind group
    /// d'affichage qui référence son ancienne texture.
    fn invalidate_resident_canvas(&mut self) {
        self.canvas_cache.invalidate();
        self.display_resources = None;
    }

    /// Prépare (ou réutilise) le tampon uniforme et le bind group de la passe
    /// d'affichage pour la vue du canevas résident courant.
    ///
    /// Le bind group n'est recréé que lorsque la texture du canevas change
    /// (nouvelle construction) ; les changements de caméra/filtre/damier
    /// réécrivent seulement les uniformes via `write_buffer`.
    fn ensure_display_resources(&mut self, canvas_id: u64) -> Result<(), GpuError> {
        if self
            .display_resources
            .as_ref()
            .is_some_and(|resources| resources.canvas_id == canvas_id)
        {
            self.display_bind_group_reuses = self.display_bind_group_reuses.saturating_add(1);
            return Ok(());
        }
        let canvas_view =
            self.canvas_cache
                .sample_view()
                .cloned()
                .ok_or(GpuError::UnsupportedFeature {
                    feature: "resident-canvas",
                })?;
        let uniform = create_uniform_buffer(&self.device, DisplayUniforms::SIZE);
        let bind_group = create_display_bind_group(
            &self.device,
            &self.pipelines.display_layout,
            &uniform,
            &canvas_view,
            &self.pipelines.sampler_linear,
            &self.pipelines.sampler_nearest,
        );
        self.display_resources = Some(DisplayResources {
            canvas_id,
            uniform,
            bind_group,
        });
        self.display_bind_group_builds = self.display_bind_group_builds.saturating_add(1);
        Ok(())
    }

    /// Alloue (ou réutilise) la cible de sortie et le tampon de readback pour
    /// une frame headless, et retourne le pas de ligne aligné sur 256 octets.
    fn ensure_output_targets(
        &mut self,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> u32 {
        let output_needs_alloc = self.output_target.as_ref().is_none_or(|target| {
            target.width != width || target.height != height || target.format != format
        });
        if output_needs_alloc {
            self.output_target = Some(OutputTarget::new(&self.device, width, height, format));
        }
        let padded_bytes_per_row = (width * 4).div_ceil(256) * 256;
        let readback_needs_alloc =
            self.readback
                .as_ref()
                .is_none_or(|(current_width, current_height, _)| {
                    *current_width != width || *current_height != height
                });
        if readback_needs_alloc {
            let size = u64::from(padded_bytes_per_row) * u64::from(height);
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pixelity readback"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.readback = Some((width, height, buffer));
        }
        padded_bytes_per_row
    }

    /// Écrit les uniformes d'affichage pour la vue du canevas résident courant.
    #[allow(clippy::too_many_arguments)]
    fn write_display_uniforms(
        &self,
        document: &DocModel,
        viewport: &Viewport,
        out_width: u32,
        out_height: u32,
        options: &DisplayOptions,
        rotation: f64,
    ) -> Result<(), GpuError> {
        let (sine, cosine) = rotation.sin_cos();
        let filter = resolve_display_filter(options.filter, viewport, rotation);
        let uniforms = display_uniforms(
            document, viewport, out_width, out_height, options, cosine, sine, filter,
        );
        let display_resources =
            self.display_resources
                .as_ref()
                .ok_or(GpuError::UnsupportedFeature {
                    feature: "display-resources",
                })?;
        self.queue
            .write_buffer(&display_resources.uniform, 0, bytes_of(&uniforms));
        Ok(())
    }

    /// Met à jour seulement les chunks sales du canevas résident et les
    /// régions correspondantes de la chaîne de mips, jusqu'au niveau
    /// `max_mip_level` requis par l'affichage courant.
    fn apply_partial_canvas_update(
        &mut self,
        document: &DocModel,
        canvas: &mut CachedCanvas,
        nodes: &[RenderNode],
        chunks: &[Rect],
        max_mip_level: u32,
    ) -> Result<u32, GpuError> {
        let format = self.pipelines.intermediate_format;
        let max_dimension = self.capabilities.max_texture_dimension_2d;
        self.texture_cache.begin_frame();
        let prepared = prepare_nodes(
            nodes,
            &mut self.texture_cache,
            &mut self.lut_cache,
            &self.device,
            &self.queue,
            max_dimension,
            &self.dummy_mask_view,
        )?;
        self.texture_cache.trim(MAX_RESIDENT_LAYER_TEXTURES);
        let required_depth = max_group_depth(&prepared) + 1;
        ensure_targets(
            &mut self.targets,
            &self.device,
            document.width,
            document.height,
            format,
            required_depth,
        );
        let seed = self.cache.ensure_transparent_seed(
            &self.device,
            &self.queue,
            document.width,
            document.height,
            format,
        );
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pixelity canvas partial update"),
            });
        let mut resources = FrameResources::default();
        for chunk in chunks {
            let clipped = chunk.clip(document.width, document.height);
            if clipped.is_empty() {
                continue;
            }
            let origin = wgpu::Origin3d {
                x: clipped.x.max(0) as u32,
                y: clipped.y.max(0) as u32,
                z: 0,
            };
            let extent = wgpu::Extent3d {
                width: clipped.width as u32,
                height: clipped.height as u32,
                depth_or_array_layers: 1,
            };
            copy_surface_region(
                &mut encoder,
                &seed.texture,
                &self.targets[0]._textures[0],
                origin,
                extent,
            );
            let current = encode_nodes(
                &self.device,
                &self.queue,
                &self.pipelines,
                &mut encoder,
                &self.targets,
                0,
                0,
                &prepared,
                &mut resources,
                None,
                None,
                &self.dummy_mask_view,
                Some(clipped),
            );
            copy_surface_region(
                &mut encoder,
                &self.targets[0]._textures[current],
                canvas.texture(),
                origin,
                extent,
            );
        }
        let mip_passes =
            canvas.encode_mip_update(&mut encoder, &self.pipelines, chunks, max_mip_level);
        self.queue.submit(std::iter::once(encoder.finish()));
        drop(resources);
        drop(seed);
        Ok(mip_passes)
    }

    /// Régénère paresseusement les niveaux de mip devenus nécessaires à
    /// l'affichage courant (zoom arrière ou changement de filtre) sans
    /// recomposer le canevas ni ses chunks.
    fn flush_pending_canvas_mips(&mut self, max_mip_level: u32) -> u32 {
        let Some(canvas) = self.canvas_cache.entry_canvas_mut() else {
            return 0;
        };
        if !canvas.has_pending_mips_up_to(max_mip_level) {
            return 0;
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pixelity canvas lazy mips"),
            });
        let passes = canvas.encode_mip_update(&mut encoder, &self.pipelines, &[], max_mip_level);
        if passes > 0 {
            self.queue.submit(std::iter::once(encoder.finish()));
            self.canvas_cache.record_mip_updates(passes);
        }
        passes
    }

    /// Prépare (ou réutilise) le canevas résident pour une frame de viewport.
    fn ensure_resident_canvas(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
        max_mip_level: u32,
    ) -> Result<ResidentCanvasState, GpuError> {
        let viewport = &request.viewport;
        let (out_width, out_height) = viewport.output_size();
        let max_dimension = self.capabilities.max_texture_dimension_2d;
        if out_width > max_dimension || out_height > max_dimension {
            return Err(GpuError::InvalidDimensions {
                width: out_width,
                height: out_height,
                max: max_dimension,
            });
        }
        let canvas_ok = canvas_eligible(document.width, document.height, max_dimension);
        if !canvas_ok {
            self.invalidate_resident_canvas();
            return Ok(ResidentCanvasState::Legacy);
        }
        // Pendant un drag sans dirty-rect exploitable, le chemin composition
        // directe avec checkpoints reste préféré au canevas document.
        if self.moving_layer.is_some() && request.dirty.is_empty() {
            // Si le canevas résident ne correspond pas déjà à l'état courant
            // (par ex. après une frame de drag composée sans mise à jour du
            // canevas), l'invalider pour éviter une mise à jour partielle sur
            // une base périmée.
            let inspection = inspect_document(document);
            let matches = self.canvas_cache.matches_fast(
                document.width,
                document.height,
                document.source_width,
                document.source_height,
                document.view,
                document.profile,
                document.revision,
                inspection.signature,
            );
            if !matches {
                self.invalidate_resident_canvas();
            }
            return Ok(ResidentCanvasState::Legacy);
        }
        let visible = viewport.doc_rect().clip(document.width, document.height);
        if visible.is_empty() {
            self.last_draw_count = 0;
            return Ok(ResidentCanvasState::Transparent);
        }
        let inspection = inspect_document(document);
        // Chemin rapide caméra seule : si la révision, l'identité
        // documentaire et l'empreinte structurelle (pointeurs de grilles et
        // propriétés de rendu inclus) correspondent au canevas résident, on
        // saute la préparation d'assets et la reconstruction du plan
        // canonique. Les mips paresseux éventuels restent rattrapés.
        if request.dirty.is_empty()
            && self.canvas_cache.matches_fast(
                document.width,
                document.height,
                document.source_width,
                document.source_height,
                document.view,
                document.profile,
                document.revision,
                inspection.signature,
            )
        {
            self.flush_pending_canvas_mips(max_mip_level);
            self.canvas_cache.record_hit();
            self.last_draw_count = 0;
            self.last_frame_used_canvas_cache = true;
            self.present_fast_plan_skips = self.present_fast_plan_skips.saturating_add(1);
            return Ok(ResidentCanvasState::Ready);
        }
        let canonical_viewport = Viewport::fit(
            document.width,
            document.height,
            document.width,
            document.height,
        );
        let canonical_plan = if inspection.needs_asset_cache {
            let (assets, source_space, masks) = self
                .asset_cache
                .prepare_with_source_space_and_masks(document);
            collect_plan(
                document,
                &canonical_viewport,
                assets,
                Some(masks),
                Some(source_space),
            )
        } else {
            // Aucun nœud ne produit d'asset préparé : la carte vide donne
            // exactement le même plan que `asset_cache.prepare`, sans allouer
            // ni cloner les clés du cache CPU.
            let assets = std::collections::BTreeMap::new();
            collect_plan(document, &canonical_viewport, &assets, None, None)
        };
        let (nodes, draw_count) = match canonical_plan {
            Ok(plan) => plan,
            Err(error) => {
                self.invalidate_resident_canvas();
                return Err(error);
            }
        };
        if nodes.is_empty() {
            self.invalidate_resident_canvas();
            self.last_draw_count = 0;
            return Ok(ResidentCanvasState::Transparent);
        }

        let hit = request.dirty.is_empty()
            && self.canvas_cache.matches(
                document.width,
                document.height,
                document.source_width,
                document.source_height,
                document.view,
                document.profile,
                document.revision,
                &nodes,
            );
        if hit {
            self.flush_pending_canvas_mips(max_mip_level);
            self.canvas_cache.record_hit();
            self.last_draw_count = 0;
            self.last_frame_used_canvas_cache = true;
            return Ok(ResidentCanvasState::Ready);
        }
        // Mise à jour par tuiles/mips si un canevas compatible existe et que
        // la zone sale ne couvre pas tout le canevas.
        if !request.dirty.is_empty() {
            let dirty_doc: Vec<Rect> = request
                .dirty
                .iter()
                .map(|rect| rect.clip(document.width, document.height))
                .filter(|rect| !rect.is_empty())
                .collect();
            if !dirty_doc.is_empty() {
                let grid = ChunkGrid::new(document.width, document.height);
                let (chunks, chunk_count) = grid.dirty_chunks(&dirty_doc);
                if !chunks.is_empty() && chunk_count < grid.total() {
                    if let Some((old_metadata, mut canvas)) = self.canvas_cache.take_compatible(
                        document.width,
                        document.height,
                        document.source_width,
                        document.source_height,
                        document.view,
                        document.profile,
                    ) {
                        match self.apply_partial_canvas_update(
                            document,
                            &mut canvas,
                            &nodes,
                            &chunks,
                            max_mip_level,
                        ) {
                            Ok(mip_passes) => {
                                let metadata = CanvasMetadata {
                                    width: old_metadata.width,
                                    height: old_metadata.height,
                                    source_width: old_metadata.source_width,
                                    source_height: old_metadata.source_height,
                                    view: old_metadata.view,
                                    profile: old_metadata.profile,
                                    revision: document.revision,
                                    canonical_nodes: nodes,
                                    document_signature: inspection.signature,
                                };
                                self.canvas_cache.store_updated(metadata, canvas);
                                self.canvas_cache.record_partial_update(mip_passes);
                                self.last_draw_count = draw_count;
                                self.last_frame_used_canvas_cache = true;
                                return Ok(ResidentCanvasState::Ready);
                            }
                            Err(error) => {
                                self.canvas_cache.store_updated(old_metadata, canvas);
                                return Err(error);
                            }
                        }
                    }
                }
            }
        }
        if self.moving_layer.is_some() {
            // Le rendu de cette frame passera par la composition directe (sans
            // mettre à jour le canevas résident) : invalider le canevas pour
            // qu'un pas suivant avec dirty partielle ne le mette pas à jour à
            // partir d'un état périmé (fantômes de calques/quadrillage).
            self.invalidate_resident_canvas();
            return Ok(ResidentCanvasState::Legacy);
        }
        // Libère l'ancien canevas et son bind group avant d'allouer le nouveau
        // (évite de doubler le pic mémoire GPU au changement de document).
        self.invalidate_resident_canvas();
        let canvas_width = document.width;
        let canvas_height = document.height;
        let format = self.pipelines.intermediate_format;
        let mut canvas: CachedCanvas = self.canvas_cache.build_canvas(
            &self.device,
            canvas_width,
            canvas_height,
            format,
            &self.pipelines,
        );
        self.texture_cache.begin_frame();
        let prepared = prepare_nodes(
            &nodes,
            &mut self.texture_cache,
            &mut self.lut_cache,
            &self.device,
            &self.queue,
            max_dimension,
            &self.dummy_mask_view,
        )?;
        self.texture_cache.trim(MAX_RESIDENT_LAYER_TEXTURES);
        let required_depth = max_group_depth(&prepared) + 1;
        ensure_targets(
            &mut self.targets,
            &self.device,
            canvas_width,
            canvas_height,
            format,
            required_depth,
        );
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pixelity canvas build"),
            });
        let mut resources = FrameResources::default();
        clear_target(
            &mut encoder,
            &self.targets[0].views[0],
            "pixelity clear canvas root",
        );
        let root_current = encode_nodes(
            &self.device,
            &self.queue,
            &self.pipelines,
            &mut encoder,
            &self.targets,
            0,
            0,
            &prepared,
            &mut resources,
            None,
            None,
            &self.dummy_mask_view,
            None,
        );
        let copy_bind_group = create_resolve_bind_group(
            &self.device,
            &self.pipelines.resolve_layout,
            &self.targets[0].views[root_current],
        );
        draw_fullscreen(
            &mut encoder,
            canvas.level_zero_view(),
            &self.pipelines.canvas_copy,
            &copy_bind_group,
            "pixelity canvas copy pass",
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
        );
        resources.bind_groups.push(copy_bind_group);
        let mip_passes = canvas.encode_mip_chain(&mut encoder, &self.pipelines);
        self.queue.submit(std::iter::once(encoder.finish()));
        drop(resources);
        let metadata = CanvasMetadata {
            width: canvas_width,
            height: canvas_height,
            source_width: document.source_width,
            source_height: document.source_height,
            view: document.view,
            profile: document.profile,
            revision: document.revision,
            canonical_nodes: nodes,
            document_signature: inspection.signature,
        };
        self.canvas_cache.store(metadata, canvas);
        self.canvas_cache.record_build(mip_passes);
        self.last_draw_count = draw_count;
        self.last_frame_used_canvas_cache = true;
        Ok(ResidentCanvasState::Ready)
    }

    /// Rendu d'une viewport via le canevas résident et sa passe d'affichage.
    ///
    /// Si le document tient dans le budget mémoire du canevas, la première
    /// frame compose le document à sa résolution puis génère la chaîne de
    /// mipmaps ; les frames suivantes qui ne changent que la caméra
    /// (x/y/largeur/hauteur/output) ne rejouent qu'une passe d'affichage.
    /// Un changement de contenu, de révision, de vue, de profil ou une zone
    /// sale non vide reconstruit le canevas. Un document hors budget ou un
    /// déplacement de calque actif retombe sur la composition/readback (ou la
    /// composition directe Legacy en présentation surface).
    pub fn render_viewport_cached(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
    ) -> Result<Frame, GpuError> {
        self.render_viewport_cached_with_options(document, request, &DisplayOptions::default())
    }

    /// Variante de [`Self::render_viewport_cached`] avec contrôle du filtre
    /// d'échantillonnage, de la rotation de vue et du damier de transparence.
    pub fn render_viewport_cached_with_options(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
        options: &DisplayOptions,
    ) -> Result<Frame, GpuError> {
        self.last_drag_cache_hit = false;
        self.last_frame_used_canvas_cache = false;
        let viewport = &request.viewport;
        let (out_width, out_height) = viewport.output_size();
        let max_dimension = self.capabilities.max_texture_dimension_2d;
        if out_width > max_dimension || out_height > max_dimension {
            return Err(GpuError::InvalidDimensions {
                width: out_width,
                height: out_height,
                max: max_dimension,
            });
        }
        let dirty = viewport_dirty_rects(viewport, &request.dirty, out_width, out_height);
        let rotation = options.rotation_degrees.to_radians();
        let max_mip_level = required_mip_level(options.filter, viewport, rotation);
        let pixel_bytes = (out_width as usize)
            .checked_mul(out_height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(GpuError::InvalidDimensions {
                width: out_width,
                height: out_height,
                max: max_dimension,
            })?;
        let premultiplied = self.premultiplied_output;
        let transparent = || Frame {
            width: out_width,
            height: out_height,
            pixels: vec![0u8; pixel_bytes],
            revision: document.revision,
            dirty: dirty.clone(),
            premultiplied,
        };
        match self.ensure_resident_canvas(document, request, max_mip_level)? {
            ResidentCanvasState::Legacy => self.render_frame(document, viewport, &request.dirty),
            ResidentCanvasState::Transparent => Ok(transparent()),
            ResidentCanvasState::Ready => self
                .display_cached_canvas(document, viewport, out_width, out_height, dirty, options),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn display_cached_canvas(
        &mut self,
        document: &DocModel,
        viewport: &Viewport,
        out_width: u32,
        out_height: u32,
        dirty: Vec<Rect>,
        options: &DisplayOptions,
    ) -> Result<Frame, GpuError> {
        let canvas_id = self
            .canvas_cache
            .sample_view_id()
            .ok_or(GpuError::UnsupportedFeature {
                feature: "resident-canvas",
            })?;
        let display_format = if self.premultiplied_output {
            wgpu::TextureFormat::Rgba8Unorm
        } else {
            wgpu::TextureFormat::Rgba8UnormSrgb
        };
        let padded_bytes_per_row =
            self.ensure_output_targets(out_width, out_height, display_format);
        self.ensure_display_resources(canvas_id)?;
        self.write_display_uniforms(
            document,
            viewport,
            out_width,
            out_height,
            options,
            options.rotation_degrees.to_radians(),
        )?;
        let display_resources =
            self.display_resources
                .as_ref()
                .ok_or(GpuError::UnsupportedFeature {
                    feature: "display-resources",
                })?;
        let output_target = self
            .output_target
            .as_ref()
            .ok_or(GpuError::UnsupportedFeature {
                feature: "output-target",
            })?;
        let readback_buffer = self.readback.as_ref().map(|(_, _, buffer)| buffer).ok_or(
            GpuError::UnsupportedFeature {
                feature: "readback-buffer",
            },
        )?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pixelity cached viewport frame"),
            });
        let display_pipeline = if self.premultiplied_output {
            &self.pipelines.display_premultiplied
        } else {
            &self.pipelines.display
        };
        draw_fullscreen(
            &mut encoder,
            &output_target.view,
            display_pipeline,
            &display_resources.bind_group,
            "pixelity display pass",
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
        );
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &output_target.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: readback_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(out_height),
                },
            },
            wgpu::Extent3d {
                width: out_width,
                height: out_height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        let pixels = readback_frame(
            &self.device,
            readback_buffer,
            out_width,
            out_height,
            padded_bytes_per_row,
        )?;
        Ok(Frame {
            width: out_width,
            height: out_height,
            pixels,
            revision: document.revision,
            dirty,
            premultiplied: self.premultiplied_output,
        })
    }

    /// Attache une surface de présentation directe (Android zéro-copie).
    ///
    /// Retourne `Ok(true)` si la surface est créée et configurée, `Ok(false)`
    /// si le fournisseur ou les formats sRGB ne conviennent pas (le chemin
    /// headless reste alors actif).
    pub fn try_attach_surface(
        &mut self,
        target: Box<dyn ViewportSurfaceTarget>,
        width: u32,
        height: u32,
    ) -> Result<bool, GpuError> {
        let max = self.capabilities.max_texture_dimension_2d;
        if width == 0 || height == 0 {
            return Ok(false);
        }
        if width > max || height > max {
            return Err(GpuError::InvalidDimensions { width, height, max });
        }
        let Some(provider) = ProviderWindow::from_target(target) else {
            return Ok(false);
        };
        let surface =
            self.instance
                .create_surface(provider)
                .map_err(|error| GpuError::Surface {
                    detail: error.to_string(),
                })?;
        let capabilities = surface.get_capabilities(&self.adapter);
        let Some(config) = configure_surface(&capabilities, width, height) else {
            return Ok(false);
        };
        surface.configure(&self.device, &config);
        let format = config.format;
        self.ensure_surface_display(format);
        self.surface = Some(AttachedSurface {
            surface,
            config,
            needs_configure: false,
        });
        Ok(true)
    }

    /// Reconfigure la surface attachée à une nouvelle taille physique.
    pub fn try_resize_surface(&mut self, width: u32, height: u32) -> Result<bool, GpuError> {
        let max = self.capabilities.max_texture_dimension_2d;
        if width == 0 || height == 0 {
            return Ok(false);
        }
        if width > max || height > max {
            return Err(GpuError::InvalidDimensions { width, height, max });
        }
        let device = &self.device;
        let Some(surface) = self.surface.as_mut() else {
            return Ok(false);
        };
        if surface.config.width == width
            && surface.config.height == height
            && !surface.needs_configure
        {
            return Ok(true);
        }
        surface.config.width = width;
        surface.config.height = height;
        surface.surface.configure(device, &surface.config);
        surface.needs_configure = false;
        Ok(true)
    }

    /// Détache et libère la surface de présentation directe.
    pub fn detach_surface(&mut self) {
        self.surface = None;
    }

    /// Vrai si une surface de présentation directe est attachée.
    pub fn has_surface(&self) -> bool {
        self.surface.is_some()
    }

    fn ensure_surface_display(&mut self, format: wgpu::TextureFormat) {
        ensure_surface_pipeline(
            &mut self.surface_display,
            &self.device,
            &self.pipelines,
            format,
            GpuPipelines::create_surface_display_pipeline,
        );
    }

    fn ensure_surface_checker(&mut self, format: wgpu::TextureFormat) {
        ensure_surface_pipeline(
            &mut self.surface_checker,
            &self.device,
            &self.pipelines,
            format,
            GpuPipelines::create_surface_checker_pipeline,
        );
    }

    /// Affiche uniquement le damier de transparence sur la surface (document
    /// vide ou transparent), via le pipeline de damier dédié, cohérent avec la
    /// passe d'affichage du canevas.
    fn draw_surface_empty_checkerboard(
        &self,
        target_view: &wgpu::TextureView,
        checker_pipeline: &wgpu::RenderPipeline,
    ) {
        let uniform = create_uniform_buffer(&self.device, CheckerUniforms::SIZE);
        let uniforms = CheckerUniforms {
            params: [SURFACE_CHECKER_SIZE, CHECKER_LIGHT, CHECKER_DARK, 0.0],
        };
        self.queue.write_buffer(&uniform, 0, bytes_of(&uniforms));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pixelity checker bind group"),
            layout: &self.pipelines.checker_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pixelity surface checkerboard"),
            });
        draw_fullscreen(
            &mut encoder,
            target_view,
            checker_pipeline,
            &bind_group,
            "pixelity checkerboard pass",
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        drop(bind_group);
        drop(uniform);
    }

    /// Compose directement la pile de calques dans la texture de surface, sans
    /// readback. Utilise les checkpoints de préfixe/suffixe du compositor
    /// incrémental : les calques inchangés ne sont pas recomposés pendant un
    /// drag ou une édition, et seuls les calques modifiés puis la passe
    /// d'affichage (damier compris) sont rejoués. Un document vide/transparent
    /// affiche le damier via le pipeline dédié.
    fn render_composition_to_surface(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
        target_view: &wgpu::TextureView,
        display_pipeline: &wgpu::RenderPipeline,
        checker_pipeline: &wgpu::RenderPipeline,
    ) -> Result<(u32, u32), GpuError> {
        self.last_frame_used_canvas_cache = false;
        let viewport = &request.viewport;
        let (out_width, out_height) = viewport.output_size();
        let max_dimension = self.capabilities.max_texture_dimension_2d;
        if out_width > max_dimension || out_height > max_dimension {
            return Err(GpuError::InvalidDimensions {
                width: out_width,
                height: out_height,
                max: max_dimension,
            });
        }
        self.last_drag_cache_hit = false;
        self.last_incremental = false;
        self.last_updated_chunks = 0;

        let visible = viewport.doc_rect().clip(document.width, document.height);
        if visible.is_empty() {
            self.draw_surface_empty_checkerboard(target_view, checker_pipeline);
            self.last_draw_count = 0;
            self.cache.record_empty();
            return Ok((out_width, out_height));
        }

        let (nodes, draw_count) = collect_document_plan(document, viewport, &mut self.asset_cache)?;
        self.last_draw_count = draw_count;
        if nodes.is_empty() {
            self.draw_surface_empty_checkerboard(target_view, checker_pipeline);
            self.cache.record_empty();
            return Ok((out_width, out_height));
        }

        let format = self.pipelines.intermediate_format;
        let ctx = CacheContext::new(document, viewport, format, out_width, out_height);
        self.texture_cache.begin_frame();
        let context_matches = self.cache.context.as_ref() == Some(&ctx);
        if !context_matches {
            self.cache.invalidate_context(&ctx);
        }
        let moving_index = self
            .moving_layer
            .as_deref()
            .and_then(|id| nodes.iter().position(|node| node.id() == id));
        let prefix_match = self.cache.find_prefix_best(&ctx, &nodes);
        let prefix_len = prefix_match.as_ref().map_or(0, |(len, _)| *len);

        let mut suffix_start = nodes.len();
        let mut use_suffix = false;
        let suffix_candidate = if let Some(index) = moving_index {
            (index + 1 < nodes.len()).then_some(index + 1)
        } else if context_matches && prefix_len < nodes.len() {
            let old_nodes = &self.cache.last_nodes;
            let mut matched = 0usize;
            while matched < nodes.len() && matched < old_nodes.len() {
                if same_render_node(
                    &old_nodes[old_nodes.len() - 1 - matched],
                    &nodes[nodes.len() - 1 - matched],
                ) {
                    matched += 1;
                } else {
                    break;
                }
            }
            (matched > 0 && matched < nodes.len()).then_some(nodes.len() - matched)
        } else {
            None
        };
        if let Some(candidate) = suffix_candidate {
            let start = candidate.max(prefix_len);
            if start < nodes.len()
                && nodes[start..]
                    .iter()
                    .all(RenderNode::cacheable_normal_suffix)
            {
                suffix_start = start;
                use_suffix = true;
            }
        }

        let mut suffix_surface = None;
        let mut new_suffix = None;
        if use_suffix {
            let suffix_nodes = &nodes[suffix_start..];
            if let Some(surface) = self.cache.find_suffix(&ctx, suffix_nodes) {
                suffix_surface = Some(surface);
            } else {
                let surface = build_isolated_surface(
                    &self.device,
                    &self.queue,
                    &self.pipelines,
                    &mut self.texture_cache,
                    &mut self.lut_cache,
                    suffix_nodes,
                    out_width,
                    out_height,
                    max_dimension,
                    &self.dummy_mask_view,
                    "pixelity suffix cache",
                )?;
                self.suffix_cache_builds = self.suffix_cache_builds.saturating_add(1);
                new_suffix = Some((suffix_nodes.to_vec(), surface.clone()));
                suffix_surface = Some(surface);
            }
        }
        if let Some(index) = moving_index {
            if index > 0 {
                if prefix_len < index {
                    self.drag_cache_builds = self.drag_cache_builds.saturating_add(1);
                }
                self.last_drag_cache_hit = true;
            } else if use_suffix {
                self.last_drag_cache_hit = true;
            }
        }

        let middle_end = if use_suffix {
            suffix_start
        } else {
            nodes.len()
        };
        let prepared_middle = prepare_nodes(
            &nodes[prefix_len..middle_end],
            &mut self.texture_cache,
            &mut self.lut_cache,
            &self.device,
            &self.queue,
            max_dimension,
            &self.dummy_mask_view,
        )?;
        self.texture_cache.trim(MAX_RESIDENT_LAYER_TEXTURES);
        let required_depth = max_group_depth(&prepared_middle) + 1;
        ensure_targets(
            &mut self.targets,
            &self.device,
            out_width,
            out_height,
            format,
            required_depth,
        );

        let mut middle_captures: Vec<Option<CachedSurface>> =
            Vec::with_capacity(prepared_middle.len());
        for offset in 0..prepared_middle.len() {
            let boundary = prefix_len + offset + 1;
            if self.cache.has_prefix(&ctx, &nodes[..boundary]) {
                middle_captures.push(None);
            } else {
                let surface = CachedSurface::new(
                    &self.device,
                    out_width,
                    out_height,
                    format,
                    "pixelity prefix checkpoint",
                );
                self.cache.prefix_builds = self.cache.prefix_builds.saturating_add(1);
                middle_captures.push(Some(surface));
            }
        }
        let mut final_capture = None;
        if use_suffix && !self.cache.has_prefix(&ctx, &nodes) {
            let surface = CachedSurface::new(
                &self.device,
                out_width,
                out_height,
                format,
                "pixelity prefix final",
            );
            self.cache.prefix_builds = self.cache.prefix_builds.saturating_add(1);
            final_capture = Some(surface);
        }

        {
            let device = &self.device;
            let queue = &self.queue;
            let pipelines = &self.pipelines;
            let targets = &self.targets;
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pixelity surface composition"),
            });
            let mut resources = FrameResources::default();
            let full_extent = wgpu::Extent3d {
                width: out_width,
                height: out_height,
                depth_or_array_layers: 1,
            };
            let mut current = 0usize;
            if prepared_middle.is_empty() {
                if let Some((_, prefix)) = prefix_match.as_ref() {
                    copy_surface_region(
                        &mut encoder,
                        &prefix.texture,
                        &targets[0]._textures[0],
                        wgpu::Origin3d::ZERO,
                        full_extent,
                    );
                } else {
                    clear_target(&mut encoder, &targets[0].views[0], "pixelity clear root");
                }
                current = 0;
            } else {
                if prefix_len == 0 {
                    clear_target(&mut encoder, &targets[0].views[0], "pixelity clear root");
                }
                for (offset, node) in prepared_middle.iter().enumerate() {
                    let initial_backdrop = if offset == 0 && prefix_len > 0 {
                        prefix_match.as_ref().map(|(_, surface)| &surface.view)
                    } else {
                        None
                    };
                    current = encode_prepared_node(
                        device,
                        queue,
                        pipelines,
                        &mut encoder,
                        targets,
                        0,
                        current,
                        node,
                        &mut resources,
                        initial_backdrop,
                        None,
                        &self.dummy_mask_view,
                        None,
                    );
                    if let Some(surface) = middle_captures[offset].as_ref() {
                        copy_surface_region(
                            &mut encoder,
                            &targets[0]._textures[current],
                            &surface.texture,
                            wgpu::Origin3d::ZERO,
                            full_extent,
                        );
                    }
                }
            }
            if let Some(suffix) = suffix_surface.as_ref() {
                current = draw_suffix_merge(
                    device,
                    queue,
                    pipelines,
                    &mut encoder,
                    &targets[0],
                    current,
                    &suffix.view,
                    &self.dummy_mask_view,
                    &mut resources,
                    None,
                );
                if let Some(surface) = final_capture.as_ref() {
                    copy_surface_region(
                        &mut encoder,
                        &targets[0]._textures[current],
                        &surface.texture,
                        wgpu::Origin3d::ZERO,
                        full_extent,
                    );
                }
            }
            let uniforms =
                composition_display_uniforms(out_width, out_height, out_width, out_height);
            draw_composition_display(
                &mut encoder,
                device,
                queue,
                pipelines,
                display_pipeline,
                target_view,
                &targets[0].views[current],
                &uniforms,
                &mut resources,
            );
            queue.submit(std::iter::once(encoder.finish()));
            drop(resources);
        }

        for (offset, capture) in middle_captures.into_iter().enumerate() {
            if let Some(surface) = capture {
                let boundary = prefix_len + offset + 1;
                self.cache.insert_prefix(&ctx, &nodes[..boundary], surface);
            }
        }
        if let Some(surface) = final_capture {
            self.cache.insert_prefix(&ctx, &nodes, surface);
        }
        if let Some((suffix_nodes, surface)) = new_suffix {
            self.cache.insert_suffix(&ctx, &suffix_nodes, surface);
        }
        self.cache.context = Some(ctx);
        self.cache.last_nodes = nodes;
        // La sortie directe surface n'alimente pas la cible intermédiaire
        // persistante du chemin readback incrémental.
        self.cache.output_valid = false;
        self.cache.output_context = None;
        self.last_updated_chunks = ChunkGrid::new(out_width, out_height).total();
        Ok((out_width, out_height))
    }

    /// Présente directement une frame sur la surface attachée sans readback.
    ///
    /// Les frames sans dirty-rect ni drag actif utilisent le canevas résident
    /// mipmappé (une passe d'affichage). Les frames de drag, d'édition ou les
    /// documents hors budget canevas composent directement la pile avec les
    /// checkpoints incrémentaux dans la texture de surface, puis affichent la
    /// cible composée via le pipeline d'affichage avec damier ; un document
    /// vide/transparent utilise le pipeline de damier dédié. Une panique de
    /// construction du canevas résident est rattrapée et bascule sur cette
    /// composition directe Legacy.
    pub fn try_present_viewport(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
    ) -> Result<ViewportPresent, GpuError> {
        let Some((format, surface_width, surface_height)) = self.surface.as_ref().map(|surface| {
            (
                surface.config.format,
                surface.config.width,
                surface.config.height,
            )
        }) else {
            return Ok(ViewportPresent::Fallback {
                reason: "surface_not_attached".to_string(),
            });
        };
        let (out_width, out_height) = request.viewport.output_size();
        if out_width != surface_width || out_height != surface_height {
            return Ok(ViewportPresent::Fallback {
                reason: "surface_size_mismatch".to_string(),
            });
        }
        let max_dimension = self.capabilities.max_texture_dimension_2d;
        if out_width > max_dimension || out_height > max_dimension {
            return Err(GpuError::InvalidDimensions {
                width: out_width,
                height: out_height,
                max: max_dimension,
            });
        }
        self.last_frame_used_canvas_cache = false;

        let present_options = DisplayOptions {
            // La surface Android est opaque : le damier est composé dans
            // le shader pour représenter la transparence du document.
            checkerboard: true,
            checker_size: 24.0,
            ..DisplayOptions::default()
        };
        let present_rotation = present_options.rotation_degrees.to_radians();
        let max_mip_level =
            required_mip_level(present_options.filter, &request.viewport, present_rotation);
        let use_resident = canvas_eligible(document.width, document.height, max_dimension);
        let resident_state = if use_resident {
            // Une erreur de validation/allocation pendant la construction du
            // canevas résident ne doit pas condamner toute la session : on
            // libère le canevas et on retombe sur la composition directe.
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.ensure_resident_canvas(document, request, max_mip_level)
            })) {
                Ok(Ok(state)) => state,
                Ok(Err(error)) => {
                    self.invalidate_resident_canvas();
                    return Err(error);
                }
                Err(_) => {
                    self.invalidate_resident_canvas();
                    ResidentCanvasState::Legacy
                }
            }
        } else {
            ResidentCanvasState::Legacy
        };

        let mut attempt = 0usize;
        let (surface_texture, suboptimal) = loop {
            let outcome = {
                let device = &self.device;
                let Some(surface) = self.surface.as_mut() else {
                    return Ok(ViewportPresent::Fallback {
                        reason: "surface_not_attached".to_string(),
                    });
                };
                if surface.needs_configure {
                    surface.surface.configure(device, &surface.config);
                    surface.needs_configure = false;
                }
                surface.surface.get_current_texture()
            };
            match outcome {
                wgpu::CurrentSurfaceTexture::Success(texture) => break (texture, false),
                wgpu::CurrentSurfaceTexture::Suboptimal(texture) => break (texture, true),
                wgpu::CurrentSurfaceTexture::Outdated if attempt == 0 => {
                    let device = &self.device;
                    if let Some(surface) = self.surface.as_mut() {
                        surface.surface.configure(device, &surface.config);
                        surface.needs_configure = false;
                    }
                    attempt += 1;
                }
                wgpu::CurrentSurfaceTexture::Outdated => {
                    return Ok(ViewportPresent::Fallback {
                        reason: "surface_outdated".to_string(),
                    });
                }
                wgpu::CurrentSurfaceTexture::Lost => {
                    self.surface = None;
                    return Ok(ViewportPresent::Fallback {
                        reason: "surface_lost".to_string(),
                    });
                }
                wgpu::CurrentSurfaceTexture::Timeout => {
                    return Ok(ViewportPresent::Fallback {
                        reason: "surface_timeout".to_string(),
                    });
                }
                wgpu::CurrentSurfaceTexture::Occluded => {
                    return Ok(ViewportPresent::Fallback {
                        reason: "surface_occluded".to_string(),
                    });
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    return Ok(ViewportPresent::Fallback {
                        reason: "surface_validation".to_string(),
                    });
                }
            }
        };

        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        match resident_state {
            ResidentCanvasState::Ready if use_resident => {
                self.ensure_surface_display(format);
                let canvas_id =
                    self.canvas_cache
                        .sample_view_id()
                        .ok_or(GpuError::UnsupportedFeature {
                            feature: "resident-canvas",
                        })?;
                self.ensure_display_resources(canvas_id)?;
                self.write_display_uniforms(
                    document,
                    &request.viewport,
                    out_width,
                    out_height,
                    &present_options,
                    present_rotation,
                )?;
                let display_resources =
                    self.display_resources
                        .as_ref()
                        .ok_or(GpuError::UnsupportedFeature {
                            feature: "display-resources",
                        })?;
                let display_pipeline = self
                    .surface_display
                    .as_ref()
                    .map(|(_, pipeline)| pipeline)
                    .ok_or(GpuError::Surface {
                        detail: "pipeline d'affichage de surface absent".to_string(),
                    })?;
                let mut encoder =
                    self.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("pixelity gpu present"),
                        });
                draw_fullscreen(
                    &mut encoder,
                    &view,
                    display_pipeline,
                    &display_resources.bind_group,
                    "pixelity surface display pass",
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                );
                self.queue.submit(std::iter::once(encoder.finish()));
                self.present_cache_hits = self.present_cache_hits.saturating_add(1);
            }
            ResidentCanvasState::Transparent if use_resident => {
                self.ensure_surface_checker(format);
                let pipeline = self
                    .surface_checker
                    .as_ref()
                    .map(|(_, pipeline)| pipeline)
                    .ok_or(GpuError::Surface {
                        detail: "pipeline de damier de surface absent".to_string(),
                    })?;
                self.draw_surface_empty_checkerboard(&view, pipeline);
            }
            _ => {
                self.ensure_surface_display(format);
                self.ensure_surface_checker(format);
                let display = self.surface_display.take().ok_or(GpuError::Surface {
                    detail: "pipeline d'affichage de surface absent".to_string(),
                })?;
                let checker = self.surface_checker.take().ok_or(GpuError::Surface {
                    detail: "pipeline de damier de surface absent".to_string(),
                })?;
                let outcome = self.render_composition_to_surface(
                    document, request, &view, &display.1, &checker.1,
                );
                self.surface_display = Some(display);
                self.surface_checker = Some(checker);
                outcome?;
            }
        }

        drop(view);
        self.queue.present(surface_texture);
        if suboptimal {
            if let Some(surface) = self.surface.as_mut() {
                surface.needs_configure = true;
            }
        }
        Ok(ViewportPresent::Presented {
            width: out_width,
            height: out_height,
            revision: document.revision,
        })
    }

    /// Rendu d'une viewport, retournant l'erreur GPU typée sans conversion.
    pub fn try_render_viewport(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
    ) -> Result<Frame, GpuError> {
        self.render_frame(document, &request.viewport, &request.dirty)
    }

    fn render_frame(
        &mut self,
        document: &DocModel,
        viewport: &Viewport,
        doc_dirty: &[Rect],
    ) -> Result<Frame, GpuError> {
        self.last_frame_used_canvas_cache = false;
        let (out_width, out_height) = viewport.output_size();
        let max_dimension = self.capabilities.max_texture_dimension_2d;
        if out_width > max_dimension || out_height > max_dimension {
            return Err(GpuError::InvalidDimensions {
                width: out_width,
                height: out_height,
                max: max_dimension,
            });
        }
        let dirty = viewport_dirty_rects(viewport, doc_dirty, out_width, out_height);
        self.last_drag_cache_hit = false;
        self.last_incremental = false;
        self.last_updated_chunks = 0;
        let pixel_bytes = (out_width as usize)
            .checked_mul(out_height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(GpuError::InvalidDimensions {
                width: out_width,
                height: out_height,
                max: max_dimension,
            })?;
        let premultiplied = self.premultiplied_output;
        let transparent = || Frame {
            width: out_width,
            height: out_height,
            pixels: vec![0u8; pixel_bytes],
            revision: document.revision,
            dirty: dirty.clone(),
            premultiplied,
        };
        let visible = viewport.doc_rect().clip(document.width, document.height);
        if visible.is_empty() {
            self.last_draw_count = 0;
            self.cache.record_empty();
            return Ok(transparent());
        }

        let (nodes, draw_count) = collect_document_plan(document, viewport, &mut self.asset_cache)?;
        self.last_draw_count = draw_count;
        if nodes.is_empty() {
            self.cache.record_empty();
            return Ok(transparent());
        }

        let format = self.pipelines.intermediate_format;
        let ctx = CacheContext::new(document, viewport, format, out_width, out_height);
        self.texture_cache.begin_frame();
        let grid = ChunkGrid::new(out_width, out_height);
        let (dirty_rects, dirty_chunk_count) = grid.dirty_chunks(&dirty);
        let context_matches = self.cache.context.as_ref() == Some(&ctx);
        if !context_matches {
            self.cache.invalidate_context(&ctx);
        }
        let moving_index = self
            .moving_layer
            .as_deref()
            .and_then(|id| nodes.iter().position(|node| node.id() == id));

        // Préfixe réutilisable : plus long checkpoint dont la séquence de
        // nœuds correspond exactement à un préfixe de la pile courante.
        let prefix_match = self.cache.find_prefix_best(&ctx, &nodes);
        let prefix_len = prefix_match.as_ref().map_or(0, |(len, _)| *len);

        // Suffixe réutilisable : au-dessus du calque déplacé (comportement
        // historique du drag), ou suffixe inchangé de la frame précédente
        // lorsqu'il est entièrement composable en Normal.
        let mut suffix_start = nodes.len();
        let mut use_suffix = false;
        let suffix_candidate = if let Some(index) = moving_index {
            (index + 1 < nodes.len()).then_some(index + 1)
        } else if context_matches && prefix_len < nodes.len() {
            let old_nodes = &self.cache.last_nodes;
            let mut matched = 0usize;
            while matched < nodes.len() && matched < old_nodes.len() {
                if same_render_node(
                    &old_nodes[old_nodes.len() - 1 - matched],
                    &nodes[nodes.len() - 1 - matched],
                ) {
                    matched += 1;
                } else {
                    break;
                }
            }
            (matched > 0 && matched < nodes.len()).then_some(nodes.len() - matched)
        } else {
            None
        };
        if let Some(candidate) = suffix_candidate {
            let start = candidate.max(prefix_len);
            if start < nodes.len()
                && nodes[start..]
                    .iter()
                    .all(RenderNode::cacheable_normal_suffix)
            {
                suffix_start = start;
                use_suffix = true;
            }
        }

        let mut suffix_surface = None;
        let mut new_suffix = None;
        if use_suffix {
            let suffix_nodes = &nodes[suffix_start..];
            if let Some(surface) = self.cache.find_suffix(&ctx, suffix_nodes) {
                suffix_surface = Some(surface);
            } else {
                let surface = build_isolated_surface(
                    &self.device,
                    &self.queue,
                    &self.pipelines,
                    &mut self.texture_cache,
                    &mut self.lut_cache,
                    suffix_nodes,
                    out_width,
                    out_height,
                    max_dimension,
                    &self.dummy_mask_view,
                    "pixelity suffix cache",
                )?;
                self.suffix_cache_builds = self.suffix_cache_builds.saturating_add(1);
                new_suffix = Some((suffix_nodes.to_vec(), surface.clone()));
                suffix_surface = Some(surface);
            }
        }

        if let Some(index) = moving_index {
            if index > 0 {
                if prefix_len < index {
                    self.drag_cache_builds = self.drag_cache_builds.saturating_add(1);
                }
                self.last_drag_cache_hit = true;
            } else if use_suffix {
                self.last_drag_cache_hit = true;
            }
        }

        let prev_final = if context_matches && !self.cache.last_nodes.is_empty() {
            self.cache.find_last_prefix_exact(&ctx)
        } else {
            None
        };
        // Mise à jour partielle par chunks sales uniquement quand un dirty
        // partiel est fourni et que la frame précédente est réutilisable
        // dans exactement le même contexte de rendu.
        let can_partial = !doc_dirty.is_empty()
            && dirty_chunk_count < grid.total()
            && context_matches
            && self.cache.output_valid
            && self.cache.output_context.as_ref() == Some(&ctx)
            && prev_final.is_some();
        let middle_end = if use_suffix {
            suffix_start
        } else {
            nodes.len()
        };
        let prepared_middle = prepare_nodes(
            &nodes[prefix_len..middle_end],
            &mut self.texture_cache,
            &mut self.lut_cache,
            &self.device,
            &self.queue,
            max_dimension,
            &self.dummy_mask_view,
        )?;
        self.texture_cache.trim(MAX_RESIDENT_LAYER_TEXTURES);

        let required_depth = max_group_depth(&prepared_middle) + 1;
        ensure_targets(
            &mut self.targets,
            &self.device,
            out_width,
            out_height,
            format,
            required_depth,
        );
        let output_format = if self.premultiplied_output {
            wgpu::TextureFormat::Rgba8Unorm
        } else {
            wgpu::TextureFormat::Rgba8UnormSrgb
        };
        let padded_bytes_per_row = self.ensure_output_targets(out_width, out_height, output_format);

        let mut middle_captures: Vec<Option<CachedSurface>> =
            Vec::with_capacity(prepared_middle.len());
        let mut final_capture: Option<CachedSurface> = None;
        let mut final_capture_partial: Option<CachedSurface> = None;
        if can_partial {
            if !self.cache.has_prefix(&ctx, &nodes) {
                let surface = CachedSurface::new(
                    &self.device,
                    out_width,
                    out_height,
                    format,
                    "pixelity incremental final",
                );
                self.cache.prefix_builds = self.cache.prefix_builds.saturating_add(1);
                final_capture_partial = Some(surface);
            }
        } else {
            for offset in 0..prepared_middle.len() {
                let boundary = prefix_len + offset + 1;
                if self.cache.has_prefix(&ctx, &nodes[..boundary]) {
                    middle_captures.push(None);
                } else {
                    let surface = CachedSurface::new(
                        &self.device,
                        out_width,
                        out_height,
                        format,
                        "pixelity prefix checkpoint",
                    );
                    self.cache.prefix_builds = self.cache.prefix_builds.saturating_add(1);
                    middle_captures.push(Some(surface));
                }
            }
            if use_suffix && !self.cache.has_prefix(&ctx, &nodes) {
                let surface = CachedSurface::new(
                    &self.device,
                    out_width,
                    out_height,
                    format,
                    "pixelity prefix final",
                );
                self.cache.prefix_builds = self.cache.prefix_builds.saturating_add(1);
                final_capture = Some(surface);
            }
        }
        let seed_surface = if can_partial && prefix_len == 0 {
            Some(self.cache.ensure_transparent_seed(
                &self.device,
                &self.queue,
                out_width,
                out_height,
                format,
            ))
        } else {
            None
        };

        let readback_buffer = self
            .readback
            .as_ref()
            .map(|(_, _, buffer)| buffer.clone())
            .ok_or(GpuError::UnsupportedFeature {
                feature: "readback-buffer",
            })?;
        let mut root_current = 0usize;
        {
            let device = &self.device;
            let queue = &self.queue;
            let pipelines = &self.pipelines;
            let targets = &self.targets;
            let output_target =
                self.output_target
                    .as_ref()
                    .ok_or(GpuError::UnsupportedFeature {
                        feature: "output-target",
                    })?;
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pixelity gpu frame"),
            });
            let mut resources = FrameResources::default();

            if can_partial {
                let old_final = prev_final.as_ref().expect("frame précédente");
                let full_extent = wgpu::Extent3d {
                    width: out_width,
                    height: out_height,
                    depth_or_array_layers: 1,
                };
                for destination in &targets[0]._textures {
                    copy_surface_region(
                        &mut encoder,
                        &old_final.texture,
                        destination,
                        wgpu::Origin3d::ZERO,
                        full_extent,
                    );
                }
                let seed_texture = if prefix_len > 0 {
                    &prefix_match.as_ref().expect("préfixe").1.texture
                } else {
                    &seed_surface.as_ref().expect("graine transparente").texture
                };
                for rect in &dirty_rects {
                    let origin = wgpu::Origin3d {
                        x: rect.x.max(0) as u32,
                        y: rect.y.max(0) as u32,
                        z: 0,
                    };
                    let extent = wgpu::Extent3d {
                        width: rect.width.max(0) as u32,
                        height: rect.height.max(0) as u32,
                        depth_or_array_layers: 1,
                    };
                    for destination in &targets[0]._textures {
                        copy_surface_region(
                            &mut encoder,
                            seed_texture,
                            destination,
                            origin,
                            extent,
                        );
                    }
                }
                for rect in &dirty_rects {
                    let current = encode_nodes(
                        device,
                        queue,
                        pipelines,
                        &mut encoder,
                        targets,
                        0,
                        0,
                        &prepared_middle,
                        &mut resources,
                        None,
                        None,
                        &self.dummy_mask_view,
                        Some(*rect),
                    );
                    let current = if let Some(suffix) = suffix_surface.as_ref() {
                        draw_suffix_merge(
                            device,
                            queue,
                            pipelines,
                            &mut encoder,
                            &targets[0],
                            current,
                            &suffix.view,
                            &self.dummy_mask_view,
                            &mut resources,
                            Some(*rect),
                        )
                    } else {
                        current
                    };
                    root_current = current;
                }
                if let Some(surface) = final_capture_partial.as_ref() {
                    copy_surface_region(
                        &mut encoder,
                        &targets[0]._textures[root_current],
                        &surface.texture,
                        wgpu::Origin3d::ZERO,
                        full_extent,
                    );
                }
                let resolve_bind_group = create_resolve_bind_group(
                    device,
                    &pipelines.resolve_layout,
                    &targets[0].views[root_current],
                );
                let resolve_pipeline = if self.premultiplied_output {
                    &pipelines.resolve_premultiplied
                } else {
                    &pipelines.resolve
                };
                for rect in &dirty_rects {
                    draw_fullscreen_with_scissor(
                        &mut encoder,
                        &output_target.view,
                        resolve_pipeline,
                        &resolve_bind_group,
                        "pixelity resolve incremental",
                        wgpu::LoadOp::Load,
                        Some(*rect),
                    );
                }
                resources.bind_groups.push(resolve_bind_group);
                self.last_incremental = true;
                self.last_updated_chunks = dirty_chunk_count;
            } else {
                let full_extent = wgpu::Extent3d {
                    width: out_width,
                    height: out_height,
                    depth_or_array_layers: 1,
                };
                let mut current = 0usize;
                if prepared_middle.is_empty() {
                    if let Some((_, prefix)) = prefix_match.as_ref() {
                        copy_surface_region(
                            &mut encoder,
                            &prefix.texture,
                            &targets[0]._textures[0],
                            wgpu::Origin3d::ZERO,
                            full_extent,
                        );
                    } else {
                        clear_target(&mut encoder, &targets[0].views[0], "pixelity clear root");
                    }
                    current = 0;
                } else {
                    if prefix_len == 0 {
                        clear_target(&mut encoder, &targets[0].views[0], "pixelity clear root");
                    }
                    for (offset, node) in prepared_middle.iter().enumerate() {
                        let initial_backdrop = if offset == 0 && prefix_len > 0 {
                            prefix_match.as_ref().map(|(_, surface)| &surface.view)
                        } else {
                            None
                        };
                        current = encode_prepared_node(
                            device,
                            queue,
                            pipelines,
                            &mut encoder,
                            targets,
                            0,
                            current,
                            node,
                            &mut resources,
                            initial_backdrop,
                            None,
                            &self.dummy_mask_view,
                            None,
                        );
                        if let Some(surface) = middle_captures[offset].as_ref() {
                            copy_surface_region(
                                &mut encoder,
                                &targets[0]._textures[current],
                                &surface.texture,
                                wgpu::Origin3d::ZERO,
                                full_extent,
                            );
                        }
                    }
                }
                if let Some(suffix) = suffix_surface.as_ref() {
                    current = draw_suffix_merge(
                        device,
                        queue,
                        pipelines,
                        &mut encoder,
                        &targets[0],
                        current,
                        &suffix.view,
                        &self.dummy_mask_view,
                        &mut resources,
                        None,
                    );
                    if let Some(surface) = final_capture.as_ref() {
                        copy_surface_region(
                            &mut encoder,
                            &targets[0]._textures[current],
                            &surface.texture,
                            wgpu::Origin3d::ZERO,
                            full_extent,
                        );
                    }
                }
                root_current = current;
                let resolve_bind_group = create_resolve_bind_group(
                    device,
                    &pipelines.resolve_layout,
                    &targets[0].views[root_current],
                );
                let resolve_pipeline = if self.premultiplied_output {
                    &pipelines.resolve_premultiplied
                } else {
                    &pipelines.resolve
                };
                draw_fullscreen(
                    &mut encoder,
                    &output_target.view,
                    resolve_pipeline,
                    &resolve_bind_group,
                    "pixelity resolve pass",
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                );
                resources.bind_groups.push(resolve_bind_group);
                self.last_updated_chunks = grid.total();
            }

            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &output_target.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback_buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(padded_bytes_per_row),
                        rows_per_image: Some(out_height),
                    },
                },
                wgpu::Extent3d {
                    width: out_width,
                    height: out_height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit(std::iter::once(encoder.finish()));
            drop(resources);
        }

        if let Some(surface) = final_capture_partial {
            self.cache.insert_prefix(&ctx, &nodes, surface);
        }
        for (offset, capture) in middle_captures.into_iter().enumerate() {
            if let Some(surface) = capture {
                let boundary = prefix_len + offset + 1;
                self.cache.insert_prefix(&ctx, &nodes[..boundary], surface);
            }
        }
        if let Some(surface) = final_capture {
            self.cache.insert_prefix(&ctx, &nodes, surface);
        }
        if let Some((suffix_nodes, surface)) = new_suffix {
            self.cache.insert_suffix(&ctx, &suffix_nodes, surface);
        }
        self.cache.context = Some(ctx.clone());
        self.cache.last_nodes = nodes;
        self.cache.output_valid = true;
        self.cache.output_context = Some(ctx);

        let pixels = readback_frame(
            &self.device,
            &readback_buffer,
            out_width,
            out_height,
            padded_bytes_per_row,
        )?;

        Ok(Frame {
            width: out_width,
            height: out_height,
            pixels,
            revision: document.revision,
            dirty,
            premultiplied: self.premultiplied_output,
        })
    }
}

impl Renderer for GpuRenderer {
    fn render_viewport(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
    ) -> PortResult<Frame> {
        self.render_frame(document, &request.viewport, &request.dirty)
            .map_err(SessionError::from)
    }

    fn render_document(&mut self, document: &DocModel) -> PortResult<Frame> {
        if document.width == 0 || document.height == 0 {
            return Ok(Frame {
                width: document.width,
                height: document.height,
                pixels: Vec::new(),
                revision: document.revision,
                dirty: Vec::new(),
                premultiplied: self.premultiplied_output,
            });
        }
        let viewport = Viewport::fit(
            document.width,
            document.height,
            document.width,
            document.height,
        );
        self.render_frame(document, &viewport, &[])
            .map_err(SessionError::from)
    }

    fn set_moving_layer(&mut self, layer_id: Option<&str>) {
        let next = layer_id.map(str::to_string);
        if self.moving_layer != next {
            self.moving_layer = next;
        }
    }

    fn set_premultiplied_output(&mut self, enabled: bool) {
        if self.premultiplied_output != enabled {
            self.premultiplied_output = enabled;
            // Format de sortie et cache incrémental (contexte de sortie) changent.
            self.output_target = None;
            self.cache.record_empty();
        }
    }

    fn diagnostics(&self) -> RendererDiagnostics {
        let backend = format!("{:?}", self.capabilities.backend).to_lowercase();
        RendererDiagnostics::gpu(
            Some(self.capabilities.adapter_name.clone()),
            Some(backend),
            RendererCapabilities {
                max_texture_dimension_2d: self.capabilities.max_texture_dimension_2d,
                supports_compute: false,
                supports_external_surface: true,
            },
        )
    }

    fn supports_direct_presentation(&self) -> bool {
        true
    }

    fn attach_viewport_surface(
        &mut self,
        target: Box<dyn ViewportSurfaceTarget>,
        width: u32,
        height: u32,
    ) -> PortResult<bool> {
        self.try_attach_surface(target, width, height)
            .map_err(SessionError::from)
    }

    fn resize_viewport_surface(&mut self, width: u32, height: u32) -> PortResult<bool> {
        self.try_resize_surface(width, height)
            .map_err(SessionError::from)
    }

    fn detach_viewport_surface(&mut self) {
        self.detach_surface();
    }

    fn has_viewport_surface(&self) -> bool {
        self.has_surface()
    }

    fn present_viewport(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
    ) -> PortResult<ViewportPresent> {
        self.try_present_viewport(document, request)
            .map_err(SessionError::from)
    }
}

#[derive(Default)]
struct FrameResources {
    uniform_buffers: Vec<wgpu::Buffer>,
    bind_groups: Vec<wgpu::BindGroup>,
    /// Cibles temporaires de calcul des masques d'écrêtage (alpha isolé de la
    /// base d'une grappe écrêtée), conservées jusqu'à la soumission.
    scratch_targets: Vec<PingPongTargets>,
}

#[allow(clippy::too_many_arguments)]
fn encode_nodes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipelines: &GpuPipelines,
    encoder: &mut wgpu::CommandEncoder,
    targets: &[PingPongTargets],
    depth: usize,
    mut current: usize,
    nodes: &[PreparedNode],
    resources: &mut FrameResources,
    initial_backdrop: Option<&wgpu::TextureView>,
    clip_view: Option<&wgpu::TextureView>,
    dummy_mask_view: &wgpu::TextureView,
    scissor: Option<Rect>,
) -> usize {
    let mut first = true;
    for node in nodes {
        let backdrop_override = if first && depth == 0 {
            initial_backdrop
        } else {
            None
        };
        first = false;
        current = encode_prepared_node(
            device,
            queue,
            pipelines,
            encoder,
            targets,
            depth,
            current,
            node,
            resources,
            backdrop_override,
            clip_view,
            dummy_mask_view,
            scissor,
        );
    }
    current
}

#[allow(clippy::too_many_arguments)]
fn encode_prepared_node(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipelines: &GpuPipelines,
    encoder: &mut wgpu::CommandEncoder,
    targets: &[PingPongTargets],
    depth: usize,
    current: usize,
    node: &PreparedNode,
    resources: &mut FrameResources,
    backdrop_override: Option<&wgpu::TextureView>,
    clip_view: Option<&wgpu::TextureView>,
    dummy_mask_view: &wgpu::TextureView,
    scissor: Option<Rect>,
) -> usize {
    let backdrop_view = backdrop_override.unwrap_or(&targets[depth].views[current]);
    let clip_texture = clip_view.unwrap_or(dummy_mask_view);
    match node {
        PreparedNode::Layer {
            uniforms,
            content_view,
            mask_view,
        } => {
            let output = 1 - current;
            let uniform = create_uniform_buffer(device, LayerUniforms::SIZE);
            queue.write_buffer(&uniform, 0, bytes_of(uniforms));
            let bind_group = create_composition_bind_group(
                device,
                &pipelines.composition_layout,
                &uniform,
                backdrop_view,
                content_view,
                mask_view,
                clip_texture,
            );
            draw_fullscreen_with_scissor(
                encoder,
                &targets[depth].views[output],
                &pipelines.composition,
                &bind_group,
                "pixelity layer pass",
                wgpu::LoadOp::Load,
                scissor,
            );
            resources.uniform_buffers.push(uniform);
            resources.bind_groups.push(bind_group);
            output
        }
        PreparedNode::Adjustment {
            uniforms,
            mask_view,
            lut_view,
        } => {
            let output = 1 - current;
            let uniform = create_uniform_buffer(device, AdjustmentUniforms::SIZE);
            queue.write_buffer(&uniform, 0, bytes_of(uniforms));
            let bind_group = create_adjustment_bind_group(
                device,
                &pipelines.adjustment_layout,
                &uniform,
                backdrop_view,
                mask_view,
                lut_view,
                clip_texture,
            );
            draw_fullscreen_with_scissor(
                encoder,
                &targets[depth].views[output],
                &pipelines.adjustment,
                &bind_group,
                "pixelity adjustment pass",
                wgpu::LoadOp::Load,
                scissor,
            );
            resources.uniform_buffers.push(uniform);
            resources.bind_groups.push(bind_group);
            output
        }
        PreparedNode::Group {
            uniforms,
            mask_view,
            children,
        } => {
            let inner_depth = depth + 1;
            clear_target(
                encoder,
                &targets[inner_depth].views[0],
                "pixelity clear group",
            );
            // Comme le compositeur CPU, l'écrêtage d'un groupe isolé s'applique
            // à ses enfants (chaque source est pondérée), pas à la fusion du
            // groupe isolé lui-même : la passe de groupe reçoit le masque neutre.
            let inner_current = encode_nodes(
                device,
                queue,
                pipelines,
                encoder,
                targets,
                inner_depth,
                0,
                children,
                resources,
                None,
                clip_view,
                dummy_mask_view,
                scissor,
            );
            let output = 1 - current;
            let uniform = create_uniform_buffer(device, GroupUniforms::SIZE);
            queue.write_buffer(&uniform, 0, bytes_of(uniforms));
            let bind_group = create_group_bind_group(
                device,
                &pipelines.group_layout,
                &uniform,
                backdrop_view,
                &targets[inner_depth].views[inner_current],
                mask_view,
                dummy_mask_view,
            );
            draw_fullscreen_with_scissor(
                encoder,
                &targets[depth].views[output],
                &pipelines.group,
                &bind_group,
                "pixelity group pass",
                wgpu::LoadOp::Load,
                scissor,
            );
            resources.uniform_buffers.push(uniform);
            resources.bind_groups.push(bind_group);
            output
        }
        PreparedNode::Clipped { base, clipped } => {
            // Alpha isolé de la base : rendu sur transparence, sans écrêtage
            // hérité (contrat `composite_children` côté CPU), dans une cible
            // temporaire dédiée qui sert de facteur de masque aux calques
            // écrêtés au-dessus.
            let width = targets[depth].width;
            let height = targets[depth].height;
            let mut scratch = Vec::new();
            ensure_targets(
                &mut scratch,
                device,
                width,
                height,
                pipelines.intermediate_format,
                prepared_node_depth(base.as_ref()) + 1,
            );
            clear_target(encoder, &scratch[0].views[0], "pixelity clear clip base");
            let scratch_current = encode_prepared_node(
                device,
                queue,
                pipelines,
                encoder,
                &scratch,
                0,
                0,
                base.as_ref(),
                resources,
                None,
                None,
                dummy_mask_view,
                scissor,
            );
            let base_alpha_view = scratch[0].views[scratch_current].clone();
            resources.scratch_targets.extend(scratch);

            let mut output = encode_prepared_node(
                device,
                queue,
                pipelines,
                encoder,
                targets,
                depth,
                current,
                base.as_ref(),
                resources,
                backdrop_override,
                clip_view,
                dummy_mask_view,
                scissor,
            );
            for node in clipped {
                output = encode_prepared_node(
                    device,
                    queue,
                    pipelines,
                    encoder,
                    targets,
                    depth,
                    output,
                    node,
                    resources,
                    None,
                    Some(&base_alpha_view),
                    dummy_mask_view,
                    scissor,
                );
            }
            output
        }
        PreparedNode::Flat { children } => {
            let mut first = true;
            let mut output = current;
            for child in children {
                let child_backdrop = if first { backdrop_override } else { None };
                first = false;
                output = encode_prepared_node(
                    device,
                    queue,
                    pipelines,
                    encoder,
                    targets,
                    depth,
                    output,
                    child,
                    resources,
                    child_backdrop,
                    clip_view,
                    dummy_mask_view,
                    scissor,
                );
            }
            output
        }
    }
}

fn clear_target(encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, label: &str) {
    let color_attachment = Some(wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            store: wgpu::StoreOp::Store,
        },
    });
    let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[color_attachment],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
}

fn draw_fullscreen(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
    label: &str,
    load: wgpu::LoadOp<wgpu::Color>,
) {
    draw_fullscreen_with_scissor(encoder, view, pipeline, bind_group, label, load, None);
}

fn draw_fullscreen_with_scissor(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
    label: &str,
    load: wgpu::LoadOp<wgpu::Color>,
    scissor: Option<Rect>,
) {
    let color_attachment = Some(wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load,
            store: wgpu::StoreOp::Store,
        },
    });
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[color_attachment],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    if let Some(rect) = scissor {
        if rect.width > 0 && rect.height > 0 {
            pass.set_scissor_rect(
                rect.x.max(0) as u32,
                rect.y.max(0) as u32,
                rect.width as u32,
                rect.height as u32,
            );
        }
    }
    pass.set_bind_group(0, bind_group, &[]);
    pass.draw(0..3, 0..1);
}

#[allow(clippy::too_many_arguments)]
fn draw_suffix_merge(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipelines: &GpuPipelines,
    encoder: &mut wgpu::CommandEncoder,
    targets: &PingPongTargets,
    current: usize,
    suffix_view: &wgpu::TextureView,
    dummy_mask_view: &wgpu::TextureView,
    resources: &mut FrameResources,
    scissor: Option<Rect>,
) -> usize {
    let output = 1 - current;
    let uniform = create_uniform_buffer(device, GroupUniforms::SIZE);
    let uniforms = GroupUniforms {
        mask_row_x: [0.0; 4],
        mask_row_y: [0.0; 4],
        params: [0.0, 0.0, 1.0, 1.0],
        flags: [0.0, 0.0, 0.0, 0.0],
        mask_params: [1.0, 0.0, 0.0, 0.0],
    };
    queue.write_buffer(&uniform, 0, bytes_of(&uniforms));
    let bind_group = create_group_bind_group(
        device,
        &pipelines.group_layout,
        &uniform,
        &targets.views[current],
        suffix_view,
        dummy_mask_view,
        dummy_mask_view,
    );
    draw_fullscreen_with_scissor(
        encoder,
        &targets.views[output],
        &pipelines.group,
        &bind_group,
        "pixelity suffix pass",
        wgpu::LoadOp::Load,
        scissor,
    );
    resources.uniform_buffers.push(uniform);
    resources.bind_groups.push(bind_group);
    output
}

fn copy_surface_region(
    encoder: &mut wgpu::CommandEncoder,
    source: &wgpu::Texture,
    destination: &wgpu::Texture,
    origin: wgpu::Origin3d,
    extent: wgpu::Extent3d,
) {
    encoder.copy_texture_to_texture(
        wgpu::TexelCopyTextureInfo {
            texture: source,
            mip_level: 0,
            origin,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyTextureInfo {
            texture: destination,
            mip_level: 0,
            origin,
            aspect: wgpu::TextureAspect::All,
        },
        extent,
    );
}

/// Compose une suite de nœuds isolée sur transparence dans une surface aux
/// dimensions de sortie données.
#[allow(clippy::too_many_arguments)]
fn build_isolated_surface(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipelines: &GpuPipelines,
    texture_cache: &mut TextureCache,
    lut_cache: &mut AdjustmentLutCache,
    nodes: &[RenderNode],
    width: u32,
    height: u32,
    max_dimension: u32,
    dummy_mask_view: &wgpu::TextureView,
    label: &str,
) -> Result<CachedSurface, GpuError> {
    let prepared = prepare_nodes(
        nodes,
        texture_cache,
        lut_cache,
        device,
        queue,
        max_dimension,
        dummy_mask_view,
    )?;
    let required_depth = max_group_depth(&prepared) + 1;
    let mut targets = Vec::new();
    ensure_targets(
        &mut targets,
        device,
        width,
        height,
        pipelines.intermediate_format,
        required_depth,
    );
    let surface = CachedSurface::new(device, width, height, pipelines.intermediate_format, label);
    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
    let mut resources = FrameResources::default();
    clear_target(&mut encoder, &targets[0].views[0], label);
    let current = encode_nodes(
        device,
        queue,
        pipelines,
        &mut encoder,
        &targets,
        0,
        0,
        &prepared,
        &mut resources,
        None,
        None,
        dummy_mask_view,
        None,
    );
    encoder.copy_texture_to_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &targets[0]._textures[current],
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyTextureInfo {
            texture: &surface.texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(std::iter::once(encoder.finish()));
    drop(resources);
    Ok(surface)
}

fn ensure_targets(
    targets: &mut Vec<PingPongTargets>,
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    required: usize,
) {
    let size_changed = targets
        .first()
        .is_some_and(|target| target.width != width || target.height != height);
    if size_changed {
        targets.clear();
    }
    while targets.len() < required {
        targets.push(PingPongTargets::new(device, width, height, format));
    }
}

/// Convertit des rectangles sales du document en coordonnées de sortie écran.
fn viewport_dirty_rects(
    viewport: &Viewport,
    dirty: &[Rect],
    out_width: u32,
    out_height: u32,
) -> Vec<Rect> {
    let output = Rect::from_size(out_width, out_height);
    if dirty.is_empty() {
        return vec![output];
    }
    let step_x = viewport.step_x();
    let step_y = viewport.step_y();
    if step_x <= 0.0 || step_y <= 0.0 {
        return vec![output];
    }
    let mut bounds = Rect::empty();
    for rect in dirty {
        let x0 = ((rect.x as f64 - viewport.x) / step_x).floor() as i32;
        let y0 = ((rect.y as f64 - viewport.y) / step_y).floor() as i32;
        let x1 = ((rect.right() as f64 - viewport.x) / step_x).ceil() as i32;
        let y1 = ((rect.bottom() as f64 - viewport.y) / step_y).ceil() as i32;
        let clipped = Rect::new(x0, y0, x1 - x0, y1 - y0).intersection(&output);
        if !clipped.is_empty() {
            bounds = bounds.union(&clipped);
        }
    }
    if bounds.is_empty() {
        vec![output]
    } else {
        vec![bounds]
    }
}

fn same_optional_tiles(a: &Option<Arc<TileGrid>>, b: &Option<Arc<TileGrid>>) -> bool {
    match (a, b) {
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        (None, None) => true,
        _ => false,
    }
}

fn same_render_node(left: &RenderNode, right: &RenderNode) -> bool {
    match (left, right) {
        (RenderNode::Layer(a), RenderNode::Layer(b)) => {
            Arc::ptr_eq(&a.content, &b.content)
                && same_optional_tiles(&a.mask, &b.mask)
                && a.uniforms == b.uniforms
        }
        (RenderNode::Adjustment(a), RenderNode::Adjustment(b)) => {
            a.op == b.op && same_optional_tiles(&a.mask, &b.mask) && a.uniforms == b.uniforms
        }
        (RenderNode::Group(a), RenderNode::Group(b)) => {
            same_optional_tiles(&a.mask, &b.mask)
                && a.uniforms == b.uniforms
                && same_render_nodes(&a.children, &b.children)
        }
        (RenderNode::Clipped(a), RenderNode::Clipped(b)) => {
            same_render_node(&a.base, &b.base) && same_render_nodes(&a.clipped, &b.clipped)
        }
        (RenderNode::Flat(a), RenderNode::Flat(b)) => same_render_nodes(&a.children, &b.children),
        _ => false,
    }
}

pub(crate) fn same_render_nodes(left: &[RenderNode], right: &[RenderNode]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter().zip(right).all(|(a, b)| same_render_node(a, b))
}

fn readback_frame(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
) -> Result<Vec<u8>, GpuError> {
    let slice = buffer.slice(..);
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|error| GpuError::Readback {
            detail: format!("poll : {error}"),
        })?;
    receiver
        .recv()
        .map_err(|error| GpuError::Readback {
            detail: format!("canal de map : {error}"),
        })?
        .map_err(|error| GpuError::Readback {
            detail: format!("map : {error:?}"),
        })?;

    let row_bytes = width as usize * 4;
    let stride = padded_bytes_per_row as usize;
    let mut pixels = vec![0u8; row_bytes * height as usize];
    {
        let view = slice
            .get_mapped_range()
            .map_err(|error| GpuError::Readback {
                detail: format!("plage mappée : {error}"),
            })?;
        for row in 0..height as usize {
            let source = row * stride;
            let destination = row * row_bytes;
            pixels[destination..destination + row_bytes]
                .copy_from_slice(&view[source..source + row_bytes]);
        }
    }
    buffer.unmap();
    Ok(pixels)
}

/// Plan de rendu : calque, réglage, groupe isolé, groupe aplati ou suite
/// écrêtée.
#[derive(Clone)]
pub(crate) enum RenderNode {
    /// Calque de contenu (raster, texte, vecteur, stylé, prépassé).
    Layer(LayerDraw),
    /// Calque de réglage ponctuel.
    Adjustment(AdjustmentDraw),
    /// Groupe isolé (opacité, masque ou fusion non normale).
    Group(GroupDraw),
    /// Suite écrêtée : base rendue normalement, puis calques écrêtés au-dessus
    /// masqués par l'alpha isolé de la base.
    Clipped(ClippedDraw),
    /// Groupe aplati (Normal/Traversant, opacité 1, sans masque) dont les
    /// enfants composent directement sur le tampon courant.
    Flat(FlatDraw),
}

#[derive(Clone)]
pub(crate) struct LayerDraw {
    id: NodeId,
    content: Arc<TileGrid>,
    mask: Option<Arc<TileGrid>>,
    uniforms: LayerUniforms,
}

#[derive(Clone)]
pub(crate) struct AdjustmentDraw {
    id: NodeId,
    op: AdjustmentOp,
    mask: Option<Arc<TileGrid>>,
    uniforms: AdjustmentUniforms,
}

#[derive(Clone)]
pub(crate) struct GroupDraw {
    id: NodeId,
    mask: Option<Arc<TileGrid>>,
    uniforms: GroupUniforms,
    children: Vec<RenderNode>,
}

#[derive(Clone)]
pub(crate) struct ClippedDraw {
    id: NodeId,
    base: Box<RenderNode>,
    clipped: Vec<RenderNode>,
}

#[derive(Clone)]
pub(crate) struct FlatDraw {
    id: NodeId,
    children: Vec<RenderNode>,
}

impl RenderNode {
    fn id(&self) -> &str {
        match self {
            RenderNode::Layer(draw) => &draw.id,
            RenderNode::Adjustment(draw) => &draw.id,
            RenderNode::Group(draw) => &draw.id,
            RenderNode::Clipped(draw) => &draw.id,
            RenderNode::Flat(draw) => &draw.id,
        }
    }

    /// Peut être composé une fois sur transparence puis fusionné en Normal par-dessus
    /// le calque déplacé (les groupes isolés conservent leur propre mélange).
    fn cacheable_normal_suffix(&self) -> bool {
        match self {
            RenderNode::Layer(draw) => draw.uniforms.flags[2] == 0.0,
            RenderNode::Group(draw) => draw.uniforms.flags[1] == 0.0,
            RenderNode::Adjustment(_) => false,
            RenderNode::Clipped(draw) => {
                draw.base.cacheable_normal_suffix()
                    && draw.clipped.iter().all(RenderNode::cacheable_normal_suffix)
            }
            RenderNode::Flat(draw) => draw
                .children
                .iter()
                .all(RenderNode::cacheable_normal_suffix),
        }
    }
}

/// Plan prêt pour le GPU (toutes les textures et LUT résolues).
enum PreparedNode {
    Layer {
        uniforms: LayerUniforms,
        content_view: wgpu::TextureView,
        mask_view: wgpu::TextureView,
    },
    Adjustment {
        uniforms: AdjustmentUniforms,
        mask_view: wgpu::TextureView,
        lut_view: wgpu::TextureView,
    },
    Group {
        uniforms: GroupUniforms,
        mask_view: wgpu::TextureView,
        children: Vec<PreparedNode>,
    },
    Clipped {
        base: Box<PreparedNode>,
        clipped: Vec<PreparedNode>,
    },
    Flat {
        children: Vec<PreparedNode>,
    },
}

fn prepare_nodes(
    nodes: &[RenderNode],
    texture_cache: &mut TextureCache,
    lut_cache: &mut AdjustmentLutCache,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    max_dimension: u32,
    dummy_mask: &wgpu::TextureView,
) -> Result<Vec<PreparedNode>, GpuError> {
    let mut prepared = Vec::with_capacity(nodes.len());
    for node in nodes {
        prepared.push(prepare_node(
            node,
            texture_cache,
            lut_cache,
            device,
            queue,
            max_dimension,
            dummy_mask,
        )?);
    }
    Ok(prepared)
}

fn prepare_node(
    node: &RenderNode,
    texture_cache: &mut TextureCache,
    lut_cache: &mut AdjustmentLutCache,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    max_dimension: u32,
    dummy_mask: &wgpu::TextureView,
) -> Result<PreparedNode, GpuError> {
    match node {
        RenderNode::Layer(draw) => {
            let content_view = texture_cache
                .get_or_upload(
                    device,
                    queue,
                    &draw.id,
                    TextureSlot::Content,
                    &draw.content,
                    max_dimension,
                )?
                .clone();
            let mask_view = match &draw.mask {
                Some(mask) => texture_cache
                    .get_or_upload(
                        device,
                        queue,
                        &draw.id,
                        TextureSlot::Mask,
                        mask,
                        max_dimension,
                    )?
                    .clone(),
                None => dummy_mask.clone(),
            };
            Ok(PreparedNode::Layer {
                uniforms: draw.uniforms,
                content_view,
                mask_view,
            })
        }
        RenderNode::Adjustment(draw) => {
            let mask_view = match &draw.mask {
                Some(mask) => texture_cache
                    .get_or_upload(
                        device,
                        queue,
                        &draw.id,
                        TextureSlot::Mask,
                        mask,
                        max_dimension,
                    )?
                    .clone(),
                None => dummy_mask.clone(),
            };
            let lut_view = lut_cache.view_for(device, queue, &draw.op)?;
            Ok(PreparedNode::Adjustment {
                uniforms: draw.uniforms,
                mask_view,
                lut_view,
            })
        }
        RenderNode::Group(group) => {
            let mask_view = match &group.mask {
                Some(mask) => texture_cache
                    .get_or_upload(
                        device,
                        queue,
                        &group.id,
                        TextureSlot::Mask,
                        mask,
                        max_dimension,
                    )?
                    .clone(),
                None => dummy_mask.clone(),
            };
            let children = prepare_nodes(
                &group.children,
                texture_cache,
                lut_cache,
                device,
                queue,
                max_dimension,
                dummy_mask,
            )?;
            Ok(PreparedNode::Group {
                uniforms: group.uniforms,
                mask_view,
                children,
            })
        }
        RenderNode::Clipped(draw) => {
            let base = prepare_node(
                &draw.base,
                texture_cache,
                lut_cache,
                device,
                queue,
                max_dimension,
                dummy_mask,
            )?;
            let clipped = prepare_nodes(
                &draw.clipped,
                texture_cache,
                lut_cache,
                device,
                queue,
                max_dimension,
                dummy_mask,
            )?;
            Ok(PreparedNode::Clipped {
                base: Box::new(base),
                clipped,
            })
        }
        RenderNode::Flat(draw) => {
            let children = prepare_nodes(
                &draw.children,
                texture_cache,
                lut_cache,
                device,
                queue,
                max_dimension,
                dummy_mask,
            )?;
            Ok(PreparedNode::Flat { children })
        }
    }
}

fn prepared_node_depth(node: &PreparedNode) -> usize {
    match node {
        PreparedNode::Group { children, .. } => {
            1 + children.iter().map(prepared_node_depth).max().unwrap_or(0)
        }
        PreparedNode::Clipped { base, clipped } => {
            let base_depth = prepared_node_depth(base);
            clipped
                .iter()
                .map(prepared_node_depth)
                .fold(base_depth, usize::max)
        }
        PreparedNode::Flat { children } => {
            children.iter().map(prepared_node_depth).max().unwrap_or(0)
        }
        PreparedNode::Layer { .. } | PreparedNode::Adjustment { .. } => 0,
    }
}

fn max_group_depth(nodes: &[PreparedNode]) -> usize {
    nodes.iter().map(prepared_node_depth).max().unwrap_or(0)
}

fn count_draws(nodes: &[RenderNode]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            RenderNode::Layer(_) | RenderNode::Adjustment(_) => 1,
            RenderNode::Group(group) => count_draws(&group.children),
            RenderNode::Clipped(draw) => {
                count_draws(std::slice::from_ref(draw.base.as_ref())) + count_draws(&draw.clipped)
            }
            RenderNode::Flat(flat) => count_draws(&flat.children),
        })
        .sum()
}

/// Empreinte structurelle rapide d'un document pour valider un hit du canevas
/// résident sans reconstruire son plan canonique.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DocumentSignature {
    first: u64,
    second: u64,
}

struct SignatureHasher {
    first: u64,
    second: u64,
}

impl SignatureHasher {
    fn new() -> Self {
        Self {
            first: 0x243f_6a88_85a3_08d3,
            second: 0x1319_8a2e_0370_7344,
        }
    }

    fn mix_u64(&mut self, value: u64) {
        self.first = self
            .first
            .wrapping_add(value)
            .wrapping_add(0x9e37_79b9_7f4a_7c15);
        self.first = (self.first ^ (self.first >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        self.first = (self.first ^ (self.first >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        self.first ^= self.first >> 31;
        self.second = (self.second.rotate_left(17) ^ self.first.rotate_left(7))
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .wrapping_add(value);
    }

    fn mix_u32(&mut self, value: u32) {
        self.mix_u64(u64::from(value));
    }

    fn mix_u8(&mut self, value: u8) {
        self.mix_u64(u64::from(value));
    }

    fn mix_bool(&mut self, value: bool) {
        self.mix_u8(u8::from(value));
    }

    fn mix_f32(&mut self, value: f32) {
        self.mix_u32(value.to_bits());
    }

    fn mix_ptr(&mut self, value: usize) {
        self.mix_u64(value as u64);
    }

    fn mix_affine(&mut self, affine: Affine) {
        self.mix_f32(affine.a);
        self.mix_f32(affine.b);
        self.mix_f32(affine.c);
        self.mix_f32(affine.d);
        self.mix_f32(affine.e);
        self.mix_f32(affine.f);
    }

    fn mix_bytes(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut buffer = [0u8; 8];
            buffer[..chunk.len()].copy_from_slice(chunk);
            self.mix_u64(u64::from_le_bytes(buffer));
        }
        self.mix_u64(bytes.len() as u64);
    }

    fn mix_str(&mut self, value: &str) {
        self.mix_bytes(value.as_bytes());
    }

    fn finish(mut self) -> DocumentSignature {
        self.mix_u64(0xa409_3822_299f_31d0);
        DocumentSignature {
            first: self.first,
            second: self.second,
        }
    }
}

struct SignatureWriter<'a> {
    hasher: &'a mut SignatureHasher,
}

impl std::fmt::Write for SignatureWriter<'_> {
    fn write_str(&mut self, value: &str) -> std::fmt::Result {
        self.hasher.mix_str(value);
        Ok(())
    }
}

fn mix_debug<T: std::fmt::Debug>(hasher: &mut SignatureHasher, value: &T) {
    let mut writer = SignatureWriter { hasher };
    let _ = write!(&mut writer, "{value:?}");
}

fn mix_profile(hasher: &mut SignatureHasher, profile: ColorProfile) {
    hasher.mix_u8(match profile {
        ColorProfile::Srgb => 0,
        ColorProfile::DisplayP3 => 1,
        ColorProfile::AdobeRgb => 2,
        ColorProfile::ProPhotoRgb => 3,
        ColorProfile::Gray => 4,
    });
}

fn hash_node_signature(hasher: &mut SignatureHasher, node: &LayerNode) {
    hasher.mix_str(&node.id);
    hasher.mix_u8(match node.kind {
        NodeKind::Raster => 0,
        NodeKind::Group => 1,
        NodeKind::Text => 2,
        NodeKind::Vector => 3,
        NodeKind::Adjustment => 4,
        NodeKind::Fill => 5,
    });
    hasher.mix_bool(node.visible);
    hasher.mix_f32(node.opacity);
    hasher.mix_f32(node.fill_opacity);
    hasher.mix_bool(node.clipping);
    hasher.mix_f32(node.mask_density);
    hasher.mix_f32(node.mask_feather);
    hasher.mix_bool(node.mask_inverted);
    hasher.mix_f32(blend_code(node.blend));
    hasher.mix_affine(node.transform);
    match &node.content {
        LayerContent::Empty => hasher.mix_u8(0),
        LayerContent::Raster(grid) => {
            hasher.mix_u8(1);
            hasher.mix_ptr(Arc::as_ptr(grid) as *const () as usize);
            hasher.mix_u32(grid.width());
            hasher.mix_u32(grid.height());
            hasher.mix_bool(grid.is_unbounded());
            let (origin_x, origin_y) = grid.texture_origin();
            let (width, height) = grid.texture_size();
            hasher.mix_u32(origin_x as u32);
            hasher.mix_u32(origin_y as u32);
            hasher.mix_u32(width);
            hasher.mix_u32(height);
        }
    }
    match &node.mask {
        None => hasher.mix_u8(0),
        Some(mask) => {
            hasher.mix_u8(1);
            hasher.mix_ptr(Arc::as_ptr(mask) as *const () as usize);
            hasher.mix_u32(mask.width());
            hasher.mix_u32(mask.height());
        }
    }
    match &node.adjustment {
        None => hasher.mix_u8(0),
        Some(op) => {
            hasher.mix_u8(1);
            hasher.mix_str(&op.id);
            hasher.mix_bool(op.is_neutral());
            mix_debug(hasher, op);
        }
    }
    match &node.vector {
        None => hasher.mix_u8(0),
        Some(vector) => {
            hasher.mix_u8(1);
            mix_debug(hasher, vector);
        }
    }
    match &node.text {
        None => hasher.mix_u8(0),
        Some(text) => {
            hasher.mix_u8(1);
            mix_debug(hasher, text);
        }
    }
    match &node.styles {
        None => hasher.mix_u8(0),
        Some(styles) => {
            hasher.mix_u8(1);
            mix_debug(hasher, styles);
        }
    }
    match &node.fill {
        None => hasher.mix_u8(0),
        Some(fill) => {
            hasher.mix_u8(1);
            mix_debug(hasher, fill);
        }
    }
    match &node.vector_mask {
        None => hasher.mix_u8(0),
        Some(mask) => {
            hasher.mix_u8(1);
            mix_debug(hasher, mask);
        }
    }
    hasher.mix_u64(node.effects.len() as u64);
    for effect in &node.effects {
        hasher.mix_str(&effect.id);
        hasher.mix_str(&effect.effect_id);
        hasher.mix_bool(effect.enabled);
    }
    hasher.mix_u64(node.children.len() as u64);
    for child in &node.children {
        hash_node_signature(hasher, child);
    }
}

fn node_uses_assets(node: &LayerNode) -> bool {
    let active_effects = node.effects.iter().any(|effect| effect.enabled);
    let own = match node.kind {
        NodeKind::Vector => node.vector.is_some(),
        NodeKind::Text => node.text.is_some(),
        NodeKind::Fill => node.fill.is_some(),
        NodeKind::Raster => node.styles.is_some() || active_effects,
        NodeKind::Group | NodeKind::Adjustment => false,
    } || node.vector_mask_applies();
    own || node.children.iter().any(node_uses_assets)
}

struct DocumentInspection {
    signature: DocumentSignature,
    needs_asset_cache: bool,
}

fn inspect_document(document: &DocModel) -> DocumentInspection {
    let mut hasher = SignatureHasher::new();
    hasher.mix_u64(document.revision);
    hasher.mix_u32(document.width);
    hasher.mix_u32(document.height);
    hasher.mix_u32(document.source_width);
    hasher.mix_u32(document.source_height);
    hasher.mix_affine(document.view);
    mix_profile(&mut hasher, document.profile);
    hasher.mix_u64(document.effect_controls.len() as u64);
    for (key, value) in document.effect_controls.entries() {
        hasher.mix_str(key);
        match value {
            ControlValue::Number(number) => {
                hasher.mix_u8(0);
                hasher.mix_u64(number.to_bits());
            }
            ControlValue::Choice(choice) => {
                hasher.mix_u8(1);
                hasher.mix_str(choice);
            }
        }
    }
    hash_node_signature(&mut hasher, &document.root);
    DocumentInspection {
        signature: hasher.finish(),
        needs_asset_cache: node_uses_assets(&document.root),
    }
}

/// Collecte le plan de rendu en évitant la préparation du cache CPU (et ses
/// clones de clés/assets) pour les documents sans contenu à préparer.
fn collect_document_plan(
    document: &DocModel,
    viewport: &Viewport,
    asset_cache: &mut CpuAssetCache,
) -> Result<(Vec<RenderNode>, usize), GpuError> {
    if node_uses_assets(&document.root) {
        let (assets, source_space, masks) =
            asset_cache.prepare_with_source_space_and_masks(document);
        collect_plan(document, viewport, assets, Some(masks), Some(source_space))
    } else {
        let assets = std::collections::BTreeMap::new();
        collect_plan(document, viewport, &assets, None, None)
    }
}

fn collect_plan(
    document: &DocModel,
    viewport: &Viewport,
    assets: &std::collections::BTreeMap<NodeId, Arc<TileGrid>>,
    masks: Option<&std::collections::BTreeMap<NodeId, Arc<TileGrid>>>,
    source_space: Option<&std::collections::BTreeSet<NodeId>>,
) -> Result<(Vec<RenderNode>, usize), GpuError> {
    if document.profile != ColorProfile::Srgb {
        return Err(GpuError::UnsupportedProfile {
            profile: document.profile.label().to_string(),
        });
    }
    let root = &document.root;
    let root_opacity = root.opacity.clamp(0.0, 1.0);
    if !root.visible || root_opacity <= 0.0 {
        return Ok((Vec::new(), 0));
    }
    if root.mask.is_some() {
        return Err(GpuError::UnsupportedFeature {
            feature: "root-mask",
        });
    }
    let out_to_source = output_affine(document.view, viewport);
    let context = CollectContext {
        document,
        viewport,
        out_to_source,
        clip_source: !document.view.is_identity(),
        assets,
        masks,
        source_space,
    };
    let mut nodes = Vec::new();
    // Ordre de composition : bas de pile d'abord (les enfants sont listés du
    // haut vers le bas dans le panneau, comme le compositeur CPU).
    if subtree_has_clipping(root) {
        collect_children_clipped(
            &root.children,
            root_opacity,
            root.transform,
            &context,
            &mut nodes,
        )?;
    } else {
        // Documents sans écrêtage : plan historique entièrement aplati (mêmes
        // nœuds et mêmes frontières de cache que précédemment).
        for child in root.children.iter().rev() {
            collect_node(child, root_opacity, root.transform, &context, &mut nodes)?;
        }
    }
    let draws = count_draws(&nodes);
    Ok((nodes, draws))
}

struct CollectContext<'a> {
    document: &'a DocModel,
    viewport: &'a Viewport,
    out_to_source: Affine,
    clip_source: bool,
    assets: &'a std::collections::BTreeMap<NodeId, Arc<TileGrid>>,
    masks: Option<&'a std::collections::BTreeMap<NodeId, Arc<TileGrid>>>,
    source_space: Option<&'a std::collections::BTreeSet<NodeId>>,
}

fn collect_node(
    node: &LayerNode,
    parent_opacity: f32,
    parent_transform: Affine,
    context: &CollectContext<'_>,
    nodes: &mut Vec<RenderNode>,
) -> Result<(), GpuError> {
    if !node.visible || node.opacity <= 0.0 {
        return Ok(());
    }
    let opacity = (node.opacity * parent_opacity).clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return Ok(());
    }
    let total_transform = parent_transform * node.transform;
    match node.kind {
        NodeKind::Group => {
            let normalized_blend = if node.blend == BlendMode::PassThrough {
                BlendMode::Normal
            } else {
                node.blend
            };
            let effective_mask = node.effective_mask(context.masks);
            // Même critère d'aplatissement que `pixelity_core::render`
            // (le masque racine est refusé en amont, donc `parent_mask` est
            // toujours absent ici).
            let flattened = matches!(node.blend, BlendMode::Normal | BlendMode::PassThrough)
                && node.opacity >= 1.0
                && effective_mask.is_none();
            if flattened {
                for child in node.children.iter().rev() {
                    collect_node(child, opacity, total_transform, context, nodes)?;
                }
                return Ok(());
            }
            if effective_mask.is_some_and(|mask| mask.is_empty())
                && !node.mask_inverted
                && node.mask_density.clamp(0.0, 1.0) >= 1.0
            {
                return Ok(());
            }
            let inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
            let combined = inverse * context.document.view;
            let out_to_mask = output_affine(combined, context.viewport);
            let exact =
                context.document.view.is_integer_translation() && inverse.is_integer_translation();
            let (mask_width, mask_height) = effective_mask.map_or((0.0, 0.0), |mask| {
                (mask.width() as f32, mask.height() as f32)
            });
            let uniforms = GroupUniforms {
                mask_row_x: [out_to_mask.a, out_to_mask.c, out_to_mask.e, 0.0],
                mask_row_y: [out_to_mask.b, out_to_mask.d, out_to_mask.f, 0.0],
                params: [
                    mask_width,
                    mask_height,
                    opacity,
                    if exact { 1.0 } else { 0.0 },
                ],
                flags: [
                    if effective_mask.is_some() { 1.0 } else { 0.0 },
                    blend_code(normalized_blend),
                    0.0,
                    0.0,
                ],
                mask_params: [
                    node.mask_density.clamp(0.0, 1.0),
                    node.mask_feather.max(0.0),
                    if node.mask_inverted { 1.0 } else { 0.0 },
                    0.0,
                ],
            };
            let mut children = Vec::new();
            for child in node.children.iter().rev() {
                collect_node(child, 1.0, total_transform, context, &mut children)?;
            }
            if children.is_empty() {
                return Ok(());
            }
            nodes.push(RenderNode::Group(GroupDraw {
                id: node.id.clone(),
                mask: effective_mask.cloned(),
                uniforms,
                children,
            }));
            Ok(())
        }
        NodeKind::Raster | NodeKind::Vector | NodeKind::Text | NodeKind::Fill => {
            // Tout asset préparé par `CpuAssetCache` a déjà intégré
            // `fill_opacity` dans le contenu de base (avant styles/effets) :
            // l'uniforme d'opacité ne doit pas l'appliquer une seconde fois.
            // Un raster sans style/effet lit `node.content` et garde
            // `fill_opacity` dans l'uniforme.
            let asset = context.assets.get(&node.id).cloned();
            let fill_pre_attenuated = asset.is_some();
            let content = asset.or_else(|| node.content.tiles().cloned());
            let Some(content) = content else {
                return Ok(());
            };
            if content.is_empty() {
                return Ok(());
            }
            let effective_mask = node.effective_mask(context.masks);
            if effective_mask.is_some_and(|mask| mask.is_empty())
                && !node.mask_inverted
                && node.mask_density.clamp(0.0, 1.0) >= 1.0
            {
                // Grille sans aucune tuile = masque noir partout : le calque
                // est invisible (contrat CPU).
                return Ok(());
            }
            let normalized_blend = if node.blend == BlendMode::PassThrough {
                BlendMode::Normal
            } else {
                node.blend
            };
            let source_space = context
                .source_space
                .is_some_and(|nodes| nodes.contains(&node.id));
            let local_inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
            let combined_local = local_inverse * context.document.view;
            // Un asset déjà rastérisé dans le repère source se lit directement
            // avec la vue du document (aucune transformation locale appliquée).
            let content_inverse = if source_space {
                Affine::IDENTITY
            } else {
                local_inverse
            };
            let combined = content_inverse * context.document.view;
            let exact = combined.is_integer_translation()
                && (effective_mask.is_none() || combined_local.is_integer_translation());
            let mut out_to_content = output_affine(combined, context.viewport);
            let (content_origin_x, content_origin_y) = content.texture_origin();
            out_to_content.e -= content_origin_x as f32;
            out_to_content.f -= content_origin_y as f32;
            let (content_width, content_height) = content.texture_size();
            let content_width = content_width as f32;
            let content_height = content_height as f32;
            let (mask_width, mask_height) = effective_mask.map_or((0.0, 0.0), |mask| {
                (mask.width() as f32, mask.height() as f32)
            });
            let mask_to_local = output_affine(combined_local, context.viewport);
            let fill_factor = if fill_pre_attenuated {
                1.0
            } else {
                node.fill_opacity.clamp(0.0, 1.0)
            };
            let content_opacity = (opacity * fill_factor).clamp(0.0, 1.0);
            let uniforms = LayerUniforms {
                content_row_x: [out_to_content.a, out_to_content.c, out_to_content.e, 0.0],
                content_row_y: [out_to_content.b, out_to_content.d, out_to_content.f, 0.0],
                mask_row_x: [mask_to_local.a, mask_to_local.c, mask_to_local.e, 0.0],
                mask_row_y: [mask_to_local.b, mask_to_local.d, mask_to_local.f, 0.0],
                source_row_x: [
                    context.out_to_source.a,
                    context.out_to_source.c,
                    context.out_to_source.e,
                    0.0,
                ],
                source_row_y: [
                    context.out_to_source.b,
                    context.out_to_source.d,
                    context.out_to_source.f,
                    0.0,
                ],
                sizes: [content_width, content_height, mask_width, mask_height],
                source_and_opacity: [
                    context.document.source_width as f32,
                    context.document.source_height as f32,
                    content_opacity,
                    if exact { 1.0 } else { 0.0 },
                ],
                flags: [
                    if effective_mask.is_some() { 1.0 } else { 0.0 },
                    if context.clip_source { 1.0 } else { 0.0 },
                    blend_code(normalized_blend),
                    0.0,
                ],
                mask_params: [
                    node.mask_density.clamp(0.0, 1.0),
                    node.mask_feather.max(0.0),
                    if node.mask_inverted { 1.0 } else { 0.0 },
                    0.0,
                ],
            };
            nodes.push(RenderNode::Layer(LayerDraw {
                id: node.id.clone(),
                content,
                mask: effective_mask.cloned(),
                uniforms,
            }));
            Ok(())
        }
        NodeKind::Adjustment => {
            let Some(op) = &node.adjustment else {
                return Ok(());
            };
            if op.is_neutral() {
                return Ok(());
            }
            let effective_mask = node.effective_mask(context.masks);
            if effective_mask.is_some_and(|mask| mask.is_empty())
                && !node.mask_inverted
                && node.mask_density.clamp(0.0, 1.0) >= 1.0
            {
                return Ok(());
            }
            let inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
            let combined = inverse * context.document.view;
            let out_to_mask = output_affine(combined, context.viewport);
            let exact = combined.is_integer_translation();
            let (mask_width, mask_height) = effective_mask.map_or((0.0, 0.0), |mask| {
                (mask.width() as f32, mask.height() as f32)
            });
            let normalized_blend = if node.blend == BlendMode::PassThrough {
                BlendMode::Normal
            } else {
                node.blend
            };
            let uniforms = AdjustmentUniforms {
                mask_row_x: [out_to_mask.a, out_to_mask.c, out_to_mask.e, 0.0],
                mask_row_y: [out_to_mask.b, out_to_mask.d, out_to_mask.f, 0.0],
                params: [
                    mask_width,
                    mask_height,
                    opacity,
                    if exact { 1.0 } else { 0.0 },
                ],
                flags: [
                    if effective_mask.is_some() { 1.0 } else { 0.0 },
                    blend_code(normalized_blend),
                    LUT_SEGMENTS,
                    0.0,
                ],
                mask_params: [
                    node.mask_density.clamp(0.0, 1.0),
                    node.mask_feather.max(0.0),
                    if node.mask_inverted { 1.0 } else { 0.0 },
                    0.0,
                ],
            };
            nodes.push(RenderNode::Adjustment(AdjustmentDraw {
                id: node.id.clone(),
                op: op.clone(),
                mask: effective_mask.cloned(),
                uniforms,
            }));
            Ok(())
        }
    }
}

fn subtree_has_clipping(node: &LayerNode) -> bool {
    node.clipping || node.children.iter().any(subtree_has_clipping)
}

/// Collecte une liste de frères (haut → bas) en reproduisant exactement le
/// découpage en grappes écrêtées de `pixelity_core::render::composite_children`.
fn collect_children_clipped(
    children: &[LayerNode],
    parent_opacity: f32,
    parent_transform: Affine,
    context: &CollectContext<'_>,
    nodes: &mut Vec<RenderNode>,
) -> Result<(), GpuError> {
    let mut index = children.len();
    while index > 0 {
        index -= 1;
        let child = &children[index];
        let mut cluster_start = index;
        if !child.clipping {
            while cluster_start > 0 && children[cluster_start - 1].clipping {
                cluster_start -= 1;
            }
        }
        if cluster_start < index {
            let base = collect_single_node(child, parent_opacity, parent_transform, context)?;
            let mut clipped = Vec::with_capacity(index - cluster_start);
            // Du calque juste au-dessus de la base vers le haut de la grappe.
            for clipped_index in (cluster_start..index).rev() {
                if let Some(node) = collect_single_node(
                    &children[clipped_index],
                    parent_opacity,
                    parent_transform,
                    context,
                )? {
                    clipped.push(node);
                }
            }
            if let Some(base) = base {
                if clipped.is_empty() {
                    nodes.push(base);
                } else {
                    let id = base.id().to_string();
                    nodes.push(RenderNode::Clipped(ClippedDraw {
                        id,
                        base: Box::new(base),
                        clipped,
                    }));
                }
            }
            index = cluster_start;
            continue;
        }
        if let Some(node) = collect_single_node(child, parent_opacity, parent_transform, context)? {
            nodes.push(node);
        }
    }
    Ok(())
}

fn collect_single_node(
    node: &LayerNode,
    parent_opacity: f32,
    parent_transform: Affine,
    context: &CollectContext<'_>,
) -> Result<Option<RenderNode>, GpuError> {
    if !node.visible || node.opacity <= 0.0 {
        return Ok(None);
    }
    let opacity = (node.opacity * parent_opacity).clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return Ok(None);
    }
    let total_transform = parent_transform * node.transform;
    match node.kind {
        NodeKind::Group => {
            let normalized_blend = if node.blend == BlendMode::PassThrough {
                BlendMode::Normal
            } else {
                node.blend
            };
            let effective_mask = node.effective_mask(context.masks);
            let flattened = matches!(node.blend, BlendMode::Normal | BlendMode::PassThrough)
                && node.opacity >= 1.0
                && effective_mask.is_none();
            if flattened {
                let mut children = Vec::new();
                collect_children_clipped(
                    &node.children,
                    opacity,
                    total_transform,
                    context,
                    &mut children,
                )?;
                if children.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(RenderNode::Flat(FlatDraw {
                    id: node.id.clone(),
                    children,
                })));
            }
            if effective_mask.is_some_and(|mask| mask.is_empty())
                && !node.mask_inverted
                && node.mask_density.clamp(0.0, 1.0) >= 1.0
            {
                return Ok(None);
            }
            let inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
            let combined = inverse * context.document.view;
            let out_to_mask = output_affine(combined, context.viewport);
            let exact =
                context.document.view.is_integer_translation() && inverse.is_integer_translation();
            let (mask_width, mask_height) = effective_mask.map_or((0.0, 0.0), |mask| {
                (mask.width() as f32, mask.height() as f32)
            });
            let uniforms = GroupUniforms {
                mask_row_x: [out_to_mask.a, out_to_mask.c, out_to_mask.e, 0.0],
                mask_row_y: [out_to_mask.b, out_to_mask.d, out_to_mask.f, 0.0],
                params: [
                    mask_width,
                    mask_height,
                    opacity,
                    if exact { 1.0 } else { 0.0 },
                ],
                flags: [
                    if effective_mask.is_some() { 1.0 } else { 0.0 },
                    blend_code(normalized_blend),
                    0.0,
                    0.0,
                ],
                mask_params: [
                    node.mask_density.clamp(0.0, 1.0),
                    node.mask_feather.max(0.0),
                    if node.mask_inverted { 1.0 } else { 0.0 },
                    0.0,
                ],
            };
            let mut children = Vec::new();
            collect_children_clipped(&node.children, 1.0, total_transform, context, &mut children)?;
            if children.is_empty() {
                return Ok(None);
            }
            Ok(Some(RenderNode::Group(GroupDraw {
                id: node.id.clone(),
                mask: effective_mask.cloned(),
                uniforms,
                children,
            })))
        }
        NodeKind::Raster | NodeKind::Vector | NodeKind::Text | NodeKind::Fill => {
            // Même contrat que `collect_node` : un asset préparé contient déjà
            // l'atténuation `fill_opacity` du contenu de base.
            let asset = context.assets.get(&node.id).cloned();
            let fill_pre_attenuated = asset.is_some();
            let content = asset.or_else(|| node.content.tiles().cloned());
            let Some(content) = content else {
                return Ok(None);
            };
            if content.is_empty() {
                return Ok(None);
            }
            let effective_mask = node.effective_mask(context.masks);
            if effective_mask.is_some_and(|mask| mask.is_empty())
                && !node.mask_inverted
                && node.mask_density.clamp(0.0, 1.0) >= 1.0
            {
                return Ok(None);
            }
            let normalized_blend = if node.blend == BlendMode::PassThrough {
                BlendMode::Normal
            } else {
                node.blend
            };
            let source_space = context
                .source_space
                .is_some_and(|nodes| nodes.contains(&node.id));
            let local_inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
            let combined_local = local_inverse * context.document.view;
            let content_inverse = if source_space {
                Affine::IDENTITY
            } else {
                local_inverse
            };
            let combined = content_inverse * context.document.view;
            let exact = combined.is_integer_translation()
                && (effective_mask.is_none() || combined_local.is_integer_translation());
            let mut out_to_content = output_affine(combined, context.viewport);
            let (content_origin_x, content_origin_y) = content.texture_origin();
            out_to_content.e -= content_origin_x as f32;
            out_to_content.f -= content_origin_y as f32;
            let (content_width, content_height) = content.texture_size();
            let content_width = content_width as f32;
            let content_height = content_height as f32;
            let (mask_width, mask_height) = effective_mask.map_or((0.0, 0.0), |mask| {
                (mask.width() as f32, mask.height() as f32)
            });
            let mask_to_local = output_affine(combined_local, context.viewport);
            let fill_factor = if fill_pre_attenuated {
                1.0
            } else {
                node.fill_opacity.clamp(0.0, 1.0)
            };
            let content_opacity = (opacity * fill_factor).clamp(0.0, 1.0);
            let uniforms = LayerUniforms {
                content_row_x: [out_to_content.a, out_to_content.c, out_to_content.e, 0.0],
                content_row_y: [out_to_content.b, out_to_content.d, out_to_content.f, 0.0],
                mask_row_x: [mask_to_local.a, mask_to_local.c, mask_to_local.e, 0.0],
                mask_row_y: [mask_to_local.b, mask_to_local.d, mask_to_local.f, 0.0],
                source_row_x: [
                    context.out_to_source.a,
                    context.out_to_source.c,
                    context.out_to_source.e,
                    0.0,
                ],
                source_row_y: [
                    context.out_to_source.b,
                    context.out_to_source.d,
                    context.out_to_source.f,
                    0.0,
                ],
                sizes: [content_width, content_height, mask_width, mask_height],
                source_and_opacity: [
                    context.document.source_width as f32,
                    context.document.source_height as f32,
                    content_opacity,
                    if exact { 1.0 } else { 0.0 },
                ],
                flags: [
                    if effective_mask.is_some() { 1.0 } else { 0.0 },
                    if context.clip_source { 1.0 } else { 0.0 },
                    blend_code(normalized_blend),
                    0.0,
                ],
                mask_params: [
                    node.mask_density.clamp(0.0, 1.0),
                    node.mask_feather.max(0.0),
                    if node.mask_inverted { 1.0 } else { 0.0 },
                    0.0,
                ],
            };
            Ok(Some(RenderNode::Layer(LayerDraw {
                id: node.id.clone(),
                content,
                mask: effective_mask.cloned(),
                uniforms,
            })))
        }
        NodeKind::Adjustment => {
            let Some(op) = &node.adjustment else {
                return Ok(None);
            };
            if op.is_neutral() {
                return Ok(None);
            }
            let effective_mask = node.effective_mask(context.masks);
            if effective_mask.is_some_and(|mask| mask.is_empty())
                && !node.mask_inverted
                && node.mask_density.clamp(0.0, 1.0) >= 1.0
            {
                return Ok(None);
            }
            let inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
            let combined = inverse * context.document.view;
            let out_to_mask = output_affine(combined, context.viewport);
            let exact = combined.is_integer_translation();
            let (mask_width, mask_height) = effective_mask.map_or((0.0, 0.0), |mask| {
                (mask.width() as f32, mask.height() as f32)
            });
            let normalized_blend = if node.blend == BlendMode::PassThrough {
                BlendMode::Normal
            } else {
                node.blend
            };
            let uniforms = AdjustmentUniforms {
                mask_row_x: [out_to_mask.a, out_to_mask.c, out_to_mask.e, 0.0],
                mask_row_y: [out_to_mask.b, out_to_mask.d, out_to_mask.f, 0.0],
                params: [
                    mask_width,
                    mask_height,
                    opacity,
                    if exact { 1.0 } else { 0.0 },
                ],
                flags: [
                    if effective_mask.is_some() { 1.0 } else { 0.0 },
                    blend_code(normalized_blend),
                    LUT_SEGMENTS,
                    0.0,
                ],
                mask_params: [
                    node.mask_density.clamp(0.0, 1.0),
                    node.mask_feather.max(0.0),
                    if node.mask_inverted { 1.0 } else { 0.0 },
                    0.0,
                ],
            };
            Ok(Some(RenderNode::Adjustment(AdjustmentDraw {
                id: node.id.clone(),
                op: op.clone(),
                mask: effective_mask.cloned(),
                uniforms,
            })))
        }
    }
}

/// Compile ou réutilise un pipeline de surface pour le format courant.
fn ensure_surface_pipeline(
    slot: &mut Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    device: &wgpu::Device,
    pipelines: &GpuPipelines,
    format: wgpu::TextureFormat,
    create: fn(&GpuPipelines, &wgpu::Device, wgpu::TextureFormat) -> wgpu::RenderPipeline,
) {
    if slot.as_ref().map(|(current, _)| *current) != Some(format) {
        *slot = Some((format, create(pipelines, device, format)));
    }
}

/// Uniformes de la passe d'affichage du canevas résident.
#[allow(clippy::too_many_arguments)]
fn display_uniforms(
    document: &DocModel,
    viewport: &Viewport,
    out_width: u32,
    out_height: u32,
    options: &DisplayOptions,
    cosine: f64,
    sine: f64,
    filter_code: f32,
) -> DisplayUniforms {
    DisplayUniforms {
        sizes: [
            out_width as f32,
            out_height as f32,
            document.width as f32,
            document.height as f32,
        ],
        mapping: [
            viewport.step_x() as f32,
            viewport.step_y() as f32,
            (viewport.x + viewport.width * 0.5) as f32,
            (viewport.y + viewport.height * 0.5) as f32,
        ],
        params: [
            cosine as f32,
            sine as f32,
            filter_code,
            if options.checkerboard { 1.0 } else { 0.0 },
        ],
        checker: [
            options.checker_size.max(1.0),
            CHECKER_LIGHT,
            CHECKER_DARK,
            0.0,
        ],
    }
}

/// Uniformes pour afficher une cible composée à l'identique sur la surface :
/// échantillonnage nearest 1:1, damier activé sous les pixels transparents
/// (cohérent avec la passe d'affichage du canevas résident).
fn composition_display_uniforms(
    out_width: u32,
    out_height: u32,
    source_width: u32,
    source_height: u32,
) -> DisplayUniforms {
    DisplayUniforms {
        sizes: [
            out_width as f32,
            out_height as f32,
            source_width as f32,
            source_height as f32,
        ],
        mapping: [1.0, 1.0, out_width as f32 * 0.5, out_height as f32 * 0.5],
        params: [1.0, 0.0, 0.0, 1.0],
        checker: [SURFACE_CHECKER_SIZE, CHECKER_LIGHT, CHECKER_DARK, 0.0],
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_composition_display(
    encoder: &mut wgpu::CommandEncoder,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipelines: &GpuPipelines,
    display_pipeline: &wgpu::RenderPipeline,
    target_view: &wgpu::TextureView,
    source_view: &wgpu::TextureView,
    uniforms: &DisplayUniforms,
    resources: &mut FrameResources,
) {
    let uniform = create_uniform_buffer(device, DisplayUniforms::SIZE);
    queue.write_buffer(&uniform, 0, bytes_of(uniforms));
    let bind_group = create_display_bind_group(
        device,
        &pipelines.display_layout,
        &uniform,
        source_view,
        &pipelines.sampler_linear,
        &pipelines.sampler_nearest,
    );
    draw_fullscreen(
        encoder,
        target_view,
        display_pipeline,
        &bind_group,
        "pixelity composition display pass",
        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
    );
    resources.uniform_buffers.push(uniform);
    resources.bind_groups.push(bind_group);
}

/// Code de filtre transmis au shader d'affichage (0 nearest, 1 bilinéaire,
/// 2 trilinéaire). `Auto` choisit nearest pour un pan 1:1 entier sans
/// rotation, trilinéaire sinon.
fn resolve_display_filter(filter: DisplayFilter, viewport: &Viewport, rotation: f64) -> f32 {
    match filter {
        DisplayFilter::Auto => {
            let exact = rotation == 0.0
                && viewport.step_x() == 1.0
                && viewport.step_y() == 1.0
                && viewport.x.fract() == 0.0
                && viewport.y.fract() == 0.0;
            if exact {
                0.0
            } else {
                2.0
            }
        }
        DisplayFilter::Nearest => 0.0,
        DisplayFilter::Bilinear => 1.0,
        DisplayFilter::Trilinear => 2.0,
    }
}

/// Dernier niveau de mip à rafraîchir pour l'affichage courant.
///
/// Nearest et bilinéaire échantillonnent toujours le niveau 0 : aucun mip
/// n'est nécessaire. Trilinéaire échantillonne les niveaux `floor(lod)` et
/// `ceil(lod)` avec `lod = max(log2(step_max), 0)` ; on ajoute un niveau de
/// marge pour absorber l'arrondi flottant du calcul GPU du LOD, puis on borne
/// au dernier niveau de la chaîne dans [`CachedCanvas::encode_mip_update`].
fn required_mip_level(filter: DisplayFilter, viewport: &Viewport, rotation: f64) -> u32 {
    let code = resolve_display_filter(filter, viewport, rotation).round() as i32;
    if code < 2 {
        return 0;
    }
    let scale = viewport.step_x().max(viewport.step_y()).max(1.0);
    let lod = scale.log2().max(0.0);
    if lod <= 0.0 {
        return 0;
    }
    let sampled = lod.ceil() as u32;
    sampled.saturating_add(1)
}

/// Affine pixel de sortie (centre de pixel inclus) → repère cible.
fn output_affine(affine: Affine, viewport: &Viewport) -> Affine {
    let step_x = viewport.step_x() as f32;
    let step_y = viewport.step_y() as f32;
    let origin_x = viewport.x as f32;
    let origin_y = viewport.y as f32;
    // doc = (origin_x + px·step_x, origin_y + py·step_y)
    // cible = affine(doc)
    Affine {
        a: affine.a * step_x,
        b: affine.b * step_x,
        c: affine.c * step_y,
        d: affine.d * step_y,
        e: affine.a * origin_x + affine.c * origin_y + affine.e,
        f: affine.b * origin_x + affine.d * origin_y + affine.f,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn affine_de_sortie_identite_en_1_1() {
        let viewport = Viewport::fit(32, 16, 32, 16);
        let mapped = output_affine(Affine::IDENTITY, &viewport);
        assert_eq!(mapped, Affine::IDENTITY);
    }

    #[test]
    fn affine_de_sortie_decale_la_viewport() {
        let viewport = Viewport {
            x: 10.0,
            y: 4.0,
            width: 32.0,
            height: 16.0,
            out_width: 16,
            out_height: 8,
        };
        let mapped = output_affine(Affine::IDENTITY, &viewport);
        assert_eq!(mapped.a, 2.0);
        assert_eq!(mapped.d, 2.0);
        assert_eq!(mapped.e, 10.0);
        assert_eq!(mapped.f, 4.0);
    }

    #[test]
    fn niveau_de_mip_requis_selon_filtre_et_zoom() {
        let exact = Viewport::fit(100, 80, 100, 80);
        assert_eq!(required_mip_level(DisplayFilter::Auto, &exact, 0.0), 0);
        assert_eq!(required_mip_level(DisplayFilter::Nearest, &exact, 0.0), 0);
        assert_eq!(required_mip_level(DisplayFilter::Bilinear, &exact, 0.0), 0);
        assert_eq!(required_mip_level(DisplayFilter::Trilinear, &exact, 0.0), 0);
        let zoom2 = Viewport {
            width: 100.0,
            height: 80.0,
            out_width: 50,
            out_height: 40,
            ..exact
        };
        // lod = 1 → niveaux 0..1 échantillonnés, marge +1 → cible 2.
        assert_eq!(required_mip_level(DisplayFilter::Auto, &zoom2, 0.0), 2);
        assert_eq!(required_mip_level(DisplayFilter::Trilinear, &zoom2, 0.0), 2);
        assert_eq!(required_mip_level(DisplayFilter::Bilinear, &zoom2, 0.0), 0);
        assert_eq!(required_mip_level(DisplayFilter::Nearest, &zoom2, 0.0), 0);
        // Rotation en 1:1 : Auto passe en trilinéaire mais lod = 0.
        assert_eq!(required_mip_level(DisplayFilter::Auto, &exact, 0.5), 0);
        let zoom4 = Viewport {
            width: 100.0,
            height: 80.0,
            out_width: 25,
            out_height: 20,
            ..exact
        };
        assert_eq!(required_mip_level(DisplayFilter::Trilinear, &zoom4, 0.0), 3);
    }

    #[test]
    fn dirty_rect_convertie_depuis_le_document() {
        let viewport = Viewport {
            x: 10.0,
            y: 4.0,
            width: 32.0,
            height: 16.0,
            out_width: 16,
            out_height: 8,
        };
        assert_eq!(
            viewport_dirty_rects(&viewport, &[Rect::new(20, 8, 8, 4)], 16, 8),
            vec![Rect::new(5, 2, 4, 2)]
        );
        assert_eq!(
            viewport_dirty_rects(&viewport, &[], 16, 8),
            vec![Rect::from_size(16, 8)]
        );
    }

    #[test]
    fn tous_les_modes_ont_un_code_distinct() {
        let mut codes: Vec<f32> = BlendMode::ALL.iter().map(|m| blend_code(*m)).collect();
        codes.sort_by(|a, b| a.partial_cmp(b).unwrap());
        codes.dedup();
        assert_eq!(codes.len(), BlendMode::ALL.len());
    }

    #[test]
    fn composition_display_affiche_le_damier_et_les_pixels_1_1() {
        let Ok(renderer) = GpuRenderer::new() else {
            return;
        };
        let width = 48u32;
        let height = 48u32;
        let source = renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test composition source"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut bytes = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let offset = ((y * width + x) * 4) as usize;
                if x == 0 && y == 0 {
                    // Rouge linéaire opaque.
                    bytes[offset..offset + 4].copy_from_slice(&[255, 0, 0, 255]);
                } else if y == 0 && (x == 1 || x >= 24) {
                    // Transparent : le damier doit apparaître.
                    bytes[offset..offset + 4].copy_from_slice(&[0, 0, 0, 0]);
                } else {
                    // Mire linéaire 1:1 (rouge variable, vert variable, alpha 1).
                    bytes[offset] = ((x * 255) / (width - 1)) as u8;
                    bytes[offset + 1] = ((y * 255) / (height - 1)) as u8;
                    bytes[offset + 2] = 128;
                    bytes[offset + 3] = 255;
                }
            }
        }
        renderer.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &source,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let source_view = source.create_view(&wgpu::TextureViewDescriptor::default());
        let target = renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test composition target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let uniforms = composition_display_uniforms(width, height, width, height);
        let mut encoder = renderer
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test composition display"),
            });
        let mut resources = FrameResources::default();
        draw_composition_display(
            &mut encoder,
            &renderer.device,
            &renderer.queue,
            &renderer.pipelines,
            &renderer.pipelines.display,
            &target_view,
            &source_view,
            &uniforms,
            &mut resources,
        );
        let padded = (width * 4).div_ceil(256) * 256;
        let readback = renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test composition readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        renderer.queue.submit(std::iter::once(encoder.finish()));
        drop(resources);
        let pixels =
            readback_frame(&renderer.device, &readback, width, height, padded).expect("readback");
        let pixel = |x: u32, y: u32| -> [u8; 4] {
            let offset = ((y * width + x) * 4) as usize;
            [
                pixels[offset],
                pixels[offset + 1],
                pixels[offset + 2],
                pixels[offset + 3],
            ]
        };
        let srgb = |linear: f32| -> u8 {
            let encoded = if linear <= 0.0031308 {
                linear * 12.92
            } else {
                1.055 * linear.powf(1.0 / 2.4) - 0.055
            };
            (encoded.clamp(0.0, 1.0) * 255.0).round() as u8
        };
        // Pixel (0,0) rouge linéaire opaque sans décalage.
        assert_eq!(pixel(0, 0), [255, 0, 0, 255]);
        // Pixel transparent : damier clair (case paire) × 0.9 linéaire.
        let light = srgb(0.9);
        let dark = srgb(0.62);
        assert_eq!(pixel(1, 0), [light, light, light, 255]);
        // Case (1,0) du damier : sombre.
        assert_eq!(pixel(25, 0), [dark, dark, dark, 255]);
        // Mire linéaire échantillonnée à l'identique (pas de demi-texel).
        let mid = pixel(24, 24);
        let exp_r = srgb(24.0 / 47.0);
        let exp_g = srgb(24.0 / 47.0);
        let exp_b = srgb(128.0 / 255.0);
        for (actual, expected) in mid[..3].iter().zip([exp_r, exp_g, exp_b]) {
            assert!(
                (*actual as i32 - expected as i32).abs() <= 2,
                "pixel central {mid:?} != attendu ({exp_r},{exp_g},{exp_b})"
            );
        }
        assert_eq!(mid[3], 255);

        // Variante document vide : damier seul via le pipeline d'affichage de
        // surface, sans échantillonnage de contenu.
        let checker_pipeline = renderer
            .pipelines
            .create_surface_checker_pipeline(&renderer.device, wgpu::TextureFormat::Rgba8UnormSrgb);
        renderer.draw_surface_empty_checkerboard(&target_view, &checker_pipeline);
        let readback2 = renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test empty checkerboard readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = renderer
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test empty checkerboard copy"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback2,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        renderer.queue.submit(std::iter::once(encoder.finish()));
        let empty = readback_frame(&renderer.device, &readback2, width, height, padded)
            .expect("readback damier vide");
        let empty_pixel = |x: u32, y: u32| -> [u8; 4] {
            let offset = ((y * width + x) * 4) as usize;
            [
                empty[offset],
                empty[offset + 1],
                empty[offset + 2],
                empty[offset + 3],
            ]
        };
        assert_eq!(empty_pixel(0, 0), [light, light, light, 255]);
        assert_eq!(empty_pixel(25, 0), [dark, dark, dark, 255]);
        assert_eq!(empty_pixel(47, 47), [light, light, light, 255]);
    }

    #[test]
    fn composition_display_bgra_surface_et_document_vide() {
        let Ok(renderer) = GpuRenderer::new() else {
            return;
        };
        let format = wgpu::TextureFormat::Bgra8UnormSrgb;
        let pipeline = renderer
            .pipelines
            .create_surface_checker_pipeline(&renderer.device, format);
        let (width, height) = (64u32, 48u32);
        let target = renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test bgra target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        renderer.draw_surface_empty_checkerboard(&view, &pipeline);
        // Une erreur de validation wgpu aurait paniqué dans submit ; on vérifie
        // aussi que la cible contient bien le damier alterné.
        let padded = (width * 4).div_ceil(256) * 256;
        let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test bgra readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = renderer
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test bgra copy"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        renderer.queue.submit(std::iter::once(encoder.finish()));
        let pixels =
            readback_frame(&renderer.device, &buffer, width, height, padded).expect("readback");
        let first = [pixels[0], pixels[1], pixels[2], pixels[3]];
        let dark_offset = 25 * 4;
        let dark = [
            pixels[dark_offset],
            pixels[dark_offset + 1],
            pixels[dark_offset + 2],
            pixels[dark_offset + 3],
        ];
        assert_eq!(first[3], 255);
        assert_eq!(dark[3], 255);
        assert_ne!(&first[0..3], &dark[0..3]);
    }

    #[test]
    fn collecte_accepte_tous_les_modes() {
        let mut doc = DocModel::empty(8, 8, 1);
        let mut child = LayerNode::new("a", NodeKind::Raster, "A");
        child.blend = BlendMode::Multiply;
        let grid = Arc::new(TileGrid::from_fn(8, 8, |_, _| {
            pixelity_core::Rgba8::rgb(120, 60, 30)
        }));
        child.content = pixelity_core::LayerContent::Raster(grid);
        doc.root.children.push(child);
        let viewport = Viewport::fit(8, 8, 8, 8);
        let assets = std::collections::BTreeMap::new();
        let (nodes, count) = collect_plan(&doc, &viewport, &assets, None, None).expect("plan");
        assert_eq!(count, 1);
        assert_eq!(nodes.len(), 1);
    }
}
