//! Moteur pur des effets classiques (M8).
//!
//! Contrat public consommé par la session, l'arbre de rendu et le pont FFI.
//! Les effets s'appliquent à une [`TileGrid`] RGBA8 **sRGB droite (non
//! prémultipliée)**, de dimensions `width × height` bornées au document.
//!
//! # Conventions
//!
//! - Les réglages sont lus dans un [`ControlStore`] avec l'identifiant de
//!   propriétaire fourni (`effect:<id>` par convention, voir
//!   [`effect_owner_id`]). Un contrôle absent, non fini ou hors plage retombe
//!   sur le défaut du catalogue puis est borné à sa plage.
//! - Les couleurs de contrôle (`ControlKind.color`) sont encodées ARGB dans
//!   un `f64` (par exemple `0xFFB98A5A`).
//! - Les effets purement colorimétriques préservent l'alpha et laissent les
//!   pixels transparents transparents. Les effets spatiaux échantillonnent en
//!   billinéaire prémultiplié pour éviter les franges sombres, puis
//!   restaurent l'alpha. Un pixel de sortie opaque reste opaque ; un pixel
//!   d'entrée transparent peut recevoir de la matière lors d'un flou/d'une
//!   distorsion (l'alpha est alors interpolé).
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
//! Les formules précises sont définies par ce module lorsque le catalogue ne
//! contraint que les plages de contrôles.

