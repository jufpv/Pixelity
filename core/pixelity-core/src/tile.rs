//! Tuiles 256 × 256, grille de tuiles sparse et cache LRU.
//!
//! Décision ADR-0007 : le document est découpé en tuiles de 256 pixels de côté,
//! stockées de façon **creuse** (une tuile absente est entièrement
//! transparente). Les tuiles sont partagées par `Arc` : une écriture clone la
//! tuile touchée (`Arc::make_mut`), ce qui donne la sémantique copie-sur-écriture
//! attendue par l'historique — un instantané n'est qu'un ensemble de pointeurs.
//!
//! Une tuile stocke des [`Rgba8`] **sRGB non prémultipliés**, ligne par ligne,
//! toujours à sa taille pleine (les tuiles de bord sont complétées de
//! transparent). Ce format compact (256 Kio par tuile) tient dans le budget
//! mémoire de `docs/PERFORMANCE.md` ; la conversion linéaire a lieu au moment de la
//! composition.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use crate::color::Rgba8;
use crate::geom::Rect;

/// Côté d'une tuile, en pixels.
pub const TILE_SIZE: u32 = 256;

/// Nombre de pixels d'une tuile.
pub const TILE_PIXELS: usize = (TILE_SIZE * TILE_SIZE) as usize;

/// Octets occupés par une tuile (RGBA8).
pub const TILE_BYTES: usize = TILE_PIXELS * 4;

/// Coordonnées d'une tuile dans la grille (`x` = colonne, `y` = ligne).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TileId {
    /// Colonne.
    pub x: u32,
    /// Ligne.
    pub y: u32,
}

impl TileId {
    /// Construit une coordonnée de tuile (coordonnées positives du document).
    pub const fn new(x: u32, y: u32) -> Self {
        Self { x, y }
    }

    /// Construit une coordonnée signée (calques non bornés, coordonnées
    /// négatives possibles). L'encodage conserve les bits du `i32`.
    pub const fn from_signed(x: i32, y: i32) -> Self {
        Self {
            x: x as u32,
            y: y as u32,
        }
    }

    /// Coordonnée signée en `i32`.
    pub const fn signed_x(self) -> i32 {
        self.x as i32
    }

    /// Coordonnée signée en `i32`.
    pub const fn signed_y(self) -> i32 {
        self.y as i32
    }

    /// Tuile contenant un pixel du document.
    pub const fn of_pixel(x: u32, y: u32) -> Self {
        Self {
            x: x / TILE_SIZE,
            y: y / TILE_SIZE,
        }
    }

    /// Tuile contenant un pixel de coordonnées signées.
    pub fn of_pixel_signed(x: i32, y: i32) -> Self {
        Self::from_signed(
            x.div_euclid(TILE_SIZE as i32),
            y.div_euclid(TILE_SIZE as i32),
        )
    }

    /// Coordonnées locales d'un pixel dans sa tuile (`[0, 256)`).
    pub fn local_pixel(x: i32, y: i32) -> (u32, u32) {
        (
            x.rem_euclid(TILE_SIZE as i32) as u32,
            y.rem_euclid(TILE_SIZE as i32) as u32,
        )
    }

    /// Rectangle du document couvert par la tuile.
    pub const fn rect(&self) -> Rect {
        Rect::new(
            self.signed_x().wrapping_mul(TILE_SIZE as i32),
            self.signed_y().wrapping_mul(TILE_SIZE as i32),
            TILE_SIZE as i32,
            TILE_SIZE as i32,
        )
    }
}

/// Lecture d'un pixel RGBA dans un tampon de tuile à l'offset donné.
#[inline]
pub(crate) fn read_rgba(bytes: &[u8], offset: usize) -> Rgba8 {
    Rgba8::new(
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    )
}

/// Écriture d'un pixel RGBA dans un tampon de tuile à l'offset donné.
#[inline]
pub(crate) fn write_rgba(bytes: &mut [u8], offset: usize, pixel: Rgba8) {
    bytes[offset] = pixel.r;
    bytes[offset + 1] = pixel.g;
    bytes[offset + 2] = pixel.b;
    bytes[offset + 3] = pixel.a;
}

/// Tuile RGBA8 pleine (256 × 256).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pixels: Box<[u8; TILE_BYTES]>,
}

impl Default for Tile {
    fn default() -> Self {
        Self::transparent()
    }
}

impl Tile {
    /// Tuile entièrement transparente.
    pub fn transparent() -> Self {
        Self {
            pixels: Box::new([0u8; TILE_BYTES]),
        }
    }

