//! Moteur pur des effets classiques (M8).
//!
//! Contrat public consommé par la session, l'arbre de rendu et le pont FFI.
//! Les effets s'appliquent à une [`TileGrid`] RGBA8 **sRGB droite (non
//! prémultipliée)**, de dimensions `width × height` bornées au document.
//!
//! # Conventions
//!
//! - Le tampon de travail interne est **linéaire prémultiplié `f32`**
//!   (`Rgba8::to_linear_premultiplied` / `Rgba8::from_linear_premultiplied`)
//!   pour les flous, distorsions, netteté et effets de couleur. Seules les
//!   opérations de quantification (`posterize`, `comic`, `halftoneDots`,
//!   `halftoneLines`) et les courbes du traitement croisé passent
//!   explicitement par le sRGB encodé, conformément à la spec EFF-01-11.
//! - Les réglages sont lus dans un [`ControlStore`] avec l'identifiant de
//!   propriétaire fourni (`effect:<id>` par convention, voir
//!   [`effect_owner_id`]). Un contrôle absent, non fini ou hors plage retombe
//!   sur le défaut du catalogue puis est borné à sa plage.
//! - Les couleurs de contrôle (`ControlKind.color`) sont encodées ARGB dans
//!   un `f64` (par exemple `0xFFB98A5A`).
//! - Les effets purement colorimétriques préservent l'alpha et laissent les
//!   pixels transparents transparents. Les effets spatiaux échantillonnent en
//!   bilinéaire prémultiplié pour éviter les franges sombres, puis restaurent
//!   l'alpha. Un pixel de sortie opaque reste opaque ; un pixel d'entrée
//!   transparent peut recevoir de la matière lors d'un flou/d'une distorsion
//!   (l'alpha est alors interpolé).
//! - Les générateurs `clouds` remplit tout le canevas en opaque (couleurs
//!   `colorA`/`colorB`) ; `noise` ajoute un bruit déterministe aux pixels
//!   existants sans modifier leur alpha. `clouds` lit sa graine explicite
//!   `seed` ; `noise`, sans contrôle de graine au catalogue, dérive une graine
//!   fixe de l'identifiant de propriétaire (`owner_id`, donc de l'instance),
//!   stable entre sessions.
//! - Tous les aléas sont des hachages déterministes des coordonnées et d'une
//!   graine : aucun accès à l'horloge, au système ou à l'OS.
//! - Les dimensions nulles renvoient une grille vide sans erreur. Un
//!   identifiant inconnu renvoie une erreur ([`CoreError::LayerNotFound`],
//!   faute de variante dédiée dans le domaine stable).
//! - L'effet `displace` sans carte fournie est une **identité documentée** :
//!   le contrôle `map` est une action sans ressource associée dans le domaine
//!   pur, aucune carte procédurale implicite n'est inventée.
//!
//! # Rendu tuilé avec halo
//!
//! [`effect_halo`] renvoie le rayon de support en pixels de chaque effet
//! (`None` pour les remappings globaux `tile`, `kaleidoscope`, `offset` qui
//! peuvent lire n'importe quelle coordonnée du document). [`apply_effect_tile`]
//! évalue une tuile de sortie à partir d'un tampon source étendu de ce halo ;
//! [`apply_effect_tiled`] assemble la grille complète. Le rendu par tuiles est
//! identique au rendu plein buffer (au plus 1 niveau d'écart d'arrondi sur les
//! bords de tuile pour les flous à somme glissante).
//!
//! Les formules précises sont définies par ce module lorsque le catalogue ne
//! contraint que les plages de contrôles.

use std::sync::Arc;

use crate::color::{linear_to_srgb, linear_to_srgb_u8, srgb_to_linear, srgb_u8_to_linear, Rgba8};
use crate::controls::ControlStore;
use crate::error::CoreError;
use crate::layer::EffectInstance;
use crate::tile::{Tile, TileGrid, TileId, TILE_SIZE};

/// Identifiants des 31 effets classiques pris en charge, dans l'ordre du
/// catalogue.
pub const EFFECT_IDS: &[&str] = &[
    "gaussian",
    "motion",
    "radial",
    "zoom",
    "bokeh",
    "lens",
    "bump",
    "pinch",
    "twirl",
    "glass",
    "ripple",
    "displace",
    "unsharp",
    "edges",
    "vintage",
    "crossProcess",
    "bleach",
    "sepia",
    "tile",
    "kaleidoscope",
    "offset",
    "posterize",
    "comic",
    "oil",
    "crystallize",
    "halftoneDots",
    "halftoneLines",
    "clouds",
    "noise",
    "vignette",
    "glow",
];

/// Vrai si `id` désigne un effet pris en charge par ce moteur.
pub fn is_known_effect(id: &str) -> bool {
    EFFECT_IDS.contains(&id)
}

/// Identifiant de propriétaire conventionnel des réglages d'un effet
/// (`effect:<id>`).
pub fn effect_owner_id(id: &str) -> String {
    format!("effect:{id}")
}

/// Applique un effet classique à une grille de tuiles.
///
/// `controls` est interrogé avec `owner_id` (voir [`effect_owner_id`]) pour
/// chaque contrôle de l'effet. `input` est lu sur le rectangle
/// `0..width × 0..height` ; les pixels hors de la grille d'entrée ou hors du
/// canevas sont transparents. Le résultat est une nouvelle [`TileGrid`] de
/// dimensions `width × height`, toujours bornée au document.
///
/// # Erreurs
///
/// Renvoie [`CoreError::LayerNotFound`] si `id` n'appartient pas à
/// [`EFFECT_IDS`]. Les dimensions nulles renvoient une grille vide.
pub fn apply_effect(
    id: &str,
    controls: &ControlStore,
    owner_id: &str,
    input: &TileGrid,
    width: u32,
    height: u32,
) -> Result<TileGrid, CoreError> {
    if !is_known_effect(id) {
        return Err(CoreError::LayerNotFound(format!("effet inconnu : {id}")));
    }
    if width == 0 || height == 0 {
        return Ok(TileGrid::new(width, height));
    }
    let w = width as usize;
    let h = height as usize;
    let src = Buffer::from_grid_region(input, 0, 0, w, h);
    let frame = Frame {
        doc_w: w,
        doc_h: h,
        origin_x: 0,
        origin_y: 0,
    };
    let out = eval_effect(id, controls, owner_id, &src, frame)?;
    Ok(out.into_grid())
}

/// Vrai si la pile contient au moins un effet actif et connu du catalogue.
///
/// Sert de garde au chemin rapide de rendu : une pile vide, entièrement
/// désactivée ou ne contenant que des identifiants inconnus (document futur)
/// n'impose aucune prépass.
pub fn has_active_effects(effects: &[EffectInstance]) -> bool {
    effects
        .iter()
        .any(|effect| effect.enabled && is_known_effect(&effect.effect_id))
}

/// Applique une pile ordonnée d'instances d'effets à une grille.
///
/// Les effets sont évalués dans l'ordre du vecteur (premier au dernier), avec
/// les contrôles du propriétaire [`EffectInstance::owner_id`] (`effect:<id>`).
/// Un effet désactivé est ignoré (identité exacte) ; un identifiant inconnu
/// est également ignoré sans erreur (compatibilité avec un document d'une
/// version future, conformément à la spécification M8). Une pile sans effet
/// actif retourne exactement `input` (aucune allocation ni rééchantillonnage).
pub fn apply_effect_stack(
    effects: &[EffectInstance],
    controls: &ControlStore,
    input: &TileGrid,
    width: u32,
    height: u32,
) -> TileGrid {
    if !has_active_effects(effects) {
        return input.clone();
    }
    let mut current = input.clone();
    for effect in effects {
        if !effect.enabled || !is_known_effect(&effect.effect_id) {
            continue;
        }
        let owner = effect.owner_id();
        match apply_effect(&effect.effect_id, controls, &owner, &current, width, height) {
            Ok(next) => current = next,
            Err(_) => continue,
        }
    }
    current
}

/// Applique un effet avec les réglages par défaut du catalogue (magasin de
/// contrôles vide et propriétaire conventionnel [`effect_owner_id`]).
pub fn apply_effect_defaults(
    id: &str,
    input: &TileGrid,
    width: u32,
    height: u32,
) -> Result<TileGrid, CoreError> {
    let owner = effect_owner_id(id);
    apply_effect(id, &ControlStore::new(), &owner, input, width, height)
}

/// Rayon de support (halo) en pixels d'un effet pour les contrôles donnés.
///
/// `Some(0)` désigne un effet ponctuel ou purement local au pixel (couleur,
/// quantification, générateurs, bruit, vignette). `None` désigne un
/// remappage global (`tile`, `kaleidoscope`, `offset`) dont la source peut
/// être lue n'importe où dans le document : un rendu tuilé doit alors fournir
/// le tampon source complet.
pub fn effect_halo(
    id: &str,
    controls: &ControlStore,
    owner_id: &str,
    width: u32,
    height: u32,
) -> Result<Option<u32>, CoreError> {
    if !is_known_effect(id) {
        return Err(CoreError::LayerNotFound(format!("effet inconnu : {id}")));
    }
    if width == 0 || height == 0 {
        return Ok(Some(0));
    }
    Ok(halo_for(id, controls, owner_id, width, height))
}

/// Applique un effet sur une tuile de sortie `(tile_x, tile_y, tile_size)`.
///
/// La région source est étendue du halo de l'effet (borné au document), puis
/// le noyau est évalué sur ce tampon étendu et recadré sur la tuile. Le
/// résultat a les dimensions de la tuile intersection document (pouvant être
/// plus petite que `tile_size` sur les bords ou à l'extérieur).
#[allow(clippy::too_many_arguments)]
pub fn apply_effect_tile(
    id: &str,
    controls: &ControlStore,
    owner_id: &str,
    input: &TileGrid,
    width: u32,
    height: u32,
    tile_x: u32,
    tile_y: u32,
    tile_size: u32,
) -> Result<TileGrid, CoreError> {
    if !is_known_effect(id) {
        return Err(CoreError::LayerNotFound(format!("effet inconnu : {id}")));
    }
    if width == 0 || height == 0 {
        return Ok(TileGrid::new(0, 0));
    }
    let tile_size = tile_size.max(1);
    let x0 = tile_x.saturating_mul(tile_size);
    let y0 = tile_y.saturating_mul(tile_size);
    if x0 >= width || y0 >= height {
        return Ok(TileGrid::new(0, 0));
    }
    let buffer = render_tile_buffer(
        id, controls, owner_id, input, width, height, x0, y0, tile_size,
    )?;
    Ok(buffer.into_grid())
}