use crate::color::Rgba8;
use crate::controls::ControlStore;
use crate::error::CoreError;
use crate::tile::TileGrid;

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
    let src = Buffer::from_grid(input, w, h);
    let out = match id {
        "gaussian" => {
            let radius = number(controls, owner_id, "radius", 12.0, 0.0, 200.0);
            let passes = match controls.choice(owner_id, "quality") {
                Some("Brouillon") => 1,
                Some("Haute") => 3,
                _ => 2,
            };
            fx_gaussian(&src, radius, passes)
        }
        "motion" => {
            let angle = number(controls, owner_id, "angle", 0.0, -180.0, 180.0);
            let distance = number(controls, owner_id, "distance", 20.0, 0.0, 200.0);
            fx_motion(&src, angle, distance)
        }
        "radial" => {
            let cx = number(controls, owner_id, "centerX", 0.5, 0.0, 1.0);
            let cy = number(controls, owner_id, "centerY", 0.5, 0.0, 1.0);
            let amount = number(controls, owner_id, "amount", 18.0, 0.0, 100.0);
            fx_radial(&src, cx, cy, amount)
        }
        "zoom" => {
            let cx = number(controls, owner_id, "centerX", 0.5, 0.0, 1.0);
            let cy = number(controls, owner_id, "centerY", 0.5, 0.0, 1.0);
            let amount = number(controls, owner_id, "amount", 22.0, 0.0, 100.0);
            fx_zoom(&src, cx, cy, amount)
        }
        "bokeh" => {
            let radius = number(controls, owner_id, "radius", 14.0, 0.0, 100.0);
            let blades = number(controls, owner_id, "blades", 6.0, 3.0, 12.0).round() as i32;
            let rotation = number(controls, owner_id, "rotation", 0.0, 0.0, 360.0);
            fx_bokeh(&src, radius, blades.clamp(3, 12) as usize, rotation)
        }
        "lens" => {
            let radius = number(controls, owner_id, "radius", 10.0, 0.0, 80.0);
            let highlights = number(controls, owner_id, "highlights", 2.0, 1.0, 4.0);
            fx_lens(&src, radius, highlights)
        }
        "bump" => {
            let amount = number(controls, owner_id, "amount", 30.0, 0.0, 100.0);
            let scale = number(controls, owner_id, "scale", 24.0, 1.0, 100.0);
            fx_bump(&src, amount, scale)
        }
        "pinch" => {
            let amount = number(controls, owner_id, "amount", 0.3, -1.0, 1.0);
            let cx = number(controls, owner_id, "centerX", 0.5, 0.0, 1.0);
            let cy = number(controls, owner_id, "centerY", 0.5, 0.0, 1.0);
            fx_pinch(&src, amount, cx, cy)
        }
        "twirl" => {
            let angle = number(controls, owner_id, "angle", 180.0, -720.0, 720.0);
            let radius = number(controls, owner_id, "radius", 45.0, 10.0, 100.0);
            fx_twirl(&src, angle, radius)
        }
        "glass" => {
            let scale = number(controls, owner_id, "scale", 18.0, 1.0, 100.0);
            let refraction = number(controls, owner_id, "refraction", 1.4, 0.0, 5.0);
            fx_glass(&src, scale, refraction)
        }
        "ripple" => {
            let amplitude = number(controls, owner_id, "amplitude", 12.0, 0.0, 100.0);
            let wavelength = number(controls, owner_id, "wavelength", 40.0, 2.0, 200.0);
            let phase = number(controls, owner_id, "phase", 0.0, 0.0, 360.0);
            fx_ripple(&src, amplitude, wavelength, phase)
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
            fx_unsharp(&src, amount, radius)
        }
        "edges" => {
            let amount = number(controls, owner_id, "amount", 25.0, 0.0, 100.0);
            fx_edges(&src, amount)
        }
        "vintage" => {
            let fade = number(controls, owner_id, "fade", 0.3, 0.0, 1.0);
            let grain = number(controls, owner_id, "grain", 0.2, 0.0, 1.0);
            let tint = color_control(controls, owner_id, "tint", 0xFFB98A5A);
            fx_vintage(&src, fade, grain, tint)
        }
        "crossProcess" => {
            let strength = number(controls, owner_id, "strength", 0.7, 0.0, 1.0);
            fx_cross_process(&src, strength)
        }
        "bleach" => {
            let strength = number(controls, owner_id, "strength", 0.5, 0.0, 1.0);
            let preserve = toggle(controls, owner_id, "preserveColor", false);
            fx_bleach(&src, strength, preserve)
        }
        "sepia" => {
            let intensity = number(controls, owner_id, "intensity", 0.8, 0.0, 1.0);
            fx_sepia(&src, intensity)
        }
        "tile" => {
            let size = number(controls, owner_id, "tileSize", 96.0, 8.0, 400.0);
            let offset = number(controls, owner_id, "offset", 0.5, 0.0, 1.0);
            let mirror = toggle(controls, owner_id, "mirror", true);
            fx_tile(&src, size, offset, mirror)
        }
        "kaleidoscope" => {
            let segments = number(controls, owner_id, "segments", 6.0, 2.0, 24.0).round() as i32;
            let rotation = number(controls, owner_id, "rotation", 0.0, 0.0, 360.0);
            fx_kaleidoscope(&src, segments.clamp(2, 24) as usize, rotation)
        }
        "offset" => {
            let x = number(controls, owner_id, "x", 0.5, -1.0, 1.0);
            let y = number(controls, owner_id, "y", 0.5, -1.0, 1.0);
            fx_offset(&src, x, y)
        }
        "posterize" => {
            let levels = number(controls, owner_id, "levels", 8.0, 2.0, 64.0).round() as i32;
            fx_posterize(&src, levels.clamp(2, 64))
        }
        "comic" => {
            let edges = number(controls, owner_id, "edges", 0.5, 0.0, 1.0);
            let colors = number(controls, owner_id, "colors", 6.0, 2.0, 16.0).round() as i32;
            fx_comic(&src, edges, colors.clamp(2, 16))
        }
        "oil" => {
            let radius = number(controls, owner_id, "radius", 5.0, 1.0, 20.0).round() as i32;
            let sharpness = number(controls, owner_id, "sharpness", 0.4, 0.0, 1.0);
            fx_oil(&src, radius.clamp(1, 20) as usize, sharpness)
        }
        "crystallize" => {
            let size = number(controls, owner_id, "size", 24.0, 2.0, 200.0);
            fx_crystallize(&src, size)
        }
        "halftoneDots" => {
            let dot_size = number(controls, owner_id, "dotSize", 10.0, 2.0, 60.0);
            let angle = number(controls, owner_id, "angle", 45.0, 0.0, 90.0);
            let contrast = number(controls, owner_id, "contrast", 1.0, 0.0, 2.0);
            fx_halftone_dots(&src, dot_size, angle, contrast)
        }
        "halftoneLines" => {
            let spacing = number(controls, owner_id, "spacing", 8.0, 2.0, 60.0);
            let angle = number(controls, owner_id, "angle", 30.0, 0.0, 180.0);
            fx_halftone_lines(&src, spacing, angle)
        }
        "clouds" => {
            let scale = number(controls, owner_id, "scale", 4.0, 1.0, 16.0);
            let seed = number(controls, owner_id, "seed", 42.0, 0.0, 999.0).round() as u32;
            let color_a = color_control(controls, owner_id, "colorA", 0xFF2B3040);
            let color_b = color_control(controls, owner_id, "colorB", 0xFF7C5CFF);
            fx_clouds(w, h, scale, seed, color_a, color_b)
        }
        "noise" => {
            let amount = number(controls, owner_id, "amount", 0.25, 0.0, 1.0);
            let monochrome = toggle(controls, owner_id, "monochrome", true);
            let gaussian = toggle(controls, owner_id, "gaussian", false);
            fx_noise(
                &src,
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
            fx_vignette(&src, amount, radius, softness)
        }
        "glow" => {
            let radius = number(controls, owner_id, "radius", 20.0, 0.0, 100.0);
            let intensity = number(controls, owner_id, "intensity", 0.8, 0.0, 3.0);
            fx_glow(&src, radius, intensity)
        }
        _ => unreachable!("identifiant validé par is_known_effect"),
    };
    Ok(out.into_grid())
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

// ---------------------------------------------------------------------------
// Tampon de travail RGBA f32 droit
// ---------------------------------------------------------------------------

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

    fn from_grid(input: &TileGrid, width: usize, height: usize) -> Self {
        let mut buffer = Self::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let pixel = input.get(x as i32, y as i32);
                if pixel.a == 0 {
                    continue;
                }
                buffer.pixels[y * width + x] = [
                    pixel.r as f32 / 255.0,
                    pixel.g as f32 / 255.0,
                    pixel.b as f32 / 255.0,
                    pixel.a as f32 / 255.0,
                ];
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
        let alpha = encode_channel(c[3]);
        if alpha == 0 {
            return Rgba8::TRANSPARENT;
        }
        Rgba8::new(
            encode_channel(c[0]),
            encode_channel(c[1]),
            encode_channel(c[2]),
            alpha,
        )
    }

    fn get_clamped(&self, x: i32, y: i32) -> [f32; 4] {
        let cx = x.clamp(0, self.width as i32 - 1) as usize;
        let cy = y.clamp(0, self.height as i32 - 1) as usize;
        self.pixels[cy * self.width + cx]
    }

    fn luma_clamped(&self, x: i32, y: i32) -> f32 {
        luma(&self.get_clamped(x, y))
    }

    /// Échantillonne en billinéaire avec bords clampés, en prémultiplié.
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
        let p00 = self.pixels[y0 * self.width + x0];
        let p10 = self.pixels[y0 * self.width + x1];
        let p01 = self.pixels[y1 * self.width + x0];
        let p11 = self.pixels[y1 * self.width + x1];
        bilinear_premult(p00, p10, p01, p11, fx, fy)
    }

    fn sample_clamp(&self, x: f32, y: f32) -> [f32; 4] {
        straight_from_premult(self.sample_clamp_premult(x, y))
    }

    fn sample_wrap(&self, x: f32, y: f32) -> [f32; 4] {
        if !x.is_finite() || !y.is_finite() || self.width == 0 || self.height == 0 {
            return [0.0; 4];
        }
        let w = self.width as f32;
        let h = self.height as f32;
        let sx = x.rem_euclid(w);
        let sy = y.rem_euclid(h);
        let mut x0 = sx.floor() as usize % self.width;
        let mut y0 = sy.floor() as usize % self.height;
        if x0 >= self.width {
            x0 = 0;
        }
        if y0 >= self.height {
            y0 = 0;
        }
        let x1 = (x0 + 1) % self.width;
        let y1 = (y0 + 1) % self.height;
        let fx = sx - sx.floor();
        let fy = sy - sy.floor();
        let p00 = self.pixels[y0 * self.width + x0];
        let p10 = self.pixels[y0 * self.width + x1];
        let p01 = self.pixels[y1 * self.width + x0];
        let p11 = self.pixels[y1 * self.width + x1];
        straight_from_premult(bilinear_premult(p00, p10, p01, p11, fx, fy))
    }
}

