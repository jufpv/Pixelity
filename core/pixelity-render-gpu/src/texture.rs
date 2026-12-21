//! Textures RGBA8 des calques et cibles de rendu.
//!
//! Les grilles de tuiles du domaine (`TileGrid`, pixels sRGB droits) sont
//! aplaties vers une texture `Rgba8Unorm` par calque (et par masque). Le
//! décodage sRGB est fait explicitement dans le shader de composition, si bien
//! que la même texture brute sert au contenu (décodé) et au masque (canal rouge
//! linéaire). Le cache de textures est indexé par l'identité stable du nœud
//! (`NodeId`) et le slot logique (contenu ou masque), jamais par le pointeur
//! éphémère de l'`Arc<TileGrid>`. Lorsqu'une nouvelle grille arrive pour une
//! entrée résidente, seules les tuiles dont le pointeur `Arc<Tile>` a changé
//! (ou qui ont été retirées) sont ré-uploadées par rectangles 256×256 ; les
//! tuiles partagées inchangées ne coûtent rien.

use std::collections::HashMap;
use std::sync::Arc;

use pixelity_core::{NodeId, TileGrid, TileId, TILE_BYTES, TILE_SIZE};

use crate::error::GpuError;

/// Budget mémoire par défaut des textures de calques/masques résidentes.
pub(crate) const DEFAULT_TEXTURE_BUDGET_BYTES: usize = 128 * 1024 * 1024;

/// Slot logique d'un nœud dans le cache de textures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TextureSlot {
    /// Contenu du calque (texte/vecteur rastérisé, pixels raster).
    Content,
    /// Masque alpha du nœud (calque, réglage ou groupe).
    Mask,
}

/// Entrée du cache de textures.
pub(crate) struct CachedTexture {
    /// Dernière grille ayant servi à remplir la texture (comparaison par
    /// pointeurs de tuiles `Arc<Tile>`).
    grid: Arc<TileGrid>,
    width: u32,
    height: u32,
    /// Origine (pixels locaux) de la texture : non nulle pour une grille non
    /// bornée dont les tuiles peuvent être négatives.
    origin_x: i32,
    origin_y: i32,
    /// Texture GPU sous-jacente (cible des mises à jour partielles).
    texture: wgpu::Texture,
    /// Vue de la texture, liée au bind group de composition.
    pub view: wgpu::TextureView,
    /// Octets GPU retenus (RGBA8).
    bytes: usize,
    /// Dernière frame ayant utilisé cette entrée (éviction LRU simple).
    last_used: u64,
}

#[derive(Default)]
struct NodeTextures {
    content: Option<CachedTexture>,
    mask: Option<CachedTexture>,
}

impl NodeTextures {
    fn get(&self, slot: TextureSlot) -> Option<&CachedTexture> {
        match slot {
            TextureSlot::Content => self.content.as_ref(),
            TextureSlot::Mask => self.mask.as_ref(),
        }
    }

    fn set(&mut self, slot: TextureSlot, entry: CachedTexture) {
        match slot {
            TextureSlot::Content => self.content = Some(entry),
            TextureSlot::Mask => self.mask = Some(entry),
        }
    }

    fn take(&mut self, slot: TextureSlot) -> Option<CachedTexture> {
        match slot {
            TextureSlot::Content => self.content.take(),
            TextureSlot::Mask => self.mask.take(),
        }
    }

    fn is_empty(&self) -> bool {
        self.content.is_none() && self.mask.is_none()
    }

    fn len(&self) -> usize {
        usize::from(self.content.is_some()) + usize::from(self.mask.is_some())
    }
}

/// Cache de textures RGBA8 de calques et masques.
pub(crate) struct TextureCache {
    entries: HashMap<NodeId, NodeTextures>,
    generation: u64,
    budget_bytes: usize,
    used_bytes: usize,
    /// Tuile transparente réutilisée pour effacer les tuiles retirées.
    zero_tile: Vec<u8>,
    full_uploads: u64,
    incremental_updates: u64,
    uploaded_bytes: u64,
}

/// Résultat d'une mise à jour de texture.
enum UploadOutcome {
    /// Aucune écriture (même grille déjà résidente).
    Unchanged,
    /// Allocations/upload complet d'une nouvelle texture.
    Full { bytes: u64 },
    /// Mise à jour incrémentale de tuiles (rectangles).
    Partial { tiles: u64, bytes: u64 },
}

