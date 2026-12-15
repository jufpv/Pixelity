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
//!   global, aucun parallélisme. Une même entrée donne exactement la même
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

use std::collections::VecDeque;

use crate::color::{LinRgba, Rgba8};
use crate::geom::Rect;
use crate::tile::TileGrid;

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

/// Seuil de magnitude au carré des gradients retenus pour le redressement.
const EDGE_THRESHOLD_SQUARED: f32 = 64.0;

/// Nombre maximal de pixels d'une grille sans débordement ni index hors
/// bornes par les API de pixels exprimées en `i32`.
fn pixel_count(width: u32, height: u32) -> Option<usize> {
    if width > i32::MAX as u32 || height > i32::MAX as u32 {
        return None;
    }
    (width as usize).checked_mul(height as usize)
}

/// Lit la zone demandée dans un tampon dense ligne par ligne.
///
/// Une zone de taille nulle ou démesurée renvoie un tampon vide.
fn dense_pixels(grid: &TileGrid, width: u32, height: u32) -> Vec<Rgba8> {
    let Some(count) = pixel_count(width, height) else {
        return Vec::new();
    };
    let mut pixels = Vec::with_capacity(count);
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            pixels.push(grid.get(x, y));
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
    TileGrid::from_fn(width, height, |x, y| {
        pixels
            .get(y as usize * stride + x as usize)
            .copied()
            .unwrap_or(Rgba8::TRANSPARENT)
    })
}

/// Luminance Rec. 709 normalisée dans `[0, 1]` d'un pixel sRGB droit.
fn pixel_luminance(pixel: Rgba8) -> f32 {
    (LUMA_R * pixel.r as f32 + LUMA_G * pixel.g as f32 + LUMA_B * pixel.b as f32) / 255.0
}

/// Lissage boîte séparable de la luminance pondérée par l'alpha.
///
/// Sert de pré-traitement au détecteur d'orientation : la diffusion isotrope
/// de rayon 2 atténue l'escalier d'échantillonnage des contours obliques sans
/// déplacer leur orientation dominante. Les bords sont répliqués et les pixels
/// transparents contribuent un poids nul.
fn blurred_luminance(pixels: &[Rgba8], width: u32, height: u32, radius: u32) -> Vec<f32> {
    let w = width as usize;
    let h = height as usize;
    let mut values = vec![0f32; w * h];
    let mut weights = vec![0f32; w * h];
    for (index, pixel) in pixels.iter().enumerate() {
        if pixel.a != 0 {
            let alpha = pixel.a as f32 / 255.0;
            values[index] = pixel_luminance(*pixel) * alpha;
            weights[index] = alpha;
        }
    }
    let radius = radius as i32;
    let mut horizontal_values = vec![0f32; w * h];
    let mut horizontal_weights = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut value_sum = 0f32;
            let mut weight_sum = 0f32;
            for offset in -radius..=radius {
                let nx = (x as i32 + offset).clamp(0, w as i32 - 1) as usize;
                value_sum += values[y * w + nx];
                weight_sum += weights[y * w + nx];
            }
            horizontal_values[y * w + x] = value_sum;
            horizontal_weights[y * w + x] = weight_sum;
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut value_sum = 0f32;
            let mut weight_sum = 0f32;
            for offset in -radius..=radius {
                let ny = (y as i32 + offset).clamp(0, h as i32 - 1) as usize;
                value_sum += horizontal_values[ny * w + x];
                weight_sum += horizontal_weights[ny * w + x];
            }
            if weight_sum > EPSILON {
                out[y * w + x] = value_sum / weight_sum;
            }
        }
    }
    out
}

/// Applique une zone morte centrée sur zéro et neutralise les non-finis.
fn deadband(value: f32, threshold: f32) -> f32 {
    if !value.is_finite() || value.abs() < threshold {
        0.0
    } else {
        value
    }
}

