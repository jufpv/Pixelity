//! Couleur : RGBA8 sRGB (stockage) et linéaire prémultiplié f32 (calcul).
//!
//! Convention figée par ADR-0003 et ADR-0007 :
//! - les **tuiles** stockent des pixels `Rgba8` **non prémultipliés en sRGB**,
//!   format compact (4 octets/pixel) et sans perte pour les images importées ;
//! - la **composition** convertit chaque échantillon en linéaire prémultiplié
//!   `f32` (`LinRgba`), effectue les fusions dans cet espace, puis reconvertit
//!   en sRGB 8 bits pour l'affichage et les goldens.
//!
//! Les conversions passent par des tables (`u8 → f32` exacte, `f32 → u8` sur
//! 65 536 pas) : elles sont déterministes, sans `powf` sur le chemin chaud, et
//! un aplat importé traverse l'aller-retour sans dérive.

use std::sync::OnceLock;

/// Profil colorimétrique de document pris en charge par le moteur (M5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorProfile {
    /// sRGB IEC 61966-2-1 (espace par défaut, identité avec le stockage).
    #[default]
    Srgb,
    /// Display P3 (primaires DCI-P3, transfert sRGB, blanc D65).
    DisplayP3,
    /// Adobe RGB (1998) (primaires Adobe, gamma 563/256).
    AdobeRgb,
    /// ProPhoto RGB (primaires ROMM, blanc D50, gamma 1,8).
    ProPhotoRgb,
    /// Niveaux de gris (luminance Rec. 709, blanc D65).
    Gray,
}

impl ColorProfile {
    /// Tous les profils du catalogue, dans l'ordre d'affichage.
    pub const ALL: [ColorProfile; 5] = [
        ColorProfile::Srgb,
        ColorProfile::DisplayP3,
        ColorProfile::AdobeRgb,
        ColorProfile::ProPhotoRgb,
        ColorProfile::Gray,
    ];

    /// Libellé du catalogue pour ce profil.
    pub fn label(self) -> &'static str {
        match self {
            ColorProfile::Srgb => "sRGB",
            ColorProfile::DisplayP3 => "Display P3",
            ColorProfile::AdobeRgb => "Adobe RGB",
            ColorProfile::ProPhotoRgb => "ProPhoto RGB",
            ColorProfile::Gray => "Niveaux de gris",
        }
    }

    /// Parse un libellé de profil (casse et espaces tolérés).
    pub fn parse_label(label: &str) -> Option<Self> {
        let normalized = label.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "srgb" => Some(ColorProfile::Srgb),
            "display p3" | "display-p3" | "p3" => Some(ColorProfile::DisplayP3),
            "adobe rgb" | "adobe-rgb" | "adobergb" => Some(ColorProfile::AdobeRgb),
            "prophoto rgb" | "prophoto-rgb" | "prophoto" => Some(ColorProfile::ProPhotoRgb),
            "niveaux de gris" | "gray" | "grey" => Some(ColorProfile::Gray),
            _ => None,
        }
    }

    /// Décode une couleur encodée dans ce profil vers le linéaire sRGB de
    /// travail (primaires sRGB, blanc D65).
    pub fn decode_rgb_to_linear_srgb(self, r: f32, g: f32, b: f32) -> [f32; 3] {
        let _ = self;
        [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)]
    }

    /// Encode une couleur linéaire sRGB de travail vers ce profil.
    pub fn encode_rgb_from_linear_srgb(self, r: f32, g: f32, b: f32) -> [f32; 3] {
        let _ = self;
        [linear_to_srgb(r), linear_to_srgb(g), linear_to_srgb(b)]
    }

    /// Convertit un pixel RGBA8 stocké dans ce profil vers le linéaire
    /// prémultiplié sRGB de travail.
    pub fn to_linear_premultiplied(self, pixel: Rgba8) -> LinRgba {
        let alpha = pixel.a as f32 * (1.0 / 255.0);
        if alpha == 0.0 {
            return LinRgba::TRANSPARENT;
        }
        let [r, g, b] = self.decode_rgb_to_linear_srgb(
            pixel.r as f32 / 255.0,
            pixel.g as f32 / 255.0,
            pixel.b as f32 / 255.0,
        );
        LinRgba {
            r: r.clamp(0.0, 1.0) * alpha,
            g: g.clamp(0.0, 1.0) * alpha,
            b: b.clamp(0.0, 1.0) * alpha,
            a: alpha,
        }
    }
}

/// Pixel sRGB 8 bits, alpha droit (non prémultiplié).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgba8 {
    /// Rouge.
    pub r: u8,
    /// Vert.
    pub g: u8,
    /// Bleu.
    pub b: u8,
    /// Alpha (0 = transparent, 255 = opaque).
    pub a: u8,
}