fn encode_channel(value: f32) -> u8 {
    if !value.is_finite() {
        return 0;
    }
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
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
    let mut out = [0.0f32; 4];
    for (p, weight) in [(p00, w00), (p10, w10), (p01, w01), (p11, w11)] {
        let a = p[3] * weight;
        out[0] += p[0] * a;
        out[1] += p[1] * a;
        out[2] += p[2] * a;
        out[3] += a;
    }
    out
}

fn straight_from_premult(p: [f32; 4]) -> [f32; 4] {
    if p[3] <= 1e-6 {
        return [0.0; 4];
    }
    [p[0] / p[3], p[1] / p[3], p[2] / p[3], p[3]]
}

fn premultiply(p: [f32; 4]) -> [f32; 4] {
    [p[0] * p[3], p[1] * p[3], p[2] * p[3], p[3]]
}

fn luma(c: &[f32; 4]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge1 <= edge0 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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

// ---------------------------------------------------------------------------
// Flous et échantillonnage spatiaux
// ---------------------------------------------------------------------------

fn box_blur_h(src: &[[f32; 4]], width: usize, height: usize, radius: usize) -> Vec<[f32; 4]> {
    let mut dst = vec![[0.0f32; 4]; width * height];
    let r = radius as i64;
    let window = (2 * radius + 1) as f32;
    let inv = 1.0 / window;
    for y in 0..height {
        let row = y * width;
        let get = |xi: i64| src[row + xi.clamp(0, width as i64 - 1) as usize];
        let mut sum = [0.0f32; 4];
        for dx in -r..=r {
            let p = get(dx);
            for c in 0..4 {
                sum[c] += p[c];
            }
        }
        for x in 0..width {
            dst[row + x] = [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
            let old = get(x as i64 - r);
            let new = get(x as i64 + r + 1);
            for c in 0..4 {
                sum[c] += new[c] - old[c];
            }
        }
    }
    dst
}

fn box_blur_v(src: &[[f32; 4]], width: usize, height: usize, radius: usize) -> Vec<[f32; 4]> {
    let mut dst = vec![[0.0f32; 4]; width * height];
    let r = radius as i64;
    let window = (2 * radius + 1) as f32;
    let inv = 1.0 / window;
    for x in 0..width {
        let get = |yi: i64| src[yi.clamp(0, height as i64 - 1) as usize * width + x];
        let mut sum = [0.0f32; 4];
        for dy in -r..=r {
            let p = get(dy);
            for c in 0..4 {
                sum[c] += p[c];
            }
        }
        for y in 0..height {
            dst[y * width + x] = [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
            let old = get(y as i64 - r);
            let new = get(y as i64 + r + 1);
            for c in 0..4 {
                sum[c] += new[c] - old[c];
            }
        }
    }
    dst
}

fn box_blur(src: &Buffer, rx: usize, ry: usize) -> Buffer {
    if rx == 0 && ry == 0 {
        return src.clone();
    }
    let mut premult: Vec<[f32; 4]> = src.pixels.iter().map(|p| premultiply(*p)).collect();
    if rx > 0 {
        premult = box_blur_h(&premult, src.width, src.height, rx);
    }
    if ry > 0 {
        premult = box_blur_v(&premult, src.width, src.height, ry);
    }
    let pixels = premult.into_iter().map(straight_from_premult).collect();
    Buffer {
        width: src.width,
        height: src.height,
        pixels,
    }
}

/// Flou gaussien approché par `passes` flous boîte séparables, d'écart-type
/// `radius / 2`.
fn gaussian_blur(src: &Buffer, radius: f32, passes: usize) -> Buffer {
    if radius <= 0.0 || src.pixels.is_empty() {
        return src.clone();
    }
    let passes = passes.max(1);
    let sigma = radius * 0.5;
    let n = passes as f32;
    let exact = ((12.0 * sigma * sigma / n + 1.0).sqrt() - 1.0) * 0.5;
    let box_radius = exact.round().max(1.0) as usize;
    let mut current = src.clone();
    for _ in 0..passes {
        current = box_blur(&current, box_radius, box_radius);
    }
    current
}

// ---------------------------------------------------------------------------
// Effets — flous
// ---------------------------------------------------------------------------

fn fx_gaussian(src: &Buffer, radius: f32, passes: usize) -> Buffer {
    if radius <= 0.0 {
        return src.clone();
    }
    gaussian_blur(src, radius, passes)
}

fn fx_motion(src: &Buffer, angle_deg: f32, distance: f32) -> Buffer {
    if distance <= 0.0 {
        return src.clone();
    }
    let angle = angle_deg.to_radians();
    let (sin, cos) = angle.sin_cos();
    let samples = ((distance.ceil() as usize) + 1).clamp(2, 129);
    let last = (samples - 1) as f32;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let mut sum = [0.0f32; 4];
            for i in 0..samples {
                let t = i as f32 / last - 0.5;
                let offset = t * distance;
                let p = src.sample_clamp_premult(x as f32 + cos * offset, y as f32 + sin * offset);
                for c in 0..4 {
                    sum[c] += p[c];
                }
            }
            let inv = 1.0 / samples as f32;
            out.pixels[y * src.width + x] =
                straight_from_premult([sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv]);
        }
    }
    out
}

fn fx_radial(src: &Buffer, center_x: f32, center_y: f32, amount: f32) -> Buffer {
    if amount <= 0.0 {
        return src.clone();
    }
    let cx = center_x * (src.width as f32 - 1.0);
    let cy = center_y * (src.height as f32 - 1.0);
    let span = (amount * 0.5).to_radians();
    let samples = 12usize;
    let last = (samples - 1) as f32;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let mut sum = [0.0f32; 4];
            for i in 0..samples {
                let t = i as f32 / last - 0.5;
                let a = span * t;
                let (sin, cos) = a.sin_cos();
                let sx = cx + dx * cos - dy * sin;
                let sy = cy + dx * sin + dy * cos;
                let p = src.sample_clamp_premult(sx, sy);
                for c in 0..4 {
                    sum[c] += p[c];
                }
            }
            let inv = 1.0 / samples as f32;
            out.pixels[y * src.width + x] =
                straight_from_premult([sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv]);
        }
    }
    out
}