/// Percentile d'un histogramme de luminance à 256 classes.
///
/// `fraction` est bornée à `[0, 1]`. Un histogramme vide renvoie `0.5`.
fn histogram_percentile(histogram: &[u64; 256], total: u64, fraction: f32) -> f32 {
    if total == 0 {
        return 0.5;
    }
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let target = fraction as f64 * (total as f64 - 1.0);
    let mut accumulated = 0u64;
    for (value, count) in histogram.iter().enumerate() {
        accumulated = accumulated.saturating_add(*count);
        if accumulated as f64 > target {
            return value as f32 / 255.0;
        }
    }
    1.0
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
    /// Point noir d'entrée recommandé (niveau normalisé), borné à
    /// `[0.0, 0.25]`.
    pub black_point: f32,
    /// Point blanc d'entrée recommandé (niveau normalisé), borné à
    /// `[0.75, 1.0]`.
    pub white_point: f32,
    /// Luminance moyenne observée dans `[0.0, 1.0]` (0 si aucune donnée).
    pub mean_luminance: f32,
    /// Nombre de pixels visibles (alpha non nul) analysés.
    pub sample_count: u64,
}

impl AutoEnhancement {
    /// Suggestion neutre (aucune correction) et compteur nul.
    pub const fn neutral() -> Self {
        Self {
            exposure: 0.0,
            contrast: 0.0,
            saturation: 0.0,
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
            && self.black_point == 0.0
            && self.white_point == 1.0
    }
}

impl Default for AutoEnhancement {
    fn default() -> Self {
        Self::neutral()
    }
}

/// Analyse l'image et propose une amélioration tonale automatique bornée.
///
/// L'analyse travaille sur tous les pixels visibles de la zone
/// `width × height` (pixels d'alpha nul ignorés) :
///
/// - l'histogramme de luminance sRGB (Rec. 709) fournit la moyenne et les
///   percentiles robustes 2 % / 98 % ;
/// - l'exposition vise une luminance moyenne de `0,5` (`log2(0,5 / moyenne)`),
///   bornée à ±2 EV avec une zone morte de 0,05 EV ;
/// - le contraste augmente lorsque la plage dynamique 2–98 % est inférieure à
///   0,85, sans jamais imposer de réduction ;
/// - le point noir suit le percentile bas (marge de 0,02) et le point blanc le
///   percentile haut (marge de 0,02), avec les bornes documentées ;
/// - la saturation est ajustée modérément vers une chroma moyenne de 0,18 et
///   reste nulle sur une image déjà neutre en couleur (chroma < 0,015).
///
/// Une image sans pixel visible renvoie [`AutoEnhancement::neutral`].
pub fn analyze_auto_enhance(grid: &TileGrid, width: u32, height: u32) -> AutoEnhancement {
    let pixels = dense_pixels(grid, width, height);
    let mut histogram = [0u64; 256];
    let mut total = 0u64;
    let mut sum_luma = 0f64;
    let mut sum_chroma = 0f64;

    for pixel in pixels {
        if pixel.a == 0 {
            continue;
        }
        let r = pixel.r as f32;
        let g = pixel.g as f32;
        let b = pixel.b as f32;
        let luma = pixel_luminance(pixel);
        let bin = (luma * 255.0).round().clamp(0.0, 255.0) as usize;
        histogram[bin] = histogram[bin].saturating_add(1);
        total = total.saturating_add(1);
        sum_luma += luma as f64;
        let maximum = r.max(g).max(b);
        let minimum = r.min(g).min(b);
        sum_chroma += ((maximum - minimum) / 255.0) as f64;
    }

    if total == 0 {
        return AutoEnhancement::neutral();
    }

    let count = total as f64;
    let mean_luma = (sum_luma / count).clamp(0.0, 1.0) as f32;
    let mean_chroma = (sum_chroma / count).clamp(0.0, 1.0) as f32;
    let low = histogram_percentile(&histogram, total, 0.02);
    let high = histogram_percentile(&histogram, total, 0.98);

    let exposure_raw = if mean_luma <= 0.005 {
        2.0
    } else {
        (0.5 / mean_luma).log2()
    };
    let exposure = deadband(exposure_raw, 0.05).clamp(-2.0, 2.0);

    let dynamic_range = (high - low).max(0.0);
    let contrast_raw = if dynamic_range >= 0.85 {
        0.0
    } else {
        ((0.85 - dynamic_range) / 0.85) * 0.9
    };
    let contrast = deadband(contrast_raw, 0.04).clamp(0.0, 1.0);

    let black_raw = if low > 0.02 { low - 0.02 } else { 0.0 };
    let black_point = deadband(black_raw, 0.015).clamp(0.0, 0.25);

    let white_raw = if high >= 0.97 { 1.0 } else { high + 0.02 };
    let white_point = if white_raw >= 0.985 {
        1.0
    } else {
        white_raw.clamp(0.75, 1.0)
    };

    let saturation_raw = if mean_chroma < 0.015 {
        0.0
    } else {
        0.18 - mean_chroma
    };
    let saturation = deadband(saturation_raw, 0.03).clamp(-0.2, 0.3);

    AutoEnhancement {
        exposure,
        contrast,
        saturation,
        black_point,
        white_point,
        mean_luminance: mean_luma,
        sample_count: total,
    }
}

/// Estime l'angle de redressement automatique en degrés.
///
/// La méthode classique calcule les gradients de luminance par opérateur de
/// Sobel sur le voisinage 3 × 3 (les contours touchant un pixel transparent
/// sont ignorés), puis agrège les orientations dominantes dans un histogramme
/// vectoriel d'ordre 4 : `(cos 4θ, sin 4θ)`. Cette représentation identifie
/// les orientations modulo 90°, ce qui renforce ensemble les arêtes
/// horizontales et verticales d'une image penchée d'un même angle.
///
/// La convention de signe suit celle de [`crate::crop::CropSpec`] et de
/// l'interface de redressement : un angle **positif** redresse une image dont
/// l'horizon descend vers la droite (rotation horaire à l'écran), et un angle
/// négatif redresse un horizon qui monte vers la droite. Le résultat est
/// borné à `[-45, 45]` degrés ; une image uniforme, trop petite (< 3 × 3),
/// vide ou sans contour significatif renvoie `0.0`.
pub fn detect_straighten_angle(grid: &TileGrid, width: u32, height: u32) -> f32 {
    if width < 3 || height < 3 || pixel_count(width, height).is_none() {
        return 0.0;
    }
    let pixels = dense_pixels(grid, width, height);
    if pixels.is_empty() {
        return 0.0;
    }
    let w = width as usize;
    let h = height as usize;

    // Luminance 0..255 légèrement diffusée pour fiabiliser l'orientation des
    // contours obliques échantillonnés (escalier d'un pixel).
    let lumas = blurred_luminance(&pixels, width, height, 2)
        .into_iter()
        .map(|value| value * 255.0)
        .collect::<Vec<f32>>();

    let mut sum_cos = 0f64;
    let mut sum_sin = 0f64;

    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let center = pixels[y * w + x];
            if center.a == 0 {
                continue;
            }
            let mut min_alpha = 255u8;
            for oy in 0..3 {
                let row = (y + oy - 1) * w;
                for ox in 0..3 {
                    let alpha = pixels[row + x + ox - 1].a;
                    if alpha < min_alpha {
                        min_alpha = alpha;
                    }
                }
            }
            if min_alpha == 0 {
                continue;
            }

            let top_left = lumas[(y - 1) * w + (x - 1)];
            let top = lumas[(y - 1) * w + x];
            let top_right = lumas[(y - 1) * w + (x + 1)];
            let left = lumas[y * w + (x - 1)];
            let right = lumas[y * w + (x + 1)];
            let bottom_left = lumas[(y + 1) * w + (x - 1)];
            let bottom = lumas[(y + 1) * w + x];
            let bottom_right = lumas[(y + 1) * w + (x + 1)];

            let gx = -top_left - 2.0 * left - bottom_left + top_right + 2.0 * right + bottom_right;
            let gy = -top_left - 2.0 * top - top_right + bottom_left + 2.0 * bottom + bottom_right;

            let magnitude_squared = gx * gx + gy * gy;
            if magnitude_squared <= EDGE_THRESHOLD_SQUARED {
                continue;
            }
            let inverse = 1.0 / magnitude_squared;
            // Angle du gradient γ : cos 2γ et sin 2γ sans trigonométrie.
            let cos_two = (gx * gx - gy * gy) * inverse;
            let sin_two = (2.0 * gx * gy) * inverse;
            // Passage au double : orientation modulo 90° (ordre 4).
            let cos_four = cos_two * cos_two - sin_two * sin_two;
            let sin_four = 2.0 * sin_two * cos_two;
            let weight = magnitude_squared.sqrt() * (min_alpha as f32 / 255.0);
            sum_cos += (cos_four * weight) as f64;
            sum_sin += (sin_four * weight) as f64;
        }
    }

    if sum_cos * sum_cos + sum_sin * sum_sin <= f64::EPSILON {
        return 0.0;
    }

    let angle = (sum_sin.atan2(sum_cos) * 0.25).to_degrees() as f32;
    let angle = if angle.is_finite() {
        angle.clamp(-45.0, 45.0)
    } else {
        0.0
    };
    if angle.abs() < 0.05 {
        0.0
    } else {
        angle
    }
}

