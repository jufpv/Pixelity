//! Renderer GPU headless (`wgpu`) au-dessus du port `Renderer`.
//!
//! ## Cycle d'une frame
//!
//! 1. **Collecte** : l'arbre de calques est aplati en une liste ordonnée de
//!    draws (bas → haut), avec opacité cumulée, transformation affine cumulée
//!    et masque alpha éventuel.
//! 2. **Textures** : chaque `TileGrid` de contenu/masque est aplatie en RGBA8
//!    et mise en cache par pointeur d'`Arc` (aucun ré-upload d'un calque
//!    inchangé).
//! 3. **Composition** : une passe plein cadre par calque dans une cible
//!    linéaire prémultipliée (format flottant si l'adaptateur le permet),
//!    mélange source-over prémultiplié, décodage sRGB et échantillonnage
//!    exact/bilinéaire identiques au compositeur CPU.
//! 4. **Résolution** : passage linéaire prémultiplié → `Rgba8UnormSrgb` droit.
//! 5. **Readback** : copie texture → tampon aligné 256 octets → `Frame`.
//!
//! ## Périmètre volontairement typé
//!
//! Sont couverts les calques raster (et tout nœud portant du contenu raster),
//! les groupes traversants sans isolation, les transformations affines, la vue
//! de document (recadrage/rotation), l'opacité, les masques alpha, la
//! viewport et le mode Normal. Les autres cas renvoient une [`GpuError`]
//! explicite (voir [`GpuError`]) pour que l'intégrateur retombe sur le CPU.

use std::sync::Arc;

use imagin_app::ports::{
    Frame, PortResult, RenderRequest, Renderer, RendererCapabilities, RendererDiagnostics,
};
use imagin_app::session::SessionError;
use imagin_core::effects::has_active_effects;
use imagin_core::{
    Affine, BlendMode, ColorProfile, DocModel, LayerNode, NodeKind, Rect, TileGrid, Viewport,
};

use crate::error::GpuError;
use crate::pipeline::{
    create_composition_bind_group, create_resolve_bind_group, create_uniform_buffer, GpuPipelines,
    LayerUniforms,
};
use crate::texture::{create_dummy_mask, RenderTargets, TextureCache};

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