/// Applique un effet par tuiles de `tile_size` pixels avec halo, puis assemble
/// la grille complète. Le résultat est identique au rendu plein buffer (aux
/// arrondis f32 près, ≤ 1 niveau sur les bords de tuile).
pub fn apply_effect_tiled(
    id: &str,
    controls: &ControlStore,
    owner_id: &str,
    input: &TileGrid,
    width: u32,
    height: u32,
    tile_size: u32,
) -> Result<TileGrid, CoreError> {
    if !is_known_effect(id) {
        return Err(CoreError::LayerNotFound(format!("effet inconnu : {id}")));
    }
    if width == 0 || height == 0 {
        return Ok(TileGrid::new(width, height));
    }
    let tile_size = tile_size.max(1);
    match halo_for(id, controls, owner_id, width, height) {
        None => apply_effect(id, controls, owner_id, input, width, height),
        Some(_) => {
            let mut out = TileGrid::new(width, height);
            let aligned = tile_size == TILE_SIZE;
            let cols = width.div_ceil(tile_size);
            let rows = height.div_ceil(tile_size);
            for ty in 0..rows {
                for tx in 0..cols {
                    let x0 = tx * tile_size;
                    let y0 = ty * tile_size;
                    let buffer = render_tile_buffer(
                        id, controls, owner_id, input, width, height, x0, y0, tile_size,
                    )?;
                    if aligned {
                        write_aligned_tile(&mut out, tx, ty, &buffer);
                    } else {
                        let bw = buffer.width;
                        let bh = buffer.height;
                        for ly in 0..bh {
                            for lx in 0..bw {
                                let pixel = buffer.pixel_u8(lx, ly);
                                out.set(x0 as i32 + lx as i32, y0 as i32 + ly as i32, pixel);
                            }
                        }
                    }
                }
            }
            Ok(out)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_tile_buffer(
    id: &str,
    controls: &ControlStore,
    owner_id: &str,
    input: &TileGrid,
    width: u32,
    height: u32,
    x0: u32,
    y0: u32,
    tile_size: u32,
) -> Result<Buffer, CoreError> {
    let tile_w = tile_size.min(width - x0);
    let tile_h = tile_size.min(height - y0);
    let halo = match halo_for(id, controls, owner_id, width, height) {
        Some(halo) => halo as i64,
        None => {
            let full = apply_effect(id, controls, owner_id, input, width, height)?;
            let full_buffer =
                Buffer::from_grid_region(&full, 0, 0, width as usize, height as usize);
            return Ok(full_buffer.crop(
                x0 as usize,
                y0 as usize,
                tile_w as usize,
                tile_h as usize,
            ));
        }
    };
    let ex0 = (x0 as i64 - halo).max(0);
    let ey0 = (y0 as i64 - halo).max(0);
    let ex1 = (x0 as i64 + tile_w as i64 + halo).min(width as i64);
    let ey1 = (y0 as i64 + tile_h as i64 + halo).min(height as i64);
    let ew = (ex1 - ex0) as usize;
    let eh = (ey1 - ey0) as usize;
    let src = Buffer::from_grid_region(input, ex0 as i32, ey0 as i32, ew, eh);
    let frame = Frame {
        doc_w: width as usize,
        doc_h: height as usize,
        origin_x: ex0 as i32,
        origin_y: ey0 as i32,
    };
    let extended = eval_effect(id, controls, owner_id, &src, frame)?;
    let crop_x = (x0 as i64 - ex0) as usize;
    let crop_y = (y0 as i64 - ey0) as usize;
    Ok(extended.crop(crop_x, crop_y, tile_w as usize, tile_h as usize))
}

fn write_aligned_tile(out: &mut TileGrid, tx: u32, ty: u32, buffer: &Buffer) {
    let mut tile = Tile::transparent();
    let mut any = false;
    let bytes = tile.as_bytes_mut();
    let stride = TILE_SIZE as usize;
    for ly in 0..buffer.height {
        for lx in 0..buffer.width {
            let p = buffer.pixel_u8(lx, ly);
            let off = (ly * stride + lx) * 4;
            bytes[off] = p.r;
            bytes[off + 1] = p.g;
            bytes[off + 2] = p.b;
            bytes[off + 3] = p.a;
            any |= p.a != 0;
        }
    }
    if any {
        out.set_tile(TileId::new(tx, ty), Arc::new(tile));
    }
}

// ---------------------------------------------------------------------------
// Lecture des contrôles
// ---------------------------------------------------------------------------

fn number(
    controls: &ControlStore,
    owner: &str,
    control: &str,
    default: f32,
    min: f32,
    max: f32,
) -> f32 {
    match controls.number(owner, control) {
        Some(value) if value.is_finite() => (value as f32).clamp(min, max),
        _ => default.clamp(min, max),
    }
}

fn toggle(controls: &ControlStore, owner: &str, control: &str, default: bool) -> bool {
    match controls.number(owner, control) {
        Some(value) if value.is_finite() => value != 0.0,
        _ => default,
    }
}

fn color_control(controls: &ControlStore, owner: &str, control: &str, default: u32) -> [f32; 3] {
    let argb = match controls.number(owner, control) {
        Some(value) if value.is_finite() => value.round().clamp(0.0, u32::MAX as f64) as u32,
        _ => default,
    };
    [
        ((argb >> 16) & 0xFF) as f32 / 255.0,
        ((argb >> 8) & 0xFF) as f32 / 255.0,
        (argb & 0xFF) as f32 / 255.0,
    ]
}

fn quality_choice(controls: &ControlStore, owner: &str) -> Quality {
    match controls.choice(owner, "quality") {
        Some("Brouillon") => Quality::Draft,
        Some("Haute") => Quality::High,
        _ => Quality::Normal,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Quality {
    Draft,
    Normal,
    High,
}

// ---------------------------------------------------------------------------
// Contexte géométrique et tampon de travail linéaire prémultiplié
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Frame {
    doc_w: usize,
    doc_h: usize,
    origin_x: i32,
    origin_y: i32,
}

impl Frame {
    fn global_x(self, local_x: usize) -> i32 {
        self.origin_x + local_x as i32
    }

    fn global_y(self, local_y: usize) -> i32 {
        self.origin_y + local_y as i32
    }
}

#[derive(Clone)]
struct Buffer {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 4]>,
}

impl Buffer {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![[0.0; 4]; width.saturating_mul(height)],
        }
    }

    fn from_grid_region(input: &TileGrid, x0: i32, y0: i32, width: usize, height: usize) -> Self {
        let mut buffer = Self::new(width, height);
        if width == 0 || height == 0 {
            return buffer;
        }
        let x1 = x0 + width as i32;
        let y1 = y0 + height as i32;
        let in_w = input.width() as i32;
        let in_h = input.height() as i32;
        let tile_side = TILE_SIZE as i32;
        for (id, tile) in input.iter_tiles() {
            let tx0 = id.x as i32 * tile_side;
            let ty0 = id.y as i32 * tile_side;
            let rx0 = tx0.max(x0).max(0);
            let ry0 = ty0.max(y0).max(0);
            let rx1 = (tx0 + tile_side).min(x1).min(in_w);
            let ry1 = (ty0 + tile_side).min(y1).min(in_h);
            if rx0 >= rx1 || ry0 >= ry1 {
                continue;
            }
            let bytes = tile.as_bytes();
            for gy in ry0..ry1 {
                let local_y = (gy - ty0) as usize;
                let dst_y = (gy - y0) as usize;
                let row_base = local_y * TILE_SIZE as usize;
                for gx in rx0..rx1 {
                    let local_x = (gx - tx0) as usize;
                    let dst_x = (gx - x0) as usize;
                    let off = (row_base + local_x) * 4;
                    let a = bytes[off + 3];
                    if a == 0 {
                        continue;
                    }
                    let alpha = a as f32 / 255.0;
                    buffer.pixels[dst_y * width + dst_x] = [
                        srgb_u8_to_linear(bytes[off]) * alpha,
                        srgb_u8_to_linear(bytes[off + 1]) * alpha,
                        srgb_u8_to_linear(bytes[off + 2]) * alpha,
                        alpha,
                    ];
                }
            }
        }
        buffer
    }

    fn into_grid(self) -> TileGrid {
        let width = self.width as u32;
        let height = self.height as u32;
        TileGrid::from_fn(width, height, |x, y| self.pixel_u8(x as usize, y as usize))
    }

    fn pixel_u8(&self, x: usize, y: usize) -> Rgba8 {
        let c = self.pixels[y * self.width + x];
        if !c[3].is_finite() || !c[0].is_finite() || !c[1].is_finite() || !c[2].is_finite() {
            return Rgba8::TRANSPARENT;
        }
        let alpha = c[3].clamp(0.0, 1.0);
        let alpha_u8 = (alpha * 255.0).round() as u8;
        if alpha_u8 == 0 {
            return Rgba8::TRANSPARENT;
        }
        let inv = 1.0 / alpha;
        Rgba8::new(
            linear_to_srgb_u8(c[0] * inv),
            linear_to_srgb_u8(c[1] * inv),
            linear_to_srgb_u8(c[2] * inv),
            alpha_u8,
        )
    }

    fn crop(&self, x: usize, y: usize, width: usize, height: usize) -> Buffer {
        let mut out = Buffer::new(width, height);
        for row in 0..height {
            let src_start = (y + row) * self.width + x;
            let dst_start = row * width;
            out.pixels[dst_start..dst_start + width]
                .copy_from_slice(&self.pixels[src_start..src_start + width]);
        }
        out
    }

    /// Échantillonne en bilinéaire avec bords clampés (tampon déjà prémultiplié).
    fn sample_clamp_premult(&self, x: f32, y: f32) -> [f32; 4] {
        if !x.is_finite() || !y.is_finite() || self.width == 0 || self.height == 0 {
            return [0.0; 4];
        }
        let max_x = (self.width - 1) as f32;
        let max_y = (self.height - 1) as f32;
        let sx = x.clamp(0.0, max_x);
        let sy = y.clamp(0.0, max_y);
        let x0 = sx.floor() as usize;
        let y0 = sy.floor() as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = sx - x0 as f32;
        let fy = sy - y0 as f32;
        bilinear_premult(
            self.pixels[y0 * self.width + x0],
            self.pixels[y0 * self.width + x1],
            self.pixels[y1 * self.width + x0],
            self.pixels[y1 * self.width + x1],
            fx,
            fy,
        )
    }

    fn sample_wrap_premult(&self, x: f32, y: f32) -> [f32; 4] {
        if !x.is_finite() || !y.is_finite() || self.width == 0 || self.height == 0 {
            return [0.0; 4];
        }
        let w = self.width as f32;
        let h = self.height as f32;
        let sx = x.rem_euclid(w);
        let sy = y.rem_euclid(h);
        let fx0 = sx.floor();
        let fy0 = sy.floor();
        let mut x0 = fx0 as usize % self.width;
        let mut y0 = fy0 as usize % self.height;
        if x0 >= self.width {
            x0 = 0;
        }
        if y0 >= self.height {
            y0 = 0;
        }
        let x1 = (x0 + 1) % self.width;
        let y1 = (y0 + 1) % self.height;
        let fx = sx - fx0;
        let fy = sy - fy0;
        bilinear_premult(
            self.pixels[y0 * self.width + x0],
            self.pixels[y0 * self.width + x1],
            self.pixels[y1 * self.width + x0],
            self.pixels[y1 * self.width + x1],
            fx,
            fy,
        )
    }
}

fn bilinear_premult(
    p00: [f32; 4],
    p10: [f32; 4],
    p01: [f32; 4],
    p11: [f32; 4],
    fx: f32,
    fy: f32,
) -> [f32; 4] {
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    [
        p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11,
        p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11,
        p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11,
        p00[3] * w00 + p10[3] * w10 + p01[3] * w01 + p11[3] * w11,
    ]
}

fn straight_rgb(p: [f32; 4]) -> [f32; 3] {
    if p[3] > 1e-6 {
        let inv = 1.0 / p[3];
        [p[0] * inv, p[1] * inv, p[2] * inv]
    } else {
        [0.0; 3]
    }
}

fn premult_rgb(rgb: [f32; 3], alpha: f32) -> [f32; 4] {
    [rgb[0] * alpha, rgb[1] * alpha, rgb[2] * alpha, alpha]
}

fn luma_rgb(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

fn clamp_rgb(rgb: [f32; 3]) -> [f32; 3] {
    [
        rgb[0].clamp(0.0, 1.0),
        rgb[1].clamp(0.0, 1.0),
        rgb[2].clamp(0.0, 1.0),
    ]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge1 <= edge0 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn srgb_rgb_to_linear(rgb: [f32; 3]) -> [f32; 3] {
    [
        srgb_to_linear(rgb[0]),
        srgb_to_linear(rgb[1]),
        srgb_to_linear(rgb[2]),
    ]
}

// ---------------------------------------------------------------------------
// Aléas et bruit déterministes
// ---------------------------------------------------------------------------

fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

fn hash_coords(x: i64, y: i64, seed: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9);
    h ^= (x as u32).wrapping_mul(0x85EB_CA6B);
    h = h.rotate_left(11);
    h ^= ((x as u64 >> 32) as u32).wrapping_mul(0xC2B2_AE35);
    h = h.rotate_left(7);
    h ^= (y as u32).wrapping_mul(0x27D4_EB2F);
    h = h.rotate_left(13);
    h ^= ((y as u64 >> 32) as u32).wrapping_mul(0x1656_67B1);
    h = hash_u32(h);
    (h >> 8) as f32 / 16_777_216.0
}

fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let xf = x.floor();
    let yf = y.floor();
    let tx = x - xf;
    let ty = y - yf;
    let x0 = xf as i64;
    let y0 = yf as i64;
    let ux = tx * tx * tx * (tx * (tx * 6.0 - 15.0) + 10.0);
    let uy = ty * ty * ty * (ty * (ty * 6.0 - 15.0) + 10.0);
    let a = hash_coords(x0, y0, seed);
    let b = hash_coords(x0 + 1, y0, seed);
    let c = hash_coords(x0, y0 + 1, seed);
    let d = hash_coords(x0 + 1, y0 + 1, seed);
    let top = mix(a, b, ux);
    let bottom = mix(c, d, ux);
    mix(top, bottom, uy)
}

fn signed_value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let xf = x.floor();
    let yf = y.floor();
    let tx = x - xf;
    let ty = y - yf;
    let x0 = xf as i64;
    let y0 = yf as i64;
    let ux = tx * tx * (3.0 - 2.0 * tx);
    let uy = ty * ty * (3.0 - 2.0 * ty);
    let signed = |ix: i64, iy: i64| -> f32 { hash_coords(ix, iy, seed) * 2.0 - 1.0 };
    let a = signed(x0, y0);
    let b = signed(x0 + 1, y0);
    let c = signed(x0, y0 + 1);
    let d = signed(x0 + 1, y0 + 1);
    mix(mix(a, b, ux), mix(c, d, ux), uy)
}

fn fbm(mut x: f32, mut y: f32, seed: u32, octaves: u32) -> f32 {
    let mut amplitude = 0.5f32;
    let mut total = 0.0f32;
    let mut norm = 0.0f32;
    for octave in 0..octaves {
        let octave_seed = seed.wrapping_add(octave.wrapping_mul(0x9E37_79B9));
        total += amplitude * value_noise(x, y, octave_seed);
        norm += amplitude;
        x = x * 2.0 + 13.7;
        y = y * 2.0 + 7.3;
        amplitude *= 0.5;
    }
    if norm > 0.0 {
        total / norm
    } else {
        0.0
    }
}

/// Graine fixe et stable dérivée de l'identifiant de propriétaire/instance
/// (FNV-1a 32 bits puis brassage [`hash_u32`]).
fn seed_from_owner(owner_id: &str) -> u32 {
    let mut hash = 0x811C_9DC5u32;
    for byte in owner_id.as_bytes() {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash_u32(hash) | 1
}

// ---------------------------------------------------------------------------
// Évaluation des effets (mêmes bras de lecture des contrôles que le catalogue)
// ---------------------------------------------------------------------------

fn eval_effect(
    id: &str,
    controls: &ControlStore,
    owner_id: &str,
    src: &Buffer,
    frame: Frame,
) -> Result<Buffer, CoreError> {
    let w = src.width;
    let h = src.height;
    let out = match id {
        "gaussian" => {
            let radius = number(controls, owner_id, "radius", 12.0, 0.0, 200.0);
            let quality = match controls.choice(owner_id, "quality") {
                Some("Brouillon") => Quality::Draft,
                Some("Haute") => Quality::High,
                _ => Quality::Normal,
            };
            fx_gaussian(src, radius, quality)
        }
        "motion" => {
            let angle = number(controls, owner_id, "angle", 0.0, -180.0, 180.0);
            let distance = number(controls, owner_id, "distance", 20.0, 0.0, 200.0);
            fx_motion(src, angle, distance)
        }
        "radial" => {
            let cx = number(controls, owner_id, "centerX", 0.5, 0.0, 1.0);
            let cy = number(controls, owner_id, "centerY", 0.5, 0.0, 1.0);
            let amount = number(controls, owner_id, "amount", 18.0, 0.0, 100.0);
            fx_radial(src, frame, cx, cy, amount)
        }
        "zoom" => {
            let cx = number(controls, owner_id, "centerX", 0.5, 0.0, 1.0);
            let cy = number(controls, owner_id, "centerY", 0.5, 0.0, 1.0);
            let amount = number(controls, owner_id, "amount", 22.0, 0.0, 100.0);
            fx_zoom(src, frame, cx, cy, amount)
        }
        "bokeh" => {
            let radius = number(controls, owner_id, "radius", 14.0, 0.0, 100.0);
            let blades = number(controls, owner_id, "blades", 6.0, 3.0, 12.0).round() as i32;
            let rotation = number(controls, owner_id, "rotation", 0.0, 0.0, 360.0);
            fx_bokeh(src, radius, blades.clamp(3, 12) as usize, rotation)
        }
        "lens" => {
            let radius = number(controls, owner_id, "radius", 10.0, 0.0, 80.0);
            let highlights = number(controls, owner_id, "highlights", 2.0, 1.0, 4.0);
            fx_lens(src, radius, highlights)
        }
        "bump" => {
            let amount = number(controls, owner_id, "amount", 30.0, 0.0, 100.0);
            let scale = number(controls, owner_id, "scale", 24.0, 1.0, 100.0);
            fx_bump(src, frame, amount, scale)
        }
        "pinch" => {
            let amount = number(controls, owner_id, "amount", 0.3, -1.0, 1.0);
            let cx = number(controls, owner_id, "centerX", 0.5, 0.0, 1.0);
            let cy = number(controls, owner_id, "centerY", 0.5, 0.0, 1.0);
            fx_pinch(src, frame, amount, cx, cy)
        }
        "twirl" => {
            let angle = number(controls, owner_id, "angle", 180.0, -720.0, 720.0);
            let radius = number(controls, owner_id, "radius", 45.0, 10.0, 100.0);
            fx_twirl(src, frame, angle, radius)
        }
        "glass" => {
            let scale = number(controls, owner_id, "scale", 18.0, 1.0, 100.0);
            let refraction = number(controls, owner_id, "refraction", 1.4, 0.0, 5.0);
            fx_glass(src, frame, scale, refraction)
        }
        "ripple" => {
            let amplitude = number(controls, owner_id, "amplitude", 12.0, 0.0, 100.0);
            let wavelength = number(controls, owner_id, "wavelength", 40.0, 2.0, 200.0);
            let phase = number(controls, owner_id, "phase", 0.0, 0.0, 360.0);
            fx_ripple(src, frame, amplitude, wavelength, phase)
        }
        "displace" => {
            // Le contrôle `scale` reste lu et borné pour rester aligné sur le
            // catalogue, mais sans carte fournie l'effet est une identité
            // documentée (aucune carte procédurale implicite).
            let _ = number(controls, owner_id, "scale", 32.0, 0.0, 200.0);
            src.clone()
        }
        "unsharp" => {
            let amount = number(controls, owner_id, "amount", 0.6, 0.0, 3.0);
            let radius = number(controls, owner_id, "radius", 2.0, 0.2, 40.0);
            fx_unsharp(src, amount, radius)
        }
        "edges" => {
            let amount = number(controls, owner_id, "amount", 25.0, 0.0, 100.0);
            fx_edges(src, amount)
        }
        "vintage" => {
            let fade = number(controls, owner_id, "fade", 0.3, 0.0, 1.0);
            let grain = number(controls, owner_id, "grain", 0.2, 0.0, 1.0);
            let tint = color_control(controls, owner_id, "tint", 0xFFB98A5A);
            fx_vintage(src, frame, fade, grain, tint)
        }
        "crossProcess" => {
            let strength = number(controls, owner_id, "strength", 0.7, 0.0, 1.0);
            fx_cross_process(src, strength)
        }
        "bleach" => {
            let strength = number(controls, owner_id, "strength", 0.5, 0.0, 1.0);
            let preserve = toggle(controls, owner_id, "preserveColor", false);
            fx_bleach(src, strength, preserve)
        }
        "sepia" => {
            let intensity = number(controls, owner_id, "intensity", 0.8, 0.0, 1.0);
            fx_sepia(src, intensity)
        }
        "tile" => {
            let size = number(controls, owner_id, "tileSize", 96.0, 8.0, 400.0);
            let offset = number(controls, owner_id, "offset", 0.5, 0.0, 1.0);
            let mirror = toggle(controls, owner_id, "mirror", true);
            fx_tile(src, size, offset, mirror)
        }
        "kaleidoscope" => {
            let segments = number(controls, owner_id, "segments", 6.0, 2.0, 24.0).round() as i32;
            let rotation = number(controls, owner_id, "rotation", 0.0, 0.0, 360.0);
            fx_kaleidoscope(src, segments.clamp(2, 24) as usize, rotation)
        }
        "offset" => {
            let x = number(controls, owner_id, "x", 0.5, -1.0, 1.0);
            let y = number(controls, owner_id, "y", 0.5, -1.0, 1.0);
            fx_offset(src, x, y)
        }
        "posterize" => {
            let levels = number(controls, owner_id, "levels", 8.0, 2.0, 64.0).round() as i32;
            fx_posterize(src, levels.clamp(2, 64))
        }
        "comic" => {
            let edges = number(controls, owner_id, "edges", 0.5, 0.0, 1.0);
            let colors = number(controls, owner_id, "colors", 6.0, 2.0, 16.0).round() as i32;
            fx_comic(src, edges, colors.clamp(2, 16))
        }
        "oil" => {
            let radius = number(controls, owner_id, "radius", 5.0, 1.0, 20.0).round() as i32;
            let sharpness = number(controls, owner_id, "sharpness", 0.4, 0.0, 1.0);
            fx_oil(src, radius.clamp(1, 20) as usize, sharpness)
        }
        "crystallize" => {
            let size = number(controls, owner_id, "size", 24.0, 2.0, 200.0);
            fx_crystallize(src, frame, size)
        }
        "halftoneDots" => {
            let dot_size = number(controls, owner_id, "dotSize", 10.0, 2.0, 60.0);
            let angle = number(controls, owner_id, "angle", 45.0, 0.0, 90.0);
            let contrast = number(controls, owner_id, "contrast", 1.0, 0.0, 2.0);
            fx_halftone_dots(src, frame, dot_size, angle, contrast)
        }
        "halftoneLines" => {
            let spacing = number(controls, owner_id, "spacing", 8.0, 2.0, 60.0);
            let angle = number(controls, owner_id, "angle", 30.0, 0.0, 180.0);
            fx_halftone_lines(src, frame, spacing, angle)
        }
        "clouds" => {
            let scale = number(controls, owner_id, "scale", 4.0, 1.0, 16.0);
            let seed = number(controls, owner_id, "seed", 42.0, 0.0, 999.0).round() as u32;
            let color_a = color_control(controls, owner_id, "colorA", 0xFF2B3040);
            let color_b = color_control(controls, owner_id, "colorB", 0xFF7C5CFF);
            fx_clouds(
                w,
                h,
                frame,
                scale,
                seed,
                srgb_rgb_to_linear(color_a),
                srgb_rgb_to_linear(color_b),
            )
        }
        "noise" => {
            let amount = number(controls, owner_id, "amount", 0.25, 0.0, 1.0);
            let monochrome = toggle(controls, owner_id, "monochrome", true);
            let gaussian = toggle(controls, owner_id, "gaussian", false);
            fx_noise(
                src,
                frame,
                amount,
                monochrome,
                gaussian,
                seed_from_owner(owner_id),
            )
        }
        "vignette" => {
            let amount = number(controls, owner_id, "amount", 0.4, -1.0, 1.0);
            let radius = number(controls, owner_id, "radius", 0.6, 0.0, 1.0);
            let softness = number(controls, owner_id, "softness", 0.5, 0.0, 1.0);
            fx_vignette(src, frame, amount, radius, softness)
        }
        "glow" => {
            let radius = number(controls, owner_id, "radius", 20.0, 0.0, 100.0);
            let intensity = number(controls, owner_id, "intensity", 0.8, 0.0, 3.0);
            fx_glow(src, radius, intensity)
        }
        _ => unreachable!("identifiant validé par is_known_effect"),
    };
    Ok(out)
}

// ---------------------------------------------------------------------------
// Support (halo) par effet
// ---------------------------------------------------------------------------

fn draft_box_radius(sigma: f32) -> usize {
    let n = 2.0f32;
    let exact = ((12.0 * sigma * sigma / n + 1.0).sqrt() - 1.0) * 0.5;
    exact.round().max(1.0) as usize
}

fn halo_for(
    id: &str,
    controls: &ControlStore,
    owner_id: &str,
    width: u32,
    height: u32,
) -> Option<u32> {
    let doc_w = width as f32;
    let doc_h = height as f32;
    match id {
        "gaussian" => {
            let radius = number(controls, owner_id, "radius", 12.0, 0.0, 200.0);
            if radius <= 0.0 {
                return Some(0);
            }
            let sigma = radius * 0.5;
            let support = match quality_choice(controls, owner_id) {
                Quality::Draft => 2 * draft_box_radius(sigma),
                Quality::Normal => (3.0 * sigma).ceil() as usize,
                Quality::High => (4.0 * sigma).ceil() as usize,
            };
            Some(support as u32 + 1)
        }
        "motion" => {
            let distance = number(controls, owner_id, "distance", 20.0, 0.0, 200.0);
            if distance <= 0.0 {
                Some(0)
            } else {
                Some((distance * 0.5).ceil() as u32 + 2)
            }
        }
        "radial" | "zoom" => {
            let amount = if id == "radial" {
                number(controls, owner_id, "amount", 18.0, 0.0, 100.0)
            } else {
                number(controls, owner_id, "amount", 22.0, 0.0, 100.0)
            };
            if amount <= 0.0 {
                return Some(0);
            }
            let cx = number(controls, owner_id, "centerX", 0.5, 0.0, 1.0) * doc_w;
            let cy = number(controls, owner_id, "centerY", 0.5, 0.0, 1.0) * doc_h;
            let rx = cx.max((doc_w - 1.0 - cx).abs());
            let ry = cy.max((doc_h - 1.0 - cy).abs());
            let reach = (rx * rx + ry * ry).sqrt();
            Some((reach * amount * 0.01).ceil() as u32 + 2)
        }
        "bokeh" => {
            let radius = number(controls, owner_id, "radius", 14.0, 0.0, 100.0);
            if radius <= 0.0 {
                Some(0)
            } else {
                Some(radius.ceil() as u32 + 2)
            }
        }
        "lens" => {
            let radius = number(controls, owner_id, "radius", 10.0, 0.0, 80.0);
            if radius <= 0.0 {
                Some(0)
            } else {
                Some((3.0 * radius * 0.5).ceil() as u32 + 2)
            }
        }
        "bump" => {
            let amount = number(controls, owner_id, "amount", 30.0, 0.0, 100.0);
            let scale = number(controls, owner_id, "scale", 24.0, 1.0, 100.0);
            if amount <= 0.0 {
                Some(0)
            } else {
                Some((amount * 0.01 * scale * 0.15).ceil() as u32 + 2)
            }
        }
        "pinch" => {
            let amount = number(controls, owner_id, "amount", 0.3, -1.0, 1.0);
            if amount == 0.0 {
                return Some(0);
            }
            let radius_norm = 0.5 * doc_w.min(doc_h);
            let factor = if amount > 0.0 {
                amount / (1.0 + amount)
            } else {
                1.0 / (1.0 + amount).max(0.05) - 1.0
            };
            Some((radius_norm * factor).ceil() as u32 + 2)
        }
        "twirl" => {
            let angle = number(controls, owner_id, "angle", 180.0, -720.0, 720.0);
            let radius = number(controls, owner_id, "radius", 45.0, 10.0, 100.0);
            if angle == 0.0 {
                Some(0)
            } else {
                Some((2.0 * radius).ceil() as u32 + 2)
            }
        }
        "glass" => {
            let scale = number(controls, owner_id, "scale", 18.0, 1.0, 100.0);
            let refraction = number(controls, owner_id, "refraction", 1.4, 0.0, 5.0);
            if refraction <= 0.0 {
                Some(0)
            } else {
                Some((refraction * scale * 0.25).ceil() as u32 + 2)
            }
        }
        "ripple" => {
            let amplitude = number(controls, owner_id, "amplitude", 12.0, 0.0, 100.0);
            if amplitude == 0.0 {
                Some(0)
            } else {
                Some((amplitude / 25.0).ceil() as u32 + 2)
            }
        }
        "displace" => Some(0),
        "unsharp" => {
            let amount = number(controls, owner_id, "amount", 0.6, 0.0, 3.0);
            let radius = number(controls, owner_id, "radius", 2.0, 0.2, 40.0);
            if amount <= 0.0 {
                Some(0)
            } else {
                Some((3.0 * radius).ceil() as u32 + 2)
            }
        }
        "edges" => {
            let amount = number(controls, owner_id, "amount", 25.0, 0.0, 100.0);
            if amount <= 0.0 {
                Some(0)
            } else {
                Some(2)
            }
        }
        "vintage" | "crossProcess" | "bleach" | "sepia" => Some(0),
        "tile" | "kaleidoscope" | "offset" => None,
        "posterize" => Some(0),
        "comic" => {
            let edges = number(controls, owner_id, "edges", 0.5, 0.0, 1.0);
            if edges > 0.0 {
                Some(2)
            } else {
                Some(0)
            }
        }
        "oil" => {
            let radius = number(controls, owner_id, "radius", 5.0, 1.0, 20.0).round() as i32;
            Some(radius.clamp(1, 20) as u32 + 1)
        }
        "crystallize" => {
            let size = number(controls, owner_id, "size", 24.0, 2.0, 200.0);
            Some((2.0 * size).ceil() as u32 + 3)
        }
        "halftoneDots" | "halftoneLines" | "clouds" | "noise" | "vignette" => Some(0),
        "glow" => {
            let radius = number(controls, owner_id, "radius", 20.0, 0.0, 100.0);
            let intensity = number(controls, owner_id, "intensity", 0.8, 0.0, 3.0);
            if intensity <= 0.0 || radius <= 0.0 {
                Some(0)
            } else {
                Some((3.0 * radius * 0.5).ceil() as u32 + 2)
            }
        }
        _ => Some(0),
    }
}

// ---------------------------------------------------------------------------
// Flous et échantillonnage spatiaux
// ---------------------------------------------------------------------------

fn box_blur_h(src: &[[f32; 4]], width: usize, height: usize, radius: usize) -> Vec<[f32; 4]> {
    let mut dst = vec![[0.0f32; 4]; width * height];
    if width == 0 || height == 0 || radius == 0 {
        dst.copy_from_slice(src);
        return dst;
    }
    let r = radius as i64;
    let max_x = width as i64 - 1;
    let inv = 1.0 / (2 * radius + 1) as f32;
    for y in 0..height {
        let row = y * width;
        let row_src = &src[row..row + width];
        let row_dst = &mut dst[row..row + width];
        let mut sum = [0.0f32; 4];
        for dx in -r..=r {
            let p = row_src[dx.clamp(0, max_x) as usize];
            for c in 0..4 {
                sum[c] += p[c];
            }
        }
        for x in 0..width {
            row_dst[x] = [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
            let old = row_src[(x as i64 - r).clamp(0, max_x) as usize];
            let new = row_src[(x as i64 + r + 1).clamp(0, max_x) as usize];
            for c in 0..4 {
                sum[c] += new[c] - old[c];
            }
        }
    }
    dst
}

fn box_blur_v(src: &[[f32; 4]], width: usize, height: usize, radius: usize) -> Vec<[f32; 4]> {
    let mut dst = vec![[0.0f32; 4]; width * height];
    if width == 0 || height == 0 || radius == 0 {
        dst.copy_from_slice(src);
        return dst;
    }
    let r = radius as i64;
    let max_y = height as i64 - 1;
    let inv = 1.0 / (2 * radius + 1) as f32;
    for x in 0..width {
        let mut sum = [0.0f32; 4];
        for dy in -r..=r {
            let p = src[dy.clamp(0, max_y) as usize * width + x];
            for c in 0..4 {
                sum[c] += p[c];
            }
        }
        for y in 0..height {
            dst[y * width + x] = [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
            let old = src[(y as i64 - r).clamp(0, max_y) as usize * width + x];
            let new = src[(y as i64 + r + 1).clamp(0, max_y) as usize * width + x];
            for c in 0..4 {
                sum[c] += new[c] - old[c];
            }
        }
    }
    dst
}

fn box_blur_buffer(src: &Buffer, rx: usize, ry: usize) -> Buffer {
    if rx == 0 && ry == 0 {
        return src.clone();
    }
    let mut pixels = src.pixels.clone();
    if rx > 0 {
        pixels = box_blur_h(&pixels, src.width, src.height, rx);
    }
    if ry > 0 {
        pixels = box_blur_v(&pixels, src.width, src.height, ry);
    }
    Buffer {
        width: src.width,
        height: src.height,
        pixels,
    }
}

fn gaussian_weights(sigma: f32, radius: usize) -> Vec<f32> {
    let mut weights = Vec::with_capacity(radius + 1);
    let mut sum = 0.0f32;
    let inv = 1.0 / sigma;
    for k in 0..=radius {
        let t = k as f32 * inv;
        let weight = (-0.5 * t * t).exp();
        weights.push(weight);
        sum += if k == 0 { weight } else { 2.0 * weight };
    }
    if sum > 0.0 {
        for weight in &mut weights {
            *weight /= sum;
        }
    }
    weights
}

#[allow(clippy::needless_range_loop)]
fn gaussian_convolve_premult(src: &Buffer, sigma: f32, truncation: f32) -> Buffer {
    if sigma <= 0.0 || src.pixels.is_empty() {
        return src.clone();
    }
    let radius = (sigma * truncation).ceil().max(1.0) as usize;
    let weights = gaussian_weights(sigma, radius);
    let width = src.width;
    let height = src.height;
    let w0 = weights[0];
    let mut tmp = vec![[0.0f32; 4]; width * height];
    for (dst, p) in tmp.iter_mut().zip(src.pixels.iter()) {
        dst[0] = p[0] * w0;
        dst[1] = p[1] * w0;
        dst[2] = p[2] * w0;
        dst[3] = p[3] * w0;
    }
    // Passe horizontale : k externe pour des accès contigus et vectorisables.
    for k in 1..=radius {
        let weight = weights[k];
        for y in 0..height {
            let row = &src.pixels[y * width..(y + 1) * width];
            let dst = &mut tmp[y * width..(y + 1) * width];
            if width > 2 * k {
                for x in k..width - k {
                    let a = row[x - k];
                    let b = row[x + k];
                    dst[x][0] += weight * (a[0] + b[0]);
                    dst[x][1] += weight * (a[1] + b[1]);
                    dst[x][2] += weight * (a[2] + b[2]);
                    dst[x][3] += weight * (a[3] + b[3]);
                }
                for x in 0..k {
                    let a = row[0];
                    let b = row[x + k];
                    dst[x][0] += weight * (a[0] + b[0]);
                    dst[x][1] += weight * (a[1] + b[1]);
                    dst[x][2] += weight * (a[2] + b[2]);
                    dst[x][3] += weight * (a[3] + b[3]);
                }
                for x in width - k..width {
                    let a = row[x - k];
                    let b = row[width - 1];
                    dst[x][0] += weight * (a[0] + b[0]);
                    dst[x][1] += weight * (a[1] + b[1]);
                    dst[x][2] += weight * (a[2] + b[2]);
                    dst[x][3] += weight * (a[3] + b[3]);
                }
            } else {
                for x in 0..width {
                    let left = x.saturating_sub(k);
                    let right = (x + k).min(width - 1);
                    let a = row[left];
                    let b = row[right];
                    dst[x][0] += weight * (a[0] + b[0]);
                    dst[x][1] += weight * (a[1] + b[1]);
                    dst[x][2] += weight * (a[2] + b[2]);
                    dst[x][3] += weight * (a[3] + b[3]);
                }
            }
        }
    }
    let mut out = vec![[0.0f32; 4]; width * height];
    for (dst, p) in out.iter_mut().zip(tmp.iter()) {
        dst[0] = p[0] * w0;
        dst[1] = p[1] * w0;
        dst[2] = p[2] * w0;
        dst[3] = p[3] * w0;
    }
    for k in 1..=radius {
        let weight = weights[k];
        if height > 2 * k {
            for y in k..height - k {
                let above = (y - k) * width;
                let below = (y + k) * width;
                let dst_row = &mut out[y * width..(y + 1) * width];
                let a_row = &tmp[above..above + width];
                let b_row = &tmp[below..below + width];
                for x in 0..width {
                    let a = a_row[x];
                    let b = b_row[x];
                    dst_row[x][0] += weight * (a[0] + b[0]);
                    dst_row[x][1] += weight * (a[1] + b[1]);
                    dst_row[x][2] += weight * (a[2] + b[2]);
                    dst_row[x][3] += weight * (a[3] + b[3]);
                }
            }
            for y in 0..k {
                let a_row = &tmp[0..width];
                let b_row = &tmp[(y + k) * width..(y + k + 1) * width];
                let dst_row = &mut out[y * width..(y + 1) * width];
                for x in 0..width {
                    let a = a_row[x];
                    let b = b_row[x];
                    dst_row[x][0] += weight * (a[0] + b[0]);
                    dst_row[x][1] += weight * (a[1] + b[1]);
                    dst_row[x][2] += weight * (a[2] + b[2]);
                    dst_row[x][3] += weight * (a[3] + b[3]);
                }
            }
            for y in height - k..height {
                let a_row = &tmp[(y - k) * width..(y - k + 1) * width];
                let b_row = &tmp[(height - 1) * width..height * width];
                let dst_row = &mut out[y * width..(y + 1) * width];
                for x in 0..width {
                    let a = a_row[x];
                    let b = b_row[x];
                    dst_row[x][0] += weight * (a[0] + b[0]);
                    dst_row[x][1] += weight * (a[1] + b[1]);
                    dst_row[x][2] += weight * (a[2] + b[2]);
                    dst_row[x][3] += weight * (a[3] + b[3]);
                }
            }
        } else {
            for y in 0..height {
                let up = y.saturating_sub(k);
                let down = (y + k).min(height - 1);
                let a_row = &tmp[up * width..(up + 1) * width];
                let b_row = &tmp[down * width..(down + 1) * width];
                let dst_row = &mut out[y * width..(y + 1) * width];
                for x in 0..width {
                    let a = a_row[x];
                    let b = b_row[x];
                    dst_row[x][0] += weight * (a[0] + b[0]);
                    dst_row[x][1] += weight * (a[1] + b[1]);
                    dst_row[x][2] += weight * (a[2] + b[2]);
                    dst_row[x][3] += weight * (a[3] + b[3]);
                }
            }
        }
    }
    Buffer {
        width,
        height,
        pixels: out,
    }
}

fn gaussian_blur_quality(src: &Buffer, radius: f32, quality: Quality) -> Buffer {
    if radius <= 0.0 || src.pixels.is_empty() {
        return src.clone();
    }
    let sigma = radius * 0.5;
    match quality {
        Quality::Draft => {
            let box_radius = draft_box_radius(sigma);
            let mut current = box_blur_buffer(src, box_radius, box_radius);
            current = box_blur_buffer(&current, box_radius, box_radius);
            current
        }
        Quality::Normal => gaussian_convolve_premult(src, sigma, 3.0),
        Quality::High => gaussian_convolve_premult(src, sigma, 4.0),
    }
}

// ---------------------------------------------------------------------------
// Effets — flous
// ---------------------------------------------------------------------------

fn fx_gaussian(src: &Buffer, radius: f32, quality: Quality) -> Buffer {
    if radius <= 0.0 {
        return src.clone();
    }
    gaussian_blur_quality(src, radius, quality)
}

fn fx_motion(src: &Buffer, angle_deg: f32, distance: f32) -> Buffer {
    if distance <= 0.0 {
        return src.clone();
    }
    let angle = angle_deg.to_radians();
    let (sin, cos) = angle.sin_cos();
    let samples = (distance.ceil() as usize).clamp(1, 64);
    let mut out = Buffer::new(src.width, src.height);
    let inv = 1.0 / samples as f32;
    for y in 0..src.height {
        for x in 0..src.width {
            let mut sum = [0.0f32; 4];
            for i in 0..samples {
                let t = if samples > 1 {
                    i as f32 / (samples - 1) as f32 - 0.5
                } else {
                    0.0
                };
                let offset = t * distance;
                let p = src.sample_clamp_premult(x as f32 + cos * offset, y as f32 + sin * offset);
                sum[0] += p[0];
                sum[1] += p[1];
                sum[2] += p[2];
                sum[3] += p[3];
            }
            out.pixels[y * src.width + x] =
                [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
        }
    }
    out
}

fn fx_radial(src: &Buffer, frame: Frame, center_x: f32, center_y: f32, amount: f32) -> Buffer {
    if amount <= 0.0 {
        return src.clone();
    }
    let cx = center_x * frame.doc_w as f32 - frame.origin_x as f32;
    let cy = center_y * frame.doc_h as f32 - frame.origin_y as f32;
    let strength = amount * 0.01;
    let samples = 16usize;
    let mut out = Buffer::new(src.width, src.height);
    let inv = 1.0 / samples as f32;
    for y in 0..src.height {
        for x in 0..src.width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let mut sum = [0.0f32; 4];
            for i in 0..samples {
                let t = i as f32 / (samples - 1) as f32;
                let scale = 1.0 + strength * t;
                let p = src.sample_clamp_premult(cx + dx * scale, cy + dy * scale);
                sum[0] += p[0];
                sum[1] += p[1];
                sum[2] += p[2];
                sum[3] += p[3];
            }
            out.pixels[y * src.width + x] =
                [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
        }
    }
    out
}

fn fx_zoom(src: &Buffer, frame: Frame, center_x: f32, center_y: f32, amount: f32) -> Buffer {
    if amount <= 0.0 {
        return src.clone();
    }
    let cx = center_x * frame.doc_w as f32 - frame.origin_x as f32;
    let cy = center_y * frame.doc_h as f32 - frame.origin_y as f32;
    let strength = amount * 0.01;
    let samples = 16usize;
    let mut out = Buffer::new(src.width, src.height);
    let inv = 1.0 / samples as f32;
    for y in 0..src.height {
        for x in 0..src.width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let mut sum = [0.0f32; 4];
            for i in 0..samples {
                let t = i as f32 / (samples - 1) as f32;
                let scale = 1.0 - strength * t;
                let p = src.sample_clamp_premult(cx + dx * scale, cy + dy * scale);
                sum[0] += p[0];
                sum[1] += p[1];
                sum[2] += p[2];
                sum[3] += p[3];
            }
            out.pixels[y * src.width + x] =
                [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
        }
    }
    out
}

#[derive(Clone, Copy)]
struct BokehTerm {
    dy: i32,
    full_lo: i32,
    full_hi: i32,
    full_w: f32,
    left_dx: i32,
    left_w: f32,
    right_dx: i32,
    right_w: f32,
}

fn polygon_span(normals: &[(f32, f32)], apothem: f32, y: f32) -> Option<(f32, f32)> {
    let mut lo = f32::NEG_INFINITY;
    let mut hi = f32::INFINITY;
    for &(nx, ny) in normals {
        if nx.abs() < 1e-7 {
            if ny * y > apothem + 1e-5 {
                return None;
            }
            continue;
        }
        let x = (apothem - ny * y) / nx;
        if nx > 0.0 {
            hi = hi.min(x);
        } else {
            lo = lo.max(x);
        }
    }
    if hi > lo + 1e-6 {
        Some((lo, hi))
    } else {
        None
    }
}

fn push_bokeh_term(terms: &mut Vec<BokehTerm>, dy: i32, a: f32, b: f32, vertical_weight: f32) {
    if b <= a + 1e-6 {
        return;
    }
    let i_lo = (a - 0.5).floor() as i32 + 1;
    let i_hi = (b + 0.5).ceil() as i32 - 1;
    let mut cells: Vec<(i32, f32)> = Vec::new();
    for i in i_lo..=i_hi {
        let lo = (i as f32 - 0.5).max(a);
        let hi = (i as f32 + 0.5).min(b);
        let weight = (hi - lo).clamp(0.0, 1.0);
        if weight > 1e-6 {
            cells.push((i, weight));
        }
    }
    if cells.is_empty() {
        return;
    }
    let first_full = cells.iter().position(|&(_, w)| w >= 1.0 - 1e-5);
    let last_full = cells.iter().rposition(|&(_, w)| w >= 1.0 - 1e-5);
    let mut term = BokehTerm {
        dy,
        full_lo: 1,
        full_hi: 0,
        full_w: 0.0,
        left_dx: 0,
        left_w: 0.0,
        right_dx: 0,
        right_w: 0.0,
    };
    if let (Some(first), Some(last)) = (first_full, last_full) {
        term.full_lo = cells[first].0;
        term.full_hi = cells[last].0;
        term.full_w = vertical_weight;
        if first > 0 {
            term.left_dx = cells[first - 1].0;
            term.left_w = cells[first - 1].1 * vertical_weight;
        }
        if last + 1 < cells.len() {
            term.right_dx = cells[last + 1].0;
            term.right_w = cells[last + 1].1 * vertical_weight;
        }
    } else {
        term.left_dx = cells[0].0;
        term.left_w = cells[0].1 * vertical_weight;
        if cells.len() > 1 {
            term.right_dx = cells[1].0;
            term.right_w = cells[1].1 * vertical_weight;
        }
    }
    terms.push(term);
}

#[allow(clippy::needless_range_loop)]
fn fx_bokeh(src: &Buffer, radius: f32, blades: usize, rotation_deg: f32) -> Buffer {
    if radius <= 0.0 || src.pixels.is_empty() {
        return src.clone();
    }
    let n = blades.max(3);
    let rotation = rotation_deg.to_radians();
    let apothem = radius * (std::f32::consts::PI / n as f32).cos();
    let normals: Vec<(f32, f32)> = (0..n)
        .map(|k| {
            let angle = rotation
                + std::f32::consts::PI / n as f32
                + 2.0 * std::f32::consts::PI * k as f32 / n as f32;
            (angle.cos(), angle.sin())
        })
        .collect();
    let max_row = radius.ceil() as i32;
    let mut terms: Vec<BokehTerm> = Vec::new();
    for dy in -max_row..=max_row {
        for sub in [-0.25f32, 0.25f32] {
            if let Some((a, b)) = polygon_span(&normals, apothem, dy as f32 + sub) {
                push_bokeh_term(&mut terms, dy, a, b, 0.5);
            }
        }
    }
    if terms.is_empty() {
        return src.clone();
    }
    let mut total_weight = 0.0f32;
    let mut max_abs_dx = max_row as usize;
    for term in &terms {
        if term.full_lo <= term.full_hi {
            total_weight +=
                (term.full_hi - term.full_lo + 1) as f32 * term.full_w + term.left_w + term.right_w;
            max_abs_dx = max_abs_dx
                .max(term.full_lo.unsigned_abs() as usize)
                .max(term.full_hi.unsigned_abs() as usize);
        } else {
            total_weight += term.left_w + term.right_w;
        }
        max_abs_dx = max_abs_dx
            .max(term.left_dx.unsigned_abs() as usize)
            .max(term.right_dx.unsigned_abs() as usize);
    }
    if total_weight <= 0.0 {
        return src.clone();
    }
    let pad = max_abs_dx + 1;
    let ext_len = src.width + 2 * pad;
    let width = src.width;
    let height = src.height;
    let max_dy = max_row as usize;
    let cache_len = 2 * max_dy + 1;
    struct PrefixRow {
        key: usize,
        prefix: Vec<[f32; 4]>,
    }
    let mut cache: Vec<Option<PrefixRow>> = (0..cache_len).map(|_| None).collect();
    let ensure = |cache: &mut Vec<Option<PrefixRow>>, key: usize| {
        let slot = key % cache_len;
        let needs = cache[slot].as_ref().is_none_or(|row| row.key != key);
        if !needs {
            return;
        }
        if cache[slot].is_none() {
            cache[slot] = Some(PrefixRow {
                key,
                prefix: vec![[0.0f32; 4]; ext_len + 1],
            });
        }
        let row = cache[slot].as_mut().expect("ligne de préfixe");
        row.key = key;
        row.prefix.fill([0.0f32; 4]);
        let src_row = &src.pixels[key * width..(key + 1) * width];
        let mut running = [0.0f32; 4];
        for (i, slot_p) in row.prefix.iter_mut().enumerate().take(ext_len).skip(1) {
            let ext_x = (i - 1) as i32 - pad as i32;
            let sx = ext_x.clamp(0, width as i32 - 1) as usize;
            let p = src_row[sx];
            running[0] += p[0];
            running[1] += p[1];
            running[2] += p[2];
            running[3] += p[3];
            *slot_p = running;
        }
    };
    let mut out = Buffer::new(width, height);
    let mut accum = vec![[0.0f32; 4]; width];
    let inv_total = 1.0 / total_weight;
    let w_i = width as i32;
    for y in 0..height {
        accum.fill([0.0f32; 4]);
        for term in &terms {
            let sy = (y as i32 + term.dy).clamp(0, height as i32 - 1) as usize;
            ensure(&mut cache, sy);
        }
        for term in &terms {
            let sy = (y as i32 + term.dy).clamp(0, height as i32 - 1) as usize;
            let prefix = &cache[sy % cache_len]
                .as_ref()
                .expect("préfixe de ligne")
                .prefix;
            let src_row = &src.pixels[sy * width..(sy + 1) * width];
            if term.full_lo <= term.full_hi {
                let lo_base = term.full_lo + pad as i32;
                let hi_base = term.full_hi + 1 + pad as i32;
                let full_w = term.full_w;
                let left_dx = term.left_dx;
                let left_w = term.left_w;
                let right_dx = term.right_dx;
                let right_w = term.right_w;
                for x in 0..width {
                    let xi = x as i32;
                    let lo = prefix[(xi + lo_base) as usize];
                    let hi = prefix[(xi + hi_base) as usize];
                    let mut r = (hi[0] - lo[0]) * full_w;
                    let mut g = (hi[1] - lo[1]) * full_w;
                    let mut b = (hi[2] - lo[2]) * full_w;
                    let mut a = (hi[3] - lo[3]) * full_w;
                    if left_w != 0.0 {
                        let sx = (xi + left_dx).clamp(0, w_i - 1) as usize;
                        let p = src_row[sx];
                        r += p[0] * left_w;
                        g += p[1] * left_w;
                        b += p[2] * left_w;
                        a += p[3] * left_w;
                    }
                    if right_w != 0.0 {
                        let sx = (xi + right_dx).clamp(0, w_i - 1) as usize;
                        let p = src_row[sx];
                        r += p[0] * right_w;
                        g += p[1] * right_w;
                        b += p[2] * right_w;
                        a += p[3] * right_w;
                    }
                    accum[x][0] += r;
                    accum[x][1] += g;
                    accum[x][2] += b;
                    accum[x][3] += a;
                }
            } else {
                let left_dx = term.left_dx;
                let left_w = term.left_w;
                let right_dx = term.right_dx;
                let right_w = term.right_w;
                for x in 0..width {
                    let xi = x as i32;
                    let mut r = 0.0f32;
                    let mut g = 0.0f32;
                    let mut b = 0.0f32;
                    let mut a = 0.0f32;
                    if left_w != 0.0 {
                        let sx = (xi + left_dx).clamp(0, w_i - 1) as usize;
                        let p = src_row[sx];
                        r += p[0] * left_w;
                        g += p[1] * left_w;
                        b += p[2] * left_w;
                        a += p[3] * left_w;
                    }
                    if right_w != 0.0 {
                        let sx = (xi + right_dx).clamp(0, w_i - 1) as usize;
                        let p = src_row[sx];
                        r += p[0] * right_w;
                        g += p[1] * right_w;
                        b += p[2] * right_w;
                        a += p[3] * right_w;
                    }
                    accum[x][0] += r;
                    accum[x][1] += g;
                    accum[x][2] += b;
                    accum[x][3] += a;
                }
            }
        }
        let out_row = &mut out.pixels[y * width..(y + 1) * width];
        for x in 0..width {
            let acc = accum[x];
            out_row[x] = [
                acc[0] * inv_total,
                acc[1] * inv_total,
                acc[2] * inv_total,
                acc[3] * inv_total,
            ];
        }
    }
    out
}

fn fx_lens(src: &Buffer, radius: f32, highlights: f32) -> Buffer {
    if radius <= 0.0 || src.pixels.is_empty() {
        return src.clone();
    }
    let sigma = radius * 0.5;
    let base = gaussian_convolve_premult(src, sigma, 3.0);
    let boost = (highlights - 1.0).max(0.0);
    if boost <= 0.0 {
        return base;
    }
    let mut boosted = src.clone();
    for (dst, p) in boosted.pixels.iter_mut().zip(src.pixels.iter()) {
        if p[3] <= 1e-6 {
            continue;
        }
        let straight = straight_rgb(*p);
        if luma_rgb(straight) > 0.7 {
            let factor = 1.0 + boost;
            dst[0] = p[0] * factor;
            dst[1] = p[1] * factor;
            dst[2] = p[2] * factor;
        }
    }
    let blurred_boost = gaussian_convolve_premult(&boosted, sigma, 3.0);
    let mix_weight = boost / (1.0 + boost);
    let mut out = base;
    for (dst, boosted_p) in out.pixels.iter_mut().zip(blurred_boost.pixels.iter()) {
        for c in 0..3 {
            dst[c] += (boosted_p[c] - dst[c]) * mix_weight;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Effets — distorsions
// ---------------------------------------------------------------------------

fn fx_bump(src: &Buffer, frame: Frame, amount: f32, scale: f32) -> Buffer {
    if amount <= 0.0 {
        return src.clone();
    }
    let scale = scale.max(1.0);
    let freq = std::f32::consts::TAU / scale;
    let amplitude = amount * 0.01 * scale * 0.15;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        let gy = frame.global_y(y) as f32;
        let dy = amplitude * (gy * freq).sin();
        for x in 0..src.width {
            let gx = frame.global_x(x) as f32;
            let dx = amplitude * (gx * freq).sin();
            out.pixels[y * src.width + x] = src.sample_clamp_premult(x as f32 + dx, y as f32 + dy);
        }
    }
    out
}

fn fx_pinch(src: &Buffer, frame: Frame, amount: f32, center_x: f32, center_y: f32) -> Buffer {
    if amount == 0.0 {
        return src.clone();
    }
    let cx = center_x * frame.doc_w as f32 - frame.origin_x as f32;
    let cy = center_y * frame.doc_h as f32 - frame.origin_y as f32;
    let radius = 0.5 * frame.doc_w.min(frame.doc_h) as f32;
    let radius = radius.max(1e-6);
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        let dy = y as f32 - cy;
        for x in 0..src.width {
            let dx = x as f32 - cx;
            let r = (dx * dx + dy * dy).sqrt();
            let rho = (r / radius).clamp(0.0, 1.0);
            let k = 1.0 + amount * (1.0 - smoothstep(0.0, 1.0, rho));
            let factor = 1.0 / k.max(0.05);
            if (factor - 1.0).abs() <= 1e-7 {
                out.pixels[y * src.width + x] = src.pixels[y * src.width + x];
            } else {
                out.pixels[y * src.width + x] =
                    src.sample_clamp_premult(cx + dx * factor, cy + dy * factor);
            }
        }
    }
    out
}

fn fx_twirl(src: &Buffer, frame: Frame, angle_deg: f32, radius_px: f32) -> Buffer {
    if angle_deg == 0.0 {
        return src.clone();
    }
    let cx = (frame.doc_w as f32 - 1.0) * 0.5 - frame.origin_x as f32;
    let cy = (frame.doc_h as f32 - 1.0) * 0.5 - frame.origin_y as f32;
    let radius = radius_px.max(1.0);
    let angle = angle_deg.to_radians();
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        let dy = y as f32 - cy;
        for x in 0..src.width {
            let dx = x as f32 - cx;
            let r = (dx * dx + dy * dy).sqrt();
            if r >= radius || r <= 1e-6 {
                out.pixels[y * src.width + x] = src.pixels[y * src.width + x];
                continue;
            }
            let t = 1.0 - smoothstep(0.0, 1.0, r / radius);
            let theta = -angle * t;
            let (sin, cos) = theta.sin_cos();
            let sx = cx + dx * cos - dy * sin;
            let sy = cy + dx * sin + dy * cos;
            out.pixels[y * src.width + x] = src.sample_clamp_premult(sx, sy);
        }
    }
    out
}

fn fx_glass(src: &Buffer, frame: Frame, scale: f32, refraction: f32) -> Buffer {
    if refraction <= 0.0 {
        return src.clone();
    }
    let scale = scale.max(1.0);
    let strength = refraction * scale * 0.25;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        let gy = frame.global_y(y) as f32;
        for x in 0..src.width {
            let gx = frame.global_x(x) as f32;
            let u = gx / scale;
            let v = gy / scale;
            let nx = signed_value_noise(u, v, 0x1F12_3A5C);
            let ny = signed_value_noise(u + 17.3, v - 9.1, 0x5C3A_12F1);
            let dx = nx * strength;
            let dy = ny * strength;
            out.pixels[y * src.width + x] = src.sample_clamp_premult(x as f32 + dx, y as f32 + dy);
        }
    }
    out
}

fn fx_ripple(
    src: &Buffer,
    frame: Frame,
    amplitude: f32,
    wavelength: f32,
    phase_deg: f32,
) -> Buffer {
    if amplitude == 0.0 {
        return src.clone();
    }
    let wavelength = wavelength.max(1.0);
    let phase = phase_deg.to_radians();
    let freq = std::f32::consts::TAU / wavelength;
    let amplitude = amplitude / 25.0;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let gx = frame.global_x(x) as f32;
            let dy = amplitude * (gx * freq + phase).sin();
            out.pixels[y * src.width + x] = src.sample_clamp_premult(x as f32, y as f32 + dy);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Effets — netteté
// ---------------------------------------------------------------------------

#[allow(clippy::needless_range_loop)]
fn gaussian_blur_scalar(src: &[f32], width: usize, height: usize, sigma: f32) -> Vec<f32> {
    if sigma <= 0.0 || width == 0 || height == 0 {
        return src.to_vec();
    }
    let radius = (3.0 * sigma).ceil().max(1.0) as usize;
    let weights = gaussian_weights(sigma, radius);
    let w0 = weights[0];
    let mut tmp = vec![0.0f32; width * height];
    for (dst, v) in tmp.iter_mut().zip(src.iter()) {
        *dst = *v * w0;
    }
    for k in 1..=radius {
        let weight = weights[k];
        for y in 0..height {
            let row = &src[y * width..(y + 1) * width];
            let dst = &mut tmp[y * width..(y + 1) * width];
            if width > 2 * k {
                for x in k..width - k {
                    dst[x] += weight * (row[x - k] + row[x + k]);
                }
                for x in 0..k {
                    dst[x] += weight * (row[0] + row[x + k]);
                }
                for x in width - k..width {
                    dst[x] += weight * (row[x - k] + row[width - 1]);
                }
            } else {
                for x in 0..width {
                    let left = x.saturating_sub(k);
                    let right = (x + k).min(width - 1);
                    dst[x] += weight * (row[left] + row[right]);
                }
            }
        }
    }
    let mut out = vec![0.0f32; width * height];
    for (dst, v) in out.iter_mut().zip(tmp.iter()) {
        *dst = *v * w0;
    }
    for k in 1..=radius {
        let weight = weights[k];
        if height > 2 * k {
            for y in k..height - k {
                let above = (y - k) * width;
                let below = (y + k) * width;
                let dst_row = &mut out[y * width..(y + 1) * width];
                let a_row = &tmp[above..above + width];
                let b_row = &tmp[below..below + width];
                for x in 0..width {
                    dst_row[x] += weight * (a_row[x] + b_row[x]);
                }
            }
            for y in 0..k {
                let a_row = &tmp[0..width];
                let b_row = &tmp[(y + k) * width..(y + k + 1) * width];
                let dst_row = &mut out[y * width..(y + 1) * width];
                for x in 0..width {
                    dst_row[x] += weight * (a_row[x] + b_row[x]);
                }
            }
            for y in height - k..height {
                let a_row = &tmp[(y - k) * width..(y - k + 1) * width];
                let b_row = &tmp[(height - 1) * width..height * width];
                let dst_row = &mut out[y * width..(y + 1) * width];
                for x in 0..width {
                    dst_row[x] += weight * (a_row[x] + b_row[x]);
                }
            }
        } else {
            for y in 0..height {
                let up = y.saturating_sub(k);
                let down = (y + k).min(height - 1);
                let a_row = &tmp[up * width..(up + 1) * width];
                let b_row = &tmp[down * width..(down + 1) * width];
                let dst_row = &mut out[y * width..(y + 1) * width];
                for x in 0..width {
                    dst_row[x] += weight * (a_row[x] + b_row[x]);
                }
            }
        }
    }
    out
}

fn luminance_buffer(src: &Buffer) -> Vec<f32> {
    src.pixels
        .iter()
        .map(|&p| {
            if p[3] > 1e-6 {
                luma_rgb(straight_rgb(p))
            } else {
                0.0
            }
        })
        .collect()
}

fn fx_unsharp(src: &Buffer, amount: f32, radius: f32) -> Buffer {
    if amount <= 0.0 {
        return src.clone();
    }
    let width = src.width;
    let height = src.height;
    let lum = luminance_buffer(src);
    let blurred = gaussian_blur_scalar(&lum, width, height, radius.max(0.01));
    let mut out = src.clone();
    let width_i = width as i32;
    let height_i = height as i32;
    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            let original = src.pixels[index];
            if original[3] <= 1e-6 {
                continue;
            }
            let luma = lum[index];
            let detail = luma - blurred[index];
            let mut lo = luma;
            let mut hi = luma;
            for dy in -1..=1 {
                let yy = (y as i32 + dy).clamp(0, height_i - 1) as usize;
                for dx in -1..=1 {
                    let xx = (x as i32 + dx).clamp(0, width_i - 1) as usize;
                    let v = lum[yy * width + xx];
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            let target = (luma + amount * detail).clamp(lo, hi).clamp(0.0, 1.0);
            if (target - luma).abs() <= 1e-6 {
                continue;
            }
            let rgb = straight_rgb(original);
            let new_rgb = if luma > 1e-4 {
                let scale = target / luma;
                clamp_rgb([rgb[0] * scale, rgb[1] * scale, rgb[2] * scale])
            } else {
                let delta = target - luma;
                clamp_rgb([rgb[0] + delta, rgb[1] + delta, rgb[2] + delta])
            };
            out.pixels[index] = premult_rgb(new_rgb, original[3]);
        }
    }
    out
}

fn fx_edges(src: &Buffer, amount: f32) -> Buffer {
    if amount <= 0.0 {
        return src.clone();
    }
    let width = src.width;
    let height = src.height;
    let lum = luminance_buffer(src);
    let strength = (amount * 0.01) * 1.5;
    let mut out = src.clone();
    let width_i = width as i32;
    let height_i = height as i32;
    let sample = |x: i32, y: i32| -> f32 {
        let xx = x.clamp(0, width_i - 1) as usize;
        let yy = y.clamp(0, height_i - 1) as usize;
        lum[yy * width + xx]
    };
    for y in 0..height {
        let yi = y as i32;
        for x in 0..width {
            let index = y * width + x;
            let original = src.pixels[index];
            if original[3] <= 1e-6 {
                continue;
            }
            let xi = x as i32;
            let luma = lum[index];
            let gx = (sample(xi + 1, yi - 1) + 2.0 * sample(xi + 1, yi) + sample(xi + 1, yi + 1))
                - (sample(xi - 1, yi - 1) + 2.0 * sample(xi - 1, yi) + sample(xi - 1, yi + 1));
            let gy = (sample(xi - 1, yi + 1) + 2.0 * sample(xi, yi + 1) + sample(xi + 1, yi + 1))
                - (sample(xi - 1, yi - 1) + 2.0 * sample(xi, yi - 1) + sample(xi + 1, yi - 1));
            let edge = (gx * gx + gy * gy).sqrt() * 0.25;
            let target = (luma + strength * edge).clamp(0.0, 1.0);
            if (target - luma).abs() <= 1e-6 {
                continue;
            }
            let rgb = straight_rgb(original);
            let new_rgb = if luma > 1e-4 {
                let scale = target / luma;
                clamp_rgb([rgb[0] * scale, rgb[1] * scale, rgb[2] * scale])
            } else {
                let delta = target - luma;
                clamp_rgb([rgb[0] + delta, rgb[1] + delta, rgb[2] + delta])
            };
            out.pixels[index] = premult_rgb(new_rgb, original[3]);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Effets — couleur
// ---------------------------------------------------------------------------

fn fx_vintage(src: &Buffer, frame: Frame, fade: f32, grain: f32, tint_srgb: [f32; 3]) -> Buffer {
    if fade <= 0.0 && grain <= 0.0 {
        return src.clone();
    }
    let tint = srgb_rgb_to_linear(tint_srgb);
    let y_tint = luma_rgb(tint).max(1e-4);
    let mut out = src.clone();
    for y in 0..src.height {
        for x in 0..src.width {
            let index = y * src.width + x;
            let original = src.pixels[index];
            if original[3] <= 1e-6 {
                continue;
            }
            let rgb = straight_rgb(original);
            let mut x1 = [0.0f32; 3];
            for c in 0..3 {
                let v = (rgb[c] - 0.5) * (1.0 - 0.3 * fade) + 0.5;
                x1[c] = v * (1.0 - 0.15 * fade) + 0.08 * fade;
            }
            let mix_amount = 0.35 * fade;
            let mut x2 = [0.0f32; 3];
            for c in 0..3 {
                let target = x1[c] * tint[c] / y_tint;
                x2[c] = mix(x1[c], target, mix_amount);
            }
            if grain > 0.0 {
                let gx = frame.global_x(x) as i64;
                let gy = frame.global_y(y) as i64;
                let g = (hash_coords(gx, gy, 0x56A1_0F3D) - 0.5) * 2.0 * grain * 0.04;
                for channel in &mut x2 {
                    *channel += g;
                }
            }
            out.pixels[index] = premult_rgb(clamp_rgb(x2), original[3]);
        }
    }
    out
}

fn fx_cross_process(src: &Buffer, strength: f32) -> Buffer {
    if strength <= 0.0 {
        return src.clone();
    }
    let mut out = src.clone();
    let s = strength;
    let gamma_r = 1.0 / (1.0 + 0.30 * s);
    let gamma_g = 1.0 / (1.0 + 0.10 * s);
    let gamma_b = 1.0 / (1.0 - 0.25 * s).max(0.05);
    let contrast_r = 1.0 + 0.15 * s;
    let contrast_g = 1.0 + 0.05 * s;
    let contrast_b = 1.0 + 0.25 * s;
    for (dst, original) in out.pixels.iter_mut().zip(src.pixels.iter()) {
        if original[3] <= 1e-6 {
            continue;
        }
        let rgb = straight_rgb(*original);
        let enc = [
            linear_to_srgb(rgb[0]),
            linear_to_srgb(rgb[1]),
            linear_to_srgb(rgb[2]),
        ];
        let curve = |value: f32, gamma: f32, contrast: f32| -> f32 {
            let curved = value.clamp(0.0, 1.0).powf(gamma);
            (0.5 + (curved - 0.5) * contrast).clamp(0.0, 1.0)
        };
        let crossed = [
            srgb_to_linear(curve(enc[0], gamma_r, contrast_r)),
            srgb_to_linear(curve(enc[1], gamma_g, contrast_g)),
            srgb_to_linear(curve(enc[2], gamma_b, contrast_b)),
        ];
        let mixed = clamp_rgb(mix_rgb(rgb, crossed, strength));
        *dst = premult_rgb(mixed, original[3]);
    }
    out
}

fn contrast_in_srgb(rgb: [f32; 3], contrast: f32) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for c in 0..3 {
        let enc = linear_to_srgb(rgb[c].clamp(0.0, 1.0));
        let curved = (0.5 + (enc - 0.5) * contrast).clamp(0.0, 1.0);
        out[c] = srgb_to_linear(curved);
    }
    out
}

fn fx_bleach(src: &Buffer, strength: f32, preserve_color: bool) -> Buffer {
    if strength <= 0.0 {
        return src.clone();
    }
    let mut out = src.clone();
    let contrast = 1.0 + 0.4 * strength;
    for (dst, original) in out.pixels.iter_mut().zip(src.pixels.iter()) {
        if original[3] <= 1e-6 {
            continue;
        }
        let rgb = straight_rgb(*original);
        let y = luma_rgb(rgb);
        let desaturated = mix_rgb(rgb, [y; 3], strength * 0.8);
        let bleached = contrast_in_srgb(desaturated, contrast);
        let result = if preserve_color {
            let colored = contrast_in_srgb(rgb, contrast);
            mix_rgb(bleached, colored, strength * 0.5)
        } else {
            bleached
        };
        *dst = premult_rgb(clamp_rgb(result), original[3]);
    }
    out
}

fn fx_sepia(src: &Buffer, intensity: f32) -> Buffer {
    if intensity <= 0.0 {
        return src.clone();
    }
    let mut out = src.clone();
    for (dst, original) in out.pixels.iter_mut().zip(src.pixels.iter()) {
        if original[3] <= 1e-6 {
            continue;
        }
        let rgb = straight_rgb(*original);
        let y = luma_rgb(rgb);
        let sepia = [y * 1.07, y * 0.74, y * 0.43];
        let result = clamp_rgb(mix_rgb(rgb, sepia, intensity));
        *dst = premult_rgb(result, original[3]);
    }
    out
}

// ---------------------------------------------------------------------------
// Effets — tuilage et décalage
// ---------------------------------------------------------------------------

fn fx_tile(src: &Buffer, tile_size: f32, offset: f32, mirror: bool) -> Buffer {
    let ts = tile_size.max(1.0);
    let src_w = src.width as f32;
    let src_h = src.height as f32;
    let shift = offset * ts;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        let oy = y as f32 + shift;
        let cell_y = (oy / ts).floor();
        let mut ly = oy - cell_y * ts;
        if mirror && (cell_y as i64).rem_euclid(2) == 1 {
            ly = ts - 1.0 - ly;
        }
        let sy = (ly + 0.5) * src_h / ts - 0.5;
        for x in 0..src.width {
            let ox = x as f32 + shift;
            let cell_x = (ox / ts).floor();
            let mut lx = ox - cell_x * ts;
            if mirror && (cell_x as i64).rem_euclid(2) == 1 {
                lx = ts - 1.0 - lx;
            }
            let sx = (lx + 0.5) * src_w / ts - 0.5;
            out.pixels[y * src.width + x] = src.sample_clamp_premult(sx, sy);
        }
    }
    out
}

fn fx_kaleidoscope(src: &Buffer, segments: usize, rotation_deg: f32) -> Buffer {
    let segments = segments.max(2);
    let wedge = std::f32::consts::TAU / segments as f32;
    let half_wedge = wedge * 0.5;
    let rotation = rotation_deg.to_radians();
    let cx = (src.width as f32 - 1.0) * 0.5;
    let cy = (src.height as f32 - 1.0) * 0.5;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let r = (dx * dx + dy * dy).sqrt();
            if r <= 1e-6 {
                out.pixels[y * src.width + x] = src.sample_clamp_premult(cx, cy);
                continue;
            }
            let theta = dy.atan2(dx) - rotation;
            let mut a = theta.rem_euclid(wedge);
            if a > half_wedge {
                a = wedge - a;
            }
            let source_angle = a + rotation;
            let (sin, cos) = source_angle.sin_cos();
            out.pixels[y * src.width + x] = src.sample_clamp_premult(cx + r * cos, cy + r * sin);
        }
    }
    out
}

fn fx_offset(src: &Buffer, x_fraction: f32, y_fraction: f32) -> Buffer {
    if x_fraction == 0.0 && y_fraction == 0.0 {
        return src.clone();
    }
    let dx = x_fraction * src.width as f32;
    let dy = y_fraction * src.height as f32;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        let sy = y as f32 - dy;
        for x in 0..src.width {
            let sx = x as f32 - dx;
            out.pixels[y * src.width + x] = src.sample_wrap_premult(sx, sy);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Effets — stylisation et demi-teintes
// ---------------------------------------------------------------------------

fn fx_posterize(src: &Buffer, levels: i32) -> Buffer {
    let steps = (levels.max(2) - 1) as f32;
    let mut out = src.clone();
    for (dst, original) in out.pixels.iter_mut().zip(src.pixels.iter()) {
        if original[3] <= 1e-6 {
            continue;
        }
        let rgb = straight_rgb(*original);
        let mut quant = [0.0f32; 3];
        for c in 0..3 {
            let enc = linear_to_srgb(rgb[c]);
            let q = (enc.clamp(0.0, 1.0) * steps + 0.5).floor() / steps;
            quant[c] = srgb_to_linear(q);
        }
        *dst = premult_rgb(clamp_rgb(quant), original[3]);
    }
    out
}

fn fx_comic(src: &Buffer, edges: f32, colors: i32) -> Buffer {
    let steps = (colors.max(2) - 1) as f32;
    let width = src.width;
    let height = src.height;
    let lum = if edges > 0.0 {
        luminance_buffer(src)
    } else {
        Vec::new()
    };
    let mut out = Buffer::new(width, height);
    let width_i = width as i32;
    let height_i = height as i32;
    let threshold = 0.4 * (1.0 - 0.9 * edges).max(0.05);
    for y in 0..height {
        let yi = y as i32;
        for x in 0..width {
            let index = y * width + x;
            let original = src.pixels[index];
            if original[3] <= 1e-6 {
                continue;
            }
            let rgb = straight_rgb(original);
            let mut quant = [0.0f32; 3];
            for c in 0..3 {
                let enc = linear_to_srgb(rgb[c]);
                let q = (enc.clamp(0.0, 1.0) * steps + 0.5).floor() / steps;
                quant[c] = srgb_to_linear(q);
            }
            if edges > 0.0 {
                let xi = x as i32;
                let sample = |dx: i32, dy: i32| -> f32 {
                    let xx = (xi + dx).clamp(0, width_i - 1) as usize;
                    let yy = (yi + dy).clamp(0, height_i - 1) as usize;
                    lum[yy * width + xx]
                };
                let gx = (sample(1, -1) + 2.0 * sample(1, 0) + sample(1, 1))
                    - (sample(-1, -1) + 2.0 * sample(-1, 0) + sample(-1, 1));
                let gy = (sample(-1, 1) + 2.0 * sample(0, 1) + sample(1, 1))
                    - (sample(-1, -1) + 2.0 * sample(0, -1) + sample(1, -1));
                let magnitude = (gx * gx + gy * gy).sqrt() * 0.25;
                if magnitude > threshold {
                    quant = [0.0; 3];
                }
            }
            out.pixels[index] = premult_rgb(clamp_rgb(quant), original[3]);
        }
    }
    out
}

fn oil_value(p: [f32; 4]) -> [f32; 6] {
    let luma = if p[3] > 1e-6 {
        (0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]) / p[3]
    } else {
        0.0
    };
    [p[0], p[1], p[2], p[3], luma, luma * luma]
}

struct OilRow {
    key: usize,
    left: Vec<[f32; 6]>,
    right: Vec<[f32; 6]>,
}

fn ensure_oil_row(
    cache: &mut [Option<OilRow>],
    key: usize,
    src: &Buffer,
    r: usize,
    scratch: &mut [[f32; 6]],
) {
    let cache_len = cache.len();
    let slot = key % cache_len;
    if cache[slot].as_ref().is_some_and(|row| row.key == key) {
        return;
    }
    let width = src.width;
    let row = &src.pixels[key * width..(key + 1) * width];
    for (i, value) in scratch.iter_mut().enumerate() {
        *value = oil_value(row[i]);
    }
    if cache[slot].is_none() {
        cache[slot] = Some(OilRow {
            key,
            left: vec![[0.0f32; 6]; width],
            right: vec![[0.0f32; 6]; width],
        });
    }
    let cache_row = cache[slot].as_mut().expect("ligne huile");
    cache_row.key = key;
    let mut cur_left = [0.0f32; 6];
    for c in 0..6 {
        cur_left[c] = scratch[0][c] * (r + 1) as f32;
    }
    let mut cur_right = [0.0f32; 6];
    for dx in 0..=r {
        let idx = dx.min(width - 1);
        for c in 0..6 {
            cur_right[c] += scratch[idx][c];
        }
    }
    let max_x = width - 1;
    for x in 0..width {
        cache_row.left[x] = cur_left;
        cache_row.right[x] = cur_right;
        if x + 1 < width {
            let remove_left = x.saturating_sub(r);
            let add_left = x + 1;
            let add_right = (x + r + 1).min(max_x);
            for c in 0..6 {
                cur_left[c] += scratch[add_left][c] - scratch[remove_left][c];
                cur_right[c] += scratch[add_right][c] - scratch[x][c];
            }
        }
    }
}

fn fx_oil(src: &Buffer, radius: usize, sharpness: f32) -> Buffer {
    let r = radius.clamp(1, 20);
    let width = src.width;
    let height = src.height;
    let mut out = Buffer::new(width, height);
    if width == 0 || height == 0 {
        return out;
    }
    let cache_len = 2 * r + 1;
    let mut cache: Vec<Option<OilRow>> = (0..cache_len).map(|_| None).collect();
    let mut scratch = vec![[0.0f32; 6]; width];
    let mut top_left = vec![[0.0f32; 6]; width];
    let mut top_right = vec![[0.0f32; 6]; width];
    let mut bottom_left = vec![[0.0f32; 6]; width];
    let mut bottom_right = vec![[0.0f32; 6]; width];

    // Initialisation pour y = 0.
    for key in 0..=r.min(height - 1) {
        ensure_oil_row(&mut cache, key, src, r, &mut scratch);
    }
    {
        let top = cache[0].as_ref().expect("ligne 0");
        let factor = (r + 1) as f32;
        for x in 0..width {
            for c in 0..6 {
                top_left[x][c] = top.left[x][c] * factor;
                top_right[x][c] = top.right[x][c] * factor;
            }
        }
        for dy in 0..=r {
            let key = dy.min(height - 1);
            ensure_oil_row(&mut cache, key, src, r, &mut scratch);
            let row = cache[key % cache_len].as_ref().expect("ligne basse");
            for x in 0..width {
                for c in 0..6 {
                    bottom_left[x][c] += row.left[x][c];
                    bottom_right[x][c] += row.right[x][c];
                }
            }
        }
    }

    let count = ((r + 1) * (r + 1)) as f32;
    let inv_count = 1.0 / count;
    let original_weight = sharpness.clamp(0.0, 1.0) * 0.4;

    for y in 0..height {
        let out_row = &mut out.pixels[y * width..(y + 1) * width];
        for x in 0..width {
            let original = src.pixels[y * width + x];
            if original[3] <= 1e-6 {
                continue;
            }
            let quadrants = [
                &top_left[x],
                &top_right[x],
                &bottom_left[x],
                &bottom_right[x],
            ];
            let mut best_variance = f32::INFINITY;
            let mut best = [0.0f32; 6];
            for sum in quadrants {
                let mean_l = sum[4] * inv_count;
                let variance = (sum[5] * inv_count - mean_l * mean_l).max(0.0);
                if variance < best_variance {
                    best_variance = variance;
                    best = *sum;
                }
            }
            let avg_alpha = best[3] * inv_count;
            let rgb = if avg_alpha > 1e-6 {
                [
                    best[0] * inv_count / avg_alpha,
                    best[1] * inv_count / avg_alpha,
                    best[2] * inv_count / avg_alpha,
                ]
            } else {
                [0.0; 3]
            };
            let original_rgb = straight_rgb(original);
            let mixed = clamp_rgb(mix_rgb(rgb, original_rgb, original_weight));
            out_row[x] = premult_rgb(mixed, original[3]);
        }
        if y + 1 < height {
            let old_top_key = (y as i32 - r as i32).clamp(0, height as i32 - 1) as usize;
            let old_bottom_key = y;
            {
                let row = cache[old_top_key % cache_len]
                    .as_ref()
                    .expect("ligne haute sortante");
                for x in 0..width {
                    for c in 0..6 {
                        top_left[x][c] -= row.left[x][c];
                        top_right[x][c] -= row.right[x][c];
                    }
                }
            }
            {
                let row = cache[old_bottom_key % cache_len]
                    .as_ref()
                    .expect("ligne basse sortante");
                for x in 0..width {
                    for c in 0..6 {
                        bottom_left[x][c] -= row.left[x][c];
                        bottom_right[x][c] -= row.right[x][c];
                    }
                }
            }
            let new_top_key = (y + 1).min(height - 1);
            let new_bottom_key = (y + 1 + r).min(height - 1);
            ensure_oil_row(&mut cache, new_top_key, src, r, &mut scratch);
            ensure_oil_row(&mut cache, new_bottom_key, src, r, &mut scratch);
            {
                let row = cache[new_top_key % cache_len]
                    .as_ref()
                    .expect("ligne haute entrante");
                for x in 0..width {
                    for c in 0..6 {
                        top_left[x][c] += row.left[x][c];
                        top_right[x][c] += row.right[x][c];
                    }
                }
            }
            {
                let row = cache[new_bottom_key % cache_len]
                    .as_ref()
                    .expect("ligne basse entrante");
                for x in 0..width {
                    for c in 0..6 {
                        bottom_left[x][c] += row.left[x][c];
                        bottom_right[x][c] += row.right[x][c];
                    }
                }
            }
        }
    }
    out
}

fn fx_crystallize(src: &Buffer, frame: Frame, size: f32) -> Buffer {
    let size = size.max(1.0);
    let mut out = Buffer::new(src.width, src.height);
    let origin_x = frame.origin_x as f32;
    let origin_y = frame.origin_y as f32;
    for y in 0..src.height {
        let gy = frame.global_y(y) as f32;
        let fy = gy / size;
        let cell_y0 = fy.floor() as i64;
        for x in 0..src.width {
            let gx = frame.global_x(x) as f32;
            let fx = gx / size;
            let cell_x0 = fx.floor() as i64;
            let mut best_distance = f32::INFINITY;
            let mut best = (gx, gy);
            for oy in -1i64..=1 {
                for ox in -1i64..=1 {
                    let cx = cell_x0 + ox;
                    let cy = cell_y0 + oy;
                    let jx = hash_coords(cx, cy, 0x1B87_3593);
                    let jy = hash_coords(cx, cy, 0x4F1B_BCDC);
                    let px = (cx as f32 + 0.2 + 0.6 * jx) * size;
                    let py = (cy as f32 + 0.2 + 0.6 * jy) * size;
                    let dx = px - gx;
                    let dy = py - gy;
                    let distance = dx * dx + dy * dy;
                    if distance < best_distance {
                        best_distance = distance;
                        best = (px, py);
                    }
                }
            }
            out.pixels[y * src.width + x] =
                src.sample_clamp_premult(best.0 - origin_x, best.1 - origin_y);
        }
    }
    out
}

fn encoded_luma(rgb: [f32; 3]) -> f32 {
    0.2126 * linear_to_srgb(rgb[0])
        + 0.7152 * linear_to_srgb(rgb[1])
        + 0.0722 * linear_to_srgb(rgb[2])
}

fn fx_halftone_dots(
    src: &Buffer,
    frame: Frame,
    dot_size: f32,
    angle_deg: f32,
    contrast: f32,
) -> Buffer {
    let size = dot_size.max(1.0);
    let angle = angle_deg.to_radians();
    let (sin, cos) = angle.sin_cos();
    let mut out = Buffer::new(src.width, src.height);
    let half = size * 0.5;
    let offsets = [-0.25f32, 0.25f32];
    for y in 0..src.height {
        let gy = frame.global_y(y) as f32;
        for x in 0..src.width {
            let original = src.pixels[y * src.width + x];
            if original[3] <= 1e-6 {
                continue;
            }
            let rgb = straight_rgb(original);
            let luma = encoded_luma(rgb);
            let adjusted = ((luma - 0.5) * contrast + 0.5).clamp(0.0, 1.0);
            let radius = half * (1.0 - adjusted).max(0.0).sqrt();
            let gx = frame.global_x(x) as f32;
            let mut black = 0usize;
            for oy in offsets {
                for ox in offsets {
                    let px = gx + ox;
                    let py = gy + oy;
                    let u = px * cos + py * sin;
                    let w = -px * sin + py * cos;
                    let cx = (u / size).rem_euclid(1.0) - 0.5;
                    let cy = (w / size).rem_euclid(1.0) - 0.5;
                    let dist = (cx * cx + cy * cy).sqrt() * size;
                    if dist <= radius {
                        black += 1;
                    }
                }
            }
            let white_srgb = 1.0 - black as f32 * 0.25;
            let value = srgb_to_linear(white_srgb);
            out.pixels[y * src.width + x] = premult_rgb([value; 3], original[3]);
        }
    }
    out
}

fn fx_halftone_lines(src: &Buffer, frame: Frame, spacing: f32, angle_deg: f32) -> Buffer {
    let spacing = spacing.max(1.0);
    let angle = angle_deg.to_radians();
    let (sin, cos) = angle.sin_cos();
    let mut out = Buffer::new(src.width, src.height);
    let offsets = [-0.25f32, 0.25f32];
    for y in 0..src.height {
        let gy = frame.global_y(y) as f32;
        for x in 0..src.width {
            let original = src.pixels[y * src.width + x];
            if original[3] <= 1e-6 {
                continue;
            }
            let rgb = straight_rgb(original);
            let luma = encoded_luma(rgb);
            let width = (1.0 - luma).clamp(0.0, 1.0);
            let gx = frame.global_x(x) as f32;
            let mut black = 0usize;
            for oy in offsets {
                for ox in offsets {
                    let px = gx + ox;
                    let py = gy + oy;
                    let normal = -px * sin + py * cos;
                    let frac = (normal / spacing).rem_euclid(1.0);
                    if (frac - 0.5).abs() <= width * 0.5 {
                        black += 1;
                    }
                }
            }
            let white_srgb = 1.0 - black as f32 * 0.25;
            let value = srgb_to_linear(white_srgb);
            out.pixels[y * src.width + x] = premult_rgb([value; 3], original[3]);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Effets — générateurs, vignette et lueur
// ---------------------------------------------------------------------------

fn fx_clouds(
    width: usize,
    height: usize,
    frame: Frame,
    scale: f32,
    seed: u32,
    color_a: [f32; 3],
    color_b: [f32; 3],
) -> Buffer {
    let mut out = Buffer::new(width, height);
    let doc_w = frame.doc_w.max(1) as f32;
    let doc_h = frame.doc_h.max(1) as f32;
    for y in 0..height {
        let gy = frame.global_y(y) as f32;
        let v = gy / doc_h * scale;
        for x in 0..width {
            let gx = frame.global_x(x) as f32;
            let u = gx / doc_w * scale;
            let t = fbm(u, v, seed, 4).clamp(0.0, 1.0);
            let rgb = clamp_rgb(mix_rgb(color_a, color_b, t));
            out.pixels[y * width + x] = [rgb[0], rgb[1], rgb[2], 1.0];
        }
    }
    out
}

fn fx_noise(
    src: &Buffer,
    frame: Frame,
    amount: f32,
    monochrome: bool,
    gaussian: bool,
    seed: u32,
) -> Buffer {
    let mut out = src.clone();
    if amount <= 0.0 {
        return out;
    }
    let amplitude = amount * 0.2;
    for y in 0..src.height {
        let gy = frame.global_y(y) as i64;
        for x in 0..src.width {
            let gx = frame.global_x(x) as i64;
            let index = y * src.width + x;
            let original = src.pixels[index];
            if original[3] <= 1e-6 {
                continue;
            }
            let sample = |channel_seed: u32| -> f32 {
                let base = seed ^ channel_seed;
                if gaussian {
                    let mut sum = 0.0f32;
                    for k in 0..12u32 {
                        let h = hash_coords(gx, gy, base.wrapping_add(k.wrapping_mul(0x9E37_79B9)));
                        sum += (h - 0.5) * 2.0;
                    }
                    sum * 0.5
                } else {
                    (hash_coords(gx, gy, base) - 0.5) * 2.0
                }
            };
            let deltas = if monochrome {
                let d = sample(0x1111) * amplitude;
                [d, d, d]
            } else {
                [
                    sample(0x1111) * amplitude,
                    sample(0x2222) * amplitude,
                    sample(0x3333) * amplitude,
                ]
            };
            let rgb = straight_rgb(original);
            let noisy = clamp_rgb([rgb[0] + deltas[0], rgb[1] + deltas[1], rgb[2] + deltas[2]]);
            out.pixels[index] = premult_rgb(noisy, original[3]);
        }
    }
    out
}

fn fx_vignette(src: &Buffer, frame: Frame, amount: f32, radius: f32, softness: f32) -> Buffer {
    if amount == 0.0 {
        return src.clone();
    }
    let mut out = src.clone();
    let cx = (frame.doc_w as f32 - 1.0) * 0.5;
    let cy = (frame.doc_h as f32 - 1.0) * 0.5;
    let diag = ((frame.doc_w as f32 - 1.0).powi(2) + (frame.doc_h as f32 - 1.0).powi(2))
        .sqrt()
        .max(1e-6);
    let denominator = 0.5 * diag * radius.max(1e-6);
    let low = 1.0 - softness;
    let high = 1.0 + softness;
    for y in 0..src.height {
        let gy = frame.global_y(y) as f32;
        for x in 0..src.width {
            let index = y * src.width + x;
            let original = src.pixels[index];
            if original[3] <= 1e-6 {
                continue;
            }
            let gx = frame.global_x(x) as f32;
            let dx = gx - cx;
            let dy = gy - cy;
            let normalized = (dx * dx + dy * dy).sqrt() / denominator;
            let t = smoothstep(low, high, normalized);
            let factor = (1.0 - amount * t).clamp(0.0, 2.0);
            let rgb = straight_rgb(original);
            let shaded = clamp_rgb([rgb[0] * factor, rgb[1] * factor, rgb[2] * factor]);
            out.pixels[index] = premult_rgb(shaded, original[3]);
        }
    }
    out
}

fn fx_glow(src: &Buffer, radius: f32, intensity: f32) -> Buffer {
    if intensity <= 0.0 || radius <= 0.0 || src.pixels.is_empty() {
        return src.clone();
    }
    let sigma = radius * 0.5;
    let mut bright = Buffer::new(src.width, src.height);
    for (dst, p) in bright.pixels.iter_mut().zip(src.pixels.iter()) {
        if p[3] <= 1e-6 {
            *dst = [0.0, 0.0, 0.0, 1.0];
            continue;
        }
        let rgb = straight_rgb(*p);
        let luma = luma_rgb(rgb);
        let highlights = (luma - 0.6).max(0.0);
        *dst = [
            rgb[0] * highlights,
            rgb[1] * highlights,
            rgb[2] * highlights,
            1.0,
        ];
    }
    let blurred = gaussian_convolve_premult(&bright, sigma, 3.0);
    let mut out = src.clone();
    for index in 0..src.pixels.len() {
        let original = src.pixels[index];
        if original[3] <= 1e-6 {
            continue;
        }
        let rgb = straight_rgb(original);
        let glow = blurred.pixels[index];
        let lit = clamp_rgb([
            rgb[0] + glow[0] * intensity,
            rgb[1] + glow[1] * intensity,
            rgb[2] + glow[2] * intensity,
        ]);
        out.pixels[index] = premult_rgb(lit, original[3]);
    }
    out
}