/// Boîte englobante des pixels visibles de l'image.
///
/// Un pixel est considéré comme contenu dès que son canal alpha est non nul
/// (alpha partiel compris). La boîte renvoyée est **serrée**, exprimée en
/// pixels du document et bornée à la zone `width × height`.
///
/// Si l'image est entièrement transparente, vide ou de dimensions nulles, la
/// fonction renvoie le rectangle complet `Rect::from_size(width, height)` :
/// l'appelant peut ainsi appliquer un recadrage identité sans traitement
/// particulier.
pub fn auto_crop_bounds(grid: &TileGrid, width: u32, height: u32) -> Rect {
    if width == 0 || height == 0 || pixel_count(width, height).is_none() {
        return Rect::from_size(width, height);
    }
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for y in 0..height {
        for x in 0..width {
            if grid.get(x as i32, y as i32).a != 0 {
                if !found {
                    min_x = x;
                    min_y = y;
                    max_x = x;
                    max_y = y;
                    found = true;
                } else {
                    if x < min_x {
                        min_x = x;
                    }
                    if y < min_y {
                        min_y = y;
                    }
                    if x > max_x {
                        max_x = x;
                    }
                    if y > max_y {
                        max_y = y;
                    }
                }
            }
        }
    }

    if !found {
        Rect::from_size(width, height)
    } else {
        Rect::new(
            min_x as i32,
            min_y as i32,
            (max_x - min_x + 1) as i32,
            (max_y - min_y + 1) as i32,
        )
    }
}

