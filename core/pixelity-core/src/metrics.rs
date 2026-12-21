//! Métriques de comparaison d'images : SSIM, ΔE00 et PSNR.
//!
//! Utilisées par les goldens de M3 (`docs/PERFORMANCE.md`). Le calcul est pur,
//! déterministe et sans dépendance : les seuils de parité peuvent être vérifiés
//! en CI sur n'importe quelle plateforme.
//!
//! - **SSIM** : indice structurel global calculé sur la luminance relative, avec
//!   les constantes usuelles `C1 = (0,01·L)²` et `C2 = (0,03·L)²`.
//! - **ΔE00** : différence de couleur CIEDE2000, après conversion sRGB → XYZ
//!   (illuminant D65) → Lab. Moyenne, p95 et maximum.
//! - **PSNR** : sur les canaux RGB, utile pour les différences géométriques.

/// Résultat d'une comparaison.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageMetrics {
    /// Indice structurel `[0, 1]` (1 = identique).
    pub ssim: f64,
    /// Erreur colorimétrique moyenne (CIEDE2000).
    pub delta_e_mean: f64,
    /// Erreur colorimétrique au 95ᵉ centile.
    pub delta_e_p95: f64,
    /// Erreur colorimétrique maximale.
    pub delta_e_max: f64,
    /// Rapport signal/bruit de crête en dB (`∞` si identique).
    pub psnr: f64,
    /// Nombre de pixels comparés.
    pub pixels: usize,
}

/// Compare deux images RGBA8 de mêmes dimensions.
///
/// Retourne `None` si les tampons diffèrent en taille ou sont vides.
pub fn compare(reference: &[u8], candidate: &[u8]) -> Option<ImageMetrics> {
    if reference.len() != candidate.len() || reference.is_empty() || reference.len() % 4 != 0 {
        return None;
    }
    let count = reference.len() / 4;
    let mut reference_luma = Vec::with_capacity(count);
    let mut candidate_luma = Vec::with_capacity(count);
    let mut squared_error = 0f64;
    let mut deltas = Vec::with_capacity(count);
    for index in 0..count {
        let offset = index * 4;
        let a = &reference[offset..offset + 4];
        let b = &candidate[offset..offset + 4];
        reference_luma.push(luma(a[0], a[1], a[2]));
        candidate_luma.push(luma(b[0], b[1], b[2]));
        for channel in 0..3 {
            let difference = a[channel] as f64 - b[channel] as f64;
            squared_error += difference * difference;
        }
        deltas.push(delta_e00(srgb_to_lab(a), srgb_to_lab(b)));
    }
    deltas.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let delta_e_mean = deltas.iter().sum::<f64>() / count as f64;
    let delta_e_p95 = percentile(&deltas, 95.0);
    let delta_e_max = *deltas.last().unwrap_or(&0.0);
    let mse = squared_error / (count as f64 * 3.0);
    let psnr = if mse <= f64::EPSILON {
        f64::INFINITY
    } else {
        10.0 * (255.0 * 255.0 / mse).log10()
    };
    Some(ImageMetrics {
        ssim: ssim(&reference_luma, &candidate_luma),
        delta_e_mean,
        delta_e_p95,
        delta_e_max,
        psnr,
        pixels: count,
    })
}

/// Centile `p` (`0..100`) d'une série triée.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let position = (p / 100.0) * (sorted.len() - 1) as f64;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    if lower == upper {
        sorted[lower]
    } else {
        let weight = position - lower as f64;
        sorted[lower] * (1.0 - weight) + sorted[upper] * weight
    }
}

/// Luminance relative normalisée `[0, 1]` (Rec. 709 sur les valeurs sRGB).
fn luma(r: u8, g: u8, b: u8) -> f64 {
    (0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64) / 255.0
}

