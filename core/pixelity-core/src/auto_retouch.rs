//! Actions automatiques de retouche M8 (algorithmes classiques déterministes).
//!
//! Ce module regroupe des briques pures, sans modèle ni dépendance externe,
//! qui calculent des suggestions ou produisent des grilles dérivées à partir
//! d'une [`TileGrid`] RGBA8 sRGB **droite** :
//!
//! - [`analyze_auto_enhance`] propose une correction tonale bornée à partir de
//!   l'histogramme de luminance robuste (percentiles et moyenne) ;
//! - [`detect_straighten_angle`] estime l'inclinaison dominante des contours
//!   par gradients de Sobel et histogramme vectoriel d'orientations ;
//! - [`auto_crop_bounds`] renvoie la boîte englobante des pixels visibles ;
//! - [`background_mask`] détoure le fond par remplissage depuis les bords et
//!   produit un masque éditable ;
//! - [`denoise_grid`], [`deband_grid`] et les fonctions `upscale_*` fournissent
//!   des traitements spatiaux classiques reproductibles.
//!
//! # Conventions
//!
//! - Toutes les fonctions sont déterministes : aucune horloge, aucun aléatoire
//!   global ; le parallélisme par lignes produit exactement la même sortie
//!   qu'une exécution séquentielle. Une même entrée donne exactement la même
//!   sortie.
//! - Les dimensions `width × height` décrivent la zone utile demandée. La
//!   lecture hors de la grille source ou hors de cette zone vaut transparent.
//! - Les pixels d'alpha nul sont ignorés par les analyses et restent
//!   transparents dans les grilles produites. Les pixels partiellement
//!   transparents sont traités comme visibles, avec leur alpha conservé par
//!   les filtres spatiaux.
//! - Les dimensions nulles, les contrôles non finis et les débordements de
//!   taille sont traités sans panique : les fonctions renvoient une valeur
//!   neutre, une copie inchangée ou une grille vide documentée.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};
use std::sync::Arc;

use crate::color::{srgb_u8_to_linear, LinRgba, Rgba8};
use crate::geom::Rect;
use crate::tile::{Tile, TileGrid, TileId, TILE_SIZE};

/// Poids rouge de la luminance Rec. 709.
const LUMA_R: f32 = 0.2126;
/// Poids vert de la luminance Rec. 709.
const LUMA_G: f32 = 0.7152;
/// Poids bleu de la luminance Rec. 709.
const LUMA_B: f32 = 0.0722;

/// Tolérance numérique pour les comparaisons flottantes.
const EPSILON: f32 = 1e-6;

/// Tolérance de fond par défaut lorsqu'une valeur non finie est fournie.
const DEFAULT_BACKGROUND_TOLERANCE: f32 = 0.1;

/// Nombre maximal de pixels autorisé pour une super-résolution (100 MP).
pub const MAX_SUPER_RESOLUTION_PIXELS: u64 = 100_000_000;

/// Résolution d'analyse maximale pour le détourage et le redressement.
const ANALYSIS_MAX_SIDE: u32 = 1024;

/// Résolution maximale des statistiques d'amélioration automatique.
const ENHANCE_MAX_SIDE: u32 = 512;

/// Seuil de confiance minimal du détecteur d'horizon.
const STRAIGHTEN_CONFIDENCE: f64 = 0.35;

/// Nombre maximal de pixels d'une grille sans débordement ni index hors
/// bornes par les API de pixels exprimées en `i32`.
fn pixel_count(width: u32, height: u32) -> Option<usize> {
    if width > i32::MAX as u32 || height > i32::MAX as u32 {
        return None;
    }
    (width as usize).checked_mul(height as usize)
}

/// Répartit des lignes contiguës sur le pool de threads standard.
///
/// Chaque ligne est traitée indépendamment et écrit uniquement sa tranche :
/// le résultat est déterministe, identique à une exécution séquentielle.
fn parallel_rows_mut<T: Send>(
    buffer: &mut [T],
    row_width: usize,
    min_rows_per_thread: usize,
    f: impl Fn(usize, &mut [T]) + Sync,
) {
    if row_width == 0 || buffer.len() < row_width {
        return;
    }
    let rows = buffer.len() / row_width;
    let available = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1);
    let workers = available.min((rows / min_rows_per_thread.max(1)).max(1));
    if workers <= 1 {
        for (index, row) in buffer.chunks_mut(row_width).enumerate() {
            f(index, row);
        }
        return;
    }
    let chunk_rows = rows.div_ceil(workers);
    let chunk_len = chunk_rows * row_width;
    let work: Vec<(usize, &mut [T])> = buffer
        .chunks_mut(chunk_len)
        .enumerate()
        .map(|(chunk_index, chunk)| (chunk_index * chunk_rows, chunk))
        .collect();
    let f_ref = &f;
    std::thread::scope(|scope| {
        for (start_row, chunk) in work {
            scope.spawn(move || {
                for (offset, row) in chunk.chunks_mut(row_width).enumerate() {
                    f_ref(start_row + offset, row);
                }
            });
        }
    });
}

/// Lit la zone demandée dans un tampon dense ligne par ligne.
///
/// Une zone de taille nulle ou démesurée renvoie un tampon vide.
fn dense_pixels(grid: &TileGrid, width: u32, height: u32) -> Vec<Rgba8> {
    let Some(count) = pixel_count(width, height) else {
        return Vec::new();
    };
    let mut pixels = vec![Rgba8::TRANSPARENT; count];
    if width == 0 || height == 0 {
        return pixels;
    }
    let zone_width = width as usize;
    let zone_height = height as usize;
    let tile_side = TILE_SIZE as usize;
    for (id, tile) in grid.iter_tiles() {
        let base_x = id.x as usize * tile_side;
        let base_y = id.y as usize * tile_side;
        if base_x >= zone_width || base_y >= zone_height {
            continue;
        }
        let copy_width = (zone_width - base_x).min(tile_side);
        let copy_height = (zone_height - base_y).min(tile_side);
        let bytes = tile.as_bytes();
        for local_y in 0..copy_height {
            let source = &bytes[local_y * tile_side * 4..][..copy_width * 4];
            let destination = &mut pixels[(base_y + local_y) * zone_width + base_x..][..copy_width];
            for (pixel, chunk) in destination.iter_mut().zip(source.chunks_exact(4)) {
                *pixel = Rgba8::new(chunk[0], chunk[1], chunk[2], chunk[3]);
            }
        }
    }
    pixels
}

/// Construit une grille à partir d'un tampon dense `width × height`.
///
/// Si le tampon ne couvre pas la zone demandée, la grille renvoyée est vide
/// (toutes tuiles transparentes) pour éviter toute lecture hors bornes.
fn grid_from_dense(width: u32, height: u32, pixels: &[Rgba8]) -> TileGrid {
    if width == 0 || height == 0 {
        return TileGrid::new(width, height);
    }
    let Some(count) = pixel_count(width, height) else {
        return TileGrid::new(width, height);
    };
    if pixels.len() < count {
        return TileGrid::new(width, height);
    }
    let stride = width as usize;
    let mut grid = TileGrid::new(width, height);
    for tile_y in 0..grid.tile_rows() {
        for tile_x in 0..grid.tile_columns() {
            let base_x = tile_x * TILE_SIZE;
            let base_y = tile_y * TILE_SIZE;
            let copy_width = (width - base_x).min(TILE_SIZE) as usize;
            let copy_height = (height - base_y).min(TILE_SIZE) as usize;
            let mut tile = Tile::transparent();
            let mut any = false;
            let bytes = tile.as_bytes_mut();
            for local_y in 0..copy_height {
                let source =
                    &pixels[(base_y as usize + local_y) * stride + base_x as usize..][..copy_width];
                let destination = &mut bytes[local_y * TILE_SIZE as usize * 4..][..copy_width * 4];
                for (pixel, out) in source.iter().zip(destination.chunks_exact_mut(4)) {
                    out[0] = pixel.r;
                    out[1] = pixel.g;
                    out[2] = pixel.b;
                    out[3] = pixel.a;
                    if pixel.a != 0 {
                        any = true;
                    }
                }
            }
            if any {
                grid.set_tile(TileId::new(tile_x, tile_y), Arc::new(tile));
            }
        }
    }
    grid
}

/// Lissage de Hermite borné.
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() <= f32::EPSILON {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Luminance linéaire Rec. 709 d'une couleur linéaire droite.
fn linear_luminance(r: f32, g: f32, b: f32) -> f32 {
    LUMA_R * r + LUMA_G * g + LUMA_B * b
}

/// Conversion linéaire sRGB → OKLab (formules publiques Oklab).
fn linear_to_oklab(r: f32, g: f32, b: f32) -> [f32; 3] {
    let l = 0.412_221_47 * r + 0.536_332_54 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_84 * g + 0.629_978_7 * b;
    let l_ = l.cbrt();
    let m_ = m.cbrt();
    let s_ = s.cbrt();
    [
        0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_,
        1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_,
        0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
    ]
}

/// OKLab d'un pixel sRGB droit (alpha non prémultiplié).
fn pixel_oklab(pixel: Rgba8) -> [f32; 3] {
    let r = srgb_u8_to_linear(pixel.r);
    let g = srgb_u8_to_linear(pixel.g);
    let b = srgb_u8_to_linear(pixel.b);
    linear_to_oklab(r, g, b)
}

/// Distance euclidienne dans l'espace OKLab.
fn oklab_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    (dl * dl + da * da + db * db).sqrt()
}

/// Pixel de masque au format des sélections (transparent si couverture nulle).
fn coverage_pixel(value: u8) -> Rgba8 {
    if value == 0 {
        Rgba8::TRANSPARENT
    } else {
        Rgba8::new(value, value, value, 255)
    }
}

/// Luminance Rec. 709 normalisée dans `[0, 1]` d'un pixel sRGB droit.
fn pixel_luminance(pixel: Rgba8) -> f32 {
    (LUMA_R * pixel.r as f32 + LUMA_G * pixel.g as f32 + LUMA_B * pixel.b as f32) / 255.0
}

/// Applique une zone morte centrée sur zéro et neutralise les non-finis.
fn deadband(value: f32, threshold: f32) -> f32 {
    if !value.is_finite() || value.abs() < threshold {
        0.0
    } else {
        value
    }
}

/// Options de l'amélioration automatique (AIM-03).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoEnhanceOptions {
    /// Amplitude globale des corrections, bornée à `[0, 1]`.
    pub strength: f32,
    /// Limite l'écrêtage des hautes lumières et des ombres.
    pub preserve_tone: bool,
}

impl Default for AutoEnhanceOptions {
    fn default() -> Self {
        Self {
            strength: 0.7,
            preserve_tone: true,
        }
    }
}

impl AutoEnhanceOptions {
    /// Ramène les valeurs hors plage ou non finies aux défauts documentés.
    pub fn sanitized(self) -> Self {
        Self {
            strength: if self.strength.is_finite() {
                self.strength.clamp(0.0, 1.0)
            } else {
                0.7
            },
            preserve_tone: self.preserve_tone,
        }
    }
}

/// Suggestion d'amélioration automatique calculée sur une image.
///
/// Tous les champs sont finis et bornés ; une image vide ou entièrement
/// transparente renvoie [`AutoEnhancement::neutral`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoEnhancement {
    /// Exposition recommandée en diaphragmes (EV), bornée à `[-2.0, 2.0]`.
    pub exposure: f32,
    /// Contraste recommandé, borné à `[0.0, 1.0]`.
    pub contrast: f32,
    /// Saturation recommandée, bornée à `[-0.2, 0.3]`.
    pub saturation: f32,
    /// Vibrance recommandée, bornée à `[0.0, 0.3]`.
    pub vibrance: f32,
    /// Température de balance des blancs M5 recommandée (plage 2000..11000 K).
    pub temperature: f32,
    /// Teinte de balance des blancs M5 recommandée (plage -30..30).
    pub tint: f32,
    /// Point noir d'entrée recommandé (niveau normalisé), borné à
    /// `[0.0, 0.25]`.
    pub black_point: f32,
    /// Point blanc d'entrée recommandé (niveau normalisé), borné à
    /// `[0.75, 1.0]`.
    pub white_point: f32,
    /// Luminance moyenne linéaire observée dans `[0.0, 1.0]` (0 si aucune
    /// donnée).
    pub mean_luminance: f32,
    /// Nombre de pixels visibles (alpha >= 0,5) analysés.
    pub sample_count: u64,
}

impl AutoEnhancement {
    /// Suggestion neutre (aucune correction) et compteur nul.
    pub const fn neutral() -> Self {
        Self {
            exposure: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            vibrance: 0.0,
            temperature: 6500.0,
            tint: 0.0,
            black_point: 0.0,
            white_point: 1.0,
            mean_luminance: 0.0,
            sample_count: 0,
        }
    }

    /// Vrai si tous les réglages recommandés sont dans leur zone neutre.
    pub fn is_neutral(&self) -> bool {
        self.exposure == 0.0
            && self.contrast == 0.0
            && self.saturation == 0.0
            && self.vibrance == 0.0
            && self.temperature == 6500.0
            && self.tint == 0.0
            && self.black_point == 0.0
            && self.white_point == 1.0
    }
}

impl Default for AutoEnhancement {
    fn default() -> Self {
        Self::neutral()
    }
}

/// Gains de balance des blancs du réglage M5 `whiteBalance`.
fn m5_white_balance_gains(temperature: f32, tint: f32) -> [f32; 3] {
    let warm = ((temperature - 6500.0) / 4500.0).clamp(-1.0, 1.0);
    let tint_norm = (tint / 100.0).clamp(-1.0, 1.0);
    [
        1.0 + 0.25 * warm + 0.05 * tint_norm,
        1.0 - 0.10 * tint_norm,
        1.0 - 0.25 * warm + 0.05 * tint_norm,
    ]
}

