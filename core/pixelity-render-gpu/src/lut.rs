//! LUT 3D des réglages ponctuels.
//!
//! Un calque de réglage est résolu côté cœur en un [`AdjustmentOp`] opaque.
//! Pour couvrir tous les réglages ponctuels sans dupliquer leurs formules en
//! WGSL, l'adaptateur GPU évalue l'opérateur CPU (`AdjustmentOp::apply_pixel`)
//! sur une grille régulière `N³` de couleurs sRGB linéaires droites et upload
//! une texture 3D `Rgba16Float`. L'axe d'entrée de la LUT est paramétré en
//! sRGB codé (plus fin dans les ombres, là où les réglages de couleur sont les
//! plus non linéaires) ; le shader convertit la couleur droite linéaire en
//! coordonnée sRGB avant l'échantillonnage trilinéaire. La LUT est mise en
//! cache par opérateur
//! (`AdjustmentOp: PartialEq`) : une translation de calque ne la reconstruit
//! jamais ; seul un changement de réglage la remplace.
//!
//! Contrat CPU miroir (`pixelity_core::adjustments`) :
//! - les opérateurs ponctuels préservent l'alpha ; une inversion du canal
//!   `Alpha` (ou tout opérateur qui modifierait l'alpha) est refusée par
//!   [`GpuError::UnsupportedFeature`] (`adjustment-alpha`) ;
//! - les opérateurs spatiaux (`AdjustmentOp::tile_halo() > 0` : clarté,
//!   netteté, débruitage, débanding, super-résolution locale) sont refusés
//!   (`adjustment-spatial`), car ils nécessitent un voisinage de pixels.

use pixelity_core::{AdjustmentOp, LinRgba};

use crate::error::GpuError;

/// Résolution de la LUT (nombre de points par axe).
pub(crate) const LUT_SIZE: u32 = 33;

/// Nombre de segments de la LUT (`LUT_SIZE - 1`), transmis au shader.
pub(crate) const LUT_SEGMENTS: f32 = (LUT_SIZE - 1) as f32;

struct LutEntry {
    op: AdjustmentOp,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Cache borné (LRU grossier) des LUT de réglages.
pub(crate) struct AdjustmentLutCache {
    entries: Vec<LutEntry>,
    max_entries: usize,
}

impl AdjustmentLutCache {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            max_entries: 16,
        }
    }

    /// Vue de la LUT d'un opérateur, construite et uploadée au premier usage.
    pub fn view_for(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        op: &AdjustmentOp,
    ) -> Result<wgpu::TextureView, GpuError> {
        if let Some(index) = self.entries.iter().position(|entry| &entry.op == op) {
            let entry = self.entries.remove(index);
            let view = entry.view.clone();
            // Remet en fin de liste (approximation LRU).
            self.entries.push(entry);
            return Ok(view);
        }
        if op.tile_halo() > 0 {
            return Err(GpuError::UnsupportedFeature {
                feature: "adjustment-spatial",
            });
        }
        let data = build_lut_data(op)?;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pixelity adjustment lut"),
            size: wgpu::Extent3d {
                width: LUT_SIZE,
                height: LUT_SIZE,
                depth_or_array_layers: LUT_SIZE,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(LUT_SIZE * 16),
                rows_per_image: Some(LUT_SIZE),
            },
            wgpu::Extent3d {
                width: LUT_SIZE,
                height: LUT_SIZE,
                depth_or_array_layers: LUT_SIZE,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        if self.entries.len() >= self.max_entries {
            self.entries.remove(0);
        }
        self.entries.push(LutEntry {
            op: op.clone(),
            _texture: texture,
            view: view.clone(),
        });
        Ok(view)
    }
}

impl Default for AdjustmentLutCache {
    fn default() -> Self {
        Self::new()
    }
}

fn build_lut_data(op: &AdjustmentOp) -> Result<Vec<u8>, GpuError> {
    let size = LUT_SIZE as usize;
    let mut data = Vec::with_capacity(size * size * size * 16);
    let scale = 1.0 / (LUT_SIZE - 1) as f32;
    for b in 0..size {
        let blue = srgb_to_linear(b as f32 * scale);
        for g in 0..size {
            let green = srgb_to_linear(g as f32 * scale);
            for r in 0..size {
                let red = srgb_to_linear(r as f32 * scale);
                let input = LinRgba {
                    r: red,
                    g: green,
                    b: blue,
                    a: 1.0,
                };
                let output = op.apply_pixel(input);
                if !output.a.is_finite() || (output.a - 1.0).abs() > 1e-6 {
                    return Err(GpuError::UnsupportedFeature {
                        feature: "adjustment-alpha",
                    });
                }
                for channel in [output.r, output.g, output.b] {
                    let value = if channel.is_finite() {
                        channel.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    data.extend_from_slice(&value.to_le_bytes());
                }
                // Alpha de la LUT (non utilisé par le shader).
                data.extend_from_slice(&1.0f32.to_le_bytes());
            }
        }
    }
    Ok(data)
}
