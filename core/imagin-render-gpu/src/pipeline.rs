//! Pipelines, layouts de bind groups et uniformes de calque, groupe et réglage.
//!
//! Trois pipelines de composition partagent la même cible intermédiaire
//! linéaire prémultipliée et écrivent le résultat complet (la fusion est
//! calculée dans le shader, sans état de fusion fixe) :
//!
//! - [`GpuPipelines::composition`] : un calque (raster, texte, vecteur, stylé
//!   ou prépassé par effets) échantillonné par affine ;
//! - [`GpuPipelines::group`] : composition d'un groupe isolé préalablement
//!   rendu dans sa propre cible ;
//! - [`GpuPipelines::adjustment`] : calque de réglage ponctuel via LUT 3D.
//!
//! Le pipeline de résolution convertit la cible linéaire prémultipliée vers
//! `Rgba8UnormSrgb` droit.

use bytemuck::{Pod, Zeroable};
use imagin_core::BlendMode;

use crate::shaders::{
    adjustment_wgsl, canvas_copy_wgsl, composition_wgsl, display_wgsl, group_wgsl, mip_wgsl,
    resolve_wgsl,
};

/// Code numérique d'un mode de fusion, aligné sur l'ordre de
/// [`BlendMode::ALL`] et sur le `switch` du shader.
pub(crate) fn blend_code(mode: BlendMode) -> f32 {
    match mode {
        BlendMode::Normal => 0.0,
        BlendMode::Darken => 1.0,
        BlendMode::Multiply => 2.0,
        BlendMode::ColorBurn => 3.0,
        BlendMode::LinearBurn => 4.0,
        BlendMode::DarkerColor => 5.0,
        BlendMode::Lighten => 6.0,
        BlendMode::Screen => 7.0,
        BlendMode::ColorDodge => 8.0,
        BlendMode::LinearDodge => 9.0,
        BlendMode::LighterColor => 10.0,
        BlendMode::Overlay => 11.0,
        BlendMode::SoftLight => 12.0,
        BlendMode::HardLight => 13.0,
        BlendMode::VividLight => 14.0,
        BlendMode::LinearLight => 15.0,
        BlendMode::PinLight => 16.0,
        BlendMode::HardMix => 17.0,
        BlendMode::Difference => 18.0,
        BlendMode::Exclusion => 19.0,
        BlendMode::Subtract => 20.0,
        BlendMode::Divide => 21.0,
        BlendMode::Hue => 22.0,
        BlendMode::Saturation => 23.0,
        BlendMode::Color => 24.0,
        BlendMode::Luminosity => 25.0,
        BlendMode::PassThrough => 26.0,
    }
}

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
    /// `(a_masque, clip_source, code_mode_fusion, 0)`.
    pub flags: [f32; 4],
}

impl LayerUniforms {
    /// Taille en octets transmise au tampon uniforme.
    pub const SIZE: u64 = std::mem::size_of::<Self>() as u64;
}

/// Uniforme d'un groupe isolé (4 `vec4`, 64 octets).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct GroupUniforms {
    /// `(a, c, e, 0)` sortie → masque local du groupe.
    pub mask_row_x: [f32; 4],
    /// `(b, d, f, 0)` sortie → masque local du groupe.
    pub mask_row_y: [f32; 4],
    /// `(largeur masque, hauteur masque, opacité, exact)`.
    pub params: [f32; 4],
    /// `(a_masque, code_mode_fusion, 0, 0)`.
    pub flags: [f32; 4],
}

impl GroupUniforms {
    /// Taille en octets transmise au tampon uniforme.
    pub const SIZE: u64 = std::mem::size_of::<Self>() as u64;
}

/// Uniforme d'un calque de réglage (4 `vec4`, 64 octets).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct AdjustmentUniforms {
    /// `(a, c, e, 0)` sortie → masque local du réglage.
    pub mask_row_x: [f32; 4],
    /// `(b, d, f, 0)` sortie → masque local du réglage.
    pub mask_row_y: [f32; 4],
    /// `(largeur masque, hauteur masque, opacité, exact)`.
    pub params: [f32; 4],
    /// `(a_masque, code_mode_fusion, segments_lut, 0)`.
    pub flags: [f32; 4],
}