impl Rgba8 {
    /// Pixel entièrement transparent.
    pub const TRANSPARENT: Rgba8 = Rgba8 {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };
    /// Noir opaque.
    pub const BLACK: Rgba8 = Rgba8 {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    /// Blanc opaque.
    pub const WHITE: Rgba8 = Rgba8 {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };

    /// Construit un pixel.
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Pixel opaque à partir d'un triplet.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Pixel depuis un entier `0xRRGGBBAA`.
    pub const fn from_hex(value: u32) -> Self {
        Self {
            r: (value >> 24) as u8,
            g: (value >> 16) as u8,
            b: (value >> 8) as u8,
            a: value as u8,
        }
    }

    /// Vrai si le pixel est invisible.
    pub const fn is_transparent(&self) -> bool {
        self.a == 0
    }

    /// Convertit en linéaire prémultiplié (cœur du chemin de composition).
    pub fn to_linear_premultiplied(&self) -> LinRgba {
        let alpha = self.a as f32 * (1.0 / 255.0);
        if alpha == 0.0 {
            return LinRgba::TRANSPARENT;
        }
        LinRgba {
            r: srgb_u8_to_linear(self.r) * alpha,
            g: srgb_u8_to_linear(self.g) * alpha,
            b: srgb_u8_to_linear(self.b) * alpha,
            a: alpha,
        }
    }

    /// Convertit en linéaire prémultiplié en interprétant le pixel comme
    /// encodé dans `profile` (M5).
    pub fn to_linear_premultiplied_in(&self, profile: ColorProfile) -> LinRgba {
        if profile == ColorProfile::Srgb {
            self.to_linear_premultiplied()
        } else {
            profile.to_linear_premultiplied(*self)
        }
    }

    /// Depuis un linéaire prémultiplié (reconverti en sRGB droit).
    pub fn from_linear_premultiplied(value: LinRgba) -> Self {
        if value.a <= 0.0 {
            return Rgba8::TRANSPARENT;
        }
        let inverse = 1.0 / value.a;
        let alpha = (value.a.clamp(0.0, 1.0) * 255.0).round() as u8;
        Self {
            r: linear_to_srgb_u8(value.r * inverse),
            g: linear_to_srgb_u8(value.g * inverse),
            b: linear_to_srgb_u8(value.b * inverse),
            a: alpha,
        }
    }

    /// Depuis un linéaire prémultiplié, encodé dans `profile` (M5).
    pub fn from_linear_premultiplied_in(value: LinRgba, profile: ColorProfile) -> Self {
        if profile == ColorProfile::Srgb {
            return Self::from_linear_premultiplied(value);
        }
        if value.a <= 0.0 {
            return Rgba8::TRANSPARENT;
        }
        let inverse = 1.0 / value.a;
        let [r, g, b] = profile.encode_rgb_from_linear_srgb(
            value.r * inverse,
            value.g * inverse,
            value.b * inverse,
        );
        Self {
            r: (r.clamp(0.0, 1.0) * 255.0).round() as u8,
            g: (g.clamp(0.0, 1.0) * 255.0).round() as u8,
            b: (b.clamp(0.0, 1.0) * 255.0).round() as u8,
            a: (value.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        }
    }

    /// Mélange linéaire de deux pixels sRGB (utilisé pour les dégradés).
    ///
    /// Le mélange a lieu en linéaire pour rester perceptuellement correct ;
    /// l'alpha est interpolé linéairement en sRGB.
    pub fn lerp(self, other: Rgba8, t: f32) -> Rgba8 {
        let t = t.clamp(0.0, 1.0);
        if t <= 0.0 {
            return self;
        }
        if t >= 1.0 {
            return other;
        }
        let mix = |a: u8, b: u8| -> u8 {
            let la = srgb_u8_to_linear(a);
            let lb = srgb_u8_to_linear(b);
            linear_to_srgb_u8(la + (lb - la) * t)
        };
        Rgba8 {
            r: mix(self.r, other.r),
            g: mix(self.g, other.g),
            b: mix(self.b, other.b),
            a: (self.a as f32 + (other.a as f32 - self.a as f32) * t).round() as u8,
        }
    }
}

/// Couleur linéaire **prémultipliée** `f32` (`r, g, b` déjà multipliés par `a`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LinRgba {
    /// Rouge prémultiplié.
    pub r: f32,
    /// Vert prémultiplié.
    pub g: f32,
    /// Bleu prémultiplié.
    pub b: f32,
    /// Alpha.
    pub a: f32,
}

impl LinRgba {
    /// Invisible.
    pub const TRANSPARENT: LinRgba = LinRgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
    /// Noir opaque.
    pub const BLACK: LinRgba = LinRgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    /// Blanc opaque.
    pub const WHITE: LinRgba = LinRgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };

    /// Construit une couleur **non prémultipliée** puis applique l'alpha.
    pub fn from_straight(r: f32, g: f32, b: f32, a: f32) -> Self {
        let a = a.clamp(0.0, 1.0);
        Self {
            r: r.clamp(0.0, 1.0) * a,
            g: g.clamp(0.0, 1.0) * a,
            b: b.clamp(0.0, 1.0) * a,
            a,
        }
    }

    /// Composantes non prémultipliées (division protégée par `a`).
    pub fn straight(&self) -> [f32; 3] {
        if self.a <= 0.0 {
            [0.0, 0.0, 0.0]
        } else {
            let inverse = 1.0 / self.a;
            [self.r * inverse, self.g * inverse, self.b * inverse]
        }
    }