/// Normalise des gains pour préserver la luminance Rec. 709.
fn normalize_gains(gains: [f32; 3]) -> [f32; 3] {
    let luma = linear_luminance(gains[0], gains[1], gains[2]);
    if !luma.is_finite() || luma.abs() <= EPSILON {
        return [1.0, 1.0, 1.0];
    }
    [
        (gains[0] / luma).clamp(0.5, 2.0),
        (gains[1] / luma).clamp(0.5, 2.0),
        (gains[2] / luma).clamp(0.5, 2.0),
    ]
}

/// Recherche déterministe grossière du couple (température, teinte) M5 qui
/// approche au mieux les gains cibles.
fn approximate_white_balance(target: [f32; 3]) -> (f32, f32) {
    let mut best_temperature = 6500.0f32;
    let mut best_tint = 0.0f32;
    let mut best_error = f32::INFINITY;
    let mut temperature = 2000.0f32;
    while temperature <= 11000.0 + 1e-3 {
        let mut tint = -30.0f32;
        while tint <= 30.0 + 1e-3 {
            let gains = normalize_gains(m5_white_balance_gains(temperature, tint));
            let error = (gains[0] - target[0]).powi(2)
                + (gains[1] - target[1]).powi(2)
                + (gains[2] - target[2]).powi(2);
            if error < best_error - 1e-12 {
                best_error = error;
                best_temperature = temperature;
                best_tint = tint;
            }
            tint += 5.0;
        }
        temperature += 100.0;
    }
    (best_temperature, best_tint.round())
}

/// Quantile d'un échantillon déjà trié.
fn percentile_sorted(sorted: &[f32], fraction: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let index = (fraction * (sorted.len() - 1) as f32).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

/// Analyse l'image et propose une amélioration automatique bornée.
///
/// L'analyse est déterministe et sous-échantillonnée jusqu'à 512 px de côté.
/// Les pixels d'alpha inférieur à 0,5 sont ignorés. Travail en linéaire :
/// percentiles de luminance (0,5 %, 1 %, 50 %, 99 %, 99,5 %), balance des
/// blancs gray-world robuste (1 % extrêmes exclus) convertie en
/// température/teinte M5, exposition visant une médiane de 0,18, niveaux
/// doux et légère vibrance sur les images peu chromatiques.
pub fn analyze_auto_enhance(grid: &TileGrid, width: u32, height: u32) -> AutoEnhancement {
    analyze_auto_enhance_with(grid, width, height, AutoEnhanceOptions::default())
}

/// Variante paramétrée de l'amélioration automatique.
pub fn analyze_auto_enhance_with(
    grid: &TileGrid,
    width: u32,
    height: u32,
    options: AutoEnhanceOptions,
) -> AutoEnhancement {
    let options = options.sanitized();
    if width == 0 || height == 0 || pixel_count(width, height).is_none() {
        return AutoEnhancement::neutral();
    }
    let step = width.max(height).div_ceil(ENHANCE_MAX_SIDE).max(1);
    let mut samples: Vec<(f32, f32, f32, f32, f32)> = Vec::new();
    let mut y = 0u32;
    while y < height {
        let mut x = 0u32;
        while x < width {
            let pixel = grid.get(x as i32, y as i32);
            if pixel.a as f32 / 255.0 >= 0.5 {
                let linear = pixel.to_linear_premultiplied();
                let inverse = 1.0 / linear.a;
                let r = (linear.r * inverse).clamp(0.0, 1.0);
                let g = (linear.g * inverse).clamp(0.0, 1.0);
                let b = (linear.b * inverse).clamp(0.0, 1.0);
                let luma = linear_luminance(r, g, b).clamp(0.0, 1.0);
                let lab = linear_to_oklab(r, g, b);
                let chroma = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
                samples.push((luma, r, g, b, chroma));
            }
            x += step;
        }
        y += step;
    }
    if samples.is_empty() {
        return AutoEnhancement::neutral();
    }

    let mut lumas: Vec<f32> = samples.iter().map(|sample| sample.0).collect();
    lumas.sort_by(|a, b| a.total_cmp(b));
    let p005 = percentile_sorted(&lumas, 0.005);
    let p01 = percentile_sorted(&lumas, 0.01);
    let p25 = percentile_sorted(&lumas, 0.25);
    let p50 = percentile_sorted(&lumas, 0.50);
    let p75 = percentile_sorted(&lumas, 0.75);
    let p99 = percentile_sorted(&lumas, 0.99);
    let p995 = percentile_sorted(&lumas, 0.995);

    let mut mean_rgb = [0f64; 3];
    let mut robust_count = 0u64;
    for &(luma, r, g, b, _) in &samples {
        if luma >= p01 - 1e-6 && luma <= p99 + 1e-6 {
            mean_rgb[0] += r as f64;
            mean_rgb[1] += g as f64;
            mean_rgb[2] += b as f64;
            robust_count += 1;
        }
    }
    if robust_count == 0 {
        for &(_, r, g, b, _) in &samples {
            mean_rgb[0] += r as f64;
            mean_rgb[1] += g as f64;
            mean_rgb[2] += b as f64;
        }
        robust_count = samples.len() as u64;
    }
    let count = robust_count as f64;
    let mu = [
        (mean_rgb[0] / count).max(1e-5) as f32,
        (mean_rgb[1] / count).max(1e-5) as f32,
        (mean_rgb[2] / count).max(1e-5) as f32,
    ];
    let mean_luma = linear_luminance(mu[0], mu[1], mu[2]).clamp(0.0, 1.0);
    let raw_gains = [mean_luma / mu[0], mean_luma / mu[1], mean_luma / mu[2]];
    let normalized = normalize_gains(raw_gains);
    let mix = options.strength * 0.5;
    let mixed = [
        1.0 + (normalized[0] - 1.0) * mix,
        1.0 + (normalized[1] - 1.0) * mix,
        1.0 + (normalized[2] - 1.0) * mix,
    ];
    let target_gains = normalize_gains(mixed);
    let (temperature, tint) = if (target_gains[0] - 1.0).abs() < 1e-4
        && (target_gains[1] - 1.0).abs() < 1e-4
        && (target_gains[2] - 1.0).abs() < 1e-4
    {
        (6500.0, 0.0)
    } else {
        approximate_white_balance(target_gains)
    };

    let raw_ev = if p50 <= 1e-6 {
        2.0
    } else {
        (0.18f32 / p50).log2().clamp(-2.0, 2.0)
    };
    let mut exposure = raw_ev * options.strength;
    if options.preserve_tone {
        if exposure > 0.0 {
            let highlight_limit = if p99 >= 1.0 {
                0.0
            } else {
                (1.0 / p99.max(1e-5)).log2().max(0.0)
            };
            exposure = exposure.min(highlight_limit);
        } else if exposure < 0.0 {
            let shadow_limit = if p01 > 1e-4 {
                (0.005 / p01).log2().min(0.0)
            } else {
                0.0
            };
            exposure = exposure.max(shadow_limit);
        }
    }
    let exposure = deadband(exposure.clamp(-2.0, 2.0), 0.05);

    let dynamic_range = (p995 - p005).max(0.0);
    let (black_point, white_point) = if dynamic_range < 0.05 || options.strength <= 0.0 {
        (0.0, 1.0)
    } else {
        let black = deadband((p005 * options.strength).clamp(0.0, 0.25), 0.015);
        let white_raw = 1.0 - (1.0 - p995) * options.strength;
        let white = if white_raw >= 0.985 {
            1.0
        } else {
            white_raw.clamp(0.75, 1.0)
        };
        (black, white)
    };

    let interquartile = (p75 - p25).max(0.0);
    let contrast_raw = if interquartile >= 0.15 {
        0.0
    } else {
        ((0.15 - interquartile) / 0.15) * 0.5 * options.strength
    };
    let contrast = deadband(contrast_raw.clamp(0.0, 1.0), 0.02);

    let mean_chroma =
        (samples.iter().map(|sample| sample.4).sum::<f32>() / samples.len() as f32).clamp(0.0, 1.0);
    let (vibrance, saturation) = if mean_chroma > 0.004 && mean_chroma < 0.08 {
        (
            (0.25 * options.strength).clamp(0.0, 0.3),
            (0.10 * options.strength).clamp(-0.2, 0.3),
        )
    } else {
        (0.0, 0.0)
    };

    let mean_sample_luma =
        (samples.iter().map(|sample| sample.0).sum::<f32>() / samples.len() as f32).clamp(0.0, 1.0);
    AutoEnhancement {
        exposure,
        contrast,
        saturation,
        vibrance,
        temperature,
        tint,
        black_point,
        white_point,
        mean_luminance: mean_sample_luma,
        sample_count: samples.len() as u64,
    }
}

/// Réduit une image en luminance sRGB encodée et alpha moyens par blocs
/// déterministes pour l'analyse (côté maximal `max_side`).
fn analysis_luma_alpha(
    pixels: &[Rgba8],
    width: u32,
    height: u32,
    max_side: u32,
) -> (Vec<f32>, Vec<f32>, u32, u32) {
    let w = width as usize;
    let block = width.max(height).div_ceil(max_side).max(1);
    let out_w = width.div_ceil(block);
    let out_h = height.div_ceil(block);
    let mut luma = vec![0f32; (out_w * out_h) as usize];
    let mut alpha = vec![0f32; (out_w * out_h) as usize];
    for oy in 0..out_h {
        for ox in 0..out_w {
            let x0 = ox * block;
            let y0 = oy * block;
            let x1 = (x0 + block).min(width);
            let y1 = (y0 + block).min(height);
            let mut sum_luma = 0f32;
            let mut sum_alpha = 0f32;
            let mut count = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let pixel = pixels[y as usize * w + x as usize];
                    let a = pixel.a as f32 / 255.0;
                    sum_luma += pixel_luminance(pixel) * a;
                    sum_alpha += a;
                    count += 1;
                }
            }
            let index = (oy * out_w + ox) as usize;
            if sum_alpha > EPSILON {
                luma[index] = sum_luma / sum_alpha;
                alpha[index] = sum_alpha / count.max(1) as f32;
            }
        }
    }
    (luma, alpha, out_w, out_h)
}

/// Flou boîte séparable sur une carte scalaire (bords répliqués).
fn blur_scalar(values: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || width == 0 || height == 0 {
        return values.to_vec();
    }
    let r = radius as i32;
    let mut horizontal = vec![0f32; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0f32;
            for offset in -r..=r {
                let nx = (x as i32 + offset).clamp(0, width as i32 - 1) as usize;
                sum += values[y * width + nx];
            }
            horizontal[y * width + x] = sum / (2 * r + 1) as f32;
        }
    }
    let mut out = vec![0f32; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0f32;
            for offset in -r..=r {
                let ny = (y as i32 + offset).clamp(0, height as i32 - 1) as usize;
                sum += horizontal[ny * width + x];
            }
            out[y * width + x] = sum / (2 * r + 1) as f32;
        }
    }
    out
}

/// Somme des quatre plus grands pics non nuls d'un accumulateur Hough.
fn top_four_sum(accumulator: &[f32]) -> f32 {
    let mut top = [0f32; 4];
    for &value in accumulator {
        if value <= 0.0 {
            continue;
        }
        for slot in 0..4 {
            if value > top[slot] {
                top[slot..].rotate_right(1);
                top[slot] = value;
                break;
            }
        }
    }
    top.iter().sum()
}