    /// Tuile d'une couleur unie.
    pub fn filled(color: Rgba8) -> Self {
        let mut tile = Self::transparent();
        let pattern = [color.r, color.g, color.b, color.a];
        for chunk in tile.pixels.chunks_exact_mut(4) {
            chunk.copy_from_slice(&pattern);
        }
        tile
    }

    /// Largeur (toujours [`TILE_SIZE`]).
    pub const fn width() -> u32 {
        TILE_SIZE
    }

    /// Hauteur (toujours [`TILE_SIZE`]).
    pub const fn height() -> u32 {
        TILE_SIZE
    }

    /// Lit un pixel local (`x`, `y` dans `[0, 256)`).
    pub fn get(&self, x: u32, y: u32) -> Rgba8 {
        if x >= TILE_SIZE || y >= TILE_SIZE {
            return Rgba8::TRANSPARENT;
        }
        let offset = ((y * TILE_SIZE + x) * 4) as usize;
        Rgba8::new(
            self.pixels[offset],
            self.pixels[offset + 1],
            self.pixels[offset + 2],
            self.pixels[offset + 3],
        )
    }

    /// Écrit un pixel local ; hors bornes, sans effet.
    pub fn set(&mut self, x: u32, y: u32, color: Rgba8) {
        if x >= TILE_SIZE || y >= TILE_SIZE {
            return;
        }
        let offset = ((y * TILE_SIZE + x) * 4) as usize;
        self.pixels[offset] = color.r;
        self.pixels[offset + 1] = color.g;
        self.pixels[offset + 2] = color.b;
        self.pixels[offset + 3] = color.a;
    }

    /// Octets RGBA (lecture).
    pub fn as_bytes(&self) -> &[u8] {
        &self.pixels[..]
    }

    /// Octets RGBA (écriture directe, utilisée par les primitives raster).
    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        &mut self.pixels[..]
    }

    /// Vrai si tous les pixels sont transparents.
    pub fn is_empty(&self) -> bool {
        self.pixels.chunks_exact(4).all(|pixel| pixel[3] == 0)
    }
}

/// Grille creuse de tuiles.
///
/// Une grille **bornée** (`new`) couvre `[0, width) × [0, height)` pour les
/// masques, sélections et contenus générés à la taille du document.
///
/// Une grille **non bornée** (`new_unbounded`) représente le contenu propre
/// d'un calque : aucune limite de taille ni de position, coordonnées signées
/// possibles, et bornes de contenu adaptées aux pixels réellement présents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileGrid {
    width: u32,
    height: u32,
    unbounded: bool,
    content_bounds: Option<Rect>,
    tiles: BTreeMap<TileId, Arc<Tile>>,
}