fn fx_zoom(src: &Buffer, center_x: f32, center_y: f32, amount: f32) -> Buffer {
    if amount <= 0.0 {
        return src.clone();
    }
    let cx = center_x * (src.width as f32 - 1.0);
    let cy = center_y * (src.height as f32 - 1.0);
    let zoom = amount * 0.01;
    let samples = 12usize;
    let last = (samples - 1) as f32;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let mut sum = [0.0f32; 4];
            for i in 0..samples {
                let t = i as f32 / last - 0.5;
                let scale = 1.0 + t * zoom;
                let p = src.sample_clamp_premult(cx + dx * scale, cy + dy * scale);
                for c in 0..4 {
                    sum[c] += p[c];
                }
            }
            let inv = 1.0 / samples as f32;
            out.pixels[y * src.width + x] =
                straight_from_premult([sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv]);
        }
    }
    out
}

fn fx_bokeh(src: &Buffer, radius: f32, blades: usize, rotation_deg: f32) -> Buffer {
    if radius <= 0.0 || src.pixels.is_empty() {
        return src.clone();
    }
    let n = blades.max(3);
    let rotation = rotation_deg.to_radians();
    let apothem = radius * (std::f32::consts::PI / n as f32).cos();
    let normals: Vec<(f32, f32)> = (0..n)
        .map(|k| {
            let angle =
                std::f32::consts::PI / n as f32 + 2.0 * std::f32::consts::PI * k as f32 / n as f32;
            (angle.cos(), angle.sin())
        })
        .collect();
    let grid = 9usize;
    let step = 2.0 * radius / (grid - 1) as f32;
    let mut offsets: Vec<(f32, f32)> = Vec::new();
    for iy in 0..grid {
        for ix in 0..grid {
            let px = -radius + ix as f32 * step;
            let py = -radius + iy as f32 * step;
            let inside = normals
                .iter()
                .all(|(nx, ny)| px * nx + py * ny <= apothem + 1e-4);
            if inside {
                let (sin, cos) = rotation.sin_cos();
                offsets.push((px * cos - py * sin, px * sin + py * cos));
            }
        }
    }
    if offsets.is_empty() {
        return src.clone();
    }
    let inv = 1.0 / offsets.len() as f32;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let mut sum = [0.0f32; 4];
            for (dx, dy) in &offsets {
                let p = src.sample_clamp_premult(x as f32 + dx, y as f32 + dy);
                for c in 0..4 {
                    sum[c] += p[c];
                }
            }
            out.pixels[y * src.width + x] =
                straight_from_premult([sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv]);
        }
    }
    out
}

fn fx_lens(src: &Buffer, radius: f32, highlights: f32) -> Buffer {
    if radius <= 0.0 || src.pixels.is_empty() {
        return src.clone();
    }
    // Disque d'ouverture échantillonné en spirale d'or déterministe.
    let samples = 48usize;
    let golden_angle = 2.399_963_2f32;
    let offsets: Vec<(f32, f32)> = (0..samples)
        .map(|i| {
            let t = (i as f32 + 0.5) / samples as f32;
            let r = radius * t.sqrt();
            let angle = i as f32 * golden_angle;
            (r * angle.cos(), r * angle.sin())
        })
        .collect();
    let boost = (highlights - 1.0).max(0.0);
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let mut sum = [0.0f32; 4];
            let mut weight_sum = 0.0f32;
            for (dx, dy) in &offsets {
                let p = src.sample_clamp_premult(x as f32 + dx, y as f32 + dy);
                let straight_l = if p[3] > 1e-6 {
                    (0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]) / p[3]
                } else {
                    0.0
                };
                let highlight = ((straight_l - 0.5) * 2.0).clamp(0.0, 1.0);
                let weight = 1.0 + boost * highlight;
                for c in 0..4 {
                    sum[c] += p[c] * weight;
                }
                weight_sum += weight;
            }
            let inv = if weight_sum > 0.0 {
                1.0 / weight_sum
            } else {
                0.0
            };
            out.pixels[y * src.width + x] =
                straight_from_premult([sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv]);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Effets — distorsions
// ---------------------------------------------------------------------------