impl TextureCache {
    /// Cache vide.
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            generation: 0,
            budget_bytes: DEFAULT_TEXTURE_BUDGET_BYTES,
            used_bytes: 0,
            zero_tile: vec![0u8; TILE_BYTES],
            full_uploads: 0,
            incremental_updates: 0,
            uploaded_bytes: 0,
        }
    }

    /// Démarre une frame (horodatage pour l'éviction).
    pub fn begin_frame(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    /// Texture d'un nœud (slot contenu ou masque).
    ///
    /// La première utilisation (ou un changement de dimensions) alloue et
    /// uploade la texture complète. Ensuite, une nouvelle grille pour la même
    /// identité ne ré-uploade que les tuiles dont le pointeur `Arc<Tile>` a
    /// changé, et efface les tuiles disparues.
    pub fn get_or_upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        node: &str,
        slot: TextureSlot,
        grid: &Arc<TileGrid>,
        max_dimension: u32,
    ) -> Result<&wgpu::TextureView, GpuError> {
        let (width, height) = grid.texture_size();
        let (origin_x, origin_y) = grid.texture_origin();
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
        let generation = self.generation;
        let existing = self.take_entry(node, slot);
        let (entry, outcome) = match existing {
            Some(mut entry)
                if entry.width == width
                    && entry.height == height
                    && entry.origin_x == origin_x
                    && entry.origin_y == origin_y =>
            {
                if Arc::ptr_eq(&entry.grid, grid) {
                    entry.last_used = generation;
                    (entry, UploadOutcome::Unchanged)
                } else {
                    let (tiles, bytes) = partial_update(
                        queue,
                        &entry.texture,
                        width,
                        height,
                        origin_x,
                        origin_y,
                        &entry.grid,
                        grid,
                        &self.zero_tile,
                    );
                    entry.grid = Arc::clone(grid);
                    entry.last_used = generation;
                    (entry, UploadOutcome::Partial { tiles, bytes })
                }
            }
            Some(_stale) => {
                // Dimensions différentes : l'ancienne texture est remplacée.
                let entry = create_full_texture(device, queue, grid, generation)?;
                let bytes = entry.bytes as u64;
                (entry, UploadOutcome::Full { bytes })
            }
            None => {
                let entry = create_full_texture(device, queue, grid, generation)?;
                let bytes = entry.bytes as u64;
                (entry, UploadOutcome::Full { bytes })
            }
        };
        match outcome {
            UploadOutcome::Unchanged => {}
            UploadOutcome::Full { bytes } => {
                self.full_uploads = self.full_uploads.saturating_add(1);
                self.uploaded_bytes = self.uploaded_bytes.saturating_add(bytes);
            }
            UploadOutcome::Partial { tiles, bytes } => {
                self.incremental_updates = self.incremental_updates.saturating_add(tiles);
                self.uploaded_bytes = self.uploaded_bytes.saturating_add(bytes);
            }
        }
        self.put_entry(node, slot, entry);
        self.entries
            .get(node)
            .and_then(|slots| slots.get(slot))
            .map(|entry| &entry.view)
            .ok_or(GpuError::InvalidDimensions {
                width,
                height,
                max: max_dimension,
            })
    }

    fn take_entry(&mut self, node: &str, slot: TextureSlot) -> Option<CachedTexture> {
        let taken = self
            .entries
            .get_mut(node)
            .and_then(|slots| slots.take(slot));
        if let Some(entry) = &taken {
            self.used_bytes = self.used_bytes.saturating_sub(entry.bytes);
        }
        let empty = self.entries.get(node).is_some_and(NodeTextures::is_empty);
        if empty {
            self.entries.remove(node);
        }
        taken
    }

    fn put_entry(&mut self, node: &str, slot: TextureSlot, entry: CachedTexture) {
        self.used_bytes = self.used_bytes.saturating_add(entry.bytes);
        self.entries
            .entry(node.to_string())
            .or_default()
            .set(slot, entry);
    }

    /// Borne le nombre d'entrées et la mémoire en évictant les plus anciennes
    /// textures **inutilisées depuis la frame précédente**.
    ///
    /// Les entrées touchées pendant la frame courante (`last_used ==
    /// generation`) sont conservées même si la somme dépasse le budget ou le
    /// nombre maximal d'entrées : les évincer ferait ré-uploader en entier tous
    /// les calques de la frame suivante (thrash) au lieu de garder le jeu de
    /// travail visible résident.
    pub fn trim(&mut self, max_entries: usize) {
        if self.len() <= max_entries && self.used_bytes <= self.budget_bytes {
            return;
        }
        let current = self.generation;
        let mut ages: Vec<(u64, NodeId, TextureSlot)> = Vec::new();
        for (node, slots) in &self.entries {
            for slot in [TextureSlot::Content, TextureSlot::Mask] {
                if let Some(entry) = slots.get(slot) {
                    if entry.last_used != current {
                        ages.push((entry.last_used, node.clone(), slot));
                    }
                }
            }
        }
        ages.sort_unstable_by_key(|(age, _, _)| *age);
        for (_, node, slot) in ages {
            if self.len() <= max_entries && self.used_bytes <= self.budget_bytes {
                break;
            }
            if let Some(entry) = self.take_entry(&node, slot) {
                let _ = entry;
            }
        }
    }

    /// Nombre de textures retenues (diagnostic, tests).
    pub fn len(&self) -> usize {
        self.entries.values().map(NodeTextures::len).sum()
    }

    /// Nombre d'allocations/updates complets de textures depuis la création.
    pub fn full_uploads(&self) -> u64 {
        self.full_uploads
    }

    /// Nombre de rectangles de tuiles mis à jour/effacés de façon
    /// incrémentale depuis la création.
    pub fn incremental_updates(&self) -> u64 {
        self.incremental_updates
    }

    /// Octets CPU→GPU écrits dans les textures depuis la création.
    pub fn uploaded_bytes(&self) -> u64 {
        self.uploaded_bytes
    }
}