impl AdjustmentUniforms {
    /// Taille en octets transmise au tampon uniforme.
    pub const SIZE: u64 = std::mem::size_of::<Self>() as u64;
}

/// Uniforme de la passe d'affichage du canevas résident (4 `vec4`, 64 octets).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct DisplayUniforms {
    /// `(largeur sortie, hauteur sortie, largeur canevas, hauteur canevas)`.
    pub sizes: [f32; 4],
    /// `(pas_x, pas_y, centre_document_x, centre_document_y)`.
    pub mapping: [f32; 4],
    /// `(cosinus, sinus, code_filtre, damier_actif)`.
    pub params: [f32; 4],
    /// `(taille_case, gris_clair, gris_fonce, 0)`.
    pub checker: [f32; 4],
}

impl DisplayUniforms {
    /// Taille en octets transmise au tampon uniforme.
    pub const SIZE: u64 = std::mem::size_of::<Self>() as u64;
}

/// Layouts et pipelines créés une fois par périphérique.
pub(crate) struct GpuPipelines {
    /// Layout du bind group de composition d'un calque.
    pub composition_layout: wgpu::BindGroupLayout,
    /// Pipeline de composition d'un calque (tous modes de fusion).
    pub composition: wgpu::RenderPipeline,
    /// Layout du bind group de composition d'un groupe isolé.
    pub group_layout: wgpu::BindGroupLayout,
    /// Pipeline de composition d'un groupe isolé.
    pub group: wgpu::RenderPipeline,
    /// Layout du bind group d'un calque de réglage.
    pub adjustment_layout: wgpu::BindGroupLayout,
    /// Pipeline de calque de réglage (LUT 3D).
    pub adjustment: wgpu::RenderPipeline,
    /// Layout du bind group de résolution finale (et de la copie canevas).
    pub resolve_layout: wgpu::BindGroupLayout,
    /// Pipeline de résolution (linéaire prémultiplié → sRGB droit) pour la
    /// cible headless `Rgba8UnormSrgb`.
    pub resolve: wgpu::RenderPipeline,
    /// Module et layout conservés pour compiler une variante de résolution
    /// vers le format de surface (`Bgra8UnormSrgb`/`Rgba8UnormSrgb`).
    resolve_shader: wgpu::ShaderModule,
    resolve_pipeline_layout: wgpu::PipelineLayout,
    /// Pipeline de résolution direct vers RGBA8 sRGB prémultiplié
    /// (cible `Rgba8Unorm`, contrat du transport GPU).
    pub resolve_premultiplied: wgpu::RenderPipeline,
    /// Pipeline de copie linéaire prémultipliée vers le niveau 0 du canevas.
    pub canvas_copy: wgpu::RenderPipeline,
    /// Layout du bind group de génération de mip.
    pub mip_layout: wgpu::BindGroupLayout,
    /// Pipeline de réduction mip (niveau n → n+1).
    pub mip: wgpu::RenderPipeline,
    /// Layout du bind group d'affichage du canevas mipmappé.
    pub display_layout: wgpu::BindGroupLayout,
    /// Pipeline d'affichage (canevas mipmappé → cible sRGB, damier, rotation).
    pub display: wgpu::RenderPipeline,
    /// Pipeline d'affichage direct prémultiplié (cible `Rgba8Unorm`).
    pub display_premultiplied: wgpu::RenderPipeline,
    /// Shader et layout d'affichage conservés pour compiler une variante
    /// vers le format de surface.
    display_shader: wgpu::ShaderModule,
    display_pipeline_layout: wgpu::PipelineLayout,
    /// Sampler linéaire clamp (mips, filtrage bilinéaire/trilinéaire).
    pub sampler_linear: wgpu::Sampler,
    /// Sampler au plus proche clamp (filtrage nearest).
    pub sampler_nearest: wgpu::Sampler,
    /// Format de la cible intermédiaire effectivement retenu.
    pub intermediate_format: wgpu::TextureFormat,
}