fn fx_bump(src: &Buffer, amount: f32, scale: f32) -> Buffer {
    if amount <= 0.0 {
        return src.clone();
    }
    let scale = scale.max(1.0);
    let freq = std::f32::consts::TAU / scale;
    let amplitude = amount * 0.01 * scale * 0.5;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let fx = x as f32 * freq;
            let fy = y as f32 * freq;
            let (sin_x, cos_x) = fx.sin_cos();
            let (sin_y, cos_y) = fy.sin_cos();
            let dx = amplitude * cos_x * sin_y;
            let dy = amplitude * sin_x * cos_y;
            out.pixels[y * src.width + x] = src.sample_clamp(x as f32 + dx, y as f32 + dy);
        }
    }
    out
}

fn fx_pinch(src: &Buffer, amount: f32, center_x: f32, center_y: f32) -> Buffer {
    if amount == 0.0 {
        return src.clone();
    }
    let cx = center_x * (src.width as f32 - 1.0);
    let cy = center_y * (src.height as f32 - 1.0);
    let radius = ((src.width * src.width + src.height * src.height) as f32).sqrt() * 0.5;
    let exponent = 2.0f32.powf(amount);
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let r = (dx * dx + dy * dy).sqrt();
            if r <= 1e-6 || r >= radius {
                out.pixels[y * src.width + x] = src.sample_clamp(x as f32, y as f32);
                continue;
            }
            let t = r / radius;
            let src_r = t.powf(exponent) * radius;
            let factor = src_r / r;
            out.pixels[y * src.width + x] = src.sample_clamp(cx + dx * factor, cy + dy * factor);
        }
    }
    out
}

fn fx_twirl(src: &Buffer, angle_deg: f32, radius_percent: f32) -> Buffer {
    if angle_deg == 0.0 {
        return src.clone();
    }
    let cx = (src.width as f32 - 1.0) * 0.5;
    let cy = (src.height as f32 - 1.0) * 0.5;
    let radius = (radius_percent / 100.0) * src.width.min(src.height) as f32;
    let angle = angle_deg.to_radians();
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let r = (dx * dx + dy * dy).sqrt();
            if r >= radius || r <= 1e-6 {
                out.pixels[y * src.width + x] = src.sample_clamp(x as f32, y as f32);
                continue;
            }
            let t = 1.0 - r / radius;
            let theta = angle * t * t;
            let (sin, cos) = theta.sin_cos();
            let sx = cx + dx * cos + dy * sin;
            let sy = cy - dx * sin + dy * cos;
            out.pixels[y * src.width + x] = src.sample_clamp(sx, sy);
        }
    }
    out
}

fn fx_glass(src: &Buffer, scale: f32, refraction: f32) -> Buffer {
    if refraction <= 0.0 {
        return src.clone();
    }
    let scale = scale.max(1.0);
    let strength = refraction * 2.0;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let u = x as f32 / scale;
            let v = y as f32 / scale;
            let nx = value_noise(u, v, 0x1F12_3A5C) - 0.5;
            let ny = value_noise(u + 17.3, v - 9.1, 0x5C3A_12F1) - 0.5;
            let dx = nx * 2.0 * strength;
            let dy = ny * 2.0 * strength;
            out.pixels[y * src.width + x] = src.sample_clamp(x as f32 + dx, y as f32 + dy);
        }
    }
    out
}

fn fx_ripple(src: &Buffer, amplitude: f32, wavelength: f32, phase_deg: f32) -> Buffer {
    if amplitude == 0.0 {
        return src.clone();
    }
    let cx = (src.width as f32 - 1.0) * 0.5;
    let cy = (src.height as f32 - 1.0) * 0.5;
    let wavelength = wavelength.max(1.0);
    let phase = phase_deg.to_radians();
    let freq = std::f32::consts::TAU / wavelength;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let r = (dx * dx + dy * dy).sqrt();
            if r <= 1e-6 {
                out.pixels[y * src.width + x] = src.sample_clamp(x as f32, y as f32);
                continue;
            }
            let displaced = r + amplitude * (r * freq + phase).sin();
            let factor = displaced / r;
            out.pixels[y * src.width + x] = src.sample_clamp(cx + dx * factor, cy + dy * factor);
        }
    }
    out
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
// Effets — netteté
// ---------------------------------------------------------------------------

fn fx_unsharp(src: &Buffer, amount: f32, radius: f32) -> Buffer {
    if amount <= 0.0 {
        return src.clone();
    }
    let blurred = gaussian_blur(src, radius, 2);
    let mut out = src.clone();
    for index in 0..src.pixels.len() {
        let original = src.pixels[index];
        if original[3] <= 0.0 {
            continue;
        }
        let soft = blurred.pixels[index];
        let mut result = [0.0f32; 4];
        for c in 0..3 {
            result[c] = (original[c] + amount * (original[c] - soft[c])).clamp(0.0, 1.0);
        }
        result[3] = original[3];
        out.pixels[index] = result;
    }
    out
}

fn fx_edges(src: &Buffer, amount: f32) -> Buffer {
    if amount <= 0.0 {
        return src.clone();
    }
    let blurred = box_blur(src, 1, 1);
    let k = amount * 0.02;
    let mut out = src.clone();
    for index in 0..src.pixels.len() {
        let original = src.pixels[index];
        if original[3] <= 0.0 {
            continue;
        }
        let soft = blurred.pixels[index];
        let mut result = [0.0f32; 4];
        for c in 0..3 {
            result[c] = (original[c] + k * (original[c] - soft[c])).clamp(0.0, 1.0);
        }
        result[3] = original[3];
        out.pixels[index] = result;
    }
    out
}

// ---------------------------------------------------------------------------
// Effets — couleur
// ---------------------------------------------------------------------------