/// Détecte l'angle d'horizon par Sobel puis transformée de Hough
/// déterministe et renvoie `(angle_degrés, confiance_normalisée)`.
///
/// L'image est réduite à 512 px de côté au plus, les gradients forts sont
/// filtrés par percentile 75 et proximité de l'horizontale, puis chaque
/// candidat de `[-15°, +15°]` par pas de 0,25° projette les points sur sa
/// normale (accumulation 1 px, somme des 4 meilleurs pics). Une confiance
/// inférieure à 0,35 ou une image plus petite que 32 px renvoie un angle nul.
pub fn detect_straighten_angle_with_confidence(
    grid: &TileGrid,
    width: u32,
    height: u32,
) -> (f32, f32) {
    if width < 32 || height < 32 || pixel_count(width, height).is_none() {
        return (0.0, 0.0);
    }
    let pixels = dense_pixels(grid, width, height);
    if pixels.is_empty() {
        return (0.0, 0.0);
    }
    let (raw_luma, alpha, aw, ah) = analysis_luma_alpha(&pixels, width, height, ENHANCE_MAX_SIDE);
    let luma = blur_scalar(&raw_luma, aw as usize, ah as usize, 1);
    let w = aw as usize;
    let h = ah as usize;

    struct EdgePoint {
        x: f32,
        y: f32,
        gx: f32,
        gy: f32,
        magnitude: f32,
    }
    let mut points: Vec<EdgePoint> = Vec::new();
    let mut magnitudes: Vec<f32> = Vec::new();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let mut opaque = true;
            for oy in 0..3 {
                for ox in 0..3 {
                    if alpha[(y + oy - 1) * w + (x + ox - 1)] < 0.5 {
                        opaque = false;
                    }
                }
            }
            if !opaque {
                continue;
            }
            let at = |dx: isize, dy: isize| -> f32 {
                luma[(y as isize + dy) as usize * w + (x as isize + dx) as usize]
            };
            let top_left = at(-1, -1);
            let top = at(0, -1);
            let top_right = at(1, -1);
            let left = at(-1, 0);
            let right = at(1, 0);
            let bottom_left = at(-1, 1);
            let bottom = at(0, 1);
            let bottom_right = at(1, 1);
            let gx = -top_left - 2.0 * left - bottom_left + top_right + 2.0 * right + bottom_right;
            let gy = -top_left - 2.0 * top - top_right + bottom_left + 2.0 * bottom + bottom_right;
            let magnitude = (gx * gx + gy * gy).sqrt();
            if magnitude > 0.0 && magnitude.is_finite() {
                magnitudes.push(magnitude);
                points.push(EdgePoint {
                    x: x as f32,
                    y: y as f32,
                    gx,
                    gy,
                    magnitude,
                });
            }
        }
    }
    if points.is_empty() {
        return (0.0, 0.0);
    }
    magnitudes.sort_by(|a, b| a.total_cmp(b));
    let threshold = percentile_sorted(&magnitudes, 0.75);
    let tan_limit = 25.0f32.to_radians().tan() + 1e-4;
    let filtered: Vec<EdgePoint> = points
        .into_iter()
        .filter(|point| {
            point.magnitude >= threshold && point.gx.abs() <= point.gy.abs() * tan_limit
        })
        .collect();
    if filtered.is_empty() {
        return (0.0, 0.0);
    }
    let total_magnitude: f64 = filtered.iter().map(|point| point.magnitude as f64).sum();
    if total_magnitude <= f64::EPSILON {
        return (0.0, 0.0);
    }

    let max_dim = aw.max(ah) as usize + 3;
    let accumulator_len = max_dim * 2 + 1;
    let mut best_angle = 0.0f32;
    let mut best_score = -1.0f64;
    for step_index in 0..=120i32 {
        let angle_degrees = -15.0 + step_index as f32 * 0.25;
        let radians = angle_degrees.to_radians();
        let sin = radians.sin();
        let cos = radians.cos();
        let mut accumulator = vec![0f32; accumulator_len];
        for point in &filtered {
            let offset = -point.x * sin + point.y * cos;
            let bin = offset.round() as i32 + max_dim as i32;
            if bin >= 0 && (bin as usize) < accumulator_len {
                accumulator[bin as usize] += point.magnitude;
            }
        }
        let score = top_four_sum(&accumulator) as f64;
        let better = if best_score < 0.0 || (score - best_score).abs() > 1e-6 {
            score > best_score
        } else {
            // Égalité à 1e-6 : plus petit |θ| puis angle croissant.
            let abs_new = angle_degrees.abs();
            let abs_best = best_angle.abs();
            abs_new < abs_best || (abs_new == abs_best && angle_degrees < best_angle)
        };
        if better {
            best_score = score;
            best_angle = angle_degrees;
        }
    }
    let confidence = (best_score / total_magnitude).clamp(0.0, 1.0) as f32;
    if confidence < STRAIGHTEN_CONFIDENCE as f32 || best_score <= 0.0 {
        return (0.0, confidence);
    }
    let angle = if best_angle.is_finite() {
        best_angle.clamp(-45.0, 45.0)
    } else {
        0.0
    };
    let angle = if angle.abs() < 0.05 { 0.0 } else { angle };
    (angle, confidence)
}

/// Estime l'angle de redressement automatique en degrés.
///
/// La méthode classique combine gradients de Sobel, seuil par percentile,
/// transformée de Hough déterministe sur `[-15°, +15°]` par pas de 0,25° et
/// seuil de confiance 0,35. La convention de signe suit celle de
/// [`crate::crop::CropSpec`] : un angle positif correspond à un horizon qui
/// descend vers la droite. Le résultat est borné à `[-45, 45]` degrés ; une
/// image de moins de 32 px, uniforme, vide ou sans contour significatif
/// renvoie `0.0`.
pub fn detect_straighten_angle(grid: &TileGrid, width: u32, height: u32) -> f32 {
    detect_straighten_angle_with_confidence(grid, width, height).0
}

/// Proportions de recadrage du catalogue (`crop.ratio`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CropRatio {
    /// Aucune contrainte (plus grande surface).
    #[default]
    Free,
    /// Proportions de l'image source.
    Original,
    /// Carré 1:1.
    Square,
    /// 4:3.
    FourThree,
    /// 3:2.
    ThreeTwo,
    /// 16:9.
    SixteenNine,
    /// 9:16.
    NineSixteen,
}

impl CropRatio {
    /// Convertit un libellé du catalogue (ou une notation `a:b`).
    pub fn parse(label: &str) -> Self {
        match label.trim().to_ascii_lowercase().as_str() {
            "original" => Self::Original,
            "1:1" | "carre" | "carré" | "square" => Self::Square,
            "4:3" => Self::FourThree,
            "3:2" => Self::ThreeTwo,
            "16:9" => Self::SixteenNine,
            "9:16" => Self::NineSixteen,
            _ => Self::Free,
        }
    }

    /// Libellé du catalogue correspondant.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Free => "Libre",
            Self::Original => "Original",
            Self::Square => "1:1",
            Self::FourThree => "4:3",
            Self::ThreeTwo => "3:2",
            Self::SixteenNine => "16:9",
            Self::NineSixteen => "9:16",
        }
    }

    /// Rapport largeur/hauteur, si contraint.
    fn aspect(self, source_width: u32, source_height: u32) -> Option<f64> {
        match self {
            Self::Free => None,
            Self::Original => {
                if source_width == 0 || source_height == 0 {
                    None
                } else {
                    Some(source_width as f64 / source_height as f64)
                }
            }
            Self::Square => Some(1.0),
            Self::FourThree => Some(4.0 / 3.0),
            Self::ThreeTwo => Some(1.5),
            Self::SixteenNine => Some(16.0 / 9.0),
            Self::NineSixteen => Some(9.0 / 16.0),
        }
    }
}

/// Options de recadrage/redressement automatique (AIM-05).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoCropOptions {
    /// Angle de redressement en degrés, borné à `[-45, 45]`.
    pub angle_degrees: f32,
    /// Rogner les bords uniformes et appliquer le rectangle inscrit.
    pub auto_crop: bool,
    /// Proportions imposées du rectangle.
    pub ratio: CropRatio,
}

impl Default for AutoCropOptions {
    fn default() -> Self {
        Self {
            angle_degrees: 0.0,
            auto_crop: true,
            ratio: CropRatio::Free,
        }
    }
}

impl AutoCropOptions {
    /// Ramène l'angle non fini ou hors borne dans la plage du catalogue.
    pub fn sanitized(self) -> Self {
        Self {
            angle_degrees: if self.angle_degrees.is_finite() {
                self.angle_degrees.clamp(-45.0, 45.0)
            } else {
                0.0
            },
            auto_crop: self.auto_crop,
            ratio: self.ratio,
        }
    }
}

/// Proposition de recadrage/redressement non destructif.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoCropPlan {
    /// Angle retenu (degrés, sens horaire écran).
    pub angle_degrees: f32,
    /// Zone utile après rognage des bords uniformes.
    pub bounds: Rect,
    /// Rectangle de sortie final dans le document source.
    pub rect: Rect,
    /// Proportions demandées.
    pub ratio: CropRatio,
}

/// Statistiques d'une ligne ou colonne : luminance/alpha moyens et écarts-types.
struct LineStats {
    mean_rgba: [f32; 4],
    std_luma: f32,
    std_alpha: f32,
}

fn line_stats(
    pixels: &[Rgba8],
    width: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    horizontal: bool,
) -> LineStats {
    let mut count = 0u32;
    let mut mean_rgba = [0f32; 4];
    let mut luma_sum = 0f32;
    let mut alpha_sum = 0f32;
    let mut luma_sq_sum = 0f32;
    let mut alpha_sq_sum = 0f32;
    let mut visit = |x: u32, y: u32| {
        let pixel = pixels[y as usize * width as usize + x as usize];
        let luma = pixel_luminance(pixel);
        let alpha = pixel.a as f32 / 255.0;
        mean_rgba[0] += pixel.r as f32 / 255.0;
        mean_rgba[1] += pixel.g as f32 / 255.0;
        mean_rgba[2] += pixel.b as f32 / 255.0;
        mean_rgba[3] += alpha;
        luma_sum += luma;
        alpha_sum += alpha;
        luma_sq_sum += luma * luma;
        alpha_sq_sum += alpha * alpha;
        count += 1;
    };
    if horizontal {
        for x in x0..x1 {
            visit(x, y0);
        }
    } else {
        for y in y0..y1 {
            visit(x0, y);
        }
    }
    let n = count.max(1) as f32;
    for value in &mut mean_rgba {
        *value /= n;
    }
    let mean_luma = luma_sum / n;
    let mean_alpha = alpha_sum / n;
    let var_luma = (luma_sq_sum / n - mean_luma * mean_luma).max(0.0);
    let var_alpha = (alpha_sq_sum / n - mean_alpha * mean_alpha).max(0.0);
    LineStats {
        mean_rgba,
        std_luma: var_luma.sqrt(),
        std_alpha: var_alpha.sqrt(),
    }
}

