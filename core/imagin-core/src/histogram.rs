//! Histogrammes d'image (M5) : canaux R, G, B et luminance, 256 classes.
//!
//! Calcul pur et déterministe sur des pixels RGBA8 sRGB droits ; les pixels
//! entièrement transparents sont ignorés, les pixels partiellement
//! transparents sont comptés comme les autres (canal alpha non représenté).

/// Histogramme d'une image, 256 classes par canal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Histogram {
    /// Canal rouge.
    pub red: [u32; 256],
    /// Canal vert.
    pub green: [u32; 256],
    /// Canal bleu.
    pub blue: [u32; 256],
    /// Luminance relative (Rec. 709) quantifiée en 256 classes.
    pub luma: [u32; 256],
}

impl Default for Histogram {
    fn default() -> Self {
        Self {
            red: [0; 256],
            green: [0; 256],
            blue: [0; 256],
            luma: [0; 256],
        }
    }
}

impl Histogram {
    /// Plus grand effectif parmi toutes les classes des quatre canaux.
    pub fn max(&self) -> u32 {
        let mut maximum = 0u32;
        for channel in [&self.red, &self.green, &self.blue, &self.luma] {
            for count in channel {
                maximum = maximum.max(*count);
            }
        }
        maximum
    }

    /// Histogramme normalisé dans `[0, 1]`, dans l'ordre rouge, vert, bleu,
    /// luminance. Un histogramme vide renvoie quatre canaux à zéro.
    pub fn normalized(&self) -> [[f32; 256]; 4] {
        let maximum = self.max();
        let mut out = [[0.0f32; 256]; 4];
        if maximum == 0 {
            return out;
        }
        let scale = 1.0 / maximum as f32;
        for (target, source) in out
            .iter_mut()
            .zip([&self.red, &self.green, &self.blue, &self.luma])
        {
            for (value, count) in target.iter_mut().zip(source.iter()) {
                *value = *count as f32 * scale;
            }
        }
        out
    }
}

/// Calcule l'histogramme d'une frame RGBA8 sRGB (ligne par ligne).
///
/// Les octets restants qui ne forment pas un pixel complet sont ignorés.
pub fn compute(pixels: &[u8]) -> Histogram {
    let mut histogram = Histogram::default();
    for pixel in pixels.chunks_exact(4) {
        if pixel[3] == 0 {
            continue;
        }
        let (r, g, b) = (pixel[0] as usize, pixel[1] as usize, pixel[2] as usize);
        histogram.red[r] += 1;
        histogram.green[g] += 1;
        histogram.blue[b] += 1;
        let luma = (0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64)
            .round()
            .clamp(0.0, 255.0) as usize;
        histogram.luma[luma] += 1;
    }
    histogram
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_vide_ou_transparente() {
        let empty = compute(&[]);
        assert_eq!(empty, Histogram::default());
        assert_eq!(empty.max(), 0);
        assert_eq!(empty.normalized(), [[0.0; 256]; 4]);

        let transparent = compute(&[255, 0, 0, 0, 0, 255, 0, 0]);
        assert_eq!(transparent, Histogram::default());
    }

    #[test]
    fn repartition_rgb_et_luminance() {
        let pixels = [
            255, 0, 0, 255, // rouge opaque
            0, 255, 0, 255, // vert opaque
            0, 0, 255, 255, // bleu opaque
            255, 255, 255, 255, // blanc opaque
            0, 0, 0, 255, // noir opaque
        ];
        let histogram = compute(&pixels);
        assert_eq!(histogram.red[255], 2);
        assert_eq!(histogram.red[0], 3);
        assert_eq!(histogram.green[255], 2);
        assert_eq!(histogram.green[0], 3);
        assert_eq!(histogram.blue[255], 2);
        assert_eq!(histogram.blue[0], 3);
        // Luminances Rec. 709 : rouge 54, vert 182, bleu 18, blanc 255, noir 0.
        assert_eq!(histogram.luma[54], 1);
        assert_eq!(histogram.luma[182], 1);
        assert_eq!(histogram.luma[18], 1);
        assert_eq!(histogram.luma[255], 1);
        assert_eq!(histogram.luma[0], 1);
        assert_eq!(histogram.max(), 3);
    }

    #[test]
    fn alpha_partiel_compte() {
        let histogram = compute(&[10, 20, 30, 1, 40, 50, 60, 128]);
        assert_eq!(histogram.red[10], 1);
        assert_eq!(histogram.red[40], 1);
        assert_eq!(histogram.green[20], 1);
        assert_eq!(histogram.green[50], 1);
        assert_eq!(histogram.blue[30], 1);
        assert_eq!(histogram.blue[60], 1);
        let total: u32 = histogram.luma.iter().sum();
        assert_eq!(total, 2);
    }

    #[test]
    fn octets_residuels_ignores() {
        let histogram = compute(&[255, 128, 64, 255, 12, 34, 56]);
        assert_eq!(histogram.red[255], 1);
        assert_eq!(histogram.red[12], 0);
        let total: u32 = histogram.red.iter().sum();
        assert_eq!(total, 1);
    }

    #[test]
    fn normalisation_bornee() {
        let histogram = compute(&[255, 0, 0, 255, 255, 0, 0, 255, 10, 0, 0, 255]);
        let normalized = histogram.normalized();
        // Le maximum global est 3 (canal vert à 0 pour les trois pixels).
        assert_eq!(normalized[1][0], 1.0);
        assert!((normalized[0][255] - 2.0 / 3.0).abs() < 1e-6);
        assert!((normalized[0][10] - 1.0 / 3.0).abs() < 1e-6);
        assert!(normalized
            .iter()
            .flat_map(|channel| channel.iter())
            .all(|value| (0.0..=1.0).contains(value)));
    }
}
