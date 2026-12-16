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
//! 3. **Textures** : chaque grille de contenu/masque (`Arc<TileGrid>`) est
//!    uploadée une fois et mise en cache par pointeur d'`Arc`.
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
//! mode de fusion), les 27 modes de fusion (séparables et HSL), les calques de
//! réglage ponctuels (exposition, balance des blancs, niveaux, courbes, HSL,
//! vibrance, étalonnage `colorBalance`, mélangeur de canaux, monochrome,
//! remplacement de couleur, inversion RVB, LUT/correspondance neutres),
//! transformations affines, masques alpha, vue de document, viewport et
//! profils sRGB.
//!
//! Limites restantes (erreur typée `gpu_unsupported`, repli CPU conseillé) :
//! profils colorimétriques non sRGB, masque racine, réglages spatiaux (clarté,
//! netteté, débruitage, débanding, super-résolution locale) et inversion du
//! canal alpha. Voir la documentation du crate.

use std::sync::Arc;

use bytemuck::bytes_of;
use imagin_app::ports::{
    Frame, PortResult, RenderRequest, Renderer, RendererCapabilities, RendererDiagnostics,
    ViewportPresent, ViewportSurfaceTarget,
};
use imagin_app::session::SessionError;
use imagin_core::{
    AdjustmentOp, Affine, BlendMode, ColorProfile, ControlStore, DocModel, LayerNode, NodeId,
    NodeKind, Rect, TileGrid, Viewport,
};
use imagin_render_cpu::CpuAssetCache;

use crate::canvas_cache::{
    canvas_eligible, CachedCanvas, CanvasCache, CanvasMetadata, DisplayFilter, DisplayOptions,
};
use crate::error::GpuError;
use crate::lut::{AdjustmentLutCache, LUT_SEGMENTS};
use crate::pipeline::{
    blend_code, create_adjustment_bind_group, create_composition_bind_group,
    create_display_bind_group, create_group_bind_group, create_resolve_bind_group,
    create_uniform_buffer, AdjustmentUniforms, DisplayUniforms, GpuPipelines, GroupUniforms,
    LayerUniforms,
};
use crate::surface::{configure_surface, ProviderWindow};
use crate::texture::{create_dummy_mask, OutputTarget, PingPongTargets, TextureCache};

/// Taille d'un chunk de sortie (pixels écran) pour l'invalidation
/// incrémentale et la grille du cache GPU.
pub const CACHE_CHUNK_SIZE: u32 = 512;

/// Budget mémoire par défaut du cache de checkpoints GPU (256 Mio).
const DEFAULT_CACHE_BUDGET_BYTES: usize = 256 * 1024 * 1024;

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