/// Rogne les lignes/colonnes uniformes depuis les quatre bords.
///
/// Conserve au moins 10 % de chaque dimension et renvoie l'image entière si
/// celle-ci est globalement uniforme.
fn trim_uniform_borders(pixels: &[Rgba8], width: u32, height: u32) -> Rect {
    if width == 0 || height == 0 {
        return Rect::from_size(width, height);
    }
    let w = width as usize;
    let mut min_luma = f32::INFINITY;
    let mut max_luma = f32::NEG_INFINITY;
    let mut min_alpha = f32::INFINITY;
    let mut max_alpha = f32::NEG_INFINITY;
    for &pixel in pixels.iter().take(w * height as usize) {
        let luma = pixel_luminance(pixel);
        let alpha = pixel.a as f32 / 255.0;
        min_luma = min_luma.min(luma);
        max_luma = max_luma.max(luma);
        min_alpha = min_alpha.min(alpha);
        max_alpha = max_alpha.max(alpha);
    }
    let luma_range = (max_luma - min_luma).max(0.0);
    let alpha_range = (max_alpha - min_alpha).max(0.0);
    if luma_range <= 1e-6 && alpha_range <= 1e-6 {
        return Rect::from_size(width, height);
    }
    let luma_threshold = luma_range * 0.015;
    let alpha_threshold = alpha_range * 0.015;
    let close_to = |a: &[f32; 4], b: &[f32; 4]| -> bool {
        a.iter()
            .zip(b.iter())
            .map(|(x, y)| (x - y).abs())
            .fold(0f32, f32::max)
            <= 0.03
    };
    let top_ref = line_stats(pixels, width, 0, 0, width, 0, true).mean_rgba;
    let bottom_ref = line_stats(pixels, width, 0, height - 1, width, 0, true).mean_rgba;
    let left_ref = line_stats(pixels, width, 0, 0, 0, height, false).mean_rgba;
    let right_ref = line_stats(pixels, width, width - 1, 0, width - 1, height, false).mean_rgba;

    let mut x0 = 0u32;
    let mut y0 = 0u32;
    let mut x1 = width;
    let mut y1 = height;
    let min_width = ((width as f32 * 0.1).ceil() as u32).max(1);
    let min_height = ((height as f32 * 0.1).ceil() as u32).max(1);

    while y1 - y0 > min_height {
        let stats = line_stats(pixels, width, x0, y0, x1, y0, true);
        if stats.std_luma <= luma_threshold
            && stats.std_alpha <= alpha_threshold
            && close_to(&stats.mean_rgba, &top_ref)
        {
            y0 += 1;
        } else {
            break;
        }
    }
    while y1 - y0 > min_height {
        let stats = line_stats(pixels, width, x0, y1 - 1, x1, y1 - 1, true);
        if stats.std_luma <= luma_threshold
            && stats.std_alpha <= alpha_threshold
            && close_to(&stats.mean_rgba, &bottom_ref)
        {
            y1 -= 1;
        } else {
            break;
        }
    }
    while x1 - x0 > min_width {
        let stats = line_stats(pixels, width, x0, y0, x0, y1, false);
        if stats.std_luma <= luma_threshold
            && stats.std_alpha <= alpha_threshold
            && close_to(&stats.mean_rgba, &left_ref)
        {
            x0 += 1;
        } else {
            break;
        }
    }
    while x1 - x0 > min_width {
        let stats = line_stats(pixels, width, x1 - 1, y0, x1 - 1, y1, false);
        if stats.std_luma <= luma_threshold
            && stats.std_alpha <= alpha_threshold
            && close_to(&stats.mean_rgba, &right_ref)
        {
            x1 -= 1;
        } else {
            break;
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return Rect::from_size(width, height);
    }
    Rect::new(x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32)
}

/// Boîte englobante utile après rognage des bords uniformes/transparents.
///
/// Un pixel d'alpha non nul (alpha partiel compris) est du contenu. Les
/// lignes et colonnes uniformes sont retirées depuis chaque bord en
/// conservant au moins 10 % de chaque dimension ; une image entièrement
/// uniforme ou transparente renvoie le rectangle complet.
pub fn auto_crop_bounds(grid: &TileGrid, width: u32, height: u32) -> Rect {
    if width == 0 || height == 0 || pixel_count(width, height).is_none() {
        return Rect::from_size(width, height);
    }
    let pixels = dense_pixels(grid, width, height);
    if pixels.len() < width as usize * height as usize {
        return Rect::from_size(width, height);
    }
    trim_uniform_borders(&pixels, width, height)
}

/// Vérifie que les quatre coins du rectangle tourné tiennent dans `base`.
fn rect_fits_in_base(rect: Rect, base: Rect, angle_degrees: f32) -> bool {
    let radians = angle_degrees.to_radians();
    let cos = radians.cos() as f64;
    let sin = radians.sin() as f64;
    let cx = rect.x as f64 + rect.width as f64 * 0.5;
    let cy = rect.y as f64 + rect.height as f64 * 0.5;
    let half_w = rect.width as f64 * 0.5;
    let half_h = rect.height as f64 * 0.5;
    let bounds = [
        base.x as f64,
        base.y as f64,
        base.x as f64 + base.width as f64,
        base.y as f64 + base.height as f64,
    ];
    for (sx, sy) in [
        (-half_w, -half_h),
        (half_w, -half_h),
        (-half_w, half_h),
        (half_w, half_h),
    ] {
        let px = cx + cos * sx - sin * sy;
        let py = cy + sin * sx + cos * sy;
        if px < bounds[0] - 1e-4
            || px > bounds[2] + 1e-4
            || py < bounds[1] - 1e-4
            || py > bounds[3] + 1e-4
        {
            return false;
        }
    }
    true
}

/// Dimensions continues du plus grand rectangle axis-aligned inscrit dans un
/// rectangle `bw × bh` tourné de `angle_abs`.
fn inscribed_dimensions(bw: f64, bh: f64, angle_abs: f64, ratio: Option<f64>) -> (f64, f64) {
    let c = angle_abs.cos().abs();
    let s = angle_abs.sin().abs();
    if let Some(a) = ratio {
        let max_h = (bw / (c * a + s)).min(bh / (s * a + c));
        let h = max_h.max(0.0);
        return (a * h, h);
    }
    let eps = 1e-9;
    let det = c * c - s * s;
    let mut best_w = 0.0f64;
    let mut best_h = 0.0f64;
    let mut consider = |w: f64, h: f64| {
        if w > 0.0
            && h > 0.0
            && c * w + s * h <= bw + 1e-6
            && s * w + c * h <= bh + 1e-6
            && w * h > best_w * best_h
        {
            best_w = w;
            best_h = h;
        }
    };
    if det.abs() > eps {
        let w = (bw * c - bh * s) / det;
        let h = (bh * c - bw * s) / det;
        consider(w, h);
    }
    if c > eps && s > eps {
        consider(bw / (2.0 * c), bw / (2.0 * s));
        consider(bh / (2.0 * s), bh / (2.0 * c));
    }
    if best_w <= 0.0 || best_h <= 0.0 {
        let scale = c + s;
        let side = (bw.min(bh) / scale).max(0.0);
        (side, side)
    } else {
        (best_w, best_h)
    }
}

/// Plus grand rectangle axis-aligned inscrit dans une image `width × height`
/// après rotation de `angle_degrees`, avec proportion optionnelle.
///
/// Le rectangle est centré et arrondi de façon déterministe ; ses coins
/// tournés restent entièrement dans l'image source.
pub fn largest_inscribed_rect(
    width: u32,
    height: u32,
    angle_degrees: f32,
    ratio: CropRatio,
) -> Rect {
    let base = Rect::from_size(width, height);
    if width == 0 || height == 0 {
        return base;
    }
    let angle = if angle_degrees.is_finite() {
        angle_degrees.clamp(-45.0, 45.0)
    } else {
        0.0
    };
    if angle.abs() < 1e-6 {
        let Some(a) = ratio.aspect(width, height) else {
            return base;
        };
        let mut w = width as f64;
        let mut h = w / a;
        if h > height as f64 {
            h = height as f64;
            w = h * a;
        }
        let w_int = w.floor().max(1.0) as u32;
        let h_int = h.floor().max(1.0) as u32;
        let x = (width.saturating_sub(w_int)) / 2;
        let y = (height.saturating_sub(h_int)) / 2;
        return Rect::new(
            x as i32,
            y as i32,
            w_int.min(width) as i32,
            h_int.min(height) as i32,
        );
    }
    let bw = width as f64;
    let bh = height as f64;
    let aspect = ratio.aspect(width, height);
    let (max_w, max_h) = inscribed_dimensions(bw, bh, (angle.to_radians().abs()) as f64, aspect);
    let search_rect = |w: u32, h: u32| -> Option<Rect> {
        let center_x = bw * 0.5;
        let center_y = bh * 0.5;
        let fx = center_x - w as f64 * 0.5;
        let fy = center_y - h as f64 * 0.5;
        let xs = [fx.floor() as i32, fx.ceil() as i32];
        let ys = [fy.floor() as i32, fy.ceil() as i32];
        for &y in &ys {
            for &x in &xs {
                if x < 0 || y < 0 {
                    continue;
                }
                let candidate = Rect::new(x, y, w as i32, h as i32);
                if candidate.right() <= width as i32
                    && candidate.bottom() <= height as i32
                    && rect_fits_in_base(candidate, base, angle)
                {
                    return Some(candidate);
                }
            }
        }
        None
    };
    if let Some(a) = aspect {
        let mut h = max_h.floor().max(1.0) as u32;
        loop {
            let w = ((a * h as f64).round() as u32).max(1);
            if let Some(rect) = search_rect(w.min(width), h.min(height)) {
                return rect;
            }
            if h <= 1 {
                return search_rect(1, 1).unwrap_or(Rect::new(0, 0, 1, 1));
            }
            h -= 1;
        }
    } else {
        let mut w = max_w.floor().max(1.0) as u32;
        let mut h = max_h.floor().max(1.0) as u32;
        loop {
            if let Some(rect) = search_rect(w.min(width), h.min(height)) {
                return rect;
            }
            if w <= 1 && h <= 1 {
                return search_rect(1, 1).unwrap_or(Rect::new(0, 0, 1, 1));
            }
            if w >= h {
                w = w.saturating_sub(1);
            } else {
                h = h.saturating_sub(1);
            }
        }
    }
}

/// Calcule une proposition de recadrage/redressement automatique.
///
/// Les bords uniformes sont rognés si `options.auto_crop` est vrai, puis le
/// plus grand rectangle inscrit du rapport demandé est centré dans la zone
/// utile avec l'angle borné fourni.
pub fn plan_auto_crop(
    grid: &TileGrid,
    width: u32,
    height: u32,
    options: AutoCropOptions,
) -> AutoCropPlan {
    let options = options.sanitized();
    let full = Rect::from_size(width, height);
    let bounds = if options.auto_crop {
        auto_crop_bounds(grid, width, height)
    } else {
        full
    };
    if bounds.is_empty() || width == 0 || height == 0 {
        return AutoCropPlan {
            angle_degrees: options.angle_degrees,
            bounds,
            rect: bounds,
            ratio: options.ratio,
        };
    }
    let local = largest_inscribed_rect(
        bounds.width as u32,
        bounds.height as u32,
        options.angle_degrees,
        options.ratio,
    );
    let rect = Rect::new(
        bounds.x + local.x,
        bounds.y + local.y,
        local.width,
        local.height,
    );
    AutoCropPlan {
        angle_degrees: options.angle_degrees,
        bounds,
        rect,
        ratio: options.ratio,
    }
}

/// Raccourci vers [`plan_auto_crop`] qui ne renvoie que le rectangle final.
pub fn auto_crop_rect(
    grid: &TileGrid,
    width: u32,
    height: u32,
    angle_degrees: f32,
    ratio: CropRatio,
) -> Rect {
    plan_auto_crop(
        grid,
        width,
        height,
        AutoCropOptions {
            angle_degrees,
            auto_crop: true,
            ratio,
        },
    )
    .rect
}

/// Options du détourage automatique (AIM-02).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackgroundMaskOptions {
    /// Tolérance de distance OKLab au modèle de fond, bornée à `[0.02, 0.4]`.
    pub tolerance: f32,
    /// Raffinement des bords par filtre guidé.
    pub edge_refine: bool,
    /// Adoucissement gaussien final en pixels, borné à `[0, 4]`.
    pub feather: f32,
    /// Analyser le composite visible plutôt que le calque actif seul.
    pub sample_all: bool,
}

impl Default for BackgroundMaskOptions {
    fn default() -> Self {
        Self {
            tolerance: DEFAULT_BACKGROUND_TOLERANCE,
            edge_refine: true,
            feather: 1.0,
            sample_all: false,
        }
    }
}

impl BackgroundMaskOptions {
    /// Ramène les valeurs non finies ou hors plage aux bornes documentées.
    pub fn sanitized(self) -> Self {
        Self {
            tolerance: if self.tolerance.is_finite() {
                self.tolerance.clamp(0.02, 0.4)
            } else {
                DEFAULT_BACKGROUND_TOLERANCE
            },
            edge_refine: self.edge_refine,
            feather: if self.feather.is_finite() {
                self.feather.clamp(0.0, 4.0)
            } else {
                1.0
            },
            sample_all: self.sample_all,
        }
    }
}

/// Réduit un tampon par moyenne de blocs en linéaire prémultiplié jusqu'à un
/// côté maximal donné. Si le facteur de bloc vaut 1, copie exacte.
fn downsample_analysis(
    pixels: &[Rgba8],
    width: u32,
    height: u32,
    max_side: u32,
) -> (Vec<Rgba8>, u32, u32, u32) {
    let block = width.max(height).div_ceil(max_side).max(1);
    if block == 1 {
        return (pixels.to_vec(), width, height, 1);
    }
    let out_w = width.div_ceil(block);
    let out_h = height.div_ceil(block);
    let w = width as usize;
    let mut out = vec![Rgba8::TRANSPARENT; (out_w * out_h) as usize];
    for oy in 0..out_h {
        for ox in 0..out_w {
            let x0 = ox * block;
            let y0 = oy * block;
            let x1 = (x0 + block).min(width);
            let y1 = (y0 + block).min(height);
            let mut sum = LinRgba::TRANSPARENT;
            let mut count = 0f32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let linear = pixels[y as usize * w + x as usize].to_linear_premultiplied();
                    sum.r += linear.r;
                    sum.g += linear.g;
                    sum.b += linear.b;
                    sum.a += linear.a;
                    count += 1.0;
                }
            }
            if count > 0.0 && sum.a > 0.0 {
                let average = LinRgba {
                    r: sum.r / count,
                    g: sum.g / count,
                    b: sum.b / count,
                    a: sum.a / count,
                };
                out[(oy * out_w + ox) as usize] = Rgba8::from_linear_premultiplied(average);
            }
        }
    }
    (out, out_w, out_h, block)
}

/// k-means déterministe en OKLab (k = 4 max, 8 itérations, quantiles triés).
fn deterministic_kmeans(samples: &[[f32; 3]]) -> (Vec<[f32; 3]>, f32) {
    if samples.is_empty() {
        return (vec![[0.0; 3]], 0.0);
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| {
        a[0].total_cmp(&b[0])
            .then_with(|| a[1].total_cmp(&b[1]))
            .then_with(|| a[2].total_cmp(&b[2]))
    });
    let k = 4usize.min(sorted.len());
    let n = sorted.len();
    let mut centers: Vec<[f32; 3]> = Vec::with_capacity(k);
    for index in 0..k {
        let position = (((2 * index + 1) * n) / (2 * k)).min(n - 1);
        centers.push(sorted[position]);
    }
    let mut assignments = vec![0usize; n];
    for _ in 0..8 {
        let mut changed = false;
        for (sample_index, sample) in sorted.iter().enumerate() {
            let mut best_index = 0usize;
            let mut best_distance = f32::INFINITY;
            for (center_index, center) in centers.iter().enumerate() {
                let distance = oklab_distance(*sample, *center);
                let distance_sq = distance * distance;
                if distance_sq < best_distance - 1e-12 {
                    best_distance = distance_sq;
                    best_index = center_index;
                }
            }
            if assignments[sample_index] != best_index {
                assignments[sample_index] = best_index;
                changed = true;
            }
        }
        let mut sums = vec![[0f32; 3]; k];
        let mut counts = vec![0u32; k];
        for (sample_index, sample) in sorted.iter().enumerate() {
            let cluster = assignments[sample_index];
            sums[cluster][0] += sample[0];
            sums[cluster][1] += sample[1];
            sums[cluster][2] += sample[2];
            counts[cluster] += 1;
        }
        for index in 0..k {
            if counts[index] > 0 {
                let count = counts[index] as f32;
                centers[index] = [
                    sums[index][0] / count,
                    sums[index][1] / count,
                    sums[index][2] / count,
                ];
            }
        }
        if !changed {
            break;
        }
    }
    let mut sum_sq = 0f64;
    for (sample_index, sample) in sorted.iter().enumerate() {
        let center = centers[assignments[sample_index]];
        let d = oklab_distance(*sample, center) as f64;
        sum_sq += d * d;
    }
    let dispersion = (sum_sq / n as f64).sqrt() as f32;
    (centers, dispersion)
}

/// Seuil d'Otsu déterministe sur une liste de probabilités dans `[0, 1]`.
fn otsu_probability(values: &[f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut histogram = [0u64; 256];
    for &value in values {
        let bin = (value.clamp(0.0, 1.0) * 255.0).round() as usize;
        histogram[bin] += 1;
    }
    let total = values.len() as f64;
    let mut sum_all = 0f64;
    for (bin, &count) in histogram.iter().enumerate() {
        sum_all += bin as f64 * count as f64;
    }
    let mut weight_background = 0f64;
    let mut sum_background = 0f64;
    let mut best_variance = -1f64;
    let mut best_threshold = 0usize;
    for (bin, &count) in histogram.iter().enumerate() {
        weight_background += count as f64;
        if weight_background <= 0.0 {
            continue;
        }
        let weight_foreground = total - weight_background;
        if weight_foreground <= 0.0 {
            break;
        }
        sum_background += bin as f64 * count as f64;
        let mean_background = sum_background / weight_background;
        let mean_foreground = (sum_all - sum_background) / weight_foreground;
        let difference = mean_background - mean_foreground;
        let variance = weight_background * weight_foreground * difference * difference;
        if variance > best_variance + 1e-12 {
            best_variance = variance;
            best_threshold = bin;
        }
    }
    if best_variance <= 0.0 {
        return values[0];
    }
    best_threshold as f32 / 255.0
}

fn erode_or_dilate(binary: &[bool], width: usize, height: usize, erode: bool) -> Vec<bool> {
    let mut out = vec![false; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut result = erode;
            'outer: for dy in -1isize..=1 {
                for dx in -1isize..=1 {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    let value = if nx < 0 || ny < 0 || nx >= width as isize || ny >= height as isize
                    {
                        false
                    } else {
                        binary[ny as usize * width + nx as usize]
                    };
                    if erode && !value {
                        result = false;
                        break 'outer;
                    }
                    if !erode && value {
                        result = true;
                        break 'outer;
                    }
                }
            }
            out[y * width + x] = result;
        }
    }
    out
}