fn create_full_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    grid: &Arc<TileGrid>,
    generation: u64,
) -> Result<CachedTexture, GpuError> {
    let (width, height) = grid.texture_size();
    let (origin_x, origin_y) = grid.texture_origin();
    let pixels = flatten_grid(grid, width, height, origin_x, origin_y)?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("pixelity layer texture"),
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
    Ok(CachedTexture {
        grid: Arc::clone(grid),
        width,
        height,
        origin_x,
        origin_y,
        texture,
        view,
        bytes: pixels.len(),
        last_used: generation,
    })
}

/// Compare deux grilles et n'écrit que les tuiles ajoutées, remplacées
/// (pointeur `Arc<Tile>` différent) ou retirées (effacées en transparent).
#[allow(clippy::too_many_arguments)]
fn partial_update(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    texture_width: u32,
    texture_height: u32,
    origin_x: i32,
    origin_y: i32,
    old_grid: &TileGrid,
    new_grid: &TileGrid,
    zero_tile: &[u8],
) -> (u64, u64) {
    let mut tiles = 0u64;
    let mut bytes = 0u64;
    // Tuiles retirées ou remplacées.
    for (id, old_tile) in old_grid.iter_tiles() {
        match new_grid.tile(id) {
            Some(new_tile) => {
                if Arc::ptr_eq(old_tile, new_tile) {
                    continue;
                }
                if let Some(region) = write_tile_region(
                    queue,
                    texture,
                    texture_width,
                    texture_height,
                    origin_x,
                    origin_y,
                    id,
                    new_tile.as_bytes(),
                ) {
                    tiles += 1;
                    bytes += region;
                }
            }
            None => {
                if let Some(region) = write_tile_region(
                    queue,
                    texture,
                    texture_width,
                    texture_height,
                    origin_x,
                    origin_y,
                    id,
                    zero_tile,
                ) {
                    tiles += 1;
                    bytes += region;
                }
            }
        }
    }
    // Tuiles nouvellement présentes (absentes de l'ancienne grille).
    for (id, new_tile) in new_grid.iter_tiles() {
        if old_grid.tile(id).is_some() {
            continue;
        }
        if let Some(region) = write_tile_region(
            queue,
            texture,
            texture_width,
            texture_height,
            origin_x,
            origin_y,
            id,
            new_tile.as_bytes(),
        ) {
            tiles += 1;
            bytes += region;
        }
    }
    (tiles, bytes)
}

/// Écrit une tuile (ou sa portion de bord) à ses coordonnées dans la texture.
/// Retourne le nombre d'octets de pixels écrits, ou `None` si hors grille.
#[allow(clippy::too_many_arguments)]
fn write_tile_region(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    texture_width: u32,
    texture_height: u32,
    origin_x: i32,
    origin_y: i32,
    id: TileId,
    tile_bytes: &[u8],
) -> Option<u64> {
    let rect = id.rect();
    let relative_x = rect.x.checked_sub(origin_x)?;
    let relative_y = rect.y.checked_sub(origin_y)?;
    if relative_x < 0 || relative_y < 0 {
        return None;
    }
    let origin_x = relative_x as u32;
    let origin_y = relative_y as u32;
    if origin_x >= texture_width || origin_y >= texture_height {
        return None;
    }
    let copy_width = (texture_width - origin_x).min(TILE_SIZE);
    let copy_height = (texture_height - origin_y).min(TILE_SIZE);
    let tile_row_bytes = TILE_SIZE * 4;
    let required = copy_height as usize * tile_row_bytes as usize;
    let data = if tile_bytes.len() >= required {
        tile_bytes
    } else {
        return None;
    };
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: origin_x,
                y: origin_y,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        &data[..required],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(tile_row_bytes),
            rows_per_image: Some(copy_height),
        },
        wgpu::Extent3d {
            width: copy_width,
            height: copy_height,
            depth_or_array_layers: 1,
        },
    );
    Some(u64::from(copy_width) * u64::from(copy_height) * 4)
}

fn flatten_grid(
    grid: &TileGrid,
    width: u32,
    height: u32,
    origin_x: i32,
    origin_y: i32,
) -> Result<Vec<u8>, GpuError> {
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
        let rect = id.rect();
        let relative_x = rect.x as i64 - origin_x as i64;
        let relative_y = rect.y as i64 - origin_y as i64;
        if relative_x < 0 || relative_y < 0 {
            continue;
        }
        let origin_x = relative_x as usize;
        let origin_y = relative_y as usize;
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
        let texture_a = make_texture("pixelity intermediate a");
        let texture_b = make_texture("pixelity intermediate b");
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
            label: Some("pixelity output target"),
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
        label: Some("pixelity dummy mask"),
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