/// Rendu GPU headless : composition de calques et readback `Frame`.
///
/// ```no_run
/// use imagin_app::ports::{RenderRequest, Renderer};
/// use imagin_core::{DocModel, Viewport};
/// use imagin_render_gpu::GpuRenderer;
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
    /// Pipeline de résolution de composition compilé pour le format de surface.
    surface_resolve: Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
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

    fn find_prefix_exact(
        &mut self,
        context: &CacheContext,
        nodes: &[RenderNode],
    ) -> Option<CachedSurface> {
        let tick = self.next_tick();
        let index = self.prefixes.iter().position(|entry| {
            entry.context == *context
                && entry.nodes.len() == nodes.len()
                && same_render_nodes(&entry.nodes, nodes)
        })?;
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
            let seed = CachedSurface::new(device, width, height, format, "imagin transparent seed");
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("imagin clear transparent seed"),
            });
            clear_target(&mut encoder, &seed.view, "imagin clear transparent seed");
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
            label: Some("imagin gpu device"),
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
            surface_resolve: None,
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

    /// Met à jour seulement les chunks sales du canevas résident et les
    /// régions correspondantes de la chaîne de mips.
    fn apply_partial_canvas_update(
        &mut self,
        document: &DocModel,
        canvas: &CachedCanvas,
        nodes: &[RenderNode],
        chunks: &[Rect],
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
        self.texture_cache.trim(128);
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
                label: Some("imagin canvas partial update"),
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
        let mip_passes = canvas.encode_mip_update(&mut encoder, &self.pipelines, chunks);
        self.queue.submit(std::iter::once(encoder.finish()));
        drop(resources);
        drop(seed);
        Ok(mip_passes)
    }

    /// Prépare (ou réutilise) le canevas résident pour une frame de viewport.
    fn ensure_resident_canvas(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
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
            self.canvas_cache.invalidate();
            return Ok(ResidentCanvasState::Legacy);
        }
        // Pendant un drag sans dirty-rect exploitable, le chemin composition
        // directe avec checkpoints reste préféré au canevas document.
        if self.moving_layer.is_some() && request.dirty.is_empty() {
            return Ok(ResidentCanvasState::Legacy);
        }
        let visible = viewport.doc_rect().clip(document.width, document.height);
        if visible.is_empty() {
            self.last_draw_count = 0;
            return Ok(ResidentCanvasState::Transparent);
        }
        let canonical_viewport = Viewport::fit(
            document.width,
            document.height,
            document.width,
            document.height,
        );
        let canonical_plan = {
            let assets = self.asset_cache.prepare(document);
            collect_plan(document, &canonical_viewport, assets)
        };
        let (nodes, draw_count) = match canonical_plan {
            Ok(plan) => plan,
            Err(error) => {
                self.canvas_cache.invalidate();
                return Err(error);
            }
        };
        if nodes.is_empty() {
            self.canvas_cache.invalidate();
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
                    if let Some((old_metadata, canvas)) = self.canvas_cache.take_compatible(
                        document.width,
                        document.height,
                        document.source_width,
                        document.source_height,
                        document.view,
                        document.profile,
                    ) {
                        match self.apply_partial_canvas_update(document, &canvas, &nodes, &chunks) {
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
            return Ok(ResidentCanvasState::Legacy);
        }
        let canvas_width = document.width;
        let canvas_height = document.height;
        let format = self.pipelines.intermediate_format;
        let canvas: CachedCanvas = self.canvas_cache.build_canvas(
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
        self.texture_cache.trim(128);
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
                label: Some("imagin canvas build"),
            });
        let mut resources = FrameResources::default();
        clear_target(
            &mut encoder,
            &self.targets[0].views[0],
            "imagin clear canvas root",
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
            "imagin canvas copy pass",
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
    /// déplacement de calque actif retombe sur le chemin historique.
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
        match self.ensure_resident_canvas(document, request)? {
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
        let canvas_view =
            self.canvas_cache
                .sample_view()
                .cloned()
                .ok_or(GpuError::UnsupportedFeature {
                    feature: "resident-canvas",
                })?;
        let display_format = if self.premultiplied_output {
            wgpu::TextureFormat::Rgba8Unorm
        } else {
            wgpu::TextureFormat::Rgba8UnormSrgb
        };
        let output_needs_alloc = self.output_target.as_ref().is_none_or(|target| {
            target.width != out_width
                || target.height != out_height
                || target.format != display_format
        });
        if output_needs_alloc {
            self.output_target = Some(OutputTarget::new(
                &self.device,
                out_width,
                out_height,
                display_format,
            ));
        }
        let padded_bytes_per_row = (out_width * 4).div_ceil(256) * 256;
        let readback_needs_alloc = self
            .readback
            .as_ref()
            .is_none_or(|(width, height, _)| *width != out_width || *height != out_height);
        if readback_needs_alloc {
            let size = u64::from(padded_bytes_per_row) * u64::from(out_height);
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("imagin readback"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.readback = Some((out_width, out_height, buffer));
        }
        let rotation = options.rotation_degrees.to_radians();
        let (sine, cosine) = rotation.sin_cos();
        let filter_code = resolve_display_filter(options.filter, viewport, rotation);
        let uniforms = display_uniforms(
            document,
            viewport,
            out_width,
            out_height,
            options,
            cosine,
            sine,
            filter_code,
        );
        let uniform = create_uniform_buffer(&self.device, DisplayUniforms::SIZE);
        self.queue.write_buffer(&uniform, 0, bytes_of(&uniforms));
        let bind_group = create_display_bind_group(
            &self.device,
            &self.pipelines.display_layout,
            &uniform,
            &canvas_view,
            &self.pipelines.sampler_linear,
            &self.pipelines.sampler_nearest,
        );
        let output_target = self
            .output_target
            .as_ref()
            .ok_or(GpuError::UnsupportedFeature {
                feature: "output-target",
            })?;
        let readback_buffer = self
            .readback
            .as_ref()
            .map(|(_, _, buffer)| buffer.clone())
            .ok_or(GpuError::UnsupportedFeature {
                feature: "readback-buffer",
            })?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("imagin cached viewport frame"),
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
            &bind_group,
            "imagin display pass",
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
        self.queue.submit(std::iter::once(encoder.finish()));
        let pixels = readback_frame(
            &self.device,
            &readback_buffer,
            out_width,
            out_height,
            padded_bytes_per_row,
        )?;
        drop(uniform);
        drop(bind_group);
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
        self.ensure_surface_resolve(format);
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
        let current = self.surface_display.as_ref().map(|(format, _)| *format);
        if current != Some(format) {
            let pipeline = self
                .pipelines
                .create_surface_display_pipeline(&self.device, format);
            self.surface_display = Some((format, pipeline));
        }
    }

    fn ensure_surface_resolve(&mut self, format: wgpu::TextureFormat) {
        let current = self.surface_resolve.as_ref().map(|(format, _)| *format);
        if current != Some(format) {
            let pipeline = self
                .pipelines
                .create_surface_resolve_pipeline(&self.device, format);
            self.surface_resolve = Some((format, pipeline));
        }
    }

    /// Compose directement la pile de calques dans la texture de surface, sans
    /// readback. Utilise les checkpoints de préfixe/suffixe du compositor
    /// incrémental : les calques inchangés ne sont pas recomposés pendant un
    /// drag ou une édition, et seuls les calques modifiés + résolution sont
    /// rejoués.
    fn render_composition_to_surface(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
        target_view: &wgpu::TextureView,
        resolve_pipeline: &wgpu::RenderPipeline,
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
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("imagin clear surface empty"),
                });
            clear_target(&mut encoder, target_view, "imagin clear surface empty");
            self.queue.submit(std::iter::once(encoder.finish()));
            self.last_draw_count = 0;
            self.cache.record_empty();
            return Ok((out_width, out_height));
        }

        let plan_result = {
            let assets = self.asset_cache.prepare(document);
            collect_plan(document, viewport, assets)
        };
        let (nodes, draw_count) = plan_result?;
        self.last_draw_count = draw_count;
        if nodes.is_empty() {
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("imagin clear surface empty"),
                });
            clear_target(&mut encoder, target_view, "imagin clear surface empty");
            self.queue.submit(std::iter::once(encoder.finish()));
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
                    "imagin suffix cache",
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
        self.texture_cache.trim(128);
        let required_depth = max_group_depth(&prepared_middle) + 1;
        ensure_targets(
            &mut self.targets,
            &self.device,
            out_width,
            out_height,
            format,
            required_depth,
        );

        let mut middle_captures: Vec<Option<CachedSurface>> = Vec::new();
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
                    "imagin prefix checkpoint",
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
                "imagin prefix final",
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
                label: Some("imagin surface composition"),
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
                    clear_target(&mut encoder, &targets[0].views[0], "imagin clear root");
                }
                current = 0;
            } else {
                if prefix_len == 0 {
                    clear_target(&mut encoder, &targets[0].views[0], "imagin clear root");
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
            let resolve_bind_group = create_resolve_bind_group(
                device,
                &pipelines.resolve_layout,
                &targets[0].views[current],
            );
            draw_fullscreen(
                &mut encoder,
                target_view,
                resolve_pipeline,
                &resolve_bind_group,
                "imagin surface resolve pass",
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            );
            resources.bind_groups.push(resolve_bind_group);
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
        self.cache.context = Some(ctx.clone());
        self.cache.last_nodes = nodes.clone();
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
    /// checkpoints incrémentaux dans la texture de surface.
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

        let use_resident = canvas_eligible(document.width, document.height, max_dimension);
        let resident_state = if use_resident {
            self.ensure_resident_canvas(document, request)?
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
                let canvas_view = self.canvas_cache.sample_view().cloned().ok_or(
                    GpuError::UnsupportedFeature {
                        feature: "resident-canvas",
                    },
                )?;
                let options = DisplayOptions {
                    // La surface Android est opaque : le damier est composé dans
                    // le shader pour représenter la transparence du document.
                    checkerboard: true,
                    checker_size: 24.0,
                    ..DisplayOptions::default()
                };
                let rotation = options.rotation_degrees.to_radians();
                let (sine, cosine) = rotation.sin_cos();
                let filter = resolve_display_filter(options.filter, &request.viewport, rotation);
                let uniforms = display_uniforms(
                    document,
                    &request.viewport,
                    out_width,
                    out_height,
                    &options,
                    cosine,
                    sine,
                    filter,
                );
                let uniform = create_uniform_buffer(&self.device, DisplayUniforms::SIZE);
                self.queue.write_buffer(&uniform, 0, bytes_of(&uniforms));
                let bind_group = create_display_bind_group(
                    &self.device,
                    &self.pipelines.display_layout,
                    &uniform,
                    &canvas_view,
                    &self.pipelines.sampler_linear,
                    &self.pipelines.sampler_nearest,
                );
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
                            label: Some("imagin gpu present"),
                        });
                draw_fullscreen(
                    &mut encoder,
                    &view,
                    display_pipeline,
                    &bind_group,
                    "imagin surface display pass",
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                );
                self.queue.submit(std::iter::once(encoder.finish()));
                drop(bind_group);
                drop(uniform);
            }
            ResidentCanvasState::Transparent if use_resident => {
                let mut encoder =
                    self.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("imagin gpu present"),
                        });
                clear_target(&mut encoder, &view, "imagin clear surface");
                self.queue.submit(std::iter::once(encoder.finish()));
            }
            _ => {
                self.ensure_surface_resolve(format);
                let (_, pipeline) = self.surface_resolve.take().ok_or(GpuError::Surface {
                    detail: "pipeline de résolution de surface absent".to_string(),
                })?;
                let outcome =
                    self.render_composition_to_surface(document, request, &view, &pipeline);
                self.surface_resolve = Some((format, pipeline));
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

        let plan_result = {
            let assets = self.asset_cache.prepare(document);
            collect_plan(document, viewport, assets)
        };
        let (nodes, draw_count) = plan_result?;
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
                    "imagin suffix cache",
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

        let last_nodes = self.cache.last_nodes.clone();
        let prev_final = if context_matches && !last_nodes.is_empty() {
            self.cache.find_prefix_exact(&ctx, &last_nodes)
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
        self.texture_cache.trim(128);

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
        let output_needs_alloc = self.output_target.as_ref().is_none_or(|target| {
            target.width != out_width
                || target.height != out_height
                || target.format != output_format
        });
        if output_needs_alloc {
            self.output_target = Some(OutputTarget::new(
                &self.device,
                out_width,
                out_height,
                output_format,
            ));
        }
        let padded_bytes_per_row = (out_width * 4).div_ceil(256) * 256;
        let readback_needs_alloc = self
            .readback
            .as_ref()
            .is_none_or(|(width, height, _)| *width != out_width || *height != out_height);
        if readback_needs_alloc {
            let size = u64::from(padded_bytes_per_row) * u64::from(out_height);
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("imagin readback"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.readback = Some((out_width, out_height, buffer));
        }

        let mut middle_captures: Vec<Option<CachedSurface>> = Vec::new();
        let mut final_capture: Option<CachedSurface> = None;
        let mut final_capture_partial: Option<CachedSurface> = None;
        if can_partial {
            if !self.cache.has_prefix(&ctx, &nodes) {
                let surface = CachedSurface::new(
                    &self.device,
                    out_width,
                    out_height,
                    format,
                    "imagin incremental final",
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
                        "imagin prefix checkpoint",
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
                    "imagin prefix final",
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
                label: Some("imagin gpu frame"),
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
                        "imagin resolve incremental",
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
                        clear_target(&mut encoder, &targets[0].views[0], "imagin clear root");
                    }
                    current = 0;
                } else {
                    if prefix_len == 0 {
                        clear_target(&mut encoder, &targets[0].views[0], "imagin clear root");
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
                    "imagin resolve pass",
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
        self.cache.last_nodes = nodes.clone();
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
    scissor: Option<Rect>,
) -> usize {
    let backdrop_view = backdrop_override.unwrap_or(&targets[depth].views[current]);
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
            );
            draw_fullscreen_with_scissor(
                encoder,
                &targets[depth].views[output],
                &pipelines.composition,
                &bind_group,
                "imagin layer pass",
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
            );
            draw_fullscreen_with_scissor(
                encoder,
                &targets[depth].views[output],
                &pipelines.adjustment,
                &bind_group,
                "imagin adjustment pass",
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
                "imagin clear group",
            );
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
            );
            draw_fullscreen_with_scissor(
                encoder,
                &targets[depth].views[output],
                &pipelines.group,
                &bind_group,
                "imagin group pass",
                wgpu::LoadOp::Load,
                scissor,
            );
            resources.uniform_buffers.push(uniform);
            resources.bind_groups.push(bind_group);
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
    };
    queue.write_buffer(&uniform, 0, bytes_of(&uniforms));
    let bind_group = create_group_bind_group(
        device,
        &pipelines.group_layout,
        &uniform,
        &targets.views[current],
        suffix_view,
        dummy_mask_view,
    );
    draw_fullscreen_with_scissor(
        encoder,
        &targets.views[output],
        &pipelines.group,
        &bind_group,
        "imagin suffix pass",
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

/// Plan de rendu : calque, réglage ou groupe isolé.
#[derive(Clone)]
pub(crate) enum RenderNode {
    /// Calque de contenu (raster, texte, vecteur, stylé, prépassé).
    Layer(LayerDraw),
    /// Calque de réglage ponctuel.
    Adjustment(AdjustmentDraw),
    /// Groupe isolé (opacité, masque ou fusion non normale).
    Group(GroupDraw),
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

impl RenderNode {
    fn id(&self) -> &str {
        match self {
            RenderNode::Layer(draw) => &draw.id,
            RenderNode::Adjustment(draw) => &draw.id,
            RenderNode::Group(draw) => &draw.id,
        }
    }

    /// Peut être composé une fois sur transparence puis fusionné en Normal par-dessus
    /// le calque déplacé (les groupes isolés conservent leur propre mélange).
    fn cacheable_normal_suffix(&self) -> bool {
        match self {
            RenderNode::Layer(draw) => draw.uniforms.flags[2] == 0.0,
            RenderNode::Group(draw) => draw.uniforms.flags[1] == 0.0,
            RenderNode::Adjustment(_) => false,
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
        match node {
            RenderNode::Layer(draw) => {
                let content_view = texture_cache
                    .get_or_upload(device, queue, &draw.content, max_dimension)?
                    .clone();
                let mask_view = match &draw.mask {
                    Some(mask) => texture_cache
                        .get_or_upload(device, queue, mask, max_dimension)?
                        .clone(),
                    None => dummy_mask.clone(),
                };
                prepared.push(PreparedNode::Layer {
                    uniforms: draw.uniforms,
                    content_view,
                    mask_view,
                });
            }
            RenderNode::Adjustment(draw) => {
                let mask_view = match &draw.mask {
                    Some(mask) => texture_cache
                        .get_or_upload(device, queue, mask, max_dimension)?
                        .clone(),
                    None => dummy_mask.clone(),
                };
                let lut_view = lut_cache.view_for(device, queue, &draw.op)?;
                prepared.push(PreparedNode::Adjustment {
                    uniforms: draw.uniforms,
                    mask_view,
                    lut_view,
                });
            }
            RenderNode::Group(group) => {
                let mask_view = match &group.mask {
                    Some(mask) => texture_cache
                        .get_or_upload(device, queue, mask, max_dimension)?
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
                prepared.push(PreparedNode::Group {
                    uniforms: group.uniforms,
                    mask_view,
                    children,
                });
            }
        }
    }
    Ok(prepared)
}

fn max_group_depth(nodes: &[PreparedNode]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            PreparedNode::Group { children, .. } => 1 + max_group_depth(children),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

fn count_draws(nodes: &[RenderNode]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            RenderNode::Layer(_) | RenderNode::Adjustment(_) => 1,
            RenderNode::Group(group) => count_draws(&group.children),
        })
        .sum()
}

fn collect_plan(
    document: &DocModel,
    viewport: &Viewport,
    assets: &std::collections::BTreeMap<NodeId, Arc<TileGrid>>,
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
    };
    let mut nodes = Vec::new();
    // Ordre de composition : bas de pile d'abord (les enfants sont listés du
    // haut vers le bas dans le panneau, comme le compositeur CPU).
    for child in root.children.iter().rev() {
        collect_node(child, root_opacity, root.transform, &context, &mut nodes)?;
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
            // Même critère d'aplatissement que `imagin_core::render`
            // (le masque racine est refusé en amont, donc `parent_mask` est
            // toujours absent ici).
            let flattened = matches!(node.blend, BlendMode::Normal | BlendMode::PassThrough)
                && node.opacity >= 1.0
                && node.mask.is_none();
            if flattened {
                for child in node.children.iter().rev() {
                    collect_node(child, opacity, total_transform, context, nodes)?;
                }
                return Ok(());
            }
            if node.mask.as_ref().is_some_and(|mask| mask.is_empty()) {
                return Ok(());
            }
            let inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
            let combined = inverse * context.document.view;
            let out_to_mask = output_affine(combined, context.viewport);
            let exact =
                context.document.view.is_integer_translation() && inverse.is_integer_translation();
            let (mask_width, mask_height) = node.mask.as_ref().map_or((0.0, 0.0), |mask| {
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
                    if node.mask.is_some() { 1.0 } else { 0.0 },
                    blend_code(normalized_blend),
                    0.0,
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
                mask: node.mask.clone(),
                uniforms,
                children,
            }));
            Ok(())
        }
        NodeKind::Raster | NodeKind::Vector | NodeKind::Text => {
            let content = context
                .assets
                .get(&node.id)
                .cloned()
                .or_else(|| node.content.tiles().cloned());
            let Some(content) = content else {
                return Ok(());
            };
            if content.is_empty() {
                return Ok(());
            }
            if let Some(mask) = &node.mask {
                // Grille sans aucune tuile = masque noir partout : le calque
                // est invisible (contrat CPU).
                if mask.is_empty() {
                    return Ok(());
                }
            }
            let normalized_blend = if node.blend == BlendMode::PassThrough {
                BlendMode::Normal
            } else {
                node.blend
            };
            let inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
            let combined = inverse * context.document.view;
            let exact = combined.is_integer_translation();
            let out_to_content = output_affine(combined, context.viewport);
            let content_width = content.width() as f32;
            let content_height = content.height() as f32;
            let (mask_width, mask_height) = node.mask.as_ref().map_or((0.0, 0.0), |mask| {
                (mask.width() as f32, mask.height() as f32)
            });
            let uniforms = LayerUniforms {
                content_row_x: [out_to_content.a, out_to_content.c, out_to_content.e, 0.0],
                content_row_y: [out_to_content.b, out_to_content.d, out_to_content.f, 0.0],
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
                    opacity,
                    if exact { 1.0 } else { 0.0 },
                ],
                flags: [
                    if node.mask.is_some() { 1.0 } else { 0.0 },
                    if context.clip_source { 1.0 } else { 0.0 },
                    blend_code(normalized_blend),
                    0.0,
                ],
            };
            nodes.push(RenderNode::Layer(LayerDraw {
                id: node.id.clone(),
                content,
                mask: node.mask.clone(),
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
            if node.mask.as_ref().is_some_and(|mask| mask.is_empty()) {
                return Ok(());
            }
            let inverse = total_transform.inverse().unwrap_or(Affine::IDENTITY);
            let combined = inverse * context.document.view;
            let out_to_mask = output_affine(combined, context.viewport);
            let exact = combined.is_integer_translation();
            let (mask_width, mask_height) = node.mask.as_ref().map_or((0.0, 0.0), |mask| {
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
                    if node.mask.is_some() { 1.0 } else { 0.0 },
                    blend_code(normalized_blend),
                    LUT_SEGMENTS,
                    0.0,
                ],
            };
            nodes.push(RenderNode::Adjustment(AdjustmentDraw {
                id: node.id.clone(),
                op: op.clone(),
                mask: node.mask.clone(),
                uniforms,
            }));
            Ok(())
        }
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
        checker: [options.checker_size.max(1.0), 0.9, 0.62, 0.0],
    }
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
    fn collecte_accepte_tous_les_modes() {
        let mut doc = DocModel::empty(8, 8, 1);
        let mut child = LayerNode::new("a", NodeKind::Raster, "A");
        child.blend = BlendMode::Multiply;
        let grid = Arc::new(TileGrid::from_fn(8, 8, |_, _| {
            imagin_core::Rgba8::rgb(120, 60, 30)
        }));
        child.content = imagin_core::LayerContent::Raster(grid);
        doc.root.children.push(child);
        let viewport = Viewport::fit(8, 8, 8, 8);
        let assets = std::collections::BTreeMap::new();
        let (nodes, count) = collect_plan(&doc, &viewport, &assets).expect("plan");
        assert_eq!(count, 1);
        assert_eq!(nodes.len(), 1);
    }
}