fn fx_vintage(src: &Buffer, fade: f32, grain: f32, tint: [f32; 3]) -> Buffer {
    let mut out = src.clone();
    if fade <= 0.0 && grain <= 0.0 {
        return out;
    }
    for y in 0..src.height {
        for x in 0..src.width {
            let index = y * src.width + x;
            let original = src.pixels[index];
            if original[3] <= 0.0 {
                continue;
            }
            let l = luma(&original);
            let desat = fade * 0.25;
            let base = mix_rgb([original[0], original[1], original[2]], [l; 3], desat);
            let contrast = 1.0 - 0.25 * fade;
            let curved = [
                (0.5 + (base[0] - 0.5) * contrast).clamp(0.0, 1.0),
                (0.5 + (base[1] - 0.5) * contrast).clamp(0.0, 1.0),
                (0.5 + (base[2] - 0.5) * contrast).clamp(0.0, 1.0),
            ];
            let tint_target = [
                tint[0] * (0.5 + 0.5 * l),
                tint[1] * (0.5 + 0.5 * l),
                tint[2] * (0.5 + 0.5 * l),
            ];
            let mut rgb = mix_rgb(curved, tint_target, fade * 0.35);
            if grain > 0.0 {
                let g = (hash_coords(x as i64, y as i64, 0x56A1_0F3D) - 0.5) * 2.0 * grain * 0.08;
                for channel in &mut rgb {
                    *channel = (*channel + g).clamp(0.0, 1.0);
                }
            }
            out.pixels[index] = [rgb[0], rgb[1], rgb[2], original[3]];
        }
    }
    out
}

fn fx_cross_process(src: &Buffer, strength: f32) -> Buffer {
    let mut out = src.clone();
    if strength <= 0.0 {
        return out;
    }
    let contrast = 1.0 + 0.25 * strength;
    for y in 0..src.height {
        for x in 0..src.width {
            let index = y * src.width + x;
            let original = src.pixels[index];
            if original[3] <= 0.0 {
                continue;
            }
            let mut rgb = [0.0f32; 3];
            for c in 0..3 {
                rgb[c] = (0.5 + (original[c] - 0.5) * contrast).clamp(0.0, 1.0);
            }
            let l = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
            let shadow = (1.0 - l) * (1.0 - l);
            let highlight = l * l;
            let r = rgb[0] + strength * (0.15 * highlight - 0.06 * shadow);
            let g = rgb[1] + strength * (0.08 * highlight + 0.08 * shadow);
            let b = rgb[2] + strength * (-0.16 * highlight + 0.12 * shadow);
            out.pixels[index] = [
                r.clamp(0.0, 1.0),
                g.clamp(0.0, 1.0),
                b.clamp(0.0, 1.0),
                original[3],
            ];
        }
    }
    out
}

fn overlay_channel(base: f32, blend: f32) -> f32 {
    if base < 0.5 {
        2.0 * base * blend
    } else {
        1.0 - 2.0 * (1.0 - base) * (1.0 - blend)
    }
}

fn fx_bleach(src: &Buffer, strength: f32, preserve_color: bool) -> Buffer {
    let mut out = src.clone();
    if strength <= 0.0 {
        return out;
    }
    for index in 0..src.pixels.len() {
        let original = src.pixels[index];
        if original[3] <= 0.0 {
            continue;
        }
        let y = luma(&original);
        if preserve_color {
            let delta = (overlay_channel(y, y) - y) * strength;
            out.pixels[index] = [
                (original[0] + delta).clamp(0.0, 1.0),
                (original[1] + delta).clamp(0.0, 1.0),
                (original[2] + delta).clamp(0.0, 1.0),
                original[3],
            ];
        } else {
            for c in 0..3 {
                let bypass = 0.5 * original[c] + 0.5 * overlay_channel(original[c], y);
                out.pixels[index][c] = mix(original[c], bypass.clamp(0.0, 1.0), strength);
            }
        }
    }
    out
}

fn fx_sepia(src: &Buffer, intensity: f32) -> Buffer {
    let mut out = src.clone();
    if intensity <= 0.0 {
        return out;
    }
    for index in 0..src.pixels.len() {
        let original = src.pixels[index];
        if original[3] <= 0.0 {
            continue;
        }
        let (r, g, b) = (original[0], original[1], original[2]);
        let sepia = [
            (0.393 * r + 0.769 * g + 0.189 * b).clamp(0.0, 1.0),
            (0.349 * r + 0.686 * g + 0.168 * b).clamp(0.0, 1.0),
            (0.272 * r + 0.534 * g + 0.131 * b).clamp(0.0, 1.0),
        ];
        out.pixels[index] = [
            mix(r, sepia[0], intensity),
            mix(g, sepia[1], intensity),
            mix(b, sepia[2], intensity),
            original[3],
        ];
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
            out.pixels[y * src.width + x] = src.sample_clamp(sx, sy);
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
                out.pixels[y * src.width + x] = src.sample_clamp(cx, cy);
                continue;
            }
            let theta = dy.atan2(dx) - rotation;
            let mut a = theta.rem_euclid(wedge);
            if a > half_wedge {
                a = wedge - a;
            }
            let source_angle = a + rotation;
            let (sin, cos) = source_angle.sin_cos();
            out.pixels[y * src.width + x] = src.sample_clamp(cx + r * cos, cy + r * sin);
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
            out.pixels[y * src.width + x] = src.sample_wrap(sx, sy);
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
    for pixel in &mut out.pixels {
        if pixel[3] <= 0.0 {
            continue;
        }
        for channel in pixel.iter_mut().take(3) {
            *channel = (channel.clamp(0.0, 1.0) * steps).round() / steps;
        }
    }
    out
}