/// Rogne les composantes de fond 4-connexes de surface inférieure à 0,1 %.
fn remove_small_background_components(
    foreground: &mut [bool],
    pixels: &[Rgba8],
    width: usize,
    height: usize,
) {
    let total = width * height;
    if total == 0 {
        return;
    }
    let mut visited = vec![false; total];
    let mut component: Vec<usize> = Vec::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    for start in 0..total {
        if foreground[start] || visited[start] {
            continue;
        }
        visited[start] = true;
        queue.clear();
        component.clear();
        queue.push_back(start);
        while let Some(index) = queue.pop_front() {
            component.push(index);
            let x = index % width;
            let y = index / width;
            let mut push = |nx: usize, ny: usize, queue: &mut VecDeque<usize>| {
                let ni = ny * width + nx;
                if !foreground[ni] && !visited[ni] {
                    visited[ni] = true;
                    queue.push_back(ni);
                }
            };
            if x > 0 {
                push(x - 1, y, &mut queue);
            }
            if x + 1 < width {
                push(x + 1, y, &mut queue);
            }
            if y > 0 {
                push(x, y - 1, &mut queue);
            }
            if y + 1 < height {
                push(x, y + 1, &mut queue);
            }
        }
        if (component.len() as f64) < total as f64 * 0.001 {
            for &index in &component {
                if pixels[index].a != 0 {
                    foreground[index] = true;
                }
            }
        }
    }
}

/// Moyenne de boîte séparable O(N) sur une carte scalaire (bords clampés).
fn box_mean(values: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    if radius == 0 {
        return values.to_vec();
    }
    let window = (2 * radius + 1) as f32;
    let r = radius as i32;
    let mut horizontal = vec![0f32; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0f32;
            for offset in -r..=r {
                let nx = (x as i32 + offset).clamp(0, width as i32 - 1) as usize;
                sum += values[y * width + nx];
            }
            horizontal[y * width + x] = sum / window;
        }
    }
    let mut out = vec![0f32; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0f32;
            for offset in -r..=r {
                let ny = (y as i32 + offset).clamp(0, height as i32 - 1) as usize;
                sum += horizontal[ny * width + x];
            }
            out[y * width + x] = sum / window;
        }
    }
    out
}

/// Filtre guidé déterministe (rayon 2) guidé par la luminance de l'image.
fn guided_refine_mask(mask: &[f32], pixels: &[Rgba8], width: u32, height: u32) -> Vec<f32> {
    let w = width as usize;
    let h = height as usize;
    let total = w * h;
    let mut guide = vec![0f32; total];
    for (index, pixel) in pixels.iter().enumerate().take(total) {
        if pixel.a != 0 {
            guide[index] = pixel_luminance(*pixel) * (pixel.a as f32 / 255.0);
        }
    }
    let radius = 2usize;
    let eps = 1e-3f32;
    let mut guide_sq = vec![0f32; total];
    let mut guide_mask = vec![0f32; total];
    for index in 0..total {
        guide_sq[index] = guide[index] * guide[index];
        guide_mask[index] = guide[index] * mask[index];
    }
    let mean_i = box_mean(&guide, w, h, radius);
    let mean_p = box_mean(mask, w, h, radius);
    let corr_i = box_mean(&guide_sq, w, h, radius);
    let corr_ip = box_mean(&guide_mask, w, h, radius);
    let mut a = vec![0f32; total];
    let mut b = vec![0f32; total];
    for index in 0..total {
        let var_i = (corr_i[index] - mean_i[index] * mean_i[index]).max(0.0);
        let cov_ip = corr_ip[index] - mean_i[index] * mean_p[index];
        a[index] = cov_ip / (var_i + eps);
        b[index] = mean_p[index] - a[index] * mean_i[index];
    }
    let mean_a = box_mean(&a, w, h, radius);
    let mean_b = box_mean(&b, w, h, radius);
    let mut out = vec![0f32; total];
    for index in 0..total {
        out[index] = (mean_a[index] * guide[index] + mean_b[index]).clamp(0.0, 1.0);
    }
    out
}

/// Flou gaussien séparable d'une carte `[0, 1]` (bords clampés).
fn gaussian_blur_mask(mask: &[f32], width: u32, height: u32, sigma: f32) -> Vec<f32> {
    if sigma <= 0.0 || !sigma.is_finite() {
        return mask.to_vec();
    }
    let w = width as usize;
    let h = height as usize;
    let radius = (3.0 * sigma).ceil() as i32;
    let mut kernel = Vec::with_capacity((radius * 2 + 1) as usize);
    let mut sum = 0f32;
    for offset in -radius..=radius {
        let value = (-(offset as f32).powi(2) / (2.0 * sigma * sigma)).exp();
        kernel.push(value);
        sum += value;
    }
    for value in &mut kernel {
        *value /= sum;
    }
    let mut horizontal = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0f32;
            for (kernel_index, offset) in (-radius..=radius).enumerate() {
                let nx = (x as i32 + offset).clamp(0, w as i32 - 1) as usize;
                acc += mask[y * w + nx] * kernel[kernel_index];
            }
            horizontal[y * w + x] = acc;
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0f32;
            for (kernel_index, offset) in (-radius..=radius).enumerate() {
                let ny = (y as i32 + offset).clamp(0, h as i32 - 1) as usize;
                acc += horizontal[ny * w + x] * kernel[kernel_index];
            }
            out[y * w + x] = acc.clamp(0.0, 1.0);
        }
    }
    out
}

#[derive(Clone, Copy)]
struct GeodesicEntry {
    cost: f32,
    y: u32,
    x: u32,
}

impl PartialEq for GeodesicEntry {
    fn eq(&self, other: &Self) -> bool {
        self.cost.to_bits() == other.cost.to_bits() && self.y == other.y && self.x == other.x
    }
}

impl Eq for GeodesicEntry {}

impl Ord for GeodesicEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        // Tas min : (coût, y, x) croissant.
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.y.cmp(&self.y))
            .then_with(|| other.x.cmp(&self.x))
    }
}

impl PartialOrd for GeodesicEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Masque de détourage du fond vers l'avant-plan, éditable (AIM-02).
///
/// Le masque renvoyé a les dimensions `width × height` et suit la convention
/// des masques de sélection : le canal `r` (recopié dans `g` et `b`) porte la
/// couverture avant-plan `0..=255` (`Rgba8::TRANSPARENT` si nulle). Les
/// pixels sources ne sont jamais modifiés.
///
/// Algorithme classique déterministe :
/// 1. réduction d'analyse à 1024 px de côté au plus ;
/// 2. modèle de fond par bordure en OKLab, k-means déterministe (k ≤ 4,
///    initialisation par quantiles de luminance, 8 itérations) ;
/// 3. probabilité de fond `1 - smoothstep(0,5·tol, 1,5·tol, d)` puis
///    propagation géodésique depuis les bords (Dijkstra ordonné par
///    `(coût, y, x)`, `λ = 4`) et seuil adaptatif d'Otsu borné par la
///    tolérance ;
/// 4. ouverture/fermeture 3×3 et retrait des composantes de fond < 0,1 % ;
/// 5. garde-fous extrêmes, raffinement guidé des bords et flou `feather`.
pub fn background_mask(grid: &TileGrid, width: u32, height: u32, tolerance: f32) -> TileGrid {
    background_mask_with_options(
        grid,
        width,
        height,
        BackgroundMaskOptions {
            tolerance,
            ..BackgroundMaskOptions::default()
        },
    )
}

/// Variante paramétrée du détourage automatique.
pub fn background_mask_with_options(
    grid: &TileGrid,
    width: u32,
    height: u32,
    options: BackgroundMaskOptions,
) -> TileGrid {
    if width == 0 || height == 0 {
        return TileGrid::new(width, height);
    }
    let Some(_) = pixel_count(width, height) else {
        return TileGrid::new(width, height);
    };
    let pixels = dense_pixels(grid, width, height);
    if pixels.len() < width as usize * height as usize {
        return TileGrid::new(width, height);
    }
    let options = options.sanitized();
    let tolerance = options.tolerance;
    let (analysis_pixels, aw, ah, block) =
        downsample_analysis(&pixels, width, height, ANALYSIS_MAX_SIDE);
    let total = (aw * ah) as usize;
    let w = aw as usize;
    let lab: Vec<[f32; 3]> = analysis_pixels
        .iter()
        .map(|pixel| pixel_oklab(*pixel))
        .collect();

    // Modèle de fond : bande de bordure de largeur b = max(4, 4 % min côté).
    let border_width = ((0.04 * aw.min(ah) as f32).round() as u32).max(4);
    let mut border_samples: Vec<[f32; 3]> = Vec::new();
    for y in 0..ah {
        for x in 0..aw {
            let on_border = x < border_width
                || y < border_width
                || x + border_width >= aw
                || y + border_width >= ah;
            if on_border {
                let index = (y * aw + x) as usize;
                if analysis_pixels[index].a != 0 {
                    border_samples.push(lab[index]);
                }
            }
        }
    }
    let visible_analysis = analysis_pixels.iter().filter(|pixel| pixel.a != 0).count();
    if visible_analysis == 0 {
        return TileGrid::new(width, height);
    }
    let (centers, dispersion) = deterministic_kmeans(&border_samples);
    let scale = dispersion.max(1.0);
    let mut probability = vec![1f32; total];
    let mut min_distances = vec![0f32; total];
    for index in 0..total {
        if analysis_pixels[index].a == 0 {
            probability[index] = 1.0;
            continue;
        }
        let mut min_distance = f32::INFINITY;
        for center in &centers {
            min_distance = min_distance.min(oklab_distance(lab[index], *center));
        }
        min_distances[index] = min_distance;
        let ratio = min_distance / scale;
        probability[index] = 1.0 - smoothstep(tolerance * 0.5, tolerance * 1.5, ratio);
    }

    // Propagation géodésique depuis les bords.
    let mut dist = vec![f32::INFINITY; total];
    let mut max_edge = vec![0f32; total];
    let mut hops = vec![0u32; total];
    let mut heap: BinaryHeap<GeodesicEntry> = BinaryHeap::new();
    let mut seeded = vec![false; total];
    let seed = |x: u32,
                y: u32,
                dist: &mut [f32],
                heap: &mut BinaryHeap<GeodesicEntry>,
                seeded: &mut [bool]| {
        let index = (y * aw + x) as usize;
        if seeded[index] {
            return;
        }
        let is_background_like = analysis_pixels[index].a == 0 || probability[index] >= 0.5;
        if is_background_like {
            seeded[index] = true;
            dist[index] = 0.0;
            heap.push(GeodesicEntry { cost: 0.0, y, x });
        }
    };
    for x in 0..aw {
        seed(x, 0, &mut dist, &mut heap, &mut seeded);
        if ah > 1 {
            seed(x, ah - 1, &mut dist, &mut heap, &mut seeded);
        }
    }
    for y in 1..ah.saturating_sub(1) {
        seed(0, y, &mut dist, &mut heap, &mut seeded);
        if aw > 1 {
            seed(aw - 1, y, &mut dist, &mut heap, &mut seeded);
        }
    }
    while let Some(entry) = heap.pop() {
        let index = (entry.y * aw + entry.x) as usize;
        if entry.cost > dist[index] + 1e-6 {
            continue;
        }
        let visit = |nx: u32,
                     ny: u32,
                     dist: &mut [f32],
                     max_edge: &mut [f32],
                     hops: &mut [u32],
                     heap: &mut BinaryHeap<GeodesicEntry>| {
            let ni = (ny * aw + nx) as usize;
            let color_difference = if analysis_pixels[index].a == 0 || analysis_pixels[ni].a == 0 {
                0.0
            } else {
                oklab_distance(lab[index], lab[ni])
            };
            let step_cost = 1.0 + 4.0 * color_difference;
            let candidate = entry.cost + step_cost;
            if candidate < dist[ni] - 1e-6 {
                dist[ni] = candidate;
                max_edge[ni] = max_edge[index].max(color_difference);
                hops[ni] = hops[index].saturating_add(1);
                heap.push(GeodesicEntry {
                    cost: candidate,
                    y: ny,
                    x: nx,
                });
            }
        };
        if entry.x > 0 {
            visit(
                entry.x - 1,
                entry.y,
                &mut dist,
                &mut max_edge,
                &mut hops,
                &mut heap,
            );
        }
        if entry.x + 1 < aw {
            visit(
                entry.x + 1,
                entry.y,
                &mut dist,
                &mut max_edge,
                &mut hops,
                &mut heap,
            );
        }
        if entry.y > 0 {
            visit(
                entry.x,
                entry.y - 1,
                &mut dist,
                &mut max_edge,
                &mut hops,
                &mut heap,
            );
        }
        if entry.y + 1 < ah {
            visit(
                entry.x,
                entry.y + 1,
                &mut dist,
                &mut max_edge,
                &mut hops,
                &mut heap,
            );
        }
    }
    let max_edge_threshold = tolerance * 1.5;
    let average_cost_threshold = 1.0 + 6.0 * tolerance + 1e-4;
    let mut accessible = vec![false; total];
    let mut accessible_probabilities: Vec<f32> = Vec::new();
    for index in 0..total {
        if !dist[index].is_finite() {
            continue;
        }
        let average_cost = if hops[index] == 0 {
            1.0
        } else {
            dist[index] / hops[index] as f32
        };
        if max_edge[index] <= max_edge_threshold && average_cost <= average_cost_threshold {
            accessible[index] = true;
            accessible_probabilities.push(probability[index]);
        }
    }
    let otsu = if accessible_probabilities.is_empty() {
        tolerance
    } else {
        otsu_probability(&accessible_probabilities)
    };
    let probability_threshold = otsu.clamp(tolerance * 0.5, tolerance * 1.5);
    let mut foreground = vec![false; total];
    let mut covered_background = 0usize;
    for index in 0..total {
        let background = analysis_pixels[index].a == 0
            || (accessible[index] && probability[index] >= probability_threshold);
        if analysis_pixels[index].a != 0 && !background {
            foreground[index] = true;
        } else {
            covered_background += 1;
        }
    }

    // Nettoyage morphologique : ouverture puis fermeture 3×3.
    let opened = erode_or_dilate(&foreground, w, ah as usize, true);
    let opened = erode_or_dilate(&opened, w, ah as usize, false);
    let closed = erode_or_dilate(&opened, w, ah as usize, false);
    foreground = erode_or_dilate(&closed, w, ah as usize, true);
    remove_small_background_components(&mut foreground, &analysis_pixels, w, ah as usize);

    // Garde-fous extrêmes : contenu significatif non uniforme → réduire la
    // sélectivité ; intérieur presque entièrement fond → conserver l'avant-plan.
    let _ = covered_background;
    let foreground_count = foreground.iter().filter(|&&value| value).count();
    let background_fraction = 1.0 - foreground_count as f32 / total.max(1) as f32;
    let mut full_foreground = false;
    let mut mean_lab = [0f32; 3];
    let mut visible_count = 0u32;
    for (index, pixel) in analysis_pixels.iter().enumerate() {
        if pixel.a != 0 {
            mean_lab[0] += lab[index][0];
            mean_lab[1] += lab[index][1];
            mean_lab[2] += lab[index][2];
            visible_count += 1;
        }
    }
    let n = visible_count.max(1) as f32;
    mean_lab = [mean_lab[0] / n, mean_lab[1] / n, mean_lab[2] / n];
    let mut variance = 0f64;
    for (index, pixel) in analysis_pixels.iter().enumerate() {
        if pixel.a != 0 {
            let d = oklab_distance(lab[index], mean_lab) as f64;
            variance += d * d;
        }
    }
    let rms = (variance / n as f64).sqrt() as f32;
    if (foreground_count == 0 || background_fraction > 0.95) && rms > 0.05 {
        let reduced_threshold = tolerance * 0.5;
        for (index, pixel) in analysis_pixels.iter().enumerate() {
            foreground[index] = pixel.a != 0 && min_distances[index] > reduced_threshold;
        }
        if foreground.iter().all(|&value| !value) {
            full_foreground = true;
        }
    }
    if background_fraction < 0.02 {
        full_foreground = true;
    }
    if full_foreground {
        for (index, pixel) in analysis_pixels.iter().enumerate() {
            foreground[index] = pixel.a != 0;
        }
    }

    // Passage à pleine résolution : couverture binaire/linéaire.
    let full_w = width as usize;
    let full_h = height as usize;
    let full_total = full_w * full_h;
    let mut soft = vec![0f32; full_total];
    if block == 1 {
        for index in 0..full_total {
            soft[index] = if foreground[index] { 1.0 } else { 0.0 };
        }
    } else {
        for y in 0..full_h {
            for x in 0..full_w {
                let index = y * full_w + x;
                if pixels[index].a == 0 {
                    continue;
                }
                let fx = ((x as f32 + 0.5) / block as f32 - 0.5).clamp(0.0, aw as f32 - 1.0);
                let fy = ((y as f32 + 0.5) / block as f32 - 0.5).clamp(0.0, ah as f32 - 1.0);
                let x0 = fx.floor() as usize;
                let y0 = fy.floor() as usize;
                let x1 = (x0 + 1).min(w - 1);
                let y1 = (y0 + 1).min(ah as usize - 1);
                let tx = fx - x0 as f32;
                let ty = fy - y0 as f32;
                let value = |px: usize, py: usize| -> f32 {
                    if foreground[py * w + px] {
                        1.0
                    } else {
                        0.0
                    }
                };
                let top = value(x0, y0) * (1.0 - tx) + value(x1, y0) * tx;
                let bottom = value(x0, y1) * (1.0 - tx) + value(x1, y1) * tx;
                soft[index] = top * (1.0 - ty) + bottom * ty;
            }
        }
    }
    if options.edge_refine {
        soft = guided_refine_mask(&soft, &pixels, width, height);
    }
    if options.feather > 0.0 {
        soft = gaussian_blur_mask(&soft, width, height, options.feather);
    }
    TileGrid::from_fn(width, height, |x, y| {
        let index = y as usize * full_w + x as usize;
        if pixels[index].a == 0 {
            return Rgba8::TRANSPARENT;
        }
        let value = (soft[index].clamp(0.0, 1.0) * 255.0).round() as u8;
        coverage_pixel(value)
    })
}