    /// Multiplie l'alpha (et les composantes prémultipliées) par un facteur.
    pub fn with_alpha(self, factor: f32) -> Self {
        let factor = factor.clamp(0.0, 1.0);
        Self {
            r: self.r * factor,
            g: self.g * factor,
            b: self.b * factor,
            a: self.a * factor,
        }
    }

    /// Mélange linéaire de deux couleurs prémultipliées.
    pub fn lerp(self, other: LinRgba, t: f32) -> LinRgba {
        LinRgba {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    /// Luminance relative linéaire (Rec. 709) de la couleur non prémultipliée.
    pub fn luma(&self) -> f32 {
        let [r, g, b] = self.straight();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
}

/// Conversion sRGB 8 bits → linéaire (table exacte de 256 entrées).
pub fn srgb_u8_to_linear(value: u8) -> f32 {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0.0; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            *slot = srgb_to_linear(index as f32 / 255.0);
        }
        table
    })[value as usize]
}

/// Conversion sRGB normalisée `[0, 1]` → linéaire.
pub fn srgb_to_linear(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Conversion linéaire → sRGB normalisé `[0, 1]`.
pub fn linear_to_srgb(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// Conversion linéaire → sRGB 8 bits (table de 65 536 pas, déterministe).
pub fn linear_to_srgb_u8(value: f32) -> u8 {
    static LUT: OnceLock<Vec<u8>> = OnceLock::new();
    let table = LUT.get_or_init(|| {
        let mut table = Vec::with_capacity(65_536);
        for index in 0..65_536u32 {
            let linear = index as f32 / 65_535.0;
            table.push((linear_to_srgb(linear) * 255.0).round() as u8);
        }
        table
    });
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    if value >= 1.0 {
        return 255;
    }
    let index = (value * 65_535.0).round() as usize;
    table[index.min(65_535)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour_opaque_sans_perte() {
        for value in [0u8, 1, 2, 17, 64, 128, 200, 254, 255] {
            let pixel = Rgba8::rgb(value, value, value);
            let linear = pixel.to_linear_premultiplied();
            assert!((linear.a - 1.0).abs() < 1e-6);
            assert_eq!(Rgba8::from_linear_premultiplied(linear), pixel);
        }
        let color = Rgba8::new(13, 200, 77, 255);
        assert_eq!(
            Rgba8::from_linear_premultiplied(color.to_linear_premultiplied()),
            color
        );
    }

    #[test]
    fn transparence_conservee() {
        let transparent = Rgba8::TRANSPARENT.to_linear_premultiplied();
        assert_eq!(transparent, LinRgba::TRANSPARENT);
        assert_eq!(
            Rgba8::from_linear_premultiplied(LinRgba::TRANSPARENT),
            Rgba8::TRANSPARENT
        );
        let half = Rgba8::new(255, 0, 0, 128).to_linear_premultiplied();
        assert!((half.a - 128.0 / 255.0).abs() < 1e-6);
        assert_eq!(Rgba8::from_linear_premultiplied(half).a, 128);
    }

    #[test]
    fn premultiplication_coherente() {
        let color = LinRgba::from_straight(1.0, 0.5, 0.25, 0.5);
        assert!((color.r - 0.5).abs() < 1e-6);
        assert!((color.g - 0.25).abs() < 1e-6);
        let [r, g, b] = color.straight();
        assert!((r - 1.0).abs() < 1e-6 && (g - 0.5).abs() < 1e-6 && (b - 0.25).abs() < 1e-6);
        assert_eq!(LinRgba::TRANSPARENT.straight(), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn srgb_et_linearite() {
        assert!((srgb_to_linear(0.0) - 0.0).abs() < 1e-9);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        assert!((linear_to_srgb(0.5) - 0.735_357).abs() < 1e-4);
        // Le milieu sRGB (128) est bien plus sombre que 0,5 linéaire.
        assert!(srgb_u8_to_linear(128) < 0.25);
        assert_eq!(linear_to_srgb_u8(0.0), 0);
        assert_eq!(linear_to_srgb_u8(1.0), 255);
        assert_eq!(linear_to_srgb_u8(f32::NAN), 0);
    }

    #[test]
    fn melange_de_pixels() {
        let black = Rgba8::BLACK;
        let white = Rgba8::WHITE;
        assert_eq!(black.lerp(white, 0.0), black);
        assert_eq!(black.lerp(white, 1.0), white);
        let middle = black.lerp(white, 0.5);
        // Le mélange linéaire du noir et du blanc donne ~188 en sRGB.
        assert!((180..=196).contains(&middle.r));
    }

    #[test]
    fn hexa_et_luminance() {
        assert_eq!(
            Rgba8::from_hex(0xFF_80_40_FF),
            Rgba8::new(255, 128, 64, 255)
        );
        let gray = LinRgba::from_straight(0.2, 0.2, 0.2, 1.0);
        assert!((gray.luma() - 0.2).abs() < 1e-6);
        assert_eq!(LinRgba::TRANSPARENT.luma(), 0.0);
    }
}
