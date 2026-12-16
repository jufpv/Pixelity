//! Textures RGBA8 des calques et cibles de rendu.
//!
//! Les grilles de tuiles du domaine (`TileGrid`, pixels sRGB droits) sont
//! aplaties vers une texture `Rgba8Unorm` par calque (et par masque). Le
//! décodage sRGB est fait explicitement dans le shader de composition, si bien
//! que la même texture brute sert au contenu (décodé) et au masque (canal rouge
//! linéaire). Un cache par pointeur d'`Arc<TileGrid>` évite de ré-uploader un
//! calque inchangé entre deux frames.

use std::collections::HashMap;
use std::sync::Arc;

use imagin_core::{TileGrid, TILE_SIZE};

use crate::error::GpuError;

/// Entrée du cache de textures.
pub(crate) struct CachedTexture {
    grid: Arc<TileGrid>,
    width: u32,
    height: u32,
    /// Vue de la texture, liée au bind group de composition.
    pub view: wgpu::TextureView,
    /// Dernière frame ayant utilisé cette entrée (éviction LRU simple).
    last_used: u64,
}

/// Cache de textures RGBA8 de calques.
pub(crate) struct TextureCache {
    entries: HashMap<(usize, u32, u32), CachedTexture>,
    generation: u64,
}

impl TextureCache {
    /// Cache vide.
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            generation: 0,
        }
    }

    /// Démarre une frame (horodatage pour l'éviction).
    pub fn begin_frame(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    /// Texture d'une grille, uploadée à la première utilisation.
    pub fn get_or_upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        grid: &Arc<TileGrid>,
        max_dimension: u32,
    ) -> Result<&wgpu::TextureView, GpuError> {
        let width = grid.width();
        let height = grid.height();
        if width == 0 || height == 0 {
            return Err(GpuError::InvalidDimensions {
                width,
                height,
                max: max_dimension,
            });
        }
        if width > max_dimension || height > max_dimension {
            return Err(GpuError::InvalidDimensions {
                width,
                height,
                max: max_dimension,
            });
        }
        let key = (Arc::as_ptr(grid) as usize, width, height);
        let generation = self.generation;
        let matches_entry = |entry: &CachedTexture| {
            Arc::ptr_eq(&entry.grid, grid) && entry.width == width && entry.height == height
        };
        let hit = self.entries.get(&key).is_some_and(matches_entry);
        if !hit {
            self.entries.remove(&key);
            // Libère d'abord une éventuelle entrée morte au même pointeur.
            let pixels = flatten_grid(grid)?;
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("imagin layer texture"),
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
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &pixels,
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
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            self.entries.insert(
                key,
                CachedTexture {
                    grid: Arc::clone(grid),
                    width,
                    height,
                    view,
                    last_used: generation,
                },
            );
        }
        let entry = self
            .entries
            .get_mut(&key)
            .ok_or(GpuError::InvalidDimensions {
                width,
                height,
                max: max_dimension,
            })?;
        entry.last_used = generation;
        Ok(&entry.view)
    }

    /// Borne le nombre d'entrées en évictant les plus anciennes.
    pub fn trim(&mut self, max_entries: usize) {
        if self.entries.len() <= max_entries {
            return;
        }
        let mut ages: Vec<(u64, (usize, u32, u32))> = self
            .entries
            .iter()
            .map(|(key, entry)| (entry.last_used, *key))
            .collect();
        ages.sort_unstable_by_key(|(age, _)| *age);
        let remove = self.entries.len().saturating_sub(max_entries);
        for (_, key) in ages.into_iter().take(remove) {
            self.entries.remove(&key);
        }
    }

    /// Nombre de textures retenues (diagnostic, tests).
    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

fn flatten_grid(grid: &TileGrid) -> Result<Vec<u8>, GpuError> {
    let width = grid.width();
    let height = grid.height();
    let len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(GpuError::InvalidDimensions {
            width,
            height,
            max: u32::MAX,
        })?;
    let mut output = vec![0u8; len];
    let stride = width as usize * 4;
    for (id, tile) in grid.iter_tiles() {
        let origin_x = (id.x * TILE_SIZE) as usize;
        let origin_y = (id.y * TILE_SIZE) as usize;
        if origin_x >= width as usize || origin_y >= height as usize {
            continue;
        }
        let copy_width = (width as usize - origin_x).min(TILE_SIZE as usize);
        let copy_height = (height as usize - origin_y).min(TILE_SIZE as usize);
        let row_bytes = copy_width * 4;
        for row in 0..copy_height {
            let source = row * TILE_SIZE as usize * 4;
            let destination = (origin_y + row) * stride + origin_x * 4;
            output[destination..destination + row_bytes]
                .copy_from_slice(&tile.as_bytes()[source..source + row_bytes]);
        }
    }
    Ok(output)
}

/// Paire de cibles intermédiaires ping-pong (linéaire prémultiplié).
///
/// Chaque passe de composition lit une des deux textures (fond accumulé) et
/// écrit dans l'autre, ce qui permet d'évaluer tous les modes de fusion et les
/// réglages sans état de fusion fixe ni lecture/écriture simultanée.
pub(crate) struct PingPongTargets {
    /// Largeur des cibles.
    pub width: u32,
    /// Hauteur des cibles.
    pub height: u32,
    /// Textures des deux cibles (maintenues vivantes avec leurs vues).
    pub _textures: [wgpu::Texture; 2],
    /// Vues des deux cibles.
    pub views: [wgpu::TextureView; 2],
}

impl PingPongTargets {
    /// Crée une paire de cibles pour une taille de sortie.
    pub fn new(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        intermediate_format: wgpu::TextureFormat,
    ) -> Self {
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let make_texture = |label: &str| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: intermediate_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let texture_a = make_texture("imagin intermediate a");
        let texture_b = make_texture("imagin intermediate b");
        let view_a = texture_a.create_view(&wgpu::TextureViewDescriptor::default());
        let view_b = texture_b.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            width,
            height,
            _textures: [texture_a, texture_b],
            views: [view_a, view_b],
        }
    }
}

/// Cible de sortie (source de la copie de readback).
pub(crate) struct OutputTarget {
    /// Largeur de la cible.
    pub width: u32,
    /// Hauteur de la cible.
    pub height: u32,
    /// Format de la cible (`Rgba8UnormSrgb` pour le contrat droit,
    /// `Rgba8Unorm` pour la résolution prémultipliée explicite).
    pub format: wgpu::TextureFormat,
    /// Texture de sortie.
    pub texture: wgpu::Texture,
    /// Vue de la texture de sortie.
    pub view: wgpu::TextureView,
}

impl OutputTarget {
    /// Crée la cible de sortie pour une taille et un format donnés.
    pub fn new(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("imagin output target"),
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
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            width,
            height,
            format,
            texture,
            view,
        }
    }
}

/// Texture unicolore 1×1 servant de masque neutre (liaison toujours présente).
pub(crate) fn create_dummy_mask(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("imagin dummy mask"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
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
        &[255, 255, 255, 255],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}