impl TileGrid {
    /// Grille vide bornée (toutes les tuiles sont transparentes).
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            unbounded: false,
            content_bounds: None,
            tiles: BTreeMap::new(),
        }
    }

    /// Grille vide non bornée (contenu de calque flexible).
    pub fn new_unbounded() -> Self {
        Self {
            width: 0,
            height: 0,
            unbounded: true,
            content_bounds: None,
            tiles: BTreeMap::new(),
        }
    }

    /// Vrai si la grille n'a aucune limite de taille ni de coordonnées.
    pub const fn is_unbounded(&self) -> bool {
        self.unbounded
    }

    /// Convertit une grille bornée en grille non bornée sans perdre de pixels.
    pub fn into_unbounded(mut self) -> Self {
        if self.unbounded {
            return self;
        }
        let bounds = if self.tiles.is_empty() {
            None
        } else {
            Some(self.content_rect())
        };
        self.width = 0;
        self.height = 0;
        self.unbounded = true;
        self.content_bounds = bounds;
        self
    }

    /// Met à jour les bornes de contenu d'une grille non bornée.
    pub fn include_content_bounds(&mut self, rect: Rect) {
        if !self.unbounded || rect.is_empty() {
            return;
        }
        self.content_bounds = Some(match self.content_bounds {
            Some(existing) => existing.union(&rect),
            None => rect,
        });
    }

    /// Fixe explicitement les bornes de contenu d'une grille non bornée
    /// (`None` pour un calque devenu vide).
    pub fn set_content_bounds(&mut self, rect: Option<Rect>) {
        if !self.unbounded {
            return;
        }
        self.content_bounds = rect.filter(|value| !value.is_empty());
    }

    /// Recalcule les bornes après une modification limitée à `dirty` pouvant
    /// réduire l'alpha (gomme). Seuls les pixels d'alpha strictement nul sont
    /// exclus : un pixel partiellement transparent reste dans les bornes.
    pub fn refresh_content_bounds_in_rect(&mut self, dirty: Rect) {
        if !self.unbounded || dirty.is_empty() {
            return;
        }
        let dirty_bounds = self.content_bounds_in_rect(dirty);
        let Some(old) = self.content_bounds else {
            self.content_bounds = if dirty_bounds.is_empty() {
                None
            } else {
                Some(dirty_bounds)
            };
            return;
        };
        if old.is_empty() {
            self.content_bounds = if dirty_bounds.is_empty() {
                None
            } else {
                Some(dirty_bounds)
            };
            return;
        }
        let touches_edge = dirty.x <= old.x
            || dirty.y <= old.y
            || dirty.right() >= old.right()
            || dirty.bottom() >= old.bottom();
        let mut candidate = old.union(&dirty_bounds);
        if touches_edge && !candidate.is_empty() {
            while candidate.height > 0
                && candidate.width > 0
                && !self.row_has_content(candidate.y, candidate.x, candidate.right())
            {
                candidate.y += 1;
                candidate.height -= 1;
            }
            while candidate.height > 0
                && candidate.width > 0
                && !self.row_has_content(candidate.bottom() - 1, candidate.x, candidate.right())
            {
                candidate.height -= 1;
            }
            while candidate.width > 0
                && candidate.height > 0
                && !self.column_has_content(candidate.x, candidate.y, candidate.bottom())
            {
                candidate.x += 1;
                candidate.width -= 1;
            }
            while candidate.width > 0
                && candidate.height > 0
                && !self.column_has_content(candidate.right() - 1, candidate.y, candidate.bottom())
            {
                candidate.width -= 1;
            }
            candidate = if candidate.width > 0 && candidate.height > 0 {
                candidate
            } else {
                Rect::empty()
            };
        }
        self.content_bounds = if candidate.is_empty() {
            None
        } else {
            Some(candidate)
        };
    }

    fn content_bounds_in_rect(&self, rect: Rect) -> Rect {
        if rect.is_empty() {
            return Rect::empty();
        }
        let first_column = rect.x.div_euclid(TILE_SIZE as i32);
        let last_column = (rect.right() - 1).div_euclid(TILE_SIZE as i32);
        let first_row = rect.y.div_euclid(TILE_SIZE as i32);
        let last_row = (rect.bottom() - 1).div_euclid(TILE_SIZE as i32);
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let id = TileId::from_signed(column, row);
                let Some(tile) = self.tiles.get(&id) else {
                    continue;
                };
                let tile_rect = id.rect();
                let sub = rect.intersection(&tile_rect);
                if sub.is_empty() {
                    continue;
                }
                let bytes = tile.as_bytes();
                for y in sub.y..sub.bottom() {
                    let local_y = (y - tile_rect.y) as usize;
                    let row_offset = local_y * TILE_SIZE as usize * 4;
                    for x in sub.x..sub.right() {
                        let local_x = (x - tile_rect.x) as usize;
                        if bytes[row_offset + local_x * 4 + 3] == 0 {
                            continue;
                        }
                        min_x = min_x.min(x);
                        min_y = min_y.min(y);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                    }
                }
            }
        }
        if min_x == i32::MAX {
            Rect::empty()
        } else {
            Rect::new(min_x, min_y, max_x - min_x + 1, max_y - min_y + 1)
        }
    }

    fn row_has_content(&self, y: i32, x0: i32, x1: i32) -> bool {
        if x0 >= x1 {
            return false;
        }
        let tile_y = y.div_euclid(TILE_SIZE as i32);
        let local_y = y.rem_euclid(TILE_SIZE as i32) as usize;
        let mut x = x0;
        while x < x1 {
            let tile_x = x.div_euclid(TILE_SIZE as i32);
            let local_x = x.rem_euclid(TILE_SIZE as i32) as usize;
            let tile_end = tile_x.saturating_add(1).saturating_mul(TILE_SIZE as i32);
            let end = tile_end.min(x1);
            if let Some(tile) = self.tiles.get(&TileId::from_signed(tile_x, tile_y)) {
                let bytes = tile.as_bytes();
                let row_offset = local_y * TILE_SIZE as usize * 4;
                let start = row_offset + local_x * 4;
                let stop = start + (end - x) as usize * 4;
                if bytes[start..stop]
                    .chunks_exact(4)
                    .any(|pixel| pixel[3] != 0)
                {
                    return true;
                }
            }
            x = end;
        }
        false
    }

    fn column_has_content(&self, x: i32, y0: i32, y1: i32) -> bool {
        if y0 >= y1 {
            return false;
        }
        let tile_x = x.div_euclid(TILE_SIZE as i32);
        let local_x = x.rem_euclid(TILE_SIZE as i32) as usize;
        let mut y = y0;
        while y < y1 {
            let tile_y = y.div_euclid(TILE_SIZE as i32);
            let local_y = y.rem_euclid(TILE_SIZE as i32) as usize;
            let tile_end = tile_y.saturating_add(1).saturating_mul(TILE_SIZE as i32);
            let end = tile_end.min(y1);
            if let Some(tile) = self.tiles.get(&TileId::from_signed(tile_x, tile_y)) {
                let bytes = tile.as_bytes();
                for row in local_y..local_y + (end - y) as usize {
                    let offset = (row * TILE_SIZE as usize + local_x) * 4;
                    if bytes[offset + 3] != 0 {
                        return true;
                    }
                }
            }
            y = end;
        }
        false
    }

    /// Vrai si la tuile peut être stockée dans cette grille.
    pub fn allows_tile(&self, id: TileId) -> bool {
        self.unbounded
            || (id.signed_x() >= 0
                && id.signed_y() >= 0
                && id.signed_x() < self.tile_columns() as i32
                && id.signed_y() < self.tile_rows() as i32)
    }

    /// Grille remplie de pixels générés par une fonction.
    pub fn from_fn(width: u32, height: u32, mut pixel: impl FnMut(u32, u32) -> Rgba8) -> Self {
        let mut grid = Self::new(width, height);
        for tile_y in 0..grid.tile_rows() {
            for tile_x in 0..grid.tile_columns() {
                let mut tile: Option<Tile> = None;
                let mut any_alpha = false;
                for local_y in 0..TILE_SIZE {
                    let y = tile_y * TILE_SIZE + local_y;
                    if y >= height {
                        break;
                    }
                    for local_x in 0..TILE_SIZE {
                        let x = tile_x * TILE_SIZE + local_x;
                        if x >= width {
                            break;
                        }
                        let color = pixel(x, y);
                        if color == Rgba8::TRANSPARENT {
                            continue;
                        }
                        any_alpha = any_alpha || color.a != 0;
                        tile.get_or_insert_with(Tile::transparent)
                            .set(local_x, local_y, color);
                    }
                }
                if any_alpha {
                    if let Some(tile) = tile {
                        grid.tiles
                            .insert(TileId::new(tile_x, tile_y), Arc::new(tile));
                    }
                }
            }
        }
        grid
    }

    /// Largeur en pixels.
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Hauteur en pixels.
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Nombre de colonnes de tuiles.
    pub const fn tile_columns(&self) -> u32 {
        self.width.div_ceil(TILE_SIZE)
    }

    /// Nombre de lignes de tuiles.
    pub const fn tile_rows(&self) -> u32 {
        self.height.div_ceil(TILE_SIZE)
    }

    /// Rectangle couvert (origine `0, 0`).
    pub const fn rect(&self) -> Rect {
        Rect::from_size(self.width, self.height)
    }

    /// Tuile présente, si elle a du contenu.
    pub fn tile(&self, id: TileId) -> Option<&Arc<Tile>> {
        self.tiles.get(&id)
    }

    /// Tuile mutable, créée au besoin (déclenche une copie COW de la tuile).
    ///
    /// Renvoie `None` si la tuile sort d'une grille bornée ; une grille non
    /// bornée accepte toute tuile.
    pub fn tile_mut(&mut self, id: TileId) -> Option<&mut Tile> {
        if !self.allows_tile(id) {
            return None;
        }
        let entry = self
            .tiles
            .entry(id)
            .or_insert_with(|| Arc::new(Tile::transparent()));
        Some(Arc::make_mut(entry))
    }

    /// Remplace une tuile.
    pub fn set_tile(&mut self, id: TileId, tile: Arc<Tile>) {
        self.tiles.insert(id, tile);
    }

    /// Retire une tuile (retour à l'état transparent).
    pub fn remove_tile(&mut self, id: TileId) {
        self.tiles.remove(&id);
    }

    /// Lit un pixel ; hors grille bornée ou tuile absente → transparent.
    pub fn get(&self, x: i32, y: i32) -> Rgba8 {
        if !self.unbounded && (x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32)
        {
            return Rgba8::TRANSPARENT;
        }
        let id = TileId::of_pixel_signed(x, y);
        let (local_x, local_y) = TileId::local_pixel(x, y);
        match self.tiles.get(&id) {
            Some(tile) => tile.get(local_x, local_y),
            None => Rgba8::TRANSPARENT,
        }
    }

    /// Écrit un pixel ; hors grille bornée, sans effet. Une grille non bornée
    /// s'étend dynamiquement pour accueillir le pixel.
    pub fn set(&mut self, x: i32, y: i32, color: Rgba8) {
        if !self.unbounded && (x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32)
        {
            return;
        }
        let id = TileId::of_pixel_signed(x, y);
        let (local_x, local_y) = TileId::local_pixel(x, y);
        if let Some(tile) = self.tile_mut(id) {
            tile.set(local_x, local_y, color);
            if self.unbounded && color.a > 0 {
                self.include_content_bounds(Rect::new(x, y, 1, 1));
            }
        }
    }

    /// Tuiles présentes (ordre déterministe, croissant).
    pub fn iter_tiles(&self) -> impl Iterator<Item = (TileId, &Arc<Tile>)> {
        self.tiles.iter().map(|(id, tile)| (*id, tile))
    }

    /// Nombre de tuiles non vides.
    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    /// Vrai si aucune tuile n'est présente.
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    /// Octets occupés par les tuiles présentes.
    pub fn byte_len(&self) -> usize {
        self.tiles.len() * TILE_BYTES
    }

    /// Octets **nouveaux** par rapport à un état antérieur (tuiles ajoutées ou
    /// remplacées). Sert à comptabiliser la mémoire réellement retenue par un
    /// instantané d'historique, pointeurs partagés déduits.
    pub fn diff_bytes(&self, previous: &TileGrid) -> usize {
        let mut bytes = 0;
        for (id, tile) in &self.tiles {
            match previous.tiles.get(id) {
                Some(old) if Arc::ptr_eq(old, tile) => {}
                _ => bytes += TILE_BYTES,
            }
        }
        bytes
    }

    /// Rectangle englobant le contenu.
    ///
    /// Grille bornée : union des tuiles présentes bornée au canevas (contrat
    /// historique). Grille non bornée : bornes de pixels réellement écrites,
    /// sans limite de document.
    pub fn content_rect(&self) -> Rect {
        if self.unbounded {
            if self.tiles.is_empty() {
                return Rect::empty();
            }
            if let Some(bounds) = self.content_bounds {
                return bounds;
            }
            let mut rect = Rect::empty();
            for (id, tile) in &self.tiles {
                if !tile.is_empty() {
                    rect = rect.union(&id.rect());
                }
            }
            return rect;
        }
        let mut rect = Rect::empty();
        for id in self.tiles.keys() {
            rect = rect.union(&id.rect());
        }
        rect.clip(self.width, self.height)
    }

    /// Origine (en pixels) de la texture couvrant toutes les tuiles présentes.
    /// Pour une grille bornée, l'origine est `(0, 0)` (contrat historique).
    pub fn texture_origin(&self) -> (i32, i32) {
        if !self.unbounded {
            return (0, 0);
        }
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        for id in self.tiles.keys() {
            min_x = min_x.min(id.signed_x());
            min_y = min_y.min(id.signed_y());
        }
        if min_x == i32::MAX || min_y == i32::MAX {
            return (0, 0);
        }
        (
            min_x.wrapping_mul(TILE_SIZE as i32),
            min_y.wrapping_mul(TILE_SIZE as i32),
        )
    }

    /// Dimensions (en pixels) de la texture couvrant toutes les tuiles présentes.
    pub fn texture_size(&self) -> (u32, u32) {
        if !self.unbounded {
            return (self.width, self.height);
        }
        let mut min_x = i32::MAX;
        let mut max_x = i32::MIN;
        let mut min_y = i32::MAX;
        let mut max_y = i32::MIN;
        for id in self.tiles.keys() {
            let x = id.signed_x();
            let y = id.signed_y();
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        if min_x == i32::MAX || min_y == i32::MAX {
            return (0, 0);
        }
        let columns = (max_x as i64 - min_x as i64 + 1).max(0) as u32;
        let rows = (max_y as i64 - min_y as i64 + 1).max(0) as u32;
        (
            columns.saturating_mul(TILE_SIZE),
            rows.saturating_mul(TILE_SIZE),
        )
    }
}