/// Distance euclidienne RGB normalisée dans `[0, 1]`.
///
/// Chaque écart de canal est divisé par 255, puis la norme est divisée par
/// `sqrt(3)` : deux couleurs identiques sont à distance 0 et le noir et le
/// blanc sont à distance 1.
fn normalized_color_distance(pixel: Rgba8, reference: [u8; 3]) -> f32 {
    let dr = (pixel.r as f32 - reference[0] as f32) / 255.0;
    let dg = (pixel.g as f32 - reference[1] as f32) / 255.0;
    let db = (pixel.b as f32 - reference[2] as f32) / 255.0;
    ((dr * dr + dg * dg + db * db) / 3.0).sqrt()
}

/// Médiane par canal d'une liste de couleurs de bord.
fn median_border_color(colors: &mut [[u8; 3]]) -> Option<[u8; 3]> {
    if colors.is_empty() {
        return None;
    }
    let middle = colors.len() / 2;
    colors.sort_unstable_by_key(|color| color[0]);
    let red = colors[middle][0];
    colors.sort_unstable_by_key(|color| color[1]);
    let green = colors[middle][1];
    colors.sort_unstable_by_key(|color| color[2]);
    let blue = colors[middle][2];
    Some([red, green, blue])
}

/// Vrai si un pixel appartient au fond d'après la couleur de référence.
///
/// Les pixels transparents sont toujours du fond. Un pixel opaque n'est du
/// fond que si une référence existe et que sa distance RGB normalisée reste
/// dans la tolérance.
fn is_background_pixel(pixel: Rgba8, reference: Option<[u8; 3]>, tolerance: f32) -> bool {
    if pixel.a == 0 {
        return true;
    }
    match reference {
        Some(background) => normalized_color_distance(pixel, background) <= tolerance + EPSILON,
        None => false,
    }
}