/// Filtre bilatéral 3 × 3 déterministe sur une grille RGBA8 droite.
///
/// Chaque pixel visible est mélangé à une moyenne pondérée de ses voisins
/// visibles : poids spatial `[4, 2, 1]` (centre, axial, diagonal) multiplié par
/// un poids de proximité colorimétrique `1 / (1 + d² / (2σ²))`, où `d` est la
/// distance RGB normalisée et `σ = 0.04 + 0.12 × strength`. Le mélange final
/// vaut `0,8 × strength` : les contours de couleur très éloignés sont préservés
/// tandis que le bruit fin de faible amplitude est lissé.
///
/// `strength` est borné à `[0, 1]` ; une valeur non finie ou nulle renvoie une
/// copie neutre de la zone demandée. L'alpha de chaque pixel visible est
/// conservé exactement et les pixels transparents restent transparents. Les
/// bords sont traités en ne considérant que les voisins présents.
pub fn denoise_grid(grid: &TileGrid, width: u32, height: u32, strength: f32) -> TileGrid {
    if width == 0 || height == 0 {
        return TileGrid::new(width, height);
    }
    let Some(count) = pixel_count(width, height) else {
        return TileGrid::new(width, height);
    };
    let pixels = dense_pixels(grid, width, height);
    if pixels.len() < count {
        return TileGrid::new(width, height);
    }
    let strength = if strength.is_finite() {
        strength.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if strength <= 0.0 {
        return grid_from_dense(width, height, &pixels);
    }
    let w = width as usize;
    let h = height as usize;
    let sigma = 0.04 + 0.12 * strength;
    let twice_sigma_squared = 2.0 * sigma * sigma;
    let mix = strength * 0.8;
    let mut out = Vec::with_capacity(count);

    for y in 0..h {
        for x in 0..w {
            let center = pixels[y * w + x];
            if center.a == 0 {
                out.push(Rgba8::TRANSPARENT);
                continue;
            }
            let mut sum_r = 0f32;
            let mut sum_g = 0f32;
            let mut sum_b = 0f32;
            let mut sum_weight = 0f32;
            let start_y = y.saturating_sub(1);
            let end_y = (y + 1).min(h - 1);
            let start_x = x.saturating_sub(1);
            let end_x = (x + 1).min(w - 1);
            for ny in start_y..=end_y {
                for nx in start_x..=end_x {
                    let neighbor = pixels[ny * w + nx];
                    if neighbor.a == 0 {
                        continue;
                    }
                    let dx = nx as isize - x as isize;
                    let dy = ny as isize - y as isize;
                    let spatial = if dx == 0 && dy == 0 {
                        4.0
                    } else if dx == 0 || dy == 0 {
                        2.0
                    } else {
                        1.0
                    };
                    let dr = (neighbor.r as f32 - center.r as f32) / 255.0;
                    let dg = (neighbor.g as f32 - center.g as f32) / 255.0;
                    let db = (neighbor.b as f32 - center.b as f32) / 255.0;
                    let distance_squared = dr * dr + dg * dg + db * db;
                    let weight = spatial / (1.0 + distance_squared / twice_sigma_squared)
                        * (neighbor.a as f32 / 255.0);
                    sum_r += neighbor.r as f32 * weight;
                    sum_g += neighbor.g as f32 * weight;
                    sum_b += neighbor.b as f32 * weight;
                    sum_weight += weight;
                }
            }
            if sum_weight <= EPSILON {
                out.push(center);
                continue;
            }
            let average_r = sum_r / sum_weight;
            let average_g = sum_g / sum_weight;
            let average_b = sum_b / sum_weight;
            let red = (center.r as f32 + (average_r - center.r as f32) * mix)
                .round()
                .clamp(0.0, 255.0) as u8;
            let green = (center.g as f32 + (average_g - center.g as f32) * mix)
                .round()
                .clamp(0.0, 255.0) as u8;
            let blue = (center.b as f32 + (average_b - center.b as f32) * mix)
                .round()
                .clamp(0.0, 255.0) as u8;
            out.push(Rgba8::new(red, green, blue, center.a));
        }
    }
    grid_from_dense(width, height, &out)
}

/// Flou boîte séparable sur les couleurs droites pondérées par l'alpha.
///
/// Les pixels transparents contribuent un poids nul, ce qui évite d'assombrir
/// les bords du contenu. Le rayon est exprimé en pixels et les bords sont
/// répliqués (coordonnées bornées).
fn box_blur_rgb(pixels: &[Rgba8], width: u32, height: u32, radius: u32) -> Vec<[f32; 3]> {
    let w = width as usize;
    let h = height as usize;
    let mut channel_alpha = Vec::with_capacity(w * h);
    for pixel in pixels {
        if pixel.a == 0 {
            channel_alpha.push([0.0f32; 4]);
        } else {
            let alpha = pixel.a as f32 / 255.0;
            channel_alpha.push([
                pixel.r as f32 * alpha,
                pixel.g as f32 * alpha,
                pixel.b as f32 * alpha,
                alpha,
            ]);
        }
    }

    let radius = radius as i32;
    let mut horizontal = vec![[0.0f32; 4]; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0.0f32; 4];
            for offset in -radius..=radius {
                let nx = (x as i32 + offset).clamp(0, w as i32 - 1) as usize;
                let value = channel_alpha[y * w + nx];
                sum[0] += value[0];
                sum[1] += value[1];
                sum[2] += value[2];
                sum[3] += value[3];
            }
            horizontal[y * w + x] = sum;
        }
    }

    let mut out = vec![[0.0f32; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0.0f32; 4];
            for offset in -radius..=radius {
                let ny = (y as i32 + offset).clamp(0, h as i32 - 1) as usize;
                let value = horizontal[ny * w + x];
                sum[0] += value[0];
                sum[1] += value[1];
                sum[2] += value[2];
                sum[3] += value[3];
            }
            if sum[3] > EPSILON {
                out[y * w + x] = [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3]];
            }
        }
    }
    out
}

/// Bruit triangulaire déterministe dans `[-1, 1]` dérivé des coordonnées.
fn triangular_dither(x: u32, y: u32, channel: u32) -> f32 {
    let mut first = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(channel.wrapping_mul(2_246_822_519));
    first ^= first >> 13;
    first = first.wrapping_mul(1_274_126_177);
    first ^= first >> 16;
    let u1 = (first & 0x00FF_FFFF) as f32 / 16_777_215.0;

    let mut second = first
        .wrapping_mul(2_246_822_519)
        .wrapping_add(3_266_489_917);
    second ^= second >> 13;
    second = second.wrapping_mul(1_274_126_177);
    second ^= second >> 16;
    let u2 = (second & 0x00FF_FFFF) as f32 / 16_777_215.0;
    u1 - u2
}