/// SSIM global de deux séries de luminance.
pub fn ssim(reference: &[f64], candidate: &[f64]) -> f64 {
    if reference.is_empty() || reference.len() != candidate.len() {
        return 0.0;
    }
    let count = reference.len() as f64;
    let mean_a = reference.iter().sum::<f64>() / count;
    let mean_b = candidate.iter().sum::<f64>() / count;
    let mut variance_a = 0.0;
    let mut variance_b = 0.0;
    let mut covariance = 0.0;
    for (a, b) in reference.iter().zip(candidate) {
        variance_a += (a - mean_a) * (a - mean_a);
        variance_b += (b - mean_b) * (b - mean_b);
        covariance += (a - mean_a) * (b - mean_b);
    }
    // Variance de population (facteur 1/N) : cohérent et stable.
    variance_a /= count;
    variance_b /= count;
    covariance /= count;
    const DYNAMIC_RANGE: f64 = 1.0;
    let c1 = (0.01 * DYNAMIC_RANGE) * (0.01 * DYNAMIC_RANGE);
    let c2 = (0.03 * DYNAMIC_RANGE) * (0.03 * DYNAMIC_RANGE);
    let numerator = (2.0 * mean_a * mean_b + c1) * (2.0 * covariance + c2);
    let denominator = (mean_a * mean_a + mean_b * mean_b + c1) * (variance_a + variance_b + c2);
    if denominator.abs() <= f64::EPSILON {
        1.0
    } else {
        (numerator / denominator).clamp(-1.0, 1.0)
    }
}