impl GpuPipelines {
    /// Compile les shaders et construit les pipelines pour un périphérique.
    pub fn new(device: &wgpu::Device, intermediate_format: wgpu::TextureFormat) -> Self {
        let composition_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("imagin composition shader"),
            source: wgpu::ShaderSource::Wgsl(composition_wgsl().into()),
        });
        let group_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("imagin group shader"),
            source: wgpu::ShaderSource::Wgsl(group_wgsl().into()),
        });
        let adjustment_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("imagin adjustment shader"),
            source: wgpu::ShaderSource::Wgsl(adjustment_wgsl().into()),
        });
        let resolve_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("imagin resolve shader"),
            source: wgpu::ShaderSource::Wgsl(resolve_wgsl().into()),
        });
        let canvas_copy_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("imagin canvas copy shader"),
            source: wgpu::ShaderSource::Wgsl(canvas_copy_wgsl().into()),
        });
        let mip_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("imagin mip shader"),
            source: wgpu::ShaderSource::Wgsl(mip_wgsl().into()),
        });
        let display_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("imagin display shader"),
            source: wgpu::ShaderSource::Wgsl(display_wgsl().into()),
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
        let filterable_texture_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry =
            |binding: u32, binding_type: wgpu::SamplerBindingType| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(binding_type),
                count: None,
            };
        let texture3d_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D3,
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
                entries: &[
                    uniform_entry,
                    texture_entry(1),
                    texture_entry(2),
                    texture_entry(3),
                ],
            });
        let group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("imagin group layout"),
            entries: &[
                uniform_entry,
                texture_entry(1),
                texture_entry(2),
                texture_entry(3),
            ],
        });
        let adjustment_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("imagin adjustment layout"),
            entries: &[
                uniform_entry,
                texture_entry(1),
                texture_entry(2),
                texture3d_entry(3),
            ],
        });
        let resolve_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("imagin resolve layout"),
            entries: &[texture_entry(0)],
        });
        let mip_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("imagin mip layout"),
            entries: &[
                filterable_texture_entry(0),
                sampler_entry(1, wgpu::SamplerBindingType::Filtering),
            ],
        });
        let display_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("imagin display layout"),
            entries: &[
                uniform_entry,
                filterable_texture_entry(1),
                sampler_entry(2, wgpu::SamplerBindingType::Filtering),
                sampler_entry(3, wgpu::SamplerBindingType::NonFiltering),
            ],
        });

        let composition_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("imagin composition pipeline layout"),
                bind_group_layouts: &[Some(&composition_layout)],
                immediate_size: 0,
            });
        let group_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("imagin group pipeline layout"),
                bind_group_layouts: &[Some(&group_layout)],
                immediate_size: 0,
            });
        let adjustment_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("imagin adjustment pipeline layout"),
                bind_group_layouts: &[Some(&adjustment_layout)],
                immediate_size: 0,
            });
        let resolve_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("imagin resolve pipeline layout"),
                bind_group_layouts: &[Some(&resolve_layout)],
                immediate_size: 0,
            });
        let mip_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("imagin mip pipeline layout"),
            bind_group_layouts: &[Some(&mip_layout)],
            immediate_size: 0,
        });
        let display_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("imagin display pipeline layout"),
                bind_group_layouts: &[Some(&display_layout)],
                immediate_size: 0,
            });

        let composition = create_fullscreen_pipeline(
            device,
            &composition_shader,
            &composition_pipeline_layout,
            intermediate_format,
            "imagin composition",
        );
        let group = create_fullscreen_pipeline(
            device,
            &group_shader,
            &group_pipeline_layout,
            intermediate_format,
            "imagin group",
        );
        let adjustment = create_fullscreen_pipeline(
            device,
            &adjustment_shader,
            &adjustment_pipeline_layout,
            intermediate_format,
            "imagin adjustment",
        );
        let resolve = create_resolve_pipeline(
            device,
            &resolve_shader,
            &resolve_pipeline_layout,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            "imagin resolve",
        );

        let canvas_copy = create_entry_pipeline(
            device,
            &canvas_copy_shader,
            &resolve_pipeline_layout,
            intermediate_format,
            "imagin canvas copy",
            "copy_main",
        );
        let mip = create_entry_pipeline(
            device,
            &mip_shader,
            &mip_pipeline_layout,
            intermediate_format,
            "imagin mip",
            "mip_main",
        );
        let display = create_entry_pipeline(
            device,
            &display_shader,
            &display_pipeline_layout,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            "imagin display",
            "display_main",
        );
        let display_premultiplied = create_entry_pipeline(
            device,
            &display_shader,
            &display_pipeline_layout,
            wgpu::TextureFormat::Rgba8Unorm,
            "imagin display premultiplied",
            "display_premultiplied_main",
        );
        let sampler_linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("imagin linear sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let sampler_nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("imagin nearest sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let resolve_premultiplied =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("imagin resolve premultiplied"),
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
                    entry_point: Some("resolve_premultiplied_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            });

        Self {
            composition_layout,
            composition,
            group_layout,
            group,
            adjustment_layout,
            adjustment,
            resolve_layout,
            resolve,
            resolve_shader,
            resolve_pipeline_layout,
            resolve_premultiplied,
            canvas_copy,
            mip_layout,
            mip,
            display_layout,
            display,
            display_premultiplied,
            display_shader,
            display_pipeline_layout,
            sampler_linear,
            sampler_nearest,
            intermediate_format,
        }
    }

    /// Compile (ou recompile) la passe de résolution de composition vers le
    /// format de la surface de présentation (formats sRGB).
    pub fn create_surface_resolve_pipeline(
        &self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        create_resolve_pipeline(
            device,
            &self.resolve_shader,
            &self.resolve_pipeline_layout,
            format,
            "imagin resolve surface",
        )
    }

    /// Compile la passe d'affichage du canevas résident vers le format de la
    /// surface de présentation (formats sRGB).
    pub fn create_surface_display_pipeline(
        &self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        create_entry_pipeline(
            device,
            &self.display_shader,
            &self.display_pipeline_layout,
            format,
            "imagin display surface",
            "display_main",
        )
    }
}