/// Débanding classique : lissage doux 5 × 5 et tramage déterministe.
///
/// Le lissage est un flou boîte séparable de rayon 2 (bords répliqués,
/// transparence sans assombrissement) mélangé à l'original à hauteur de
/// `0,75 × strength`, puis un tramage triangulaire haché sur `(x, y, canal)`
/// d'amplitude `0,6 × strength` niveau 8 bits casse les marches de
/// quantification résiduelles. Le résultat est arrondi et borné à `[0, 255]`.
///
/// `strength` est borné à `[0, 1]` ; une valeur non finie ou nulle renvoie une
/// copie neutre exacte. L'alpha est conservé et les pixels transparents
/// restent transparents. Aucun état aléatoire n'est utilisé : pour une même
/// entrée la sortie est identique.
pub fn deband_grid(grid: &TileGrid, width: u32, height: u32, strength: f32) -> TileGrid {
    if width == 0 || height == 0 {
        return TileGrid::new(width, height);
    }
    let Some(count) = pixel_count(width, height) else {
        return TileGrid::new(width, height);
    };
    let pixels = dense_pixels(grid, width, height);
    if pixels.len() < count {
        return TileGrid::new(width, height);
    }
    let strength = if strength.is_finite() {
        strength.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if strength <= 0.0 {
        return grid_from_dense(width, height, &pixels);
    }
    let blurred = box_blur_rgb(&pixels, width, height, 2);
    let mix = strength * 0.75;
    let amplitude = strength * 0.6;
    let w = width as usize;
    let mut out = Vec::with_capacity(count);

    for y in 0..height {
        for x in 0..width {
            let index = y as usize * w + x as usize;
            let pixel = pixels[index];
            if pixel.a == 0 {
                out.push(Rgba8::TRANSPARENT);
                continue;
            }
            let average = blurred[index];
            let red = ((pixel.r as f32) * (1.0 - mix)
                + average[0] * mix
                + amplitude * triangular_dither(x, y, 0))
            .round()
            .clamp(0.0, 255.0) as u8;
            let green = ((pixel.g as f32) * (1.0 - mix)
                + average[1] * mix
                + amplitude * triangular_dither(x, y, 1))
            .round()
            .clamp(0.0, 255.0) as u8;
            let blue = ((pixel.b as f32) * (1.0 - mix)
                + average[2] * mix
                + amplitude * triangular_dither(x, y, 2))
            .round()
            .clamp(0.0, 255.0) as u8;
            out.push(Rgba8::new(red, green, blue, pixel.a));
        }
    }
    grid_from_dense(width, height, &out)
}

/// Noyau Lanczos-3 normalisé (`sinc(x)·sinc(x/3)` pour `|x| < 3`).
fn lanczos3_kernel(x: f32) -> f32 {
    let ax = x.abs();
    if ax < 1e-6 {
        1.0
    } else if ax >= 3.0 {
        0.0
    } else {
        let pix = std::f32::consts::PI * x;
        let sinc = pix.sin() / pix;
        let third = std::f32::consts::PI * x / 3.0;
        sinc * (third.sin() / third)
    }
}

/// Débruitage classique RTC-08 (bilatéral linéaire luminance/chrominance).
///
/// Travaille sur des pixels sRGB droits, en linéaire prémultiplié pour le
/// stockage et en composantes Y/Cb/Cr pour le filtrage. L'alpha est conservé
/// exactement ; les pixels transparents ont un poids nul.
fn rtc08_denoise_linear(
    pixels: &[Rgba8],
    width: usize,
    height: usize,
    luminance: f32,
    chroma: f32,
    detail: f32,
) -> Vec<LinRgba> {
    let total = width * height;
    let luminance = if luminance.is_finite() {
        luminance.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let chroma = if chroma.is_finite() {
        chroma.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let detail = if detail.is_finite() {
        detail.clamp(0.0, 1.0)
    } else {
        0.7
    };
    let mut alpha = vec![0f32; total];
    let mut ycc = vec![[0f32; 3]; total];
    for index in 0..total {
        let linear = pixels[index].to_linear_premultiplied();
        alpha[index] = linear.a;
        if linear.a > 0.0 {
            let inverse = 1.0 / linear.a;
            let r = (linear.r * inverse).clamp(0.0, 1.0);
            let g = (linear.g * inverse).clamp(0.0, 1.0);
            let b = (linear.b * inverse).clamp(0.0, 1.0);
            let y = linear_luminance(r, g, b);
            let cb = (b - y) / 1.8556;
            let cr = (r - y) / 1.5748;
            ycc[index] = [y, cb, cr];
        }
    }
    if luminance == 0.0 && chroma == 0.0 {
        return pixels
            .iter()
            .take(total)
            .map(|pixel| pixel.to_linear_premultiplied())
            .collect();
    }
    let sigma_s = 1.0f32;
    let sigma_y = (0.08 * (1.0 - 0.85 * detail)).max(0.02);
    let sigma_c = (0.15 * (1.0 - 0.6 * detail)).max(0.03);
    let twice_s_sq = 2.0 * sigma_s * sigma_s;
    let twice_s_y_sq = 2.0 * sigma_y * sigma_y;
    let twice_s_c_sq = 2.0 * sigma_c * sigma_c;
    let mut spatial_weights = [0f32; 9];
    for (index, slot) in spatial_weights.iter_mut().enumerate() {
        let dx = (index % 3) as isize - 1;
        let dy = (index / 3) as isize - 1;
        *slot = (-((dx * dx + dy * dy) as f32) / twice_s_sq).exp();
    }
    let mut out = vec![LinRgba::TRANSPARENT; total];
    parallel_rows_mut(&mut out, width, 16, |y, row| {
        for (x, destination) in row.iter_mut().enumerate() {
            let index = y * width + x;
            let a = alpha[index];
            if a <= 0.0 {
                continue;
            }
            let center = ycc[index];
            let mut sum_y = 0f32;
            let mut sum_y_weight = 0f32;
            let mut sum_cb = 0f32;
            let mut sum_cr = 0f32;
            let mut sum_c_weight = 0f32;
            let mut spatial_index = 0usize;
            for dy in -1isize..=1 {
                let ny = (y as isize + dy).clamp(0, height as isize - 1) as usize;
                for dx in -1isize..=1 {
                    let nx = (x as isize + dx).clamp(0, width as isize - 1) as usize;
                    let spatial = spatial_weights[spatial_index];
                    spatial_index += 1;
                    let ni = ny * width + nx;
                    if alpha[ni] <= 0.0 {
                        continue;
                    }
                    let neighbor = ycc[ni];
                    let dy_range = center[0] - neighbor[0];
                    let wy = spatial * (-(dy_range * dy_range) / twice_s_y_sq).exp();
                    sum_y += neighbor[0] * wy;
                    sum_y_weight += wy;
                    let dcb = center[1] - neighbor[1];
                    let dcr = center[2] - neighbor[2];
                    let chroma_distance = dcb * dcb + dcr * dcr;
                    let wc = spatial * (-chroma_distance / twice_s_c_sq).exp();
                    sum_cb += neighbor[1] * wc;
                    sum_cr += neighbor[2] * wc;
                    sum_c_weight += wc;
                }
            }
            let filtered_y = if sum_y_weight > 0.0 {
                sum_y / sum_y_weight
            } else {
                center[0]
            };
            let filtered_cb = if sum_c_weight > 0.0 {
                sum_cb / sum_c_weight
            } else {
                center[1]
            };
            let filtered_cr = if sum_c_weight > 0.0 {
                sum_cr / sum_c_weight
            } else {
                center[2]
            };
            let y_new = center[0] + (filtered_y - center[0]) * luminance;
            let cb_new = center[1] + (filtered_cb - center[1]) * chroma;
            let cr_new = center[2] + (filtered_cr - center[2]) * chroma;
            let r = (y_new + 1.5748 * cr_new).clamp(0.0, 1.0);
            let b = (y_new + 1.8556 * cb_new).clamp(0.0, 1.0);
            let g = ((y_new - 0.2126 * r - 0.0722 * b) / 0.7152).clamp(0.0, 1.0);
            *destination = LinRgba {
                r: r * a,
                g: g * a,
                b: b * a,
                a,
            };
        }
    });
    out
}

/// Débruitage bilatéral classique RTC-08 sur une grille RGBA8.
///
/// Version paramétrée (luminance, chroma, détail dans `[0, 1]`, rayon 1
/// « Rapide »), alpha strictement conservé et pixels transparents ignorés.
pub fn denoise_rtc08_grid(
    grid: &TileGrid,
    width: u32,
    height: u32,
    luminance: f32,
    chroma: f32,
    detail: f32,
) -> TileGrid {
    if width == 0 || height == 0 {
        return TileGrid::new(width, height);
    }
    let Some(count) = pixel_count(width, height) else {
        return TileGrid::new(width, height);
    };
    let pixels = dense_pixels(grid, width, height);
    if pixels.len() < count {
        return TileGrid::new(width, height);
    }
    let filtered = rtc08_denoise_linear(
        &pixels,
        width as usize,
        height as usize,
        luminance,
        chroma,
        detail,
    );
    TileGrid::from_fn(width, height, |x, y| {
        let index = y as usize * width as usize + x as usize;
        if pixels[index].a == 0 {
            Rgba8::TRANSPARENT
        } else {
            Rgba8::from_linear_premultiplied(filtered[index])
        }
    })
}

/// Rééchantillonnage Lanczos-3 séparable en linéaire prémultiplié.
fn lanczos_resample_linear(
    source: &[LinRgba],
    width: usize,
    height: usize,
    out_width: usize,
    out_height: usize,
    factor: f32,
) -> Vec<LinRgba> {
    let mut x_weights: Vec<Vec<(usize, f32)>> = Vec::with_capacity(out_width);
    for x in 0..out_width {
        let coordinate = (x as f32 + 0.5) / factor - 0.5;
        let base = coordinate.floor() as i32;
        let mut taps: Vec<(usize, f32)> = Vec::with_capacity(6);
        let mut sum = 0f32;
        for offset in -2..=3 {
            let source_x = base + offset;
            let weight = lanczos3_kernel(coordinate - source_x as f32);
            if weight.abs() < 1e-8 {
                continue;
            }
            let clamped = source_x.clamp(0, width as i32 - 1) as usize;
            if let Some(existing) = taps.iter_mut().find(|(index, _)| *index == clamped) {
                existing.1 += weight;
            } else {
                taps.push((clamped, weight));
            }
            sum += weight;
        }
        if sum.abs() > 1e-8 {
            for (_, weight) in &mut taps {
                *weight /= sum;
            }
        }
        x_weights.push(taps);
    }
    let mut y_weights: Vec<Vec<(usize, f32)>> = Vec::with_capacity(out_height);
    for y in 0..out_height {
        let coordinate = (y as f32 + 0.5) / factor - 0.5;
        let base = coordinate.floor() as i32;
        let mut taps: Vec<(usize, f32)> = Vec::with_capacity(6);
        let mut sum = 0f32;
        for offset in -2..=3 {
            let source_y = base + offset;
            let weight = lanczos3_kernel(coordinate - source_y as f32);
            if weight.abs() < 1e-8 {
                continue;
            }
            let clamped = source_y.clamp(0, height as i32 - 1) as usize;
            if let Some(existing) = taps.iter_mut().find(|(index, _)| *index == clamped) {
                existing.1 += weight;
            } else {
                taps.push((clamped, weight));
            }
            sum += weight;
        }
        if sum.abs() > 1e-8 {
            for (_, weight) in &mut taps {
                *weight /= sum;
            }
        }
        y_weights.push(taps);
    }

    let mut intermediate = vec![LinRgba::TRANSPARENT; out_width * height];
    parallel_rows_mut(&mut intermediate, out_width, 8, |y, row| {
        let source_row = &source[y * width..][..width];
        for (ox, destination) in row.iter_mut().enumerate() {
            let mut r = 0f32;
            let mut g = 0f32;
            let mut b = 0f32;
            let mut a = 0f32;
            for &(sx, weight) in &x_weights[ox] {
                let sample = source_row[sx];
                r += sample.r * weight;
                g += sample.g * weight;
                b += sample.b * weight;
                a += sample.a * weight;
            }
            *destination = LinRgba { r, g, b, a };
        }
    });
    let mut out = vec![LinRgba::TRANSPARENT; out_width * out_height];
    parallel_rows_mut(&mut out, out_width, 8, |oy, row| {
        for (ox, destination) in row.iter_mut().enumerate() {
            let mut r = 0f32;
            let mut g = 0f32;
            let mut b = 0f32;
            let mut a = 0f32;
            for &(sy, weight) in &y_weights[oy] {
                let sample = intermediate[sy * out_width + ox];
                r += sample.r * weight;
                g += sample.g * weight;
                b += sample.b * weight;
                a += sample.a * weight;
            }
            let alpha = a.clamp(0.0, 1.0);
            if alpha <= 1e-6 {
                *destination = LinRgba::TRANSPARENT;
                continue;
            }
            *destination = LinRgba {
                r: r.clamp(0.0, alpha),
                g: g.clamp(0.0, alpha),
                b: b.clamp(0.0, alpha),
                a: alpha,
            };
        }
    });
    out
}

/// Renforcement léger de luminance après agrandissement (masque flou borné).
fn unsharp_light_linear(pixels: &mut [LinRgba], width: usize, height: usize) {
    let total = width * height;
    if total == 0 || width == 0 || height == 0 {
        return;
    }
    let mut luma = vec![-1f32; total];
    parallel_rows_mut(&mut luma, width, 16, |y, row| {
        let base = y * width;
        for (x, slot) in row.iter_mut().enumerate() {
            let pixel = pixels[base + x];
            if pixel.a > 0.0 {
                let inverse = 1.0 / pixel.a;
                let r = pixel.r * inverse;
                let g = pixel.g * inverse;
                let b = pixel.b * inverse;
                *slot = linear_luminance(r, g, b);
            }
        }
    });
    let sigma = 0.6f32;
    let radius = 2i32;
    let mut spatial_weights = [0f32; 25];
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let index = ((dy + radius) * 5 + (dx + radius)) as usize;
            spatial_weights[index] = (-((dx * dx + dy * dy) as f32) / (2.0 * sigma * sigma)).exp();
        }
    }
    let mut blurred = vec![0f32; total];
    parallel_rows_mut(&mut blurred, width, 8, |y, row| {
        for (x, slot) in row.iter_mut().enumerate() {
            let mut sum = 0f32;
            let mut sum_weight = 0f32;
            for dy in -radius..=radius {
                let ny = (y as i32 + dy).clamp(0, height as i32 - 1) as usize;
                for dx in -radius..=radius {
                    let nx = (x as i32 + dx).clamp(0, width as i32 - 1) as usize;
                    let ni = ny * width + nx;
                    if luma[ni] < 0.0 {
                        continue;
                    }
                    let spatial = spatial_weights[((dy + radius) * 5 + (dx + radius)) as usize];
                    sum += luma[ni] * spatial;
                    sum_weight += spatial;
                }
            }
            if sum_weight > 0.0 {
                *slot = sum / sum_weight;
            }
        }
    });
    let amount = 0.25f32;
    parallel_rows_mut(pixels, width, 16, |y, row| {
        for (x, slot) in row.iter_mut().enumerate() {
            let index = y * width + x;
            let pixel = *slot;
            if pixel.a <= 0.0 {
                continue;
            }
            let original_luma = luma[index];
            let blur = blurred[index];
            let mut min_neighbor = f32::INFINITY;
            let mut max_neighbor = f32::NEG_INFINITY;
            for dy in -1isize..=1 {
                let ny = (y as isize + dy).clamp(0, height as isize - 1) as usize;
                for dx in -1isize..=1 {
                    let nx = (x as isize + dx).clamp(0, width as isize - 1) as usize;
                    let ni = ny * width + nx;
                    if luma[ni] >= 0.0 {
                        min_neighbor = min_neighbor.min(luma[ni]);
                        max_neighbor = max_neighbor.max(luma[ni]);
                    }
                }
            }
            if !min_neighbor.is_finite() || !max_neighbor.is_finite() {
                continue;
            }
            let detail = original_luma - blur;
            let target = (original_luma + amount * detail).clamp(min_neighbor, max_neighbor);
            let scale = if original_luma > 1e-5 {
                target / original_luma
            } else {
                1.0
            };
            let inverse = 1.0 / pixel.a;
            let r = (pixel.r * inverse * scale).clamp(0.0, 1.0);
            let g = (pixel.g * inverse * scale).clamp(0.0, 1.0);
            let b = (pixel.b * inverse * scale).clamp(0.0, 1.0);
            *slot = LinRgba {
                r: r * pixel.a,
                g: g * pixel.a,
                b: b * pixel.a,
                a: pixel.a,
            };
        }
    });
}

/// Moteur de super-résolution classique (M8) ou serveur (M11).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SuperResolutionEngine {
    /// Algorithme classique local déterministe M8.
    #[default]
    Local,
    /// Moteur serveur, indisponible en M8 (aucun appel réseau).
    Server,
}