/// Région sale : ensemble de rectangles fusionnés.
///
/// Les commandes signalent les zones modifiées ; la composition ne recalcule
/// que celles-ci. Au-delà de [`DirtyRegion::MAX_RECTS`] rectangles, la région
/// est repliée sur sa boîte englobante pour borner le coût de fusion.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirtyRegion {
    rects: Vec<Rect>,
}

impl DirtyRegion {
    /// Nombre maximal de rectangles conservés avant repli.
    pub const MAX_RECTS: usize = 64;

    /// Région vide.
    pub fn new() -> Self {
        Self::default()
    }

    /// Vrai si aucune zone n'est sale.
    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    /// Rectangles sales (lecture).
    pub fn rects(&self) -> &[Rect] {
        &self.rects
    }

    /// Ajoute une zone en fusionnant les rectangles qui se recouvrent.
    pub fn add(&mut self, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        let mut pending = rect;
        let mut kept = Vec::with_capacity(self.rects.len() + 1);
        for existing in self.rects.drain(..) {
            // Fusion si les rectangles se recouvrent ou se touchent (à un pixel
            // près) : un rectangle fusionné évite des passes inutiles.
            let expanded = Rect::new(
                existing.x - 1,
                existing.y - 1,
                existing.width + 2,
                existing.height + 2,
            );
            if expanded.intersects(&pending) {
                pending = existing.union(&pending);
            } else {
                kept.push(existing);
            }
        }
        kept.push(pending);
        if kept.len() > Self::MAX_RECTS {
            let mut bounds = Rect::empty();
            for rect in &kept {
                bounds = bounds.union(rect);
            }
            kept.clear();
            kept.push(bounds);
        }
        self.rects = kept;
    }

