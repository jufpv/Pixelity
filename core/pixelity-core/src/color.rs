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
    ///
    /// Les profils étendus peuvent produire des composantes linéaires hors de
    /// `[0, 1]` (gamut hors sRGB) : le résultat n'est donc pas borné. Les
    /// appelants qui composent en linéaire bornent au moment de la conversion
    /// vers 8 bits (`to_linear_premultiplied`, `encode_rgb_from_linear_srgb`).
    ///
    /// Sources des primaires et des blancs (CIE 1931 2°) :
    /// - sRGB : IEC 61966-2-1 — R `(0.64, 0.33)`, G `(0.30, 0.60)`,
    ///   B `(0.15, 0.06)`, blanc D65 `(0.3127, 0.3290)` ; transfert sRGB.
    /// - Display P3 : primaires DCI-P3 — R `(0.68, 0.32)`, G `(0.265, 0.69)`,
    ///   B `(0.15, 0.06)`, blanc D65 ; transfert sRGB.
    /// - Adobe RGB (1998) : R `(0.64, 0.33)`, G `(0.21, 0.71)`,
    ///   B `(0.15, 0.06)`, blanc D65 ; gamma `563/256`.
    /// - ProPhoto RGB : primaires ROMM — R `(0.7347, 0.2653)`,
    ///   G `(0.1596, 0.8404)`, B `(0.0366, 0.0001)`, blanc D50
    ///   `(0.34567, 0.35850)` ; adaptation chromatique Bradford D50↔D65 ;
    ///   gamma `1.8`.
    /// - Niveaux de gris : luminance relative Rec. 709
    ///   (`0.2126 R + 0.7152 G + 0.0722 B`) en linéaire, blanc D65.
    pub fn decode_rgb_to_linear_srgb(self, r: f32, g: f32, b: f32) -> [f32; 3] {
        match self {
            ColorProfile::Srgb => [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)],
            ColorProfile::DisplayP3 => {
                let linear = [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)];
                mul_matrix(P3_TO_SRGB, linear)
            }
            ColorProfile::AdobeRgb => {
                let linear = [
                    gamma_decode(r, ADOBE_GAMMA),
                    gamma_decode(g, ADOBE_GAMMA),
                    gamma_decode(b, ADOBE_GAMMA),
                ];
                mul_matrix(ADOBE_TO_SRGB, linear)
            }
            ColorProfile::ProPhotoRgb => {
                let linear = [
                    gamma_decode(r, PROPHOTO_GAMMA),
                    gamma_decode(g, PROPHOTO_GAMMA),
                    gamma_decode(b, PROPHOTO_GAMMA),
                ];
                mul_matrix(PROPHOTO_TO_SRGB, linear)
            }
            ColorProfile::Gray => {
                let linear = [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)];
                let luma = 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
                [luma, luma, luma]
            }
        }
    }

    /// Encode une couleur linéaire sRGB de travail vers ce profil.
    ///
    /// La sortie est bornée dans `[0, 1]` (écretage du gamut du profil cible).
    /// Le chemin sRGB délègue exactement à [`linear_to_srgb`] afin de préserver
    /// les goldens au bit près.
    pub fn encode_rgb_from_linear_srgb(self, r: f32, g: f32, b: f32) -> [f32; 3] {
        match self {
            ColorProfile::Srgb => [linear_to_srgb(r), linear_to_srgb(g), linear_to_srgb(b)],
            ColorProfile::DisplayP3 => {
                let linear = mul_matrix(SRGB_TO_P3, [r, g, b]);
                [
                    linear_to_srgb(linear[0]),
                    linear_to_srgb(linear[1]),
                    linear_to_srgb(linear[2]),
                ]
            }
            ColorProfile::AdobeRgb => {
                let linear = mul_matrix(SRGB_TO_ADOBE, [r, g, b]);
                [
                    gamma_encode(linear[0], ADOBE_GAMMA),
                    gamma_encode(linear[1], ADOBE_GAMMA),
                    gamma_encode(linear[2], ADOBE_GAMMA),
                ]
            }
            ColorProfile::ProPhotoRgb => {
                let linear = mul_matrix(SRGB_TO_PROPHOTO, [r, g, b]);
                [
                    gamma_encode(linear[0], PROPHOTO_GAMMA),
                    gamma_encode(linear[1], PROPHOTO_GAMMA),
                    gamma_encode(linear[2], PROPHOTO_GAMMA),
                ]
            }
            ColorProfile::Gray => {
                let luma = 0.2126 * r.clamp(0.0, 1.0)
                    + 0.7152 * g.clamp(0.0, 1.0)
                    + 0.0722 * b.clamp(0.0, 1.0);
                let value = linear_to_srgb(luma);
                [value, value, value]
            }
        }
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

/// Gamma d'Adobe RGB (1998) : 563/256 = 2,19921875.
const ADOBE_GAMMA: f32 = 563.0 / 256.0;
/// Gamma de ProPhoto RGB : 1,8.
const PROPHOTO_GAMMA: f32 = 1.8;

/// Matrice 3×3 ligne par ligne (`RVB → XYZ` ou `XYZ → RVB`).
type Matrix3 = [[f32; 3]; 3];

/// Applique une matrice 3×3 à un vecteur colonne.
fn mul_matrix(matrix: Matrix3, vector: [f32; 3]) -> [f32; 3] {
    [
        matrix[0][0] * vector[0] + matrix[0][1] * vector[1] + matrix[0][2] * vector[2],
        matrix[1][0] * vector[0] + matrix[1][1] * vector[1] + matrix[1][2] * vector[2],
        matrix[2][0] * vector[0] + matrix[2][1] * vector[1] + matrix[2][2] * vector[2],
    ]
}

/// Décodage d'une courbe gamma pure (Adobe RGB, ProPhoto).
fn gamma_decode(value: f32, gamma: f32) -> f32 {
    value.clamp(0.0, 1.0).powf(gamma)
}

/// Encodage d'une courbe gamma pure, borné dans `[0, 1]`.
fn gamma_encode(linear: f32, gamma: f32) -> f32 {
    linear.clamp(0.0, 1.0).powf(1.0 / gamma)
}

// Matrices dérivées des primaires et blancs standards (CIE 1931 2°), calculées
// en f64 puis arrondies à 9 décimales en f32. Les chaînes de primaires sont
// normalisées au blanc Y = 1, et ProPhoto est adapté par Bradford (matrice de
// cônes standard 0.8951/0.2664/-0.1614…) du D50 (0.34567, 0.35850) au D65
// (0.3127, 0.3290). La composition des adaptations Bradford est exacte, ce qui
// rend le résultat cohérent avec un moteur ICC qui passe par le PCS D50.

/// Linéaire Display P3 → linéaire sRGB (même blanc D65, sans adaptation).
/// `(sRGB→XYZ)⁻¹ × (P3→XYZ)`.
const P3_TO_SRGB: Matrix3 = [
    [1.224_940_2, -0.224_940_18, 0.0],
    [-0.042_056_955, 1.042_056_9, 0.0],
    [-0.019_637_555, -0.078_636_04, 1.098_273_6],
];

/// Linéaire sRGB → linéaire Display P3, inverse de [`P3_TO_SRGB`].
const SRGB_TO_P3: Matrix3 = [
    [0.822_461_97, 0.177_538_03, 0.0],
    [0.033_194_2, 0.966_805_8, 0.0],
    [0.017_082_631, 0.072_397_44, 0.910_519_93],
];

/// Linéaire Adobe RGB (1998) → linéaire sRGB (même blanc D65).
const ADOBE_TO_SRGB: Matrix3 = [
    [1.398_355_7, -0.398_355_74, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, -0.042_928_99, 1.042_929],
];

/// Linéaire sRGB → linéaire Adobe RGB (1998), inverse de [`ADOBE_TO_SRGB`].
const SRGB_TO_ADOBE: Matrix3 = [
    [0.715_125_6, 0.284_874_4, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.041_161_948, 0.958_838_05],
];

/// Linéaire ProPhoto RGB (D50) → linéaire sRGB (D65) :
/// `(sRGB→XYZ)⁻¹ × Bradford(D50→D65) × (ROMM→XYZ D50)`.
const PROPHOTO_TO_SRGB: Matrix3 = [
    [2.034_289_2, -0.727_507_8, -0.306_781_34],
    [-0.228_802, 1.231_725_5, -0.002_923_555],
    [-0.008_562_279, -0.153_265_3, 1.161_827_6],
];

/// Linéaire sRGB (D65) → linéaire ProPhoto RGB (D50), inverse de
/// [`PROPHOTO_TO_SRGB`].
const SRGB_TO_PROPHOTO: Matrix3 = [
    [0.529_293, 0.330_116_15, 0.140_590_85],
    [0.098_360_085, 0.873_469_9, 0.028_169_994],
    [0.016_876_12, 0.117_658_74, 0.865_465_14],
];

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
    fn profil_srgb_identique_aux_fonctions_srgb() {
        for value in 0u8..=255 {
            let normalized = value as f32 / 255.0;
            let decoded =
                ColorProfile::Srgb.decode_rgb_to_linear_srgb(normalized, normalized, normalized);
            assert_eq!(
                decoded,
                [
                    srgb_to_linear(normalized),
                    srgb_to_linear(normalized),
                    srgb_to_linear(normalized)
                ]
            );
            let encoded =
                ColorProfile::Srgb.encode_rgb_from_linear_srgb(decoded[0], decoded[1], decoded[2]);
            assert_eq!(
                encoded,
                [
                    linear_to_srgb(decoded[0]),
                    linear_to_srgb(decoded[1]),
                    linear_to_srgb(decoded[2])
                ]
            );
        }
        let pixel = Rgba8::new(13, 200, 77, 255);
        assert_eq!(
            pixel.to_linear_premultiplied_in(ColorProfile::Srgb),
            pixel.to_linear_premultiplied()
        );
        assert_eq!(
            Rgba8::from_linear_premultiplied_in(
                pixel.to_linear_premultiplied(),
                ColorProfile::Srgb
            ),
            pixel
        );
    }

    #[test]
    fn gris_neutres_et_luminance_rec709() {
        for profile in ColorProfile::ALL {
            for value in [0.0f32, 0.05, 0.25, 0.5, 0.75, 1.0] {
                let [r, g, b] = profile.decode_rgb_to_linear_srgb(value, value, value);
                assert!((r - g).abs() < 1e-5 && (g - b).abs() < 1e-5, "{profile:?}");
                let [er, eg, eb] = profile.encode_rgb_from_linear_srgb(r, g, b);
                assert!((er - value).abs() < 1e-4, "{profile:?} {value}: {er}");
                assert!((eg - value).abs() < 1e-4, "{profile:?} {value}: {eg}");
                assert!((eb - value).abs() < 1e-4, "{profile:?} {value}: {eb}");
            }
        }
        // Luminance Rec. 709 appliquée par le profil gris.
        let [r, g, b] = ColorProfile::Gray.decode_rgb_to_linear_srgb(1.0, 0.0, 0.0);
        assert!((r - 0.2126).abs() < 1e-5 && r == g && g == b);
        let [r, g, b] = ColorProfile::Gray.decode_rgb_to_linear_srgb(0.0, 1.0, 0.0);
        assert!((r - 0.7152).abs() < 1e-5 && r == g && g == b);
        let [r, g, b] = ColorProfile::Gray.decode_rgb_to_linear_srgb(0.0, 0.0, 1.0);
        assert!((r - 0.0722).abs() < 1e-5 && r == g && g == b);
    }

    #[test]
    fn aller_retour_profils_etendus_dans_le_gamut() {
        let samples = [
            [0.0f32, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.5, 0.5, 0.5],
            [0.25, 0.5, 0.75],
            [0.8, 0.3, 0.2],
            [0.1, 0.7, 0.4],
            [0.9, 0.85, 0.2],
        ];
        for profile in [
            ColorProfile::DisplayP3,
            ColorProfile::AdobeRgb,
            ColorProfile::ProPhotoRgb,
        ] {
            for [r, g, b] in samples {
                let linear = profile.decode_rgb_to_linear_srgb(r, g, b);
                assert!(linear.iter().all(|v| v.is_finite()));
                let roundtrip =
                    profile.encode_rgb_from_linear_srgb(linear[0], linear[1], linear[2]);
                for (before, after) in [r, g, b].into_iter().zip(roundtrip) {
                    assert!(
                        (before - after).abs() < 2e-3,
                        "{profile:?} {r},{g},{b}: {before} vs {after}"
                    );
                }
            }
        }
    }

    #[test]
    fn monotonie_bornage_et_identite_des_blancs() {
        for profile in ColorProfile::ALL {
            let linear = profile.decode_rgb_to_linear_srgb(1.0, 1.0, 1.0);
            let encoded = profile.encode_rgb_from_linear_srgb(1.0, 1.0, 1.0);
            // Le blanc doit rester à 1 (tolérance d'arrondi f32 des matrices).
            assert!(
                linear.iter().all(|v| (-1e-5..=1.0 + 1e-5).contains(v)),
                "{profile:?} : {linear:?}"
            );
            assert!(
                encoded.iter().all(|v| (v - 1.0).abs() < 1e-4),
                "{profile:?} blanc : {encoded:?}"
            );
            let black = profile.encode_rgb_from_linear_srgb(0.0, 0.0, 0.0);
            assert!(black.iter().all(|v| v.abs() < 1e-6), "{profile:?}");
            // Les sorties restent bornées même pour des entrées hors domaine.
            for (r, g, b) in [(-1.0, 2.0, 0.5), (0.5, -0.25, 1.5)] {
                let out = profile.encode_rgb_from_linear_srgb(r, g, b);
                assert!(
                    out.iter().all(|v| (0.0..=1.0).contains(v)),
                    "{profile:?} : {out:?}"
                );
            }
            // Monotonie sur un dégradé neutre (décodage puis encodage).
            let mut previous = -1.0f32;
            for step in 0..=32 {
                let value = step as f32 / 32.0;
                let decoded = profile.decode_rgb_to_linear_srgb(value, value, value)[1];
                assert!(decoded >= previous - 1e-6, "{profile:?} à {value}");
                previous = decoded;
            }
        }
        // Un profil étendu accepte un rouge pur sRGB et reste borné à l'encodage.
        let p3 = ColorProfile::DisplayP3.encode_rgb_from_linear_srgb(1.0, 0.0, 0.0);
        assert!(p3[0] <= 1.0 && p3[0] > 0.8 && p3[1] <= 1.0 && p3[2] <= 1.0);
    }

    #[test]
    fn conversions_profil_et_alpha_preserve() {
        for profile in [
            ColorProfile::Srgb,
            ColorProfile::DisplayP3,
            ColorProfile::AdobeRgb,
            ColorProfile::ProPhotoRgb,
        ] {
            // Couleur modérée dans le gamut commun à tous les profils.
            let pixel = Rgba8::new(96, 128, 160, 192);
            let linear = pixel.to_linear_premultiplied_in(profile);
            assert!((linear.a - 192.0 / 255.0).abs() < 1e-6);
            let back = Rgba8::from_linear_premultiplied_in(linear, profile);
            assert_eq!(back.a, 192);
            assert!(
                (back.r as i16 - 96).abs() <= 2
                    && (back.g as i16 - 128).abs() <= 2
                    && (back.b as i16 - 160).abs() <= 2,
                "{profile:?} : {back:?}"
            );
        }
        // Le profil gris est achromatique : il ne conserve que la luminance.
        let gray = Rgba8::new(120, 120, 120, 192);
        let linear = gray.to_linear_premultiplied_in(ColorProfile::Gray);
        let back = Rgba8::from_linear_premultiplied_in(linear, ColorProfile::Gray);
        assert_eq!(back.a, 192);
        assert!(
            (back.r as i16 - 120).abs() <= 2 && back.r == back.g && back.g == back.b,
            "{back:?}"
        );
        let colored = Rgba8::new(96, 128, 160, 255);
        let luma = colored.to_linear_premultiplied_in(ColorProfile::Gray);
        assert!((luma.r - luma.g).abs() < 1e-6 && (luma.g - luma.b).abs() < 1e-6);
        for profile in ColorProfile::ALL {
            let transparent = Rgba8::new(255, 0, 0, 0);
            assert_eq!(
                transparent.to_linear_premultiplied_in(profile),
                LinRgba::TRANSPARENT
            );
            assert_eq!(
                Rgba8::from_linear_premultiplied_in(LinRgba::TRANSPARENT, profile),
                Rgba8::TRANSPARENT
            );
        }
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