/// Options de super-résolution (AIM-01).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SuperResolutionOptions {
    /// Facteur du catalogue : `1.5`, `2`, `3` ou `4` (défaut `2`).
    pub factor: f32,
    /// Applique le débruitage léger RTC-08 `Rapide` avant agrandissement.
    pub denoise: bool,
    /// Conservé pour compatibilité M11 ; sans effet en M8.
    pub face: bool,
    /// Moteur local classique ou serveur refusé en M8.
    pub engine: SuperResolutionEngine,
}

impl Default for SuperResolutionOptions {
    fn default() -> Self {
        Self {
            factor: 2.0,
            denoise: true,
            face: true,
            engine: SuperResolutionEngine::Local,
        }
    }
}

impl SuperResolutionOptions {
    /// Ramène un facteur invalide/non fini au défaut `×2`.
    pub fn sanitized(self) -> Self {
        const FACTORS: [f32; 4] = [1.5, 2.0, 3.0, 4.0];
        let factor = if self.factor.is_finite()
            && FACTORS
                .iter()
                .any(|allowed| (self.factor - allowed).abs() <= 1e-3)
        {
            self.factor
        } else {
            2.0
        };
        Self { factor, ..self }
    }
}

/// Erreurs typées de la super-résolution classique.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SuperResolutionError {
    /// Dimensions source nulles ou tampon vide.
    EmptyInput,
    /// La sortie dépasse le garde-fou mémoire de 100 MP.
    TooLarge {
        /// Largeur de sortie demandée.
        width: u32,
        /// Hauteur de sortie demandée.
        height: u32,
        /// Nombre de pixels de sortie (borné si débordement).
        pixels: u64,
    },
    /// Le moteur serveur est refusé en M8.
    ServerUnavailable,
}

impl std::fmt::Display for SuperResolutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyInput => write!(f, "image source vide"),
            Self::TooLarge {
                width,
                height,
                pixels,
            } => write!(
                f,
                "sortie {width}×{height} ({pixels} pixels) au-delà du garde-fou 100 MP"
            ),
            Self::ServerUnavailable => {
                write!(f, "moteur serveur indisponible en M8 (aucun appel réseau)")
            }
        }
    }
}

impl std::error::Error for SuperResolutionError {}

/// Valide la super-résolution et renvoie `(largeur, hauteur, facteur)`.
pub fn super_resolution_layout(
    width: u32,
    height: u32,
    options: SuperResolutionOptions,
) -> Result<(u32, u32, f32), SuperResolutionError> {
    if width == 0 || height == 0 {
        return Err(SuperResolutionError::EmptyInput);
    }
    let options = options.sanitized();
    if options.engine == SuperResolutionEngine::Server {
        return Err(SuperResolutionError::ServerUnavailable);
    }
    let factor = options.factor;
    let out_width_f = (width as f64 * factor as f64).round();
    let out_height_f = (height as f64 * factor as f64).round();
    if out_width_f > u32::MAX as f64 || out_height_f > u32::MAX as f64 {
        return Err(SuperResolutionError::TooLarge {
            width: u32::MAX,
            height: u32::MAX,
            pixels: u64::MAX,
        });
    }
    let out_width = out_width_f.max(1.0) as u32;
    let out_height = out_height_f.max(1.0) as u32;
    let pixels = (out_width as u64).saturating_mul(out_height as u64);
    if pixels > MAX_SUPER_RESOLUTION_PIXELS || pixel_count(out_width, out_height).is_none() {
        return Err(SuperResolutionError::TooLarge {
            width: out_width,
            height: out_height,
            pixels,
        });
    }
    Ok((out_width, out_height, factor))
}

/// Super-résolution classique déterministe M8 (AIM-01).
///
/// Valide facteur et garde-fou 100 MP, applique éventuellement le débruitage
/// RTC-08 `Rapide` (luminance 0,15, chroma 0,20, détail 0,7), rééchantillonne
/// par Lanczos-3 séparable en linéaire prémultiplié puis applique un léger
/// masque flou de luminance borné. `face` est ignoré sans erreur et
/// `engine = Server` est refusé par [`SuperResolutionError::ServerUnavailable`].
pub fn super_resolution_grid(
    grid: &TileGrid,
    width: u32,
    height: u32,
    options: SuperResolutionOptions,
) -> Result<TileGrid, SuperResolutionError> {
    let (out_width, out_height, factor) = super_resolution_layout(width, height, options)?;
    let options = options.sanitized();
    let pixels = dense_pixels(grid, width, height);
    if pixels.len() < width as usize * height as usize {
        return Err(SuperResolutionError::EmptyInput);
    }
    let source_linear = if options.denoise {
        rtc08_denoise_linear(&pixels, width as usize, height as usize, 0.15, 0.20, 0.7)
    } else {
        pixels
            .iter()
            .map(|pixel| pixel.to_linear_premultiplied())
            .collect()
    };
    let mut resampled = lanczos_resample_linear(
        &source_linear,
        width as usize,
        height as usize,
        out_width as usize,
        out_height as usize,
        factor,
    );
    unsharp_light_linear(&mut resampled, out_width as usize, out_height as usize);
    let out_width_usize = out_width as usize;
    let out_height_usize = out_height as usize;
    let mut encoded = vec![Rgba8::TRANSPARENT; out_width_usize * out_height_usize];
    parallel_rows_mut(&mut encoded, out_width_usize, 16, |y, row| {
        let base = y * out_width_usize;
        for (x, destination) in row.iter_mut().enumerate() {
            *destination = Rgba8::from_linear_premultiplied(resampled[base + x]);
        }
    });
    Ok(grid_from_dense(out_width, out_height, &encoded))
}

/// Super-résolution avec les options par défaut (`×2`, débruitage actif).
pub fn super_resolution_grid_default(
    grid: &TileGrid,
    width: u32,
    height: u32,
) -> Result<TileGrid, SuperResolutionError> {
    super_resolution_grid(grid, width, height, SuperResolutionOptions::default())
}

/// Méthode de rééchantillonnage pour l'agrandissement classique.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UpscaleMode {
    /// Plus proche voisin : réplique exactement chaque pixel source.
    #[default]
    Nearest,
    /// Bilinéaire : interpolation en linéaire prémultiplié, bords bornés.
    Bilinear,
    /// Lanczos-3 séparable en linéaire prémultiplié, bords clampés.
    Lanczos,
}

/// Calcule les dimensions de sortie et le facteur borné.
///
/// Un facteur nul vaut 1 (identité de taille) et un facteur supérieur à 16
/// est borné à 16 pour garder un coût mémoire raisonnable. Un débordement de
/// dimensions renvoie `None`.
fn upscale_layout(width: u32, height: u32, factor: u32) -> Option<(u32, u32, u32)> {
    let factor = if factor == 0 { 1 } else { factor.min(16) };
    let out_width = width.checked_mul(factor)?;
    let out_height = height.checked_mul(factor)?;
    pixel_count(out_width, out_height)?;
    Some((out_width, out_height, factor))
}

/// Agrandit une grille avec la méthode choisie.
///
/// Les dimensions de sortie valent `width × factor` et `height × factor`. Un
/// facteur `0` est ramené à `1` (copie de même taille) et un facteur supérieur
/// à 16 est borné à 16. Un débordement de dimensions renvoie une grille `0 × 0`.
/// Une zone source de dimension nulle renvoie une grille vide de dimensions
/// de sortie cohérentes (`0` sur l'axe nul).
///
/// - [`UpscaleMode::Nearest`] : chaque pixel de sortie lit le pixel source
///   `(x / factor, y / factor)`, sans interpolation ;
/// - [`UpscaleMode::Bilinear`] : centre de pixel source
///   `(x + 0,5) / factor − 0,5` borné aux limites, interpolation bilinéaire en
///   linéaire prémultiplié (`Rgba8::to_linear_premultiplied`), coins hors zone
///   transparents. Une image opaque unie reste exactement inchangée.
///
/// Les pixels transparents restent transparents et l'alpha est interpolé de
/// façon prémultipliée en mode bilinéaire.
pub fn upscale_grid(
    grid: &TileGrid,
    width: u32,
    height: u32,
    factor: u32,
    mode: UpscaleMode,
) -> TileGrid {
    let Some((out_width, out_height, factor)) = upscale_layout(width, height, factor) else {
        return TileGrid::new(0, 0);
    };
    if width == 0 || height == 0 || grid.is_empty() {
        return TileGrid::new(out_width, out_height);
    }
    let source = dense_pixels(grid, width, height);
    let stride = width as usize;
    let source_ok = source.len() >= stride.saturating_mul(height as usize);
    if !source_ok {
        return TileGrid::new(out_width, out_height);
    }

    match mode {
        UpscaleMode::Nearest => {
            let factor = factor.max(1);
            TileGrid::from_fn(out_width, out_height, |x, y| {
                let sx = (x / factor).min(width - 1);
                let sy = (y / factor).min(height - 1);
                source
                    .get(sy as usize * stride + sx as usize)
                    .copied()
                    .unwrap_or(Rgba8::TRANSPARENT)
            })
        }
        UpscaleMode::Bilinear => {
            let factor_f = factor as f32;
            let max_x = (width - 1) as f32;
            let max_y = (height - 1) as f32;
            TileGrid::from_fn(out_width, out_height, |x, y| {
                let sx = ((x as f32 + 0.5) / factor_f - 0.5).clamp(0.0, max_x);
                let sy = ((y as f32 + 0.5) / factor_f - 0.5).clamp(0.0, max_y);
                let x0 = sx.floor() as u32;
                let y0 = sy.floor() as u32;
                let x1 = (x0 + 1).min(width - 1);
                let y1 = (y0 + 1).min(height - 1);
                let tx = sx - x0 as f32;
                let ty = sy - y0 as f32;
                let weights = [
                    (1.0 - tx) * (1.0 - ty),
                    tx * (1.0 - ty),
                    (1.0 - tx) * ty,
                    tx * ty,
                ];
                let coordinates = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];
                let mut r = 0f32;
                let mut g = 0f32;
                let mut b = 0f32;
                let mut a = 0f32;
                for (weight, (px, py)) in weights.iter().zip(coordinates) {
                    if *weight <= 0.0 {
                        continue;
                    }
                    let sample = source[py as usize * stride + px as usize];
                    if sample.a == 0 {
                        continue;
                    }
                    let linear = sample.to_linear_premultiplied();
                    r += linear.r * weight;
                    g += linear.g * weight;
                    b += linear.b * weight;
                    a += linear.a * weight;
                }
                Rgba8::from_linear_premultiplied(LinRgba { r, g, b, a })
            })
        }
        UpscaleMode::Lanczos => {
            let source_linear: Vec<LinRgba> = source
                .iter()
                .map(|pixel| pixel.to_linear_premultiplied())
                .collect();
            let resampled = lanczos_resample_linear(
                &source_linear,
                width as usize,
                height as usize,
                out_width as usize,
                out_height as usize,
                factor as f32,
            );
            TileGrid::from_fn(out_width, out_height, |x, y| {
                let index = y as usize * out_width as usize + x as usize;
                Rgba8::from_linear_premultiplied(resampled[index])
            })
        }
    }
}

/// Agrandissement au plus proche voisin (voir [`upscale_grid`]).
pub fn upscale_nearest(grid: &TileGrid, width: u32, height: u32, factor: u32) -> TileGrid {
    upscale_grid(grid, width, height, factor, UpscaleMode::Nearest)
}

/// Agrandissement bilinéaire en linéaire prémultiplié (voir [`upscale_grid`]).
pub fn upscale_bilinear(grid: &TileGrid, width: u32, height: u32, factor: u32) -> TileGrid {
    upscale_grid(grid, width, height, factor, UpscaleMode::Bilinear)
}

/// Agrandissement Lanczos-3 en linéaire prémultiplié (voir [`upscale_grid`]).
pub fn upscale_lanczos(grid: &TileGrid, width: u32, height: u32, factor: u32) -> TileGrid {
    upscale_grid(grid, width, height, factor, UpscaleMode::Lanczos)
}

/// Agrandissement avec choix explicite du mode via un booléen.
///
/// `bilinear == false` utilise le plus proche voisin ; `bilinear == true`
/// utilise l'interpolation bilinéaire. Voir [`upscale_grid`] pour les bornes et
/// conventions.
pub fn upscale_nearest_or_bilinear(
    grid: &TileGrid,
    width: u32,
    height: u32,
    factor: u32,
    bilinear: bool,
) -> TileGrid {
    let mode = if bilinear {
        UpscaleMode::Bilinear
    } else {
        UpscaleMode::Nearest
    };
    upscale_grid(grid, width, height, factor, mode)
}
