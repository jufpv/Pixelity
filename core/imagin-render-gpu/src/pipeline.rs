//! Pipelines, layouts de bind groups et uniformes de calque.
//!
//! Le cache de pipelines est le point d'extension des modes de fusion :
//! aujourd'hui seul [`BlendMode::Normal`] (et son alias de calque
//! [`BlendMode::PassThrough`]) est enregistré ; ajouter un mode consiste à
//! compiler un pipeline de composition avec le même `layout` et la même cible
//! intermédiaire (fonction de fusion dédiée ou paramètre de shader), puis à
//! l'insérer dans [`GpuPipelines::composition`].

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use imagin_core::BlendMode;

use crate::error::GpuError;
use crate::shaders::{COMPOSITION_WGSL, RESOLVE_WGSL};

/// Uniforme d'un calque (7 `vec4`, 112 octets, aligné 16).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct LayerUniforms {
    /// `(a, c, e, 0)` de l'affine sortie → contenu (`x' = a·x + c·y + e`).
    pub content_row_x: [f32; 4],
    /// `(b, d, f, 0)` de l'affine sortie → contenu (`y' = b·x + d·y + f`).
    pub content_row_y: [f32; 4],
    /// `(a, c, e, 0)` de l'affine sortie → source (vue du document).
    pub source_row_x: [f32; 4],
    /// `(b, d, f, 0)` de l'affine sortie → source.
    pub source_row_y: [f32; 4],
    /// `(largeur contenu, hauteur contenu, largeur masque, hauteur masque)`.
    pub sizes: [f32; 4],
    /// `(largeur source, hauteur source, opacité, exact)`.
    pub source_and_opacity: [f32; 4],
    /// `(a_masque, clip_source, 0, 0)`.
    pub flags: [f32; 4],
}

impl LayerUniforms {
    /// Taille en octets transmise au tampon uniforme.
    pub const SIZE: u64 = std::mem::size_of::<Self>() as u64;
}

/// Layouts et pipelines créés une fois par périphérique.
pub(crate) struct GpuPipelines {
    /// Layout du bind group de composition d'un calque.
    pub composition_layout: wgpu::BindGroupLayout,
    /// Pipelines de composition indexés par mode de fusion.
    pub composition: HashMap<BlendMode, wgpu::RenderPipeline>,
    /// Layout du bind group de résolution finale.
    pub resolve_layout: wgpu::BindGroupLayout,
    /// Pipeline de résolution (linéaire prémultiplié → sRGB droit).
    pub resolve: wgpu::RenderPipeline,
    /// Format de la cible intermédiaire effectivement retenu.
    pub intermediate_format: wgpu::TextureFormat,
}

impl GpuPipelines {
    /// Compile les shaders et construit les pipelines pour un périphérique.
    pub fn new(device: &wgpu::Device, intermediate_format: wgpu::TextureFormat) -> Self {
        let composition_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("imagin composition shader"),
            source: wgpu::ShaderSource::Wgsl(COMPOSITION_WGSL.into()),
        });
        let resolve_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("imagin resolve shader"),
            source: wgpu::ShaderSource::Wgsl(RESOLVE_WGSL.into()),
        });

        let texture_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let uniform_entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };

        let composition_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("imagin composition layout"),
                entries: &[uniform_entry, texture_entry(1), texture_entry(2)],
            });
        let composition_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("imagin composition pipeline layout"),
                bind_group_layouts: &[Some(&composition_layout)],
                immediate_size: 0,
            });

        let resolve_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("imagin resolve layout"),
            entries: &[texture_entry(0)],
        });
        let resolve_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("imagin resolve pipeline layout"),
                bind_group_layouts: &[Some(&resolve_layout)],
                immediate_size: 0,
            });

        let composition = create_composition_pipeline(
            device,
            &composition_shader,
            &composition_pipeline_layout,
            intermediate_format,
            "imagin composition normal",
        );
        let resolve = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("imagin resolve"),
            layout: Some(&resolve_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &resolve_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &resolve_shader,
                entry_point: Some("resolve_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let mut map = HashMap::new();
        map.insert(BlendMode::Normal, composition);
        Self {
            composition_layout,
            composition: map,
            resolve_layout,
            resolve,
            intermediate_format,
        }
    }

    /// Pipeline de composition pour un mode de fusion, ou erreur typée.
    pub fn composition_pipeline(&self, mode: BlendMode) -> Result<&wgpu::RenderPipeline, GpuError> {
        let key = match mode {
            BlendMode::Normal | BlendMode::PassThrough => BlendMode::Normal,
            other => {
                return Err(GpuError::UnsupportedBlendMode {
                    mode: other.id().to_string(),
                });
            }
        };
        self.composition
            .get(&key)
            .ok_or(GpuError::UnsupportedFeature {
                feature: "blend-mode-pipeline",
            })
    }
}

fn create_composition_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Construit le tampon uniforme d'un calque.
pub(crate) fn create_uniform_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("imagin layer uniform"),
        size: LayerUniforms::SIZE,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Crée un bind group de composition pour un calque.
pub(crate) fn create_composition_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    content: &wgpu::TextureView,
    mask: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("imagin layer bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(content),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(mask),
            },
        ],
    })
}

/// Crée le bind group de la passe de résolution.
pub(crate) fn create_resolve_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    source: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("imagin resolve bind group"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(source),
        }],
    })
}