/// Conversion sRGB 8 bits → Lab (D65).
pub fn srgb_to_lab(pixel: &[u8]) -> [f64; 3] {
    let r = srgb_channel(pixel[0]);
    let g = srgb_channel(pixel[1]);
    let b = srgb_channel(pixel[2]);
    // sRGB → XYZ (D65).
    let x = r * 0.412_456_4 + g * 0.357_576_1 + b * 0.180_437_5;
    let y = r * 0.212_672_9 + g * 0.715_152_2 + b * 0.072_175;
    let z = r * 0.019_333_9 + g * 0.119_192 + b * 0.950_304_1;
    // Blanc de référence D65.
    let x = x / 0.950_47;
    let z = z / 1.088_83;
    let fx = lab_curve(x);
    let fy = lab_curve(y);
    let fz = lab_curve(z);
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn srgb_channel(value: u8) -> f64 {
    let normalized = value as f64 / 255.0;
    if normalized <= 0.040_45 {
        normalized / 12.92
    } else {
        ((normalized + 0.055) / 1.055).powf(2.4)
    }
}

fn lab_curve(value: f64) -> f64 {
    const EPSILON: f64 = 216.0 / 24_389.0;
    const KAPPA: f64 = 24_389.0 / 27.0;
    if value > EPSILON {
        value.cbrt()
    } else {
        (KAPPA * value + 16.0) / 116.0
    }
}

/// Différence CIEDE2000 entre deux couleurs Lab.
pub fn delta_e00(first: [f64; 3], second: [f64; 3]) -> f64 {
    let [l1, a1, b1] = first;
    let [l2, a2, b2] = second;
    let c1 = (a1 * a1 + b1 * b1).sqrt();
    let c2 = (a2 * a2 + b2 * b2).sqrt();
    let c_mean = (c1 + c2) / 2.0;
    let c_mean_pow7 = c_mean.powi(7);
    const POW25_7: f64 = 6_103_515_625.0; // 25^7
    let g = 0.5 * (1.0 - (c_mean_pow7 / (c_mean_pow7 + POW25_7)).sqrt());
    let a1_prime = a1 * (1.0 + g);
    let a2_prime = a2 * (1.0 + g);
    let c1_prime = (a1_prime * a1_prime + b1 * b1).sqrt();
    let c2_prime = (a2_prime * a2_prime + b2 * b2).sqrt();

    let h1_prime = hue_degrees(b1, a1_prime);
    let h2_prime = hue_degrees(b2, a2_prime);

    let delta_l_prime = l2 - l1;
    let delta_c_prime = c2_prime - c1_prime;
    let delta_h_prime = if c1_prime * c2_prime <= f64::EPSILON {
        0.0
    } else {
        let difference = h2_prime - h1_prime;
        if difference.abs() <= 180.0 {
            difference
        } else if difference > 180.0 {
            difference - 360.0
        } else {
            difference + 360.0
        }
    };
    let delta_big_h_prime =
        2.0 * (c1_prime * c2_prime).sqrt() * (delta_h_prime.to_radians() / 2.0).sin();

    let l_mean = (l1 + l2) / 2.0;
    let c_mean_prime = (c1_prime + c2_prime) / 2.0;
    let h_mean_prime = if c1_prime * c2_prime <= f64::EPSILON {
        h1_prime + h2_prime
    } else if (h1_prime - h2_prime).abs() <= 180.0 {
        (h1_prime + h2_prime) / 2.0
    } else if h1_prime + h2_prime < 360.0 {
        (h1_prime + h2_prime + 360.0) / 2.0
    } else {
        (h1_prime + h2_prime - 360.0) / 2.0
    };

    let t = 1.0 - 0.17 * (h_mean_prime - 30.0).to_radians().cos()
        + 0.24 * (2.0 * h_mean_prime).to_radians().cos()
        + 0.32 * (3.0 * h_mean_prime + 6.0).to_radians().cos()
        - 0.20 * (4.0 * h_mean_prime - 63.0).to_radians().cos();

    let delta_theta = 30.0 * (-((h_mean_prime - 275.0) / 25.0).powi(2)).exp();
    let c_mean_prime_pow7 = c_mean_prime.powi(7);
    let r_c = 2.0 * (c_mean_prime_pow7 / (c_mean_prime_pow7 + POW25_7)).sqrt();
    let s_l = 1.0 + (0.015 * (l_mean - 50.0).powi(2)) / (20.0 + (l_mean - 50.0).powi(2)).sqrt();
    let s_c = 1.0 + 0.045 * c_mean_prime;
    let s_h = 1.0 + 0.015 * c_mean_prime * t;
    let r_t = -r_c * (2.0 * delta_theta).to_radians().sin();

    let l_term = delta_l_prime / s_l;
    let c_term = delta_c_prime / s_c;
    let h_term = delta_big_h_prime / s_h;
    (l_term * l_term + c_term * c_term + h_term * h_term + r_t * c_term * h_term).sqrt()
}

fn hue_degrees(b: f64, a: f64) -> f64 {
    if a.abs() <= f64::EPSILON && b.abs() <= f64::EPSILON {
        return 0.0;
    }
    let degrees = b.atan2(a).to_degrees();
    if degrees < 0.0 {
        degrees + 360.0
    } else {
        degrees
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_identiques() {
        let pixels = vec![
            10, 20, 30, 255, 200, 100, 50, 255, 0, 0, 0, 255, 255, 255, 255, 255,
        ];
        let metrics = compare(&pixels, &pixels).expect("comparaison");
        assert!((metrics.ssim - 1.0).abs() < 1e-12);
        assert!(metrics.delta_e_mean < 1e-9);
        assert_eq!(metrics.delta_e_max, 0.0);
        assert!(metrics.psnr.is_infinite());
        assert_eq!(metrics.pixels, 4);
    }

    #[test]
    fn images_incompatibles() {
        assert!(compare(&[], &[]).is_none());
        assert!(compare(&[1, 2, 3, 4], &[1, 2, 3]).is_none());
        assert!(compare(&[1, 2, 3], &[1, 2, 3]).is_none());
    }

    #[test]
    fn difference_noir_blanc() {
        let black = vec![0u8; 4];
        let white = vec![255u8; 4];
        let metrics = compare(&black, &white).expect("comparaison");
        assert!(metrics.delta_e_mean > 90.0);
        assert!(metrics.psnr < 10.0);
        assert!(metrics.ssim < 0.1);
    }

    #[test]
    fn ciede2000_valeurs_de_reference() {
        // Jeux de test publiés (Sharma et al.) : Lab1, Lab2, ΔE00 attendu.
        let cases = [
            ([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425),
            ([50.0, 3.1571, -77.2803], [50.0, 0.0, -82.7485], 2.8615),
            ([50.0, 2.8361, -74.0200], [50.0, 0.0, -82.7485], 3.4412),
            ([50.0, -1.3802, -84.2814], [50.0, 0.0, -82.7485], 1.0000),
            ([50.0, -1.1848, -84.8006], [50.0, 0.0, -82.7485], 1.0000),
        ];
        for (first, second, expected) in cases {
            let delta = delta_e00(first, second);
            assert!(
                (delta - expected).abs() < 1e-4,
                "ΔE00({first:?}, {second:?}) = {delta}, attendu {expected}"
            );
        }
    }

    #[test]
    fn conversion_lab_de_reference() {
        let white = srgb_to_lab(&[255, 255, 255, 255]);
        assert!((white[0] - 100.0).abs() < 0.2, "{white:?}");
        let black = srgb_to_lab(&[0, 0, 0, 255]);
        assert!(black[0].abs() < 1e-6);
        let red = srgb_to_lab(&[255, 0, 0, 255]);
        assert!(red[0] > 50.0 && red[1] > 70.0 && red[2] > 60.0, "{red:?}");
    }

    #[test]
    fn psnr_borne() {
        let reference = vec![0u8, 0, 0, 255, 0, 0, 0, 255];
        let candidate = vec![1u8, 0, 0, 255, 1, 0, 0, 255];
        let metrics = compare(&reference, &candidate).expect("comparaison");
        assert!(metrics.psnr > 50.0, "psnr = {}", metrics.psnr);
    }
}