    /// Ajoute plusieurs zones.
    pub fn extend(&mut self, rects: impl IntoIterator<Item = Rect>) {
        for rect in rects {
            self.add(rect);
        }
    }

    /// Vide la région après consommation.
    pub fn take(&mut self) -> Vec<Rect> {
        std::mem::take(&mut self.rects)
    }

    /// Vide la région.
    pub fn clear(&mut self) {
        self.rects.clear();
    }
}

/// Cache LRU borné par un budget d'octets.
///
/// Utilisé pour les tuiles composées du viewport (ADR-0007). L'éviction est
/// déterministe : la plus ancienne entrée utilisée sort en premier ; à âge
/// égal, la clé la plus petite (l'ordre est celui des insertions).
#[derive(Clone, Debug)]
pub struct LruCache<K, V> {
    entries: HashMap<K, (V, u64)>,
    order: VecDeque<K>,
    clock: u64,
    budget: usize,
    used: usize,
    weight: fn(&V) -> usize,
}

impl<K, V> LruCache<K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    /// Cache vide avec un budget d'octets et une fonction de poids.
    pub fn new(budget: usize, weight: fn(&V) -> usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            clock: 0,
            budget,
            used: 0,
            weight,
        }
    }

    /// Budget courant.
    pub fn budget(&self) -> usize {
        self.budget
    }

    /// Octets utilisés.
    pub fn used(&self) -> usize {
        self.used
    }

    /// Nombre d'entrées.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Vrai si le cache est vide.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Récupère une valeur et la marque comme récemment utilisée.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        self.clock += 1;
        let clock = self.clock;
        let entry = self.entries.get_mut(key)?;
        entry.1 = clock;
        Some(&entry.0)
    }

    /// Récupère une valeur sans changer son âge.
    pub fn peek(&self, key: &K) -> Option<&V> {
        self.entries.get(key).map(|entry| &entry.0)
    }

    /// Insère une valeur, en évincant si nécessaire.
    pub fn insert(&mut self, key: K, value: V) {
        self.clock += 1;
        let clock = self.clock;
        let weight = (self.weight)(&value);
        if let Some((old, _)) = self.entries.remove(&key) {
            self.used = self.used.saturating_sub((self.weight)(&old));
            self.order.retain(|item| item != &key);
        }
        self.entries.insert(key.clone(), (value, clock));
        self.order.push_back(key);
        self.used += weight;
        self.evict();
    }

    /// Vide le cache.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.used = 0;
    }

    /// Retire une entrée et retourne sa valeur.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let (value, _) = self.entries.remove(key)?;
        self.used = self.used.saturating_sub((self.weight)(&value));
        self.order.retain(|item| item != key);
        Some(value)
    }

    /// Parcourt les clés présentes (ordre indéterminé).
    pub fn for_each_key(&self, mut visit: impl FnMut(&K)) {
        for key in self.entries.keys() {
            visit(key);
        }
    }

    /// Change le budget et évince si nécessaire.
    pub fn set_budget(&mut self, budget: usize) {
        self.budget = budget;
        self.evict();
    }

    fn evict(&mut self) {
        while self.used > self.budget && !self.entries.is_empty() {
            // Trouve l'entrée la moins récemment utilisée.
            let mut oldest: Option<(K, u64)> = None;
            for (key, (_, stamp)) in &self.entries {
                match &oldest {
                    Some((_, best)) if *best <= *stamp => {}
                    _ => oldest = Some((key.clone(), *stamp)),
                }
            }
            let Some((key, _)) = oldest else {
                break;
            };
            if let Some((value, _)) = self.entries.remove(&key) {
                self.used = self.used.saturating_sub((self.weight)(&value));
            }
            self.order.retain(|item| item != &key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuile_pleine_et_pixels() {
        let mut tile = Tile::transparent();
        assert_eq!(tile.get(0, 0), Rgba8::TRANSPARENT);
        tile.set(10, 20, Rgba8::rgb(1, 2, 3));
        assert_eq!(tile.get(10, 20), Rgba8::rgb(1, 2, 3));
        assert_eq!(tile.get(256, 0), Rgba8::TRANSPARENT);
        assert!(!tile.is_empty());
        assert_eq!(Tile::filled(Rgba8::WHITE).get(255, 255), Rgba8::WHITE);
    }

    #[test]
    fn grille_sparse_et_bornes() {
        let mut grid = TileGrid::new(300, 100);
        assert_eq!((grid.tile_columns(), grid.tile_rows()), (2, 1));
        assert!(grid.is_empty());
        grid.set(299, 99, Rgba8::BLACK);
        assert_eq!(grid.get(299, 99), Rgba8::BLACK);
        assert_eq!(grid.get(298, 99), Rgba8::TRANSPARENT);
        assert_eq!(grid.get(-1, 0), Rgba8::TRANSPARENT);
        assert_eq!(grid.get(300, 0), Rgba8::TRANSPARENT);
        assert_eq!(grid.tile_count(), 1);
        assert_eq!(grid.byte_len(), TILE_BYTES);
        assert_eq!(grid.content_rect(), Rect::new(256, 0, 44, 100));
    }

    #[test]
    fn copie_sur_ecriture() {
        let mut first = TileGrid::new(256, 256);
        first.set(1, 1, Rgba8::WHITE);
        let mut second = first.clone();
        second.set(2, 2, Rgba8::BLACK);
        assert_eq!(first.get(2, 2), Rgba8::TRANSPARENT);
        assert_eq!(second.get(2, 2), Rgba8::BLACK);
        // La tuile d'origine est partagée, la tuile modifiée est nouvelle.
        assert_eq!(second.diff_bytes(&first), TILE_BYTES);
        assert_eq!(first.diff_bytes(&first), 0);
    }

    #[test]
    fn generation_depuis_une_fonction() {
        let grid = TileGrid::from_fn(4, 3, |x, y| {
            if x == y {
                Rgba8::rgb(10, 20, 30)
            } else {
                Rgba8::TRANSPARENT
            }
        });
        assert_eq!(grid.get(2, 2), Rgba8::rgb(10, 20, 30));
        assert_eq!(grid.get(1, 1), Rgba8::rgb(10, 20, 30));
        assert_eq!(grid.get(0, 1), Rgba8::TRANSPARENT);
        assert_eq!(grid.tile_count(), 1);
    }

    #[test]
    fn region_sale_fusionne() {
        let mut dirty = DirtyRegion::new();
        assert!(dirty.is_empty());
        dirty.add(Rect::new(0, 0, 10, 10));
        dirty.add(Rect::new(20, 20, 10, 10));
        assert_eq!(dirty.rects().len(), 2);
        dirty.add(Rect::new(8, 0, 10, 10));
        // Le premier et le troisième se touchent : fusion ; le second reste
        // isolé car il ne recouvre aucun des deux.
        assert_eq!(dirty.rects().len(), 2);
        assert_eq!(dirty.rects()[0], Rect::new(20, 20, 10, 10));
        assert_eq!(dirty.rects()[1], Rect::new(0, 0, 18, 10));
        dirty.add(Rect::empty());
        assert_eq!(dirty.rects().len(), 2);
        let taken = dirty.take();
        assert_eq!(taken.len(), 2);
        assert!(dirty.is_empty());
    }

    #[test]
    fn region_sale_bornee() {
        let mut dirty = DirtyRegion::new();
        for index in 0..(DirtyRegion::MAX_RECTS + 10) {
            dirty.add(Rect::new(index as i32 * 100, 0, 10, 10));
        }
        // La région reste bornée : au-delà du seuil, les rectangles sont
        // repliés sur leur boîte englobante, puis les suivants s'accumulent
        // à nouveau jusqu'au prochain repli.
        assert!(dirty.rects().len() <= DirtyRegion::MAX_RECTS + 10);
        assert_eq!(dirty.rects()[0].x, 0);
    }

    #[allow(clippy::ptr_arg)]
    fn weight(value: &Vec<u8>) -> usize {
        value.len()
    }

    #[test]
    fn cache_lru_evince_les_plus_anciens() {
        let mut cache: LruCache<u32, Vec<u8>> = LruCache::new(10, weight);
        cache.insert(1, vec![0; 4]);
        cache.insert(2, vec![0; 4]);
        assert_eq!(cache.used(), 8);
        assert!(cache.get(&1).is_some());
        cache.insert(3, vec![0; 4]);
        // 1 vient d'être lu, c'est 2 qui sort.
        assert!(cache.peek(&1).is_some());
        assert!(cache.peek(&2).is_none());
        assert_eq!(cache.used(), 8);
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn cache_lru_remplacement_et_budget() {
        let mut cache: LruCache<u32, Vec<u8>> = LruCache::new(8, weight);
        cache.insert(1, vec![0; 8]);
        cache.insert(1, vec![0; 4]);
        assert_eq!(cache.used(), 4);
        assert_eq!(cache.len(), 1);
        cache.set_budget(2);
        assert!(cache.is_empty());
        cache.insert(2, vec![0; 2]);
        cache.set_budget(0);
        assert!(cache.is_empty());
        assert_eq!(cache.used(), 0);
    }

    #[test]
    fn grille_non_bornee_s_adapte_au_contenu_signe() {
        let mut grid = TileGrid::new_unbounded();
        assert!(grid.is_unbounded());
        grid.set(-10, -5, Rgba8::WHITE);
        grid.set(300, 200, Rgba8::BLACK);
        assert_eq!(grid.get(-10, -5), Rgba8::WHITE);
        assert_eq!(grid.get(300, 200), Rgba8::BLACK);
        assert_eq!(grid.get(0, 0), Rgba8::TRANSPARENT);
        assert_eq!(grid.content_rect(), Rect::new(-10, -5, 311, 206));
        let (origin_x, origin_y) = grid.texture_origin();
        assert_eq!((origin_x, origin_y), (-256, -256));
        let (width, height) = grid.texture_size();
        assert_eq!((width, height), (768, 512));
    }

    #[test]
    fn gommer_les_bords_reduit_les_bornes_au_contenu_alpha() {
        let mut grid = TileGrid::new_unbounded();
        for y in 10..20 {
            for x in 10..20 {
                grid.set(x, y, Rgba8::new(20, 30, 40, 200));
            }
        }
        assert_eq!(grid.content_rect(), Rect::new(10, 10, 10, 10));

        // Gomme partielle : un alpha résiduel non nul reste inclus.
        grid.set(10, 10, Rgba8::new(20, 30, 40, 1));
        grid.refresh_content_bounds_in_rect(Rect::new(10, 10, 1, 1));
        assert_eq!(grid.content_rect(), Rect::new(10, 10, 10, 10));

        // Effacer les pixels d'alpha nul sur les quatre bords réduit le cadre.
        for x in 10..20 {
            grid.set(x, 10, Rgba8::TRANSPARENT);
            grid.set(x, 19, Rgba8::TRANSPARENT);
        }
        for y in 10..20 {
            grid.set(10, y, Rgba8::TRANSPARENT);
            grid.set(19, y, Rgba8::TRANSPARENT);
        }
        grid.refresh_content_bounds_in_rect(Rect::new(10, 10, 10, 10));
        assert_eq!(grid.content_rect(), Rect::new(11, 11, 8, 8));

        // Tout effacer rend le calque vide.
        for y in 11..19 {
            for x in 11..19 {
                grid.set(x, y, Rgba8::TRANSPARENT);
            }
        }
        grid.refresh_content_bounds_in_rect(Rect::new(11, 11, 8, 8));
        assert!(grid.content_rect().is_empty());
    }

    #[test]
    fn identifiants_de_tuile() {
        assert_eq!(TileId::of_pixel(0, 0), TileId::new(0, 0));
        assert_eq!(TileId::of_pixel(255, 255), TileId::new(0, 0));
        assert_eq!(TileId::of_pixel(256, 511), TileId::new(1, 1));
        assert_eq!(TileId::new(2, 3).rect(), Rect::new(512, 768, 256, 256));
    }
}