fn fx_comic(src: &Buffer, edges: f32, colors: i32) -> Buffer {
    let steps = (colors.max(2) - 1) as f32;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let index = y * src.width + x;
            let original = src.pixels[index];
            if original[3] <= 0.0 {
                continue;
            }
            let mut rgb = [0.0f32; 3];
            for c in 0..3 {
                rgb[c] = (original[c].clamp(0.0, 1.0) * steps).round() / steps;
            }
            if edges > 0.0 {
                let xi = x as i32;
                let yi = y as i32;
                let p = |dx: i32, dy: i32| src.luma_clamped(xi + dx, yi + dy);
                let gx =
                    (p(1, -1) + 2.0 * p(1, 0) + p(1, 1)) - (p(-1, -1) + 2.0 * p(-1, 0) + p(-1, 1));
                let gy =
                    (p(-1, 1) + 2.0 * p(0, 1) + p(1, 1)) - (p(-1, -1) + 2.0 * p(0, -1) + p(1, -1));
                let magnitude = (gx * gx + gy * gy).sqrt() * 0.25;
                let line = smoothstep(0.08, 0.4, magnitude) * edges;
                for channel in &mut rgb {
                    *channel *= 1.0 - line;
                }
            }
            out.pixels[index] = [rgb[0], rgb[1], rgb[2], original[3]];
        }
    }
    out
}

fn fx_oil(src: &Buffer, radius: usize, sharpness: f32) -> Buffer {
    let r = radius.clamp(1, 20) as i32;
    let quads = [(-r, 0, -r, 0), (0, r, -r, 0), (-r, 0, 0, r), (0, r, 0, r)];
    let original_weight = sharpness.clamp(0.0, 1.0) * 0.4;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let index = y * src.width + x;
            let original = src.pixels[index];
            if original[3] <= 0.0 {
                continue;
            }
            let mut best_variance = f32::INFINITY;
            let mut best_color = [0.0f32; 4];
            for (x0, x1, y0, y1) in quads {
                let mut sum_pm = [0.0f32; 4];
                let mut sum_l = 0.0f32;
                let mut sum_l2 = 0.0f32;
                let mut count = 0.0f32;
                for dy in y0..=y1 {
                    for dx in x0..=x1 {
                        let p = src.get_clamped(x as i32 + dx, y as i32 + dy);
                        let pm = premultiply(p);
                        for c in 0..4 {
                            sum_pm[c] += pm[c];
                        }
                        let l = luma(&p);
                        sum_l += l;
                        sum_l2 += l * l;
                        count += 1.0;
                    }
                }
                let inv = if count > 0.0 { 1.0 / count } else { 0.0 };
                let mean_l = sum_l * inv;
                let variance = (sum_l2 * inv - mean_l * mean_l).max(0.0);
                if variance < best_variance {
                    best_variance = variance;
                    let avg = [
                        sum_pm[0] * inv,
                        sum_pm[1] * inv,
                        sum_pm[2] * inv,
                        sum_pm[3] * inv,
                    ];
                    best_color = straight_from_premult(avg);
                }
            }
            out.pixels[index] = [
                mix(best_color[0], original[0], original_weight).clamp(0.0, 1.0),
                mix(best_color[1], original[1], original_weight).clamp(0.0, 1.0),
                mix(best_color[2], original[2], original_weight).clamp(0.0, 1.0),
                original[3],
            ];
        }
    }
    out
}

fn fx_crystallize(src: &Buffer, size: f32) -> Buffer {
    let size = size.max(1.0);
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        let fy = y as f32 / size;
        let cell_y0 = fy.floor() as i64;
        for x in 0..src.width {
            let fx = x as f32 / size;
            let cell_x0 = fx.floor() as i64;
            let mut best_distance = f32::INFINITY;
            let mut best = (x as f32, y as f32);
            for oy in -1i64..=1 {
                for ox in -1i64..=1 {
                    let cx = cell_x0 + ox;
                    let cy = cell_y0 + oy;
                    let jx = hash_coords(cx, cy, 0x1B87_3593);
                    let jy = hash_coords(cx, cy, 0x4F1B_BCDC);
                    let px = (cx as f32 + 0.2 + 0.6 * jx) * size;
                    let py = (cy as f32 + 0.2 + 0.6 * jy) * size;
                    let dx = px - x as f32;
                    let dy = py - y as f32;
                    let distance = dx * dx + dy * dy;
                    if distance < best_distance {
                        best_distance = distance;
                        best = (px, py);
                    }
                }
            }
            out.pixels[y * src.width + x] = src.sample_clamp(best.0, best.1);
        }
    }
    out
}

fn fx_halftone_dots(src: &Buffer, dot_size: f32, angle_deg: f32, contrast: f32) -> Buffer {
    let size = dot_size.max(1.0);
    let angle = angle_deg.to_radians();
    let (sin, cos) = angle.sin_cos();
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let index = y * src.width + x;
            let original = src.pixels[index];
            if original[3] <= 0.0 {
                continue;
            }
            let l = luma(&original);
            let v = ((l - 0.5) * contrast + 0.5).clamp(0.0, 1.0);
            let darkness = 1.0 - v;
            let gray = if darkness <= 0.0 {
                1.0
            } else if darkness >= 1.0 {
                0.0
            } else {
                let u = x as f32 * cos + y as f32 * sin;
                let w = -(x as f32) * sin + y as f32 * cos;
                let gx = (u / size).rem_euclid(1.0) - 0.5;
                let gy = (w / size).rem_euclid(1.0) - 0.5;
                let distance = (gx * gx + gy * gy).sqrt();
                let radius = 0.707_106_77 * darkness.sqrt();
                let coverage = ((radius - distance) * size + 0.5).clamp(0.0, 1.0);
                1.0 - coverage
            };
            out.pixels[index] = [gray, gray, gray, original[3]];
        }
    }
    out
}