fn create_resolve_pipeline(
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
            entry_point: Some("resolve_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn create_fullscreen_pipeline(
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
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn create_entry_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    label: &str,
    fragment_entry: &str,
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
            entry_point: Some(fragment_entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Construit un tampon uniforme d'une taille donnée.
pub(crate) fn create_uniform_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("imagin uniform"),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Crée un bind group de composition d'un calque.
pub(crate) fn create_composition_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    backdrop: &wgpu::TextureView,
    content: &wgpu::TextureView,
    mask: &wgpu::TextureView,
) -> wgpu::BindGroup {
    create_textured_bind_group(
        device,
        layout,
        "imagin composition bind group",
        uniform,
        backdrop,
        content,
        mask,
    )
}

/// Crée le bind group d'un groupe isolé (fond + cible interne + masque).
pub(crate) fn create_group_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    backdrop: &wgpu::TextureView,
    inner: &wgpu::TextureView,
    mask: &wgpu::TextureView,
) -> wgpu::BindGroup {
    create_textured_bind_group(
        device,
        layout,
        "imagin group bind group",
        uniform,
        backdrop,
        inner,
        mask,
    )
}

fn create_textured_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    label: &str,
    uniform: &wgpu::Buffer,
    backdrop: &wgpu::TextureView,
    content: &wgpu::TextureView,
    mask: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(backdrop),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(content),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(mask),
            },
        ],
    })
}

/// Crée le bind group d'un calque de réglage (fond + masque + LUT 3D).
pub(crate) fn create_adjustment_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    backdrop: &wgpu::TextureView,
    mask: &wgpu::TextureView,
    lut: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("imagin adjustment bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(backdrop),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(mask),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(lut),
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

/// Crée le bind group d'une réduction mip (niveau source + sampler linéaire).
pub(crate) fn create_mip_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    source: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("imagin mip bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(source),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// Crée le bind group de la passe d'affichage du canevas.
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_display_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    canvas: &wgpu::TextureView,
    linear_sampler: &wgpu::Sampler,
    nearest_sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("imagin display bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(canvas),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(linear_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(nearest_sampler),
            },
        ],
    })
}