/// Masque de détourage du fond vers l'avant-plan, éditable.
///
/// Le masque renvoyé a les dimensions `width × height` et suit la convention
/// des masques de sélection du domaine : le canal `r` (recopié dans `g` et `b`)
/// vaut **255 pour l'avant-plan conservé** et **0 pour le fond retiré**. Un
/// pixel conservé est stocké `Rgba8::rgb(255, 255, 255)` (alpha 255) ; un
/// pixel retiré est transparent (`Rgba8::TRANSPARENT`, absent ou `r = 0`),
/// ce qui permet de lire indifféremment le canal `r` ou la présence de tuile.
///
/// Algorithme classique :
/// 1. la couleur de fond de référence est la médiane par canal des pixels
///    opaques du pourtour (robuste à un objet qui mord une partie du bord) ;
/// 2. un remplissage 4-connexe depuis tous les pixels du bord (transparents
///    ou opaques à distance RGB normalisée `<= tolerance` de la référence)
///    propage le fond à travers les pixels de même couleur ;
/// 3. tout pixel opaque non atteint par le remplissage est conservé (255) ;
///    les pixels transparents sont toujours retirés. Un trou transparent
///    enclavé dans l'objet reste donc retiré.
///
/// `tolerance` est une distance normalisée dans `[0, 1]` (0 = couleur exacte,
/// 1 = tolère tout l'espace RGB) ; une valeur finie hors plage est bornée, une
/// valeur non finie retombe sur `0.1`. Une zone nulle ou démesurée renvoie un
/// masque vide de mêmes dimensions. Si toute l'image est uniforme, le fond
/// remplit tout le canevas et le masque est entièrement retiré (`r = 0`).
pub fn background_mask(grid: &TileGrid, width: u32, height: u32, tolerance: f32) -> TileGrid {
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
    let tolerance = if tolerance.is_finite() {
        tolerance.clamp(0.0, 1.0)
    } else {
        DEFAULT_BACKGROUND_TOLERANCE
    };
    let w = width as usize;

    // Couleur médiane des pixels opaques du pourtour (sans double compte des coins).
    let mut border_colors: Vec<[u8; 3]> = Vec::new();
    let push_border = |x: u32, y: u32, colors: &mut Vec<[u8; 3]>| {
        let pixel = pixels[y as usize * w + x as usize];
        if pixel.a != 0 {
            colors.push([pixel.r, pixel.g, pixel.b]);
        }
    };
    for x in 0..width {
        push_border(x, 0, &mut border_colors);
        if height > 1 {
            push_border(x, height - 1, &mut border_colors);
        }
    }
    for y in 1..height - 1 {
        push_border(0, y, &mut border_colors);
        if width > 1 {
            push_border(width - 1, y, &mut border_colors);
        }
    }
    let reference = median_border_color(&mut border_colors);

    let mut background = vec![false; count];
    let mut queue: VecDeque<(u32, u32)> = VecDeque::new();

    let seed = |x: u32, y: u32, background: &mut Vec<bool>, queue: &mut VecDeque<(u32, u32)>| {
        let index = y as usize * w + x as usize;
        if background[index] {
            return;
        }
        if is_background_pixel(pixels[index], reference, tolerance) {
            background[index] = true;
            queue.push_back((x, y));
        }
    };

    for x in 0..width {
        seed(x, 0, &mut background, &mut queue);
        if height > 1 {
            seed(x, height - 1, &mut background, &mut queue);
        }
    }
    for y in 1..height - 1 {
        seed(0, y, &mut background, &mut queue);
        if width > 1 {
            seed(width - 1, y, &mut background, &mut queue);
        }
    }

    let visit = |x: u32, y: u32, background: &mut Vec<bool>, queue: &mut VecDeque<(u32, u32)>| {
        let index = y as usize * w + x as usize;
        if background[index] {
            return;
        }
        if is_background_pixel(pixels[index], reference, tolerance) {
            background[index] = true;
            queue.push_back((x, y));
        }
    };

    while let Some((x, y)) = queue.pop_front() {
        if x > 0 {
            visit(x - 1, y, &mut background, &mut queue);
        }
        if x + 1 < width {
            visit(x + 1, y, &mut background, &mut queue);
        }
        if y > 0 {
            visit(x, y - 1, &mut background, &mut queue);
        }
        if y + 1 < height {
            visit(x, y + 1, &mut background, &mut queue);
        }
    }

    TileGrid::from_fn(width, height, |x, y| {
        let index = y as usize * w + x as usize;
        let pixel = pixels[index];
        if pixel.a != 0 && !background[index] {
            Rgba8::rgb(255, 255, 255)
        } else {
            Rgba8::TRANSPARENT
        }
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

/// Méthode de rééchantillonnage pour l'agrandissement classique.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UpscaleMode {
    /// Plus proche voisin : réplique exactement chaque pixel source.
    #[default]
    Nearest,
    /// Bilinéaire : interpolation en linéaire prémultiplié, bords bornés.
    Bilinear,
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