fn fx_halftone_lines(src: &Buffer, spacing: f32, angle_deg: f32) -> Buffer {
    let spacing = spacing.max(1.0);
    let angle = angle_deg.to_radians();
    let (sin, cos) = angle.sin_cos();
    let wave_freq = std::f32::consts::TAU / spacing;
    let mut out = Buffer::new(src.width, src.height);
    for y in 0..src.height {
        for x in 0..src.width {
            let index = y * src.width + x;
            let original = src.pixels[index];
            if original[3] <= 0.0 {
                continue;
            }
            let l = luma(&original);
            let darkness = 1.0 - l;
            let gray = if darkness <= 0.0 {
                1.0
            } else {
                let coord = -(x as f32) * sin + y as f32 * cos;
                let wave = 0.5 + 0.5 * (coord * wave_freq).cos();
                if wave < darkness {
                    0.0
                } else {
                    1.0
                }
            };
            out.pixels[index] = [gray, gray, gray, original[3]];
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
    scale: f32,
    seed: u32,
    color_a: [f32; 3],
    color_b: [f32; 3],
) -> Buffer {
    let mut out = Buffer::new(width, height);
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    for y in 0..height {
        for x in 0..width {
            let u = x as f32 / w * scale;
            let v = y as f32 / h * scale;
            let n = fbm(u, v, seed, 5).clamp(0.0, 1.0);
            let t = smoothstep(0.15, 0.85, n);
            let rgb = mix_rgb(color_a, color_b, t);
            out.pixels[y * width + x] = [rgb[0], rgb[1], rgb[2], 1.0];
        }
    }
    out
}

fn fx_noise(src: &Buffer, amount: f32, monochrome: bool, gaussian: bool, seed: u32) -> Buffer {
    let mut out = src.clone();
    if amount <= 0.0 {
        return out;
    }
    let scale = amount * 0.5;
    for y in 0..src.height {
        for x in 0..src.width {
            let index = y * src.width + x;
            let original = src.pixels[index];
            if original[3] <= 0.0 {
                continue;
            }
            let sample = |channel_seed: u32| -> f32 {
                let seed = seed ^ channel_seed;
                if gaussian {
                    let sum = hash_coords(x as i64, y as i64, seed)
                        + hash_coords(x as i64, y as i64, seed.wrapping_add(1))
                        + hash_coords(x as i64, y as i64, seed.wrapping_add(2))
                        + hash_coords(x as i64, y as i64, seed.wrapping_add(3));
                    (sum * 0.5 - 1.0).clamp(-1.0, 1.0)
                } else {
                    (hash_coords(x as i64, y as i64, seed) - 0.5) * 2.0
                }
            };
            let deltas = if monochrome {
                let d = sample(0x1111) * scale;
                [d, d, d]
            } else {
                [
                    sample(0x1111) * scale,
                    sample(0x2222) * scale,
                    sample(0x3333) * scale,
                ]
            };
            out.pixels[index] = [
                (original[0] + deltas[0]).clamp(0.0, 1.0),
                (original[1] + deltas[1]).clamp(0.0, 1.0),
                (original[2] + deltas[2]).clamp(0.0, 1.0),
                original[3],
            ];
        }
    }
    out
}

fn fx_vignette(src: &Buffer, amount: f32, radius: f32, softness: f32) -> Buffer {
    let mut out = src.clone();
    if amount == 0.0 {
        return out;
    }
    let half_w = (src.width as f32 - 1.0) * 0.5;
    let half_h = (src.height as f32 - 1.0) * 0.5;
    for y in 0..src.height {
        for x in 0..src.width {
            let index = y * src.width + x;
            let original = src.pixels[index];
            if original[3] <= 0.0 {
                continue;
            }
            let nx = if half_w > 0.0 {
                (x as f32 - half_w) / half_w
            } else {
                0.0
            };
            let ny = if half_h > 0.0 {
                (y as f32 - half_h) / half_h
            } else {
                0.0
            };
            let r = ((nx * nx + ny * ny) * 0.5).sqrt();
            let high = radius + softness;
            let t = if softness <= 1e-6 {
                if r > radius {
                    1.0
                } else {
                    0.0
                }
            } else {
                smoothstep(radius, high, r)
            };
            let factor = (1.0 - amount * t).clamp(0.0, 2.0);
            out.pixels[index] = [
                (original[0] * factor).clamp(0.0, 1.0),
                (original[1] * factor).clamp(0.0, 1.0),
                (original[2] * factor).clamp(0.0, 1.0),
                original[3],
            ];
        }
    }
    out
}

fn fx_glow(src: &Buffer, radius: f32, intensity: f32) -> Buffer {
    if intensity <= 0.0 || radius <= 0.0 || src.pixels.is_empty() {
        return src.clone();
    }
    let mut bright = Buffer::new(src.width, src.height);
    for index in 0..src.pixels.len() {
        let p = src.pixels[index];
        if p[3] <= 0.0 {
            bright.pixels[index] = [0.0, 0.0, 0.0, 1.0];
            continue;
        }
        let l = luma(&p);
        let highlight = ((l - 0.5) * 2.0).clamp(0.0, 1.0);
        bright.pixels[index] = [
            p[0] * highlight * p[3],
            p[1] * highlight * p[3],
            p[2] * highlight * p[3],
            1.0,
        ];
    }
    let blurred = gaussian_blur(&bright, radius, 2);
    let mut out = src.clone();
    for index in 0..src.pixels.len() {
        let original = src.pixels[index];
        if original[3] <= 0.0 {
            continue;
        }
        for c in 0..3 {
            let glow = (blurred.pixels[index][c] * intensity).clamp(0.0, 1.0);
            let result = original[c] + glow * (1.0 - original[c]);
            out.pixels[index][c] = result.clamp(0.0, 1.0);
        }
    }
    out
}
