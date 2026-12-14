//! Histogrammes d'image (M5) : canaux R, G, B et luminance, 256 classes.
//!
//! Calcul pur et déterministe sur des pixels RGBA8 sRGB droits ; les pixels
//! entièrement transparents sont ignorés.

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

/// Calcule l'histogramme d'une frame RGBA8 sRGB (ligne par ligne).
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