/// Rendu GPU headless : composition de calques raster et readback `Frame`.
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
    capabilities: GpuCapabilities,
    pipelines: GpuPipelines,
    texture_cache: TextureCache,
    dummy_mask_view: wgpu::TextureView,
    targets: Option<RenderTargets>,
    readback: Option<(u32, u32, wgpu::Buffer)>,
    last_draw_count: usize,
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
        let supported_blend_modes = vec![BlendMode::Normal, BlendMode::PassThrough];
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
            capabilities,
            pipelines,
            texture_cache: TextureCache::new(),
            dummy_mask_view,
            targets: None,
            readback: None,
            last_draw_count: 0,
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

    /// Rendu d'une viewport, retournant l'erreur GPU typée sans conversion.
    pub fn try_render_viewport(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
    ) -> Result<Frame, GpuError> {
        self.render_frame(document, &request.viewport)
    }

    fn render_frame(
        &mut self,
        document: &DocModel,
        viewport: &Viewport,
    ) -> Result<Frame, GpuError> {
        let (out_width, out_height) = viewport.output_size();
        let max_dimension = self.capabilities.max_texture_dimension_2d;
        if out_width > max_dimension || out_height > max_dimension {
            return Err(GpuError::InvalidDimensions {
                width: out_width,
                height: out_height,
                max: max_dimension,
            });
        }
        let dirty = vec![Rect::from_size(out_width, out_height)];
        let pixel_bytes = (out_width as usize)
            .checked_mul(out_height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(GpuError::InvalidDimensions {
                width: out_width,
                height: out_height,
                max: max_dimension,
            })?;
        let visible = viewport.doc_rect().clip(document.width, document.height);
        if visible.is_empty() {
            self.last_draw_count = 0;
            return Ok(Frame {
                width: out_width,
                height: out_height,
                pixels: vec![0u8; pixel_bytes],
                revision: document.revision,
                dirty,
            });
        }

        let draws = collect_draws(document, viewport)?;
        self.last_draw_count = draws.len();
        if draws.is_empty() {
            return Ok(Frame {
                width: out_width,
                height: out_height,
                pixels: vec![0u8; pixel_bytes],
                revision: document.revision,
                dirty,
            });
        }

        self.texture_cache.begin_frame();
        let mut prepared = Vec::with_capacity(draws.len());
        for draw in &draws {
            let content_view = self
                .texture_cache
                .get_or_upload(&self.device, &self.queue, &draw.content, max_dimension)?
                .clone();
            let mask_view = match &draw.mask {
                Some(mask) => self
                    .texture_cache
                    .get_or_upload(&self.device, &self.queue, mask, max_dimension)?
                    .clone(),
                None => self.dummy_mask_view.clone(),
            };
            prepared.push((draw.blend, draw.uniforms, content_view, mask_view));
        }
        self.texture_cache.trim(128);

        let needs_targets = self
            .targets
            .as_ref()
            .is_none_or(|targets| targets.width != out_width || targets.height != out_height);
        if needs_targets {
            self.targets = Some(RenderTargets::new(
                &self.device,
                out_width,
                out_height,
                self.pipelines.intermediate_format,
            ));
        }
        let (intermediate_view, final_view, final_texture) = {
            let targets = self.targets.as_ref().ok_or(GpuError::UnsupportedFeature {
                feature: "render-targets",
            })?;
            (
                targets.intermediate_view.clone(),
                targets.final_view.clone(),
                targets.final_texture.clone(),
            )
        };

        let mut uniform_buffers = Vec::with_capacity(prepared.len());
        let mut bind_groups = Vec::with_capacity(prepared.len());
        for (blend, uniforms, content_view, mask_view) in &prepared {
            // Valide le mode de fusion avant de créer les ressources.
            let _ = self.pipelines.composition_pipeline(*blend)?;
            let buffer = create_uniform_buffer(&self.device);
            self.queue
                .write_buffer(&buffer, 0, bytemuck::bytes_of(uniforms));
            let bind_group = create_composition_bind_group(
                &self.device,
                &self.pipelines.composition_layout,
                &buffer,
                content_view,
                mask_view,
            );
            uniform_buffers.push(buffer);
            bind_groups.push((*blend, bind_group));
        }

        let resolve_bind_group = create_resolve_bind_group(
            &self.device,
            &self.pipelines.resolve_layout,
            &intermediate_view,
        );

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("imagin gpu frame"),
            });
        {
            let color_attachment = Some(wgpu::RenderPassColorAttachment {
                view: &intermediate_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("imagin composition pass"),
                color_attachments: &[color_attachment],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for (blend, bind_group) in &bind_groups {
                let pipeline = self.pipelines.composition_pipeline(*blend)?;
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bind_group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        {
            let color_attachment = Some(wgpu::RenderPassColorAttachment {
                view: &final_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("imagin resolve pass"),
                color_attachments: &[color_attachment],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipelines.resolve);
            pass.set_bind_group(0, &resolve_bind_group, &[]);
            pass.draw(0..3, 0..1);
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
        let readback_buffer = self
            .readback
            .as_ref()
            .map(|(_, _, buffer)| buffer.clone())
            .ok_or(GpuError::UnsupportedFeature {
                feature: "readback-buffer",
            })?;

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &final_texture,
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
        drop(uniform_buffers);
        drop(bind_groups);

        Ok(Frame {
            width: out_width,
            height: out_height,
            pixels,
            revision: document.revision,
            dirty,
        })
    }
}

impl Renderer for GpuRenderer {
    fn render_viewport(
        &mut self,
        document: &DocModel,
        request: &RenderRequest,
    ) -> PortResult<Frame> {
        self.render_frame(document, &request.viewport)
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
            });
        }
        let viewport = Viewport::fit(
            document.width,
            document.height,
            document.width,
            document.height,
        );
        self.render_frame(document, &viewport)
            .map_err(SessionError::from)
    }

    fn diagnostics(&self) -> RendererDiagnostics {
        let backend = format!("{:?}", self.capabilities.backend).to_lowercase();
        RendererDiagnostics::gpu(
            Some(self.capabilities.adapter_name.clone()),
            Some(backend),
            RendererCapabilities {
                max_texture_dimension_2d: self.capabilities.max_texture_dimension_2d,
                supports_compute: false,
                supports_external_surface: false,
            },
        )
    }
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

/// Un calque prêt à être dessiné.
#[derive(Debug)]
struct LayerDraw {
    content: Arc<TileGrid>,
    mask: Option<Arc<TileGrid>>,
    blend: BlendMode,
    uniforms: LayerUniforms,
}

fn collect_draws(document: &DocModel, viewport: &Viewport) -> Result<Vec<LayerDraw>, GpuError> {
    if document.profile != ColorProfile::Srgb {
        return Err(GpuError::UnsupportedProfile {
            profile: document.profile.label().to_string(),
        });
    }
    let root = &document.root;
    let root_opacity = root.opacity.clamp(0.0, 1.0);
    if !root.visible || root_opacity <= 0.0 {
        return Ok(Vec::new());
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
    };
    let mut draws = Vec::new();
    // Ordre de composition : bas de pile d'abord (les enfants sont listés du
    // haut vers le bas dans le panneau, comme le compositeur CPU).
    for child in root.children.iter().rev() {
        collect_node(child, root_opacity, root.transform, &context, &mut draws)?;
    }
    Ok(draws)
}

struct CollectContext<'a> {
    document: &'a DocModel,
    viewport: &'a Viewport,
    out_to_source: Affine,
    clip_source: bool,
}

fn collect_node(
    node: &LayerNode,
    parent_opacity: f32,
    parent_transform: Affine,
    context: &CollectContext<'_>,
    draws: &mut Vec<LayerDraw>,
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
            if !matches!(node.blend, BlendMode::Normal | BlendMode::PassThrough) {
                return Err(GpuError::UnsupportedBlendMode {
                    mode: node.blend.id().to_string(),
                });
            }
            let flattened = matches!(node.blend, BlendMode::Normal | BlendMode::PassThrough)
                && node.opacity >= 1.0;
            if !flattened || node.mask.is_some() {
                return Err(GpuError::UnsupportedFeature {
                    feature: "group-isolation",
                });
            }
            for child in node.children.iter().rev() {
                collect_node(child, opacity, total_transform, context, draws)?;
            }
            Ok(())
        }
        NodeKind::Raster | NodeKind::Vector | NodeKind::Text => {
            if !matches!(node.blend, BlendMode::Normal | BlendMode::PassThrough) {
                return Err(GpuError::UnsupportedBlendMode {
                    mode: node.blend.id().to_string(),
                });
            }
            if node.vector.is_some() || node.text.is_some() || node.styles.is_some() {
                return Err(GpuError::UnsupportedFeature {
                    feature: "vector-text-styles",
                });
            }
            if has_active_effects(&node.effects) {
                return Err(GpuError::UnsupportedFeature {
                    feature: "layer-effects",
                });
            }
            let Some(content) = node.content.tiles() else {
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
                    0.0,
                    0.0,
                ],
            };
            draws.push(LayerDraw {
                content: Arc::clone(content),
                mask: node.mask.clone(),
                blend: node.blend,
                uniforms,
            });
            Ok(())
        }
        NodeKind::Adjustment => {
            if node.adjustment.is_some() {
                return Err(GpuError::UnsupportedFeature {
                    feature: "adjustment-layers",
                });
            }
            Ok(())
        }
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
    fn mode_non_normal_est_typé() {
        let doc = {
            let mut doc = DocModel::empty(8, 8, 1);
            let mut child = LayerNode::new("a", NodeKind::Raster, "A");
            child.blend = BlendMode::Multiply;
            doc.root.children.push(child);
            doc
        };
        let viewport = Viewport::fit(8, 8, 8, 8);
        let error = collect_draws(&doc, &viewport).expect_err("mode non normal");
        assert_eq!(
            error,
            GpuError::UnsupportedBlendMode {
                mode: "multiply".to_string()
            }
        );
        assert!(error.to_string().contains("multiply"));
    }
}
