//! Moteur pur des réglages (M5).
//!
//! Contrat public consommé par l'arbre de rendu, la session et le pont FFI.
//! Les opérateurs sont résolus depuis le catalogue de descripteurs (défauts
//! inclus) et les dérogations de [`ControlStore`], puis appliqués à des tampons
//! linéaires prémultipliés.
//!
//! # Conventions
//!
//! - Les tampons traités par [`AdjustmentOp::apply_buffer`] sont des
//!   [`LinRgba`] **linéaires prémultipliés** de dimensions `width × height`
//!   (une tuile de 256² ou une image complète).
//! - Les opérateurs colorimétriques extraient la couleur droite
//!   (`pixel.straight()`), préservent l'alpha, laissent les pixels d'alpha nul
//!   strictement inchangés, bornent les canaux dans `[0, 1]` puis
//!   re-prémultiplient. Seule l'inversion du canal `Alpha` modifie l'alpha,
//!   de manière explicite.
//! - Les opérateurs spatiaux (clarté/texture, netteté, débruitage, débanding)
//!   travaillent sur le tampon fourni avec des noyaux déterministes et des
//!   bords **clampés aux limites du tampon** : une tuile traitée isolément ne
//!   voit pas les pixels de la tuile voisine. [`AdjustmentOp::apply_buffer`]
//!   suppose donc l'origine document `(0, 0)` ; pour un rendu tuilé sans
//!   couture, l'appelant fournit un tampon étendu de [`AdjustmentOp::tile_halo`]
//!   pixels de halo et appelle [`AdjustmentOp::apply_buffer_at`] avec l'origine
//!   document du tampon étendu, puis ne conserve que l'intérieur de la tuile.
//!   En particulier, `deband` hache les coordonnées **globales** du document
//!   via `origin_x + x` / `origin_y + y` pour que le tramage ne dépende pas du
//!   découpage en tuiles.
//! - Chaque opérateur documente son espace de travail (linéaire, sRGB encodé,
//!   HSL sRGB) et l'ordre de ses opérations. Les formules sont définies par
//!   nous lorsque la spécification laisse le choix.
//! - Les valeurs non finies retombent sur le défaut du descripteur ; les
//!   valeurs finies hors plage sont bornées. Un identifiant inconnu produit un
//!   opérateur neutre.

use crate::auto_retouch::{
    super_resolution_grid, SuperResolutionEngine, SuperResolutionError, SuperResolutionOptions,
};
use crate::blend::BlendMode;
use crate::color::{linear_to_srgb, srgb_to_linear, LinRgba};
use crate::controls::ControlStore;
use crate::layer::AdjustmentInfo;
use crate::math::smoothstep01;
use crate::tile::TileGrid;

pub use crate::adjustment_descriptors::{
    descriptor, AdjustmentDescriptor, ControlDescriptor, ControlKind, DESCRIPTORS,
};

/// Interpolation d'une courbe tonale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveInterpolation {
    /// Spline monotone (PCHIP, sans dépassement).
    Monotone,
    /// Spline Catmull-Rom (Hermite à tangentes centrées).
    CatmullRom,
    /// Interpolation linéaire par segments.
    Linear,
}

/// Évalue une courbe définie par des points `(x, y)` triés par `x`.
///
/// Les abscisses et le résultat sont bornés à `[0, 1]` ; hors des points
/// extrêmes, la courbe est prolongée par la valeur du point le plus proche.
/// Une liste vide renvoie `x` borné et un point unique renvoie son ordonnée.
pub fn curve_eval(points: &[(f32, f32)], interpolation: CurveInterpolation, x: f32) -> f32 {
    CurveSampler::new(points, interpolation).eval(x)
}

/// Échantillonneur de courbe précalculé (utilisé par les opérateurs et
/// [`curve_eval`]).
struct CurveSampler {
    xs: Vec<f32>,
    ys: Vec<f32>,
    slopes: Vec<f32>,
    interpolation: CurveInterpolation,
}

impl CurveSampler {
    fn new(points: &[(f32, f32)], interpolation: CurveInterpolation) -> Self {
        let mut pairs: Vec<(f32, f32)> = points
            .iter()
            .copied()
            .filter(|(x, y)| x.is_finite() && y.is_finite())
            .collect();
        pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        // Écarte les abscisses dupliquées (on garde la première).
        let mut unique: Vec<(f32, f32)> = Vec::with_capacity(pairs.len());
        for pair in pairs {
            if unique
                .last()
                .is_none_or(|last| (pair.0 - last.0).abs() > f32::EPSILON)
            {
                unique.push(pair);
            }
        }
        let xs: Vec<f32> = unique.iter().map(|pair| pair.0).collect();
        let ys: Vec<f32> = unique.iter().map(|pair| pair.1).collect();
        let n = xs.len();
        let mut slopes = vec![0.0f32; n];
        if n >= 2 {
            let mut secants = vec![0.0f32; n - 1];
            for index in 0..n - 1 {
                let dx = xs[index + 1] - xs[index];
                secants[index] = if dx.abs() > 1e-8 {
                    (ys[index + 1] - ys[index]) / dx
                } else {
                    0.0
                };
            }
            match interpolation {
                CurveInterpolation::Linear => {}
                CurveInterpolation::CatmullRom => {
                    slopes[0] = secants[0];
                    slopes[n - 1] = secants[n - 2];
                    for index in 1..n - 1 {
                        let dx = xs[index + 1] - xs[index - 1];
                        slopes[index] = if dx.abs() > 1e-8 {
                            (ys[index + 1] - ys[index - 1]) / dx
                        } else {
                            0.0
                        };
                    }
                }
                CurveInterpolation::Monotone => {
                    slopes[0] = secants[0];
                    slopes[n - 1] = secants[n - 2];
                    for index in 1..n - 1 {
                        let a = secants[index - 1];
                        let b = secants[index];
                        slopes[index] = if a * b > 0.0 {
                            // Moyenne pondérée par les largeurs d'intervalle.
                            let h0 = xs[index] - xs[index - 1];
                            let h1 = xs[index + 1] - xs[index];
                            if h0 + h1 > 1e-8 {
                                (a * h1 + b * h0) / (h0 + h1)
                            } else {
                                (a + b) * 0.5
                            }
                        } else {
                            0.0
                        };
                    }
                    // Contrainte de Fritsch-Carlson pour préserver la monotonie.
                    for index in 0..n - 1 {
                        let d = secants[index];
                        if d.abs() <= 1e-12 {
                            slopes[index] = 0.0;
                            slopes[index + 1] = 0.0;
                            continue;
                        }
                        let alpha = slopes[index] / d;
                        let beta = slopes[index + 1] / d;
                        let mut alpha = alpha;
                        let mut beta = beta;
                        if alpha < 0.0 {
                            alpha = 0.0;
                            slopes[index] = 0.0;
                        }
                        if beta < 0.0 {
                            beta = 0.0;
                            slopes[index + 1] = 0.0;
                        }
                        let norm = alpha * alpha + beta * beta;
                        if norm > 9.0 {
                            let tau = 3.0 / norm.sqrt();
                            slopes[index] = tau * alpha * d;
                            slopes[index + 1] = tau * beta * d;
                        }
                    }
                }
            }
        }
        Self {
            xs,
            ys,
            slopes,
            interpolation,
        }
    }

    fn eval(&self, x: f32) -> f32 {
        let x = if x.is_finite() {
            x.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let n = self.xs.len();
        if n == 0 {
            return x;
        }
        if n == 1 {
            return self.ys[0].clamp(0.0, 1.0);
        }
        if x <= self.xs[0] {
            return self.ys[0].clamp(0.0, 1.0);
        }
        if x >= self.xs[n - 1] {
            return self.ys[n - 1].clamp(0.0, 1.0);
        }
        let mut segment = 0usize;
        while segment + 1 < n && x > self.xs[segment + 1] {
            segment += 1;
        }
        let x0 = self.xs[segment];
        let x1 = self.xs[segment + 1];
        let y0 = self.ys[segment];
        let y1 = self.ys[segment + 1];
        let dx = (x1 - x0).max(1e-8);
        let t = ((x - x0) / dx).clamp(0.0, 1.0);
        let value = match self.interpolation {
            CurveInterpolation::Linear => y0 + (y1 - y0) * t,
            CurveInterpolation::CatmullRom | CurveInterpolation::Monotone => {
                let t2 = t * t;
                let t3 = t2 * t;
                let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
                let h10 = t3 - 2.0 * t2 + t;
                let h01 = -2.0 * t3 + 3.0 * t2;
                let h11 = t3 - t2;
                h00 * y0
                    + h10 * dx * self.slopes[segment]
                    + h01 * y1
                    + h11 * dx * self.slopes[segment + 1]
            }
        };
        value.clamp(0.0, 1.0)
    }
}

// ---------------------------------------------------------------------------
// Paramètres résolus
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RgbChannel {
    All,
    Red,
    Green,
    Blue,
}

impl RgbChannel {
    fn applies(self, index: usize) -> bool {
        match self {
            RgbChannel::All => true,
            RgbChannel::Red => index == 0,
            RgbChannel::Green => index == 1,
            RgbChannel::Blue => index == 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToneRange {
    Midtones,
    Shadows,
    Highlights,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToneRange3 {
    Shadows,
    Midtones,
    Highlights,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HslBand {
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Violet,
    Magenta,
}

impl HslBand {
    fn center(self) -> f32 {
        match self {
            HslBand::Red => 0.0,
            HslBand::Orange => 30.0,
            HslBand::Yellow => 60.0,
            HslBand::Green => 120.0,
            HslBand::Cyan => 180.0,
            HslBand::Blue => 240.0,
            HslBand::Violet => 280.0,
            HslBand::Magenta => 320.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MixerChannel {
    Red,
    Green,
    Blue,
}

impl MixerChannel {
    fn index(self) -> usize {
        match self {
            MixerChannel::Red => 0,
            MixerChannel::Green => 1,
            MixerChannel::Blue => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InvertChannel {
    All,
    Red,
    Green,
    Blue,
    Alpha,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LutInterpolation {
    Trilinear,
    Tetrahedral,
}

/// Paramètres PSD-compatibles d'un réglage `levels` : quatre canaux
/// (`RGB` composite, rouge, vert, bleu) et cinq paramètres par canal
/// (`inBlack`, `inWhite`, `gamma`, `outBlack`, `outWhite`).
#[derive(Clone, Debug, PartialEq)]
struct PsdLevels {
    channels: [[f32; 5]; 4],
}

/// Courbes PSD-compatibles : quatre courbes de points `(x, y)` (`RGB`
/// composite, rouge, vert, bleu), exprimées dans l'espace sRGB encodé.
#[derive(Clone, Debug, PartialEq)]
struct PsdCurves {
    channels: [Vec<(f32, f32)>; 4],
}

impl PsdLevels {
    fn is_neutral(&self) -> bool {
        self.channels.iter().all(|channel| {
            channel[0] == 0.0
                && channel[1] == 1.0
                && channel[2] == 1.0
                && channel[3] == 0.0
                && channel[4] == 1.0
        })
    }
}

impl PsdCurves {
    fn is_neutral(&self) -> bool {
        self.channels.iter().all(|points| points.len() < 2)
    }
}

/// Paramètres PSD-compatibles de teinte/saturation/luminance : réglage
/// maître (`RGB`) et six plages chromatiques (`reds`, `yellows`, `greens`,
/// `cyans`, `blues`, `magentas`), chacune avec teinte en degrés, saturation
/// et luminance dans `[-1, 1]`.
#[derive(Clone, Debug, PartialEq)]
struct PsdHsl {
    master: [f32; 3],
    ranges: [[f32; 3]; 6],
}

impl PsdHsl {
    fn is_neutral(&self) -> bool {
        self.master.iter().all(|value| *value == 0.0)
            && self
                .ranges
                .iter()
                .all(|range| range.iter().all(|value| *value == 0.0))
    }
}

/// Paramètres PSD-compatibles du mélangeur de canaux : matrice 3×3 des
/// sorties RVB (coefficients d'entrée R/V/B), coefficients du canal gris et
/// indicateur monochrome.
#[derive(Clone, Debug, PartialEq)]
struct PsdChannelMixer {
    outputs: [[f32; 3]; 3],
    gray: [f32; 3],
    monochrome: bool,
}

impl PsdChannelMixer {
    fn is_neutral(&self) -> bool {
        !self.monochrome && self.outputs == [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    }
}

/// Paramètres PSD-compatibles de l'étalonnage des couleurs : trois plages
/// (`shadows`, `midtones`, `highlights`) avec trois curseurs chacune
/// (`cyanRed`, `magentaGreen`, `yellowBlue`) dans `[-1, 1]`, et préservation
/// de la luminosité.
#[derive(Clone, Debug, PartialEq)]
struct PsdColorBalance {
    shadows: [f32; 3],
    midtones: [f32; 3],
    highlights: [f32; 3],
    preserve_luminosity: bool,
}

impl PsdColorBalance {
    fn is_neutral(&self) -> bool {
        self.shadows.iter().all(|value| *value == 0.0)
            && self.midtones.iter().all(|value| *value == 0.0)
            && self.highlights.iter().all(|value| *value == 0.0)
    }
}

/// Paramètres PSD-compatibles du réglage Noir et blanc : six curseurs de
/// plages chromatiques (`red`, `yellow`, `green`, `cyan`, `blue`, `magenta`)
/// dans `[-1, 1]`.
#[derive(Clone, Debug, PartialEq)]
struct PsdBlackWhite {
    ranges: [f32; 6],
}

impl PsdBlackWhite {
    fn is_neutral(&self) -> bool {
        self.ranges.iter().all(|value| *value == 0.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Op {
    Neutral,
    Exposure {
        exposure: f32,
        brightness: f32,
        contrast: f32,
        black_point: f32,
        recovery: f32,
        preserve_luminance: bool,
    },
    WhiteBalance {
        temperature: f32,
        tint: f32,
    },
    Levels {
        channel: RgbChannel,
        in_black: f32,
        in_white: f32,
        gamma: f32,
        out_black: f32,
        out_white: f32,
        psd_levels: Option<Box<PsdLevels>>,
    },
    Curves {
        channel: RgbChannel,
        black_point: f32,
        white_point: f32,
        interpolation: CurveInterpolation,
        strength: f32,
        psd_curves: Option<Box<PsdCurves>>,
    },
    Clarity {
        clarity: f32,
        texture: f32,
        range: ToneRange,
    },
    Hsl {
        band: HslBand,
        hue: f32,
        saturation: f32,
        luminance: f32,
        overlap: f32,
        psd_hsl: Option<Box<PsdHsl>>,
    },
    Vibrance {
        vibrance: f32,
        saturation: f32,
        skin_protect: bool,
    },
    ColorBalance {
        range: ToneRange3,
        hue: f32,
        amount: f32,
        preserve_luminosity: bool,
        psd_color_balance: Option<Box<PsdColorBalance>>,
    },
    ChannelMixer {
        output: MixerChannel,
        red: f32,
        green: f32,
        blue: f32,
        monochrome: bool,
        psd_mixer: Option<Box<PsdChannelMixer>>,
    },
    Monochrome {
        red: f32,
        green: f32,
        blue: f32,
        tone: [u8; 4],
        toning: f32,
        psd_bw: Option<Box<PsdBlackWhite>>,
    },
    ColorReplace {
        target: [u8; 4],
        replacement: [u8; 4],
        tolerance: f32,
        softness: f32,
    },
    Invert {
        channel: InvertChannel,
        blend: BlendMode,
        opacity: f32,
    },
    Posterize {
        levels: f32,
    },
    Threshold {
        threshold: f32,
    },
    Lut {
        intensity: f32,
        interpolation: LutInterpolation,
    },
    Sharpen {
        amount: f32,
        radius: f32,
        threshold: f32,
        halo: bool,
    },
    Denoise {
        luminance: f32,
        chroma: f32,
        detail: f32,
        engine: &'static str,
    },
    Deband {
        strength: f32,
        preserve_detail: f32,
    },
    ColorMatch {
        strength: f32,
        method: &'static str,
    },
    SuperResolution {
        factor: &'static str,
        denoise: bool,
        face: bool,
        engine: &'static str,
    },
}

/// Opérateur de réglage résolu, prêt à être appliqué à un tampon.
#[derive(Clone, Debug, PartialEq)]
pub struct AdjustmentOp {
    /// Identifiant du réglage (`exposure`, `curves`…).
    pub id: String,
    op: Op,
}

// ---------------------------------------------------------------------------
// Résolution depuis les descripteurs et ControlStore
// ---------------------------------------------------------------------------

fn find_control<'a>(
    descriptor: &'a AdjustmentDescriptor,
    id: &str,
) -> Option<&'a ControlDescriptor> {
    descriptor.controls.iter().find(|control| control.id == id)
}

fn resolve_number(
    descriptor: &AdjustmentDescriptor,
    owner_id: &str,
    controls: &ControlStore,
    id: &str,
) -> f64 {
    let Some(control) = find_control(descriptor, id) else {
        return 0.0;
    };
    let fallback = control.default_number;
    let raw = controls.number(owner_id, id).unwrap_or(fallback);
    let value = if raw.is_finite() { raw } else { fallback };
    match control.kind {
        ControlKind::Slider | ControlKind::Toggle => {
            let value = value.clamp(control.min, control.max);
            if value.is_finite() {
                value
            } else {
                fallback
            }
        }
        ControlKind::Color => value.round().clamp(0.0, 4_294_967_295.0),
        ControlKind::Choice | ControlKind::Action => value,
    }
}

fn resolve_bool(
    descriptor: &AdjustmentDescriptor,
    owner_id: &str,
    controls: &ControlStore,
    id: &str,
) -> bool {
    resolve_number(descriptor, owner_id, controls, id) >= 0.5
}

fn resolve_choice_static(
    descriptor: &AdjustmentDescriptor,
    owner_id: &str,
    controls: &ControlStore,
    id: &str,
) -> &'static str {
    let Some(control) = find_control(descriptor, id) else {
        return "";
    };
    let fallback = if !control.default_choice.is_empty() {
        control.default_choice
    } else {
        control.options.first().copied().unwrap_or("")
    };
    let requested = controls.choice(owner_id, id).unwrap_or(fallback);
    control
        .options
        .iter()
        .copied()
        .find(|option| *option == requested)
        .unwrap_or(fallback)
}

fn parse_rgb_channel(value: &str) -> RgbChannel {
    match value {
        "Rouge" => RgbChannel::Red,
        "Vert" => RgbChannel::Green,
        "Bleu" => RgbChannel::Blue,
        _ => RgbChannel::All,
    }
}

fn parse_curve_interpolation(value: &str) -> CurveInterpolation {
    match value {
        "Catmull-Rom" => CurveInterpolation::CatmullRom,
        "Linéaire" => CurveInterpolation::Linear,
        _ => CurveInterpolation::Monotone,
    }
}

fn parse_tone_range(value: &str) -> ToneRange {
    match value {
        "Ombres" => ToneRange::Shadows,
        "Hautes lumières" => ToneRange::Highlights,
        "Tout" => ToneRange::All,
        _ => ToneRange::Midtones,
    }
}

fn parse_tone_range3(value: &str) -> ToneRange3 {
    match value {
        "Tons moyens" => ToneRange3::Midtones,
        "Hautes lumières" => ToneRange3::Highlights,
        _ => ToneRange3::Shadows,
    }
}

fn parse_hsl_band(value: &str) -> HslBand {
    match value {
        "Orange" => HslBand::Orange,
        "Jaune" => HslBand::Yellow,
        "Vert" => HslBand::Green,
        "Cyan" => HslBand::Cyan,
        "Bleu" => HslBand::Blue,
        "Violet" => HslBand::Violet,
        "Magenta" => HslBand::Magenta,
        _ => HslBand::Red,
    }
}

fn parse_mixer_channel(value: &str) -> MixerChannel {
    match value {
        "Vert" => MixerChannel::Green,
        "Bleu" => MixerChannel::Blue,
        _ => MixerChannel::Red,
    }
}

fn parse_invert_channel(value: &str) -> InvertChannel {
    match value {
        "Rouge" => InvertChannel::Red,
        "Vert" => InvertChannel::Green,
        "Bleu" => InvertChannel::Blue,
        "Alpha" => InvertChannel::Alpha,
        _ => InvertChannel::All,
    }
}

fn parse_lut_interpolation(value: &str) -> LutInterpolation {
    match value {
        "Tétraédrique" => LutInterpolation::Tetrahedral,
        _ => LutInterpolation::Trilinear,
    }
}

fn parse_super_factor(value: &str) -> f32 {
    match value {
        "×1,5" => 1.5,
        "×3" => 3.0,
        "×4" => 4.0,
        _ => 2.0,
    }
}

fn argb_bytes(value: f64) -> [u8; 4] {
    let clamped = if value.is_finite() {
        value.round().clamp(0.0, 4_294_967_295.0) as u32
    } else {
        0
    };
    [
        ((clamped >> 24) & 0xFF) as u8,
        ((clamped >> 16) & 0xFF) as u8,
        ((clamped >> 8) & 0xFF) as u8,
        (clamped & 0xFF) as u8,
    ]
}

const PSD_CURVE_CHANNELS: [&str; 4] = ["rgb", "red", "green", "blue"];
const PSD_LEVEL_PARAMS: [&str; 5] = ["inBlack", "inWhite", "gamma", "outBlack", "outWhite"];
const PSD_LEVEL_DEFAULTS: [f32; 5] = [0.0, 1.0, 1.0, 0.0, 1.0];

/// Résout les contrôles structurés PSD `psd.levels.<canal>.<param>`.
fn resolve_psd_levels(owner_id: &str, controls: &ControlStore) -> Option<Box<PsdLevels>> {
    let prefix = format!("{owner_id}/psd.levels.");
    if !controls.entries().any(|(key, _)| key.starts_with(&prefix)) {
        return None;
    }
    let mut channels = [PSD_LEVEL_DEFAULTS; 4];
    for (channel_index, channel) in PSD_CURVE_CHANNELS.iter().enumerate() {
        for (param_index, param) in PSD_LEVEL_PARAMS.iter().enumerate() {
            let control_id = format!("psd.levels.{channel}.{param}");
            if let Some(raw) = controls.number(owner_id, &control_id) {
                if raw.is_finite() {
                    let value = raw as f32;
                    channels[channel_index][param_index] = match *param {
                        "gamma" => value.clamp(0.1, 4.0),
                        _ => value.clamp(0.0, 1.0),
                    };
                }
            }
        }
    }
    let levels = PsdLevels { channels };
    if levels.is_neutral() {
        None
    } else {
        Some(Box::new(levels))
    }
}

/// Résout les contrôles structurés PSD `psd.curves.<canal>.<i>.{x,y}`.
fn resolve_psd_curves(owner_id: &str, controls: &ControlStore) -> Option<Box<PsdCurves>> {
    let prefix = format!("{owner_id}/psd.curves.");
    if !controls.entries().any(|(key, _)| key.starts_with(&prefix)) {
        return None;
    }
    let mut channels: [Vec<(f32, f32)>; 4] = Default::default();
    for (channel_index, channel) in PSD_CURVE_CHANNELS.iter().enumerate() {
        let mut points = Vec::new();
        for index in 0..64 {
            let x_id = format!("psd.curves.{channel}.{index}.x");
            let y_id = format!("psd.curves.{channel}.{index}.y");
            let (Some(raw_x), Some(raw_y)) = (
                controls.number(owner_id, &x_id),
                controls.number(owner_id, &y_id),
            ) else {
                break;
            };
            if !raw_x.is_finite() || !raw_y.is_finite() {
                break;
            }
            points.push((
                (raw_x as f32).clamp(0.0, 1.0),
                (raw_y as f32).clamp(0.0, 1.0),
            ));
        }
        channels[channel_index] = points;
    }
    let curves = PsdCurves { channels };
    if curves.is_neutral() {
        None
    } else {
        Some(Box::new(curves))
    }
}

const PSD_HSL_RANGES: [&str; 6] = ["reds", "yellows", "greens", "cyans", "blues", "magentas"];

fn resolve_psd_hsl(owner_id: &str, controls: &ControlStore) -> Option<Box<PsdHsl>> {
    let prefix = format!("{owner_id}/psd.hsl.");
    if !controls.entries().any(|(key, _)| key.starts_with(&prefix)) {
        return None;
    }
    let mut master = [0.0f32; 3];
    for (index, component) in ["hue", "saturation", "luminance"].iter().enumerate() {
        if let Some(value) = controls.number(owner_id, &format!("psd.hsl.master.{component}")) {
            if value.is_finite() {
                master[index] = if *component == "hue" {
                    (value as f32).clamp(-180.0, 180.0)
                } else {
                    (value as f32).clamp(-1.0, 1.0)
                };
            }
        }
    }
    let mut ranges = [[0.0f32; 3]; 6];
    for (band_index, band) in PSD_HSL_RANGES.iter().enumerate() {
        for (index, component) in ["hue", "saturation", "luminance"].iter().enumerate() {
            let control_id = format!("psd.hsl.{band}.{component}");
            if let Some(value) = controls.number(owner_id, &control_id) {
                if value.is_finite() {
                    ranges[band_index][index] = if *component == "hue" {
                        (value as f32).clamp(-180.0, 180.0)
                    } else {
                        (value as f32).clamp(-1.0, 1.0)
                    };
                }
            }
        }
    }
    let hsl = PsdHsl { master, ranges };
    if hsl.is_neutral() {
        None
    } else {
        Some(Box::new(hsl))
    }
}

fn resolve_psd_mixer(owner_id: &str, controls: &ControlStore) -> Option<Box<PsdChannelMixer>> {
    let prefix = format!("{owner_id}/psd.mixer.");
    if !controls.entries().any(|(key, _)| key.starts_with(&prefix)) {
        return None;
    }
    let mut outputs = [[1.0f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let output_names = ["red", "green", "blue"];
    let input_names = ["red", "green", "blue"];
    for (out_index, output) in output_names.iter().enumerate() {
        for (in_index, input) in input_names.iter().enumerate() {
            let control_id = format!("psd.mixer.{output}.{input}");
            if let Some(value) = controls.number(owner_id, &control_id) {
                if value.is_finite() {
                    outputs[out_index][in_index] = (value as f32).clamp(-4.0, 4.0);
                }
            }
        }
    }
    let mut gray = [0.3f32, 0.59, 0.11];
    for (index, input) in input_names.iter().enumerate() {
        let control_id = format!("psd.mixer.gray.{input}");
        if let Some(value) = controls.number(owner_id, &control_id) {
            if value.is_finite() {
                gray[index] = (value as f32).clamp(-4.0, 4.0);
            }
        }
    }
    let monochrome = controls
        .number(owner_id, "psd.mixer.monochrome")
        .map(|value| value >= 0.5)
        .unwrap_or(false);
    let mixer = PsdChannelMixer {
        outputs,
        gray,
        monochrome,
    };
    if mixer.is_neutral() {
        None
    } else {
        Some(Box::new(mixer))
    }
}

const PSD_BW_RANGES: [&str; 6] = ["red", "yellow", "green", "cyan", "blue", "magenta"];

fn resolve_psd_color_balance(
    owner_id: &str,
    controls: &ControlStore,
) -> Option<Box<PsdColorBalance>> {
    let prefix = format!("{owner_id}/psd.colorBalance.");
    if !controls.entries().any(|(key, _)| key.starts_with(&prefix)) {
        return None;
    }
    let ranges = ["shadows", "midtones", "highlights"];
    let components = ["cyanRed", "magentaGreen", "yellowBlue"];
    let mut values = [[0.0f32; 3]; 3];
    for (range_index, range) in ranges.iter().enumerate() {
        for (component_index, component) in components.iter().enumerate() {
            let control_id = format!("psd.colorBalance.{range}.{component}");
            if let Some(raw) = controls.number(owner_id, &control_id) {
                if raw.is_finite() {
                    values[range_index][component_index] = (raw as f32).clamp(-1.0, 1.0);
                }
            }
        }
    }
    let preserve_luminosity = controls
        .number(owner_id, "psd.colorBalance.preserveLuminosity")
        .map(|value| value >= 0.5)
        .unwrap_or(true);
    let balance = PsdColorBalance {
        shadows: values[0],
        midtones: values[1],
        highlights: values[2],
        preserve_luminosity,
    };
    if balance.is_neutral() {
        None
    } else {
        Some(Box::new(balance))
    }
}

fn resolve_psd_bw(owner_id: &str, controls: &ControlStore) -> Option<Box<PsdBlackWhite>> {
    let prefix = format!("{owner_id}/psd.bw.");
    if !controls.entries().any(|(key, _)| key.starts_with(&prefix)) {
        return None;
    }
    let mut ranges = [0.0f32; 6];
    for (index, range) in PSD_BW_RANGES.iter().enumerate() {
        let control_id = format!("psd.bw.{range}");
        if let Some(raw) = controls.number(owner_id, &control_id) {
            if raw.is_finite() {
                ranges[index] = (raw as f32).clamp(-1.0, 1.0);
            }
        }
    }
    let bw = PsdBlackWhite { ranges };
    if bw.is_neutral() {
        None
    } else {
        Some(Box::new(bw))
    }
}

impl AdjustmentOp {
    /// Résout un réglage depuis ses métadonnées, son propriétaire de contrôles
    /// (`adj:<instance>`) et les valeurs explicites de la session.
    ///
    /// Les contrôles absents retombent sur les défauts du descripteur. Les
    /// valeurs non finies sont ignorées (défaut), les valeurs finies hors
    /// plage sont bornées, un choix inconnu retombe sur le défaut et un
    /// identifiant de réglage inconnu produit un opérateur neutre.
    pub fn resolve(info: &AdjustmentInfo, owner_id: &str, controls: &ControlStore) -> Self {
        let id = info.id.clone();
        let Some(descriptor) = descriptor(&info.id) else {
            return Self {
                id,
                op: Op::Neutral,
            };
        };
        let number = |control_id: &str| resolve_number(descriptor, owner_id, controls, control_id);
        let boolean = |control_id: &str| resolve_bool(descriptor, owner_id, controls, control_id);
        let choice =
            |control_id: &str| resolve_choice_static(descriptor, owner_id, controls, control_id);
        let op = match info.id.as_str() {
            "exposure" => Op::Exposure {
                exposure: number("exposure") as f32,
                brightness: number("brightness") as f32,
                contrast: number("contrast") as f32,
                black_point: number("blackPoint") as f32,
                recovery: number("recovery") as f32,
                preserve_luminance: boolean("preserveLuminance"),
            },
            "whiteBalance" => Op::WhiteBalance {
                temperature: number("temperature") as f32,
                tint: number("tint") as f32,
            },
            "levels" => Op::Levels {
                channel: parse_rgb_channel(choice("channel")),
                in_black: number("inBlack") as f32,
                in_white: number("inWhite") as f32,
                gamma: number("gamma") as f32,
                out_black: number("outBlack") as f32,
                out_white: number("outWhite") as f32,
                psd_levels: resolve_psd_levels(owner_id, controls),
            },
            "curves" => Op::Curves {
                channel: parse_rgb_channel(choice("channel")),
                black_point: number("blackPoint") as f32,
                white_point: number("whitePoint") as f32,
                interpolation: parse_curve_interpolation(choice("interpolation")),
                strength: number("strength") as f32,
                psd_curves: resolve_psd_curves(owner_id, controls),
            },
            "clarity" => Op::Clarity {
                clarity: number("clarity") as f32,
                texture: number("texture") as f32,
                range: parse_tone_range(choice("range")),
            },
            "hsl" => Op::Hsl {
                band: parse_hsl_band(choice("band")),
                hue: number("hue") as f32,
                saturation: number("saturation") as f32,
                luminance: number("luminance") as f32,
                overlap: number("overlap") as f32,
                psd_hsl: resolve_psd_hsl(owner_id, controls),
            },
            "vibrance" => Op::Vibrance {
                vibrance: number("vibrance") as f32,
                saturation: number("saturation") as f32,
                skin_protect: boolean("skinProtect"),
            },
            "colorBalance" => Op::ColorBalance {
                range: parse_tone_range3(choice("range")),
                hue: number("hue") as f32,
                amount: number("amount") as f32,
                preserve_luminosity: boolean("preserveLuminosity"),
                psd_color_balance: resolve_psd_color_balance(owner_id, controls),
            },
            "channelMixer" => Op::ChannelMixer {
                output: parse_mixer_channel(choice("output")),
                red: number("red") as f32,
                green: number("green") as f32,
                blue: number("blue") as f32,
                monochrome: boolean("monochrome"),
                psd_mixer: resolve_psd_mixer(owner_id, controls),
            },
            "monochrome" => Op::Monochrome {
                red: number("red") as f32,
                green: number("green") as f32,
                blue: number("blue") as f32,
                tone: argb_bytes(number("tone")),
                toning: number("toning") as f32,
                psd_bw: resolve_psd_bw(owner_id, controls),
            },
            "colorReplace" => Op::ColorReplace {
                target: argb_bytes(number("target")),
                replacement: argb_bytes(number("replacement")),
                tolerance: number("tolerance") as f32,
                softness: number("softness") as f32,
            },
            "invert" => Op::Invert {
                channel: parse_invert_channel(choice("channel")),
                blend: {
                    let label = controls.choice(owner_id, "blend").unwrap_or_else(|| {
                        find_control(descriptor, "blend")
                            .map(|control| control.default_choice)
                            .unwrap_or("Normal")
                    });
                    BlendMode::from_label_or_normal(label)
                },
                opacity: number("opacity") as f32,
            },
            "posterize" => Op::Posterize {
                levels: number("levels") as f32,
            },
            "threshold" => Op::Threshold {
                threshold: number("threshold") as f32,
            },
            "lut" => Op::Lut {
                intensity: number("intensity") as f32,
                interpolation: parse_lut_interpolation(choice("interpolation")),
            },
            "sharpen" => Op::Sharpen {
                amount: number("amount") as f32,
                radius: number("radius") as f32,
                threshold: number("threshold") as f32,
                halo: boolean("halo"),
            },
            "denoise" => Op::Denoise {
                luminance: number("luminance") as f32,
                chroma: number("chroma") as f32,
                detail: number("detail") as f32,
                engine: choice("engine"),
            },
            "deband" => Op::Deband {
                strength: number("strength") as f32,
                preserve_detail: number("preserveDetail") as f32,
            },
            "colorMatch" => Op::ColorMatch {
                strength: number("strength") as f32,
                method: choice("method"),
            },
            "superResolution" => Op::SuperResolution {
                factor: choice("factor"),
                denoise: boolean("denoise"),
                face: boolean("face"),
                engine: choice("engine"),
            },
            _ => Op::Neutral,
        };
        Self { id, op }
    }

    /// Vrai si les paramètres résolus sont neutres (aucun pixel modifié).
    pub fn is_neutral(&self) -> bool {
        match &self.op {
            Op::Neutral => true,
            Op::Exposure {
                exposure,
                brightness,
                contrast,
                black_point,
                recovery,
                ..
            } => {
                *exposure == 0.0
                    && *brightness == 0.0
                    && *contrast == 0.0
                    && *black_point == 0.0
                    && *recovery == 0.0
            }
            Op::WhiteBalance { temperature, tint } => *temperature == 6500.0 && *tint == 0.0,
            Op::Levels {
                in_black,
                in_white,
                gamma,
                out_black,
                out_white,
                psd_levels,
                ..
            } => {
                *in_black == 0.0
                    && *in_white == 1.0
                    && *gamma == 1.0
                    && *out_black == 0.0
                    && *out_white == 1.0
                    && psd_levels.as_deref().is_none_or(PsdLevels::is_neutral)
            }
            Op::Curves {
                black_point,
                white_point,
                strength,
                psd_curves,
                ..
            } => {
                *black_point == 0.0
                    && *white_point == 1.0
                    && *strength == 0.0
                    && psd_curves.as_deref().is_none_or(PsdCurves::is_neutral)
            }
            Op::Clarity {
                clarity, texture, ..
            } => *clarity == 0.0 && *texture == 0.0,
            Op::Hsl {
                hue,
                saturation,
                luminance,
                psd_hsl,
                ..
            } => {
                *hue == 0.0
                    && *saturation == 0.0
                    && *luminance == 0.0
                    && psd_hsl.as_deref().is_none_or(PsdHsl::is_neutral)
            }
            Op::Vibrance {
                vibrance,
                saturation,
                ..
            } => *vibrance == 0.0 && *saturation == 0.0,
            Op::ColorBalance {
                amount,
                psd_color_balance,
                ..
            } => {
                *amount == 0.0
                    && psd_color_balance
                        .as_deref()
                        .is_none_or(PsdColorBalance::is_neutral)
            }
            Op::ChannelMixer {
                output,
                red,
                green,
                blue,
                monochrome,
                psd_mixer,
            } => {
                let base_neutral = if *monochrome {
                    false
                } else {
                    match output {
                        MixerChannel::Red => *red == 1.0 && *green == 0.0 && *blue == 0.0,
                        MixerChannel::Green => *red == 0.0 && *green == 1.0 && *blue == 0.0,
                        MixerChannel::Blue => *red == 0.0 && *green == 0.0 && *blue == 1.0,
                    }
                };
                base_neutral && psd_mixer.as_deref().is_none_or(PsdChannelMixer::is_neutral)
            }
            Op::Monochrome { .. } => false,
            Op::ColorReplace {
                target,
                replacement,
                ..
            } => target[1..4] == replacement[1..4],
            Op::Invert { opacity, .. } => *opacity == 0.0,
            Op::Posterize { levels } => *levels >= 255.0,
            Op::Threshold { .. } => false,
            Op::Lut { .. } => true,
            Op::Sharpen { amount, .. } => *amount == 0.0,
            Op::Denoise {
                luminance, chroma, ..
            } => *luminance == 0.0 && *chroma == 0.0,
            Op::Deband { strength, .. } => *strength == 0.0,
            Op::ColorMatch { .. } => true,
            // En M8, le moteur `Serveur` est refusé (aucun appel réseau) et
            // se comporte comme une identité documentée ; le moteur local est
            // un opérateur non neutre.
            Op::SuperResolution { engine, .. } => *engine == "Serveur",
        }
    }

    /// Nombre de pixels de halo nécessaires pour appliquer l'opérateur sans
    /// couture de tuile (0 pour les opérateurs ponctuels ou neutres).
    ///
    /// Contrat pour le rendu tuilé (sans modifier `render.rs`) : composer la
    /// tuile dans un tampon étendu de `halo` pixels au-delà de chaque bord
    /// (borné au document), appeler [`AdjustmentOp::apply_buffer_at`] avec les
    /// dimensions étendues et l'origine document du tampon, puis copier la
    /// zone intérieure `[halo, halo + tuile)` dans la tuile de sortie. Pour
    /// `deband`, l'origine globale garantit que le tramage TPDF est identique
    /// au rendu plein buffer ; pour tous les opérateurs spatiaux, le halo
    /// supprime les discontinuités aux frontières de tuiles internes.
    pub fn tile_halo(&self) -> u32 {
        if self.is_neutral() {
            return 0;
        }
        match &self.op {
            Op::Denoise { engine, .. } => {
                if *engine == "Rapide" {
                    1
                } else {
                    2
                }
            }
            Op::Deband { .. } => 1,
            Op::Clarity {
                clarity, texture, ..
            } => {
                if *clarity != 0.0 {
                    16
                } else if *texture != 0.0 {
                    2
                } else {
                    0
                }
            }
            Op::Sharpen { radius, .. } => (radius.round() as i64).clamp(1, 32) as u32,
            Op::SuperResolution { .. } => 2,
            _ => 0,
        }
    }

    /// Options de super-résolution classiques dérivées des contrôles résolus
    /// (`None` si l'opérateur n'est pas `superResolution`).
    ///
    /// Le facteur invalide retombe sur `×2`, `Serveur` est transmis pour que
    /// le moteur `auto_retouch` le refuse avec une erreur typée et `face` est
    /// conservé sans effet en M8.
    pub fn super_resolution_options(&self) -> Option<SuperResolutionOptions> {
        let Op::SuperResolution {
            factor,
            denoise,
            face,
            engine,
        } = &self.op
        else {
            return None;
        };
        Some(SuperResolutionOptions {
            factor: parse_super_factor(factor),
            denoise: *denoise,
            face: *face,
            engine: if *engine == "Serveur" {
                SuperResolutionEngine::Server
            } else {
                SuperResolutionEngine::Local
            },
        })
    }

    /// Délègue la super-résolution au moteur classique déterministe
    /// [`crate::auto_retouch::super_resolution_grid`] (dimensions
    /// `round(w·factor) × round(h·factor)`, débruitage optionnel, garde-fou
    /// 100 MP et refus du moteur serveur). Renvoie `None` pour un opérateur
    /// autre que `superResolution`.
    pub fn apply_super_resolution(
        &self,
        grid: &TileGrid,
        width: u32,
        height: u32,
    ) -> Option<Result<TileGrid, SuperResolutionError>> {
        let options = self.super_resolution_options()?;
        Some(super_resolution_grid(grid, width, height, options))
    }

    /// Applique le réglage à un tampon linéaire prémultiplié de dimensions
    /// `width × height` (une tuile ou une image complète).
    ///
    /// Un opérateur neutre ne touche pas le tampon. Pour les opérateurs
    /// spatiaux, les bords sont clampés au tampon : aucun voisin hors tampon
    /// n'est lu. Le tampon est supposé commencer à l'origine document `(0, 0)` ;
    /// utiliser [`AdjustmentOp::apply_buffer_at`] pour un tampon étendu.
    pub fn apply_buffer(&self, buffer: &mut [LinRgba], width: u32, height: u32) {
        self.apply_buffer_at(buffer, width, height, 0, 0);
    }

    /// Applique le réglage à un tampon linéaire prémultiplié en déclarant les
    /// coordonnées document `(origin_x, origin_y)` de son pixel `(0, 0)`.
    ///
    /// Identique à [`AdjustmentOp::apply_buffer`] pour les opérateurs ponctuels
    /// et spatiaux, sauf `deband` dont le hachage TPDF utilise les coordonnées
    /// **globales** `origin + (x, y)` : un tampon étendu avec halo traité par
    /// tuiles produit alors exactement les mêmes pixels que le rendu plein
    /// buffer (voir [`AdjustmentOp::tile_halo`]).
    pub fn apply_buffer_at(
        &self,
        buffer: &mut [LinRgba],
        width: u32,
        height: u32,
        origin_x: u32,
        origin_y: u32,
    ) {
        if self.is_neutral() || buffer.is_empty() {
            return;
        }
        match &self.op {
            Op::Clarity {
                clarity,
                texture,
                range,
            } => {
                apply_clarity_spatial(buffer, width, height, *clarity, *texture, *range);
            }
            Op::Sharpen {
                amount,
                radius,
                threshold,
                halo,
            } => {
                apply_sharpen_spatial(buffer, width, height, *amount, *radius, *threshold, *halo);
            }
            Op::Denoise {
                luminance,
                chroma,
                detail,
                engine,
            } => {
                apply_denoise_spatial(buffer, width, height, *luminance, *chroma, *detail, engine);
            }
            Op::Deband {
                strength,
                preserve_detail,
            } => {
                apply_deband_spatial(
                    buffer,
                    width,
                    height,
                    *strength,
                    *preserve_detail,
                    origin_x,
                    origin_y,
                );
            }
            Op::SuperResolution { denoise, .. } => {
                apply_super_resolution_spatial(buffer, width, height, *denoise);
            }
            Op::Curves {
                channel,
                black_point,
                white_point,
                interpolation,
                strength,
                psd_curves,
            } => {
                if let Some(psd) = psd_curves {
                    let samplers: [Option<CurveSampler>; 4] = std::array::from_fn(|index| {
                        let points = &psd.channels[index];
                        if points.len() >= 2 {
                            Some(CurveSampler::new(points, *interpolation))
                        } else {
                            None
                        }
                    });
                    for pixel in buffer.iter_mut() {
                        *pixel =
                            map_straight(*pixel, |rgb| apply_curves_psd_prepared(rgb, &samplers));
                    }
                } else {
                    // L'échantillonneur de courbe est indépendant du pixel :
                    // on le construit une fois par tampon au lieu de l'allouer
                    // pour chaque pixel.
                    let sampler = curves_sampler(*interpolation, *strength);
                    for pixel in buffer.iter_mut() {
                        *pixel = map_straight(*pixel, |rgb| {
                            apply_curves_prepared(
                                rgb,
                                *channel,
                                *black_point,
                                *white_point,
                                sampler.as_ref(),
                            )
                        });
                    }
                }
            }
            _ => {
                for pixel in buffer.iter_mut() {
                    *pixel = self.apply_pixel(*pixel);
                }
            }
        }
    }

    /// Applique la version ponctuelle du réglage à un pixel. Retourne le pixel
    /// inchangé pour les opérateurs spatiaux et les opérateurs neutres.
    pub fn apply_pixel(&self, pixel: LinRgba) -> LinRgba {
        if self.is_neutral() {
            return pixel;
        }
        match &self.op {
            Op::Exposure { .. }
            | Op::WhiteBalance { .. }
            | Op::Levels { .. }
            | Op::Curves { .. }
            | Op::Hsl { .. }
            | Op::Vibrance { .. }
            | Op::ColorBalance { .. }
            | Op::ChannelMixer { .. }
            | Op::Monochrome { .. }
            | Op::ColorReplace { .. }
            | Op::Invert { .. }
            | Op::Posterize { .. }
            | Op::Threshold { .. } => self.apply_point_op(pixel),
            Op::Neutral
            | Op::Clarity { .. }
            | Op::Lut { .. }
            | Op::Sharpen { .. }
            | Op::Denoise { .. }
            | Op::Deband { .. }
            | Op::ColorMatch { .. }
            | Op::SuperResolution { .. } => pixel,
        }
    }

    fn apply_point_op(&self, pixel: LinRgba) -> LinRgba {
        if !pixel.a.is_finite() || pixel.a <= 0.0 {
            return pixel;
        }
        match &self.op {
            Op::Exposure {
                exposure,
                brightness,
                contrast,
                black_point,
                recovery,
                preserve_luminance,
            } => map_straight(pixel, |rgb| {
                apply_exposure(
                    rgb,
                    *exposure,
                    *brightness,
                    *contrast,
                    *black_point,
                    *recovery,
                    *preserve_luminance,
                )
            }),
            Op::WhiteBalance { temperature, tint } => {
                map_straight(pixel, |rgb| apply_white_balance(rgb, *temperature, *tint))
            }
            Op::Levels {
                channel,
                in_black,
                in_white,
                gamma,
                out_black,
                out_white,
                psd_levels,
            } => {
                if let Some(psd) = psd_levels {
                    map_straight(pixel, |rgb| apply_levels_psd(rgb, psd))
                } else {
                    map_straight(pixel, |rgb| {
                        apply_levels(
                            rgb, *channel, *in_black, *in_white, *gamma, *out_black, *out_white,
                        )
                    })
                }
            }
            Op::Curves {
                channel,
                black_point,
                white_point,
                interpolation,
                strength,
                psd_curves,
            } => {
                if let Some(psd) = psd_curves {
                    let samplers: [Option<CurveSampler>; 4] = std::array::from_fn(|index| {
                        let points = &psd.channels[index];
                        if points.len() >= 2 {
                            Some(CurveSampler::new(points, *interpolation))
                        } else {
                            None
                        }
                    });
                    map_straight(pixel, |rgb| apply_curves_psd_prepared(rgb, &samplers))
                } else {
                    map_straight(pixel, |rgb| {
                        apply_curves(
                            rgb,
                            *channel,
                            *black_point,
                            *white_point,
                            *interpolation,
                            *strength,
                        )
                    })
                }
            }
            Op::Hsl {
                band,
                hue,
                saturation,
                luminance,
                overlap,
                psd_hsl,
            } => {
                if let Some(psd) = psd_hsl {
                    map_straight(pixel, |rgb| apply_hsl_psd(rgb, psd))
                } else {
                    map_straight(pixel, |rgb| {
                        apply_hsl(rgb, *band, *hue, *saturation, *luminance, *overlap)
                    })
                }
            }
            Op::Vibrance {
                vibrance,
                saturation,
                skin_protect,
            } => map_straight(pixel, |rgb| {
                apply_vibrance(rgb, *vibrance, *saturation, *skin_protect)
            }),
            Op::ColorBalance {
                range,
                hue,
                amount,
                preserve_luminosity,
                psd_color_balance,
            } => {
                if let Some(psd) = psd_color_balance {
                    map_straight(pixel, |rgb| apply_color_balance_psd(rgb, psd))
                } else {
                    map_straight(pixel, |rgb| {
                        apply_color_balance(rgb, *range, *hue, *amount, *preserve_luminosity)
                    })
                }
            }
            Op::ChannelMixer {
                output,
                red,
                green,
                blue,
                monochrome,
                psd_mixer,
            } => {
                if let Some(psd) = psd_mixer {
                    map_straight(pixel, |rgb| apply_channel_mixer_psd(rgb, psd))
                } else {
                    map_straight(pixel, |rgb| {
                        apply_channel_mixer(rgb, *output, *red, *green, *blue, *monochrome)
                    })
                }
            }
            Op::Monochrome {
                red,
                green,
                blue,
                tone,
                toning,
                psd_bw,
            } => {
                if let Some(psd) = psd_bw {
                    map_straight(pixel, |rgb| apply_black_white_psd(rgb, psd))
                } else {
                    map_straight(pixel, |rgb| {
                        apply_monochrome(rgb, *red, *green, *blue, *tone, *toning)
                    })
                }
            }
            Op::ColorReplace {
                target,
                replacement,
                tolerance,
                softness,
            } => map_straight(pixel, |rgb| {
                apply_color_replace(rgb, *target, *replacement, *tolerance, *softness)
            }),
            Op::Invert {
                channel,
                blend,
                opacity,
            } => apply_invert(pixel, *channel, *blend, *opacity),
            Op::Posterize { levels } => map_straight(pixel, |rgb| apply_posterize(rgb, *levels)),
            Op::Threshold { threshold } => {
                map_straight(pixel, |rgb| apply_threshold(rgb, *threshold))
            }
            _ => pixel,
        }
    }
}

// ---------------------------------------------------------------------------
// Utilitaires couleur et tampon
// ---------------------------------------------------------------------------

fn luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn map_straight(pixel: LinRgba, transform: impl FnOnce([f32; 3]) -> [f32; 3]) -> LinRgba {
    let alpha = pixel.a;
    if !alpha.is_finite() || alpha <= 0.0 {
        return pixel;
    }
    let straight = pixel.straight();
    let mut input = [0.0f32; 3];
    for index in 0..3 {
        input[index] = if straight[index].is_finite() {
            straight[index].clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    let output = transform(input);
    let mut result = [0.0f32; 3];
    for index in 0..3 {
        result[index] = if output[index].is_finite() {
            output[index].clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    LinRgba {
        r: result[0] * alpha,
        g: result[1] * alpha,
        b: result[2] * alpha,
        a: alpha,
    }
}

fn straight_of(pixel: LinRgba) -> [f32; 3] {
    let straight = pixel.straight();
    [
        if straight[0].is_finite() {
            straight[0].clamp(0.0, 1.0)
        } else {
            0.0
        },
        if straight[1].is_finite() {
            straight[1].clamp(0.0, 1.0)
        } else {
            0.0
        },
        if straight[2].is_finite() {
            straight[2].clamp(0.0, 1.0)
        } else {
            0.0
        },
    ]
}

fn rgb_to_hsl(rgb: [f32; 3]) -> [f32; 3] {
    let r = rgb[0].clamp(0.0, 1.0);
    let g = rgb[1].clamp(0.0, 1.0);
    let b = rgb[2].clamp(0.0, 1.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let delta = max - min;
    if delta.abs() < 1e-8 {
        return [0.0, 0.0, l];
    }
    let s = if l > 0.5 {
        delta / (2.0 - max - min)
    } else {
        delta / (max + min)
    };
    let mut hue = if max == r {
        ((g - b) / delta + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if max == g {
        ((b - r) / delta + 2.0) / 6.0
    } else {
        ((r - g) / delta + 4.0) / 6.0
    };
    hue = hue.rem_euclid(1.0) * 360.0;
    [hue, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0)]
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        p + (q - p) * 6.0 * t
    } else if t < 0.5 {
        q
    } else if t < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - t) * 6.0
    } else {
        p
    }
}

fn hsl_to_rgb(hsl: [f32; 3]) -> [f32; 3] {
    let h = hsl[0].rem_euclid(360.0) / 360.0;
    let s = hsl[1].clamp(0.0, 1.0);
    let l = hsl[2].clamp(0.0, 1.0);
    if s <= 1e-8 {
        return [l, l, l];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    [
        hue_to_rgb(p, q, h + 1.0 / 3.0).clamp(0.0, 1.0),
        hue_to_rgb(p, q, h).clamp(0.0, 1.0),
        hue_to_rgb(p, q, h - 1.0 / 3.0).clamp(0.0, 1.0),
    ]
}

/// Flou boîte séparable déterministe sur un tampon prémultiplié, bords
/// clampés au tampon. Le rayon est borné à 32 pixels pour rester prévisible.
fn box_blur(pixels: &[LinRgba], width: usize, height: usize, radius: usize) -> Vec<LinRgba> {
    let count = width * height;
    if radius == 0 || width == 0 || height == 0 || pixels.len() != count {
        return pixels.to_vec();
    }
    let radius = radius.min(32).min(width.max(height).max(1));
    let window = (2 * radius + 1) as f32;
    let inv_window = 1.0 / window;
    let mut horizontal = vec![LinRgba::default(); count];
    for y in 0..height {
        for x in 0..width {
            let mut sums = [0.0f32; 4];
            for delta in -(radius as isize)..=(radius as isize) {
                let sx = (x as isize + delta).clamp(0, width as isize - 1) as usize;
                let p = pixels[y * width + sx];
                sums[0] += p.r;
                sums[1] += p.g;
                sums[2] += p.b;
                sums[3] += p.a;
            }
            horizontal[y * width + x] = LinRgba {
                r: sums[0] * inv_window,
                g: sums[1] * inv_window,
                b: sums[2] * inv_window,
                a: sums[3] * inv_window,
            };
        }
    }
    let mut output = vec![LinRgba::default(); count];
    for y in 0..height {
        for x in 0..width {
            let mut sums = [0.0f32; 4];
            for delta in -(radius as isize)..=(radius as isize) {
                let sy = (y as isize + delta).clamp(0, height as isize - 1) as usize;
                let p = horizontal[sy * width + x];
                sums[0] += p.r;
                sums[1] += p.g;
                sums[2] += p.b;
                sums[3] += p.a;
            }
            output[y * width + x] = LinRgba {
                r: sums[0] * inv_window,
                g: sums[1] * inv_window,
                b: sums[2] * inv_window,
                a: sums[3] * inv_window,
            };
        }
    }
    output
}

fn blurred_straight(blurred: LinRgba, fallback: [f32; 3]) -> [f32; 3] {
    if blurred.a > 1e-6 {
        straight_of(blurred)
    } else {
        fallback
    }
}

fn dimensions_match(buffer: &[LinRgba], width: u32, height: u32) -> Option<(usize, usize)> {
    let width = width as usize;
    let height = height as usize;
    if width == 0 || height == 0 || width * height != buffer.len() {
        None
    } else {
        Some((width, height))
    }
}

// ---------------------------------------------------------------------------
// Opérateurs ponctuels
// ---------------------------------------------------------------------------

/// Exposition : gain linéaire `2^exposure`, point noir additif linéaire,
/// luminosité additive linéaire (`brightness * 0.25`), contraste dans sRGB
/// encodé autour de 0,5 (`facteur = 1 + contrast`), récupération douce des
/// hautes lumières (`x / (1 + recovery * x⁴ / 4)`).
///
/// Si `preserve_luminance` est vrai, la courbe est évaluée sur la luminance
/// d'origine pour obtenir la luminance cible, puis les canaux filtrés sont
/// remis à cette luminance (les rapports chromatiques sont préservés). Sinon
/// la courbe s'applique indépendamment à chaque canal.
fn apply_exposure(
    rgb: [f32; 3],
    exposure: f32,
    brightness: f32,
    contrast: f32,
    black_point: f32,
    recovery: f32,
    preserve_luminance: bool,
) -> [f32; 3] {
    let curve = |value: f32| -> f32 {
        let mut x = value.clamp(0.0, 1.0) * 2f32.powf(exposure);
        if black_point != 0.0 {
            x -= black_point;
        }
        if brightness != 0.0 {
            x += brightness * 0.25;
        }
        if contrast != 0.0 {
            let encoded = linear_to_srgb(x.clamp(0.0, 1.0));
            let adjusted = ((encoded - 0.5) * (1.0 + contrast) + 0.5).clamp(0.0, 1.0);
            x = srgb_to_linear(adjusted);
        }
        x = x.clamp(0.0, 1.0);
        if recovery > 0.0 {
            let x2 = x * x;
            x /= 1.0 + recovery * 0.25 * x2 * x2;
        }
        if x.is_finite() {
            x.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    if !preserve_luminance {
        return [curve(rgb[0]), curve(rgb[1]), curve(rgb[2])];
    }
    let original_luma = luma(rgb);
    let target_luma = curve(original_luma);
    let mut result = [curve(rgb[0]), curve(rgb[1]), curve(rgb[2])];
    let result_luma = luma(result);
    if result_luma > 1e-6 {
        let scale = target_luma / result_luma;
        for channel in &mut result {
            *channel *= scale;
        }
    } else if target_luma > 1e-6 {
        result = [target_luma; 3];
    }
    result
}

/// Balance des blancs : gains linéaires chauds/froids et teinte vert/magenta.
/// 6500 K et teinte 0 donnent exactement `[1, 1, 1]`.
fn apply_white_balance(rgb: [f32; 3], temperature: f32, tint: f32) -> [f32; 3] {
    let warm = ((temperature - 6500.0) / 4500.0).clamp(-1.0, 1.0);
    let tint_norm = (tint / 100.0).clamp(-1.0, 1.0);
    let gains = [
        1.0 + 0.25 * warm + 0.05 * tint_norm,
        1.0 - 0.10 * tint_norm,
        1.0 - 0.25 * warm + 0.05 * tint_norm,
    ];
    [
        (rgb[0] * gains[0]).clamp(0.0, 1.0),
        (rgb[1] * gains[1]).clamp(0.0, 1.0),
        (rgb[2] * gains[2]).clamp(0.0, 1.0),
    ]
}

/// Niveaux : remise à l'échelle linéaire entre `in_black` et `in_white`,
/// gamma `t^(1/gamma)`, puis mapping vers `[out_black, out_white]`.
#[allow(clippy::too_many_arguments)]
fn apply_levels(
    rgb: [f32; 3],
    channel: RgbChannel,
    in_black: f32,
    in_white: f32,
    gamma: f32,
    out_black: f32,
    out_white: f32,
) -> [f32; 3] {
    let map = |value: f32| -> f32 {
        let span = in_white - in_black;
        let t = if span.abs() < 1e-6 {
            if value >= in_white {
                1.0
            } else {
                0.0
            }
        } else {
            ((value - in_black) / span).clamp(0.0, 1.0)
        };
        let gamma = gamma.max(0.1);
        let shaped = if (gamma - 1.0).abs() < 1e-8 {
            t
        } else {
            t.powf(1.0 / gamma)
        };
        (out_black + shaped * (out_white - out_black)).clamp(0.0, 1.0)
    };
    let mut out = rgb;
    for index in 0..3 {
        if channel.applies(index) {
            out[index] = map(rgb[index]);
        }
    }
    out
}

/// Applique un enregistrement de niveaux PSD (5 paramètres) à une valeur
/// linéaire, avec la même formule que [`apply_levels`].
fn levels_record_map(value: f32, record: [f32; 5]) -> f32 {
    let [in_black, in_white, gamma, out_black, out_white] = record;
    let span = in_white - in_black;
    let t = if span.abs() < 1e-6 {
        if value >= in_white {
            1.0
        } else {
            0.0
        }
    } else {
        ((value - in_black) / span).clamp(0.0, 1.0)
    };
    let gamma = gamma.max(0.1);
    let shaped = if (gamma - 1.0).abs() < 1e-8 {
        t
    } else {
        t.powf(1.0 / gamma)
    };
    (out_black + shaped * (out_white - out_black)).clamp(0.0, 1.0)
}

/// Niveaux PSD : le canal composite (RGB) est appliqué à tous les canaux,
/// puis chaque canal R/V/B reçoit son propre enregistrement.
fn apply_levels_psd(rgb: [f32; 3], levels: &PsdLevels) -> [f32; 3] {
    let master = levels.channels[0];
    let mut out = rgb;
    for index in 0..3 {
        let value = levels_record_map(rgb[index], master);
        out[index] = levels_record_map(value, levels.channels[index + 1]);
    }
    out
}

/// Courbes PSD à points par canal : application de la courbe composite RGB
/// puis de la courbe propre au canal, dans l'espace sRGB encodé.
fn apply_curves_psd_prepared(rgb: [f32; 3], samplers: &[Option<CurveSampler>; 4]) -> [f32; 3] {
    let mut encoded = [
        linear_to_srgb(rgb[0].clamp(0.0, 1.0)),
        linear_to_srgb(rgb[1].clamp(0.0, 1.0)),
        linear_to_srgb(rgb[2].clamp(0.0, 1.0)),
    ];
    if let Some(master) = samplers[0].as_ref() {
        for value in &mut encoded {
            *value = master.eval(*value);
        }
    }
    for index in 0..3 {
        if let Some(sampler) = samplers[index + 1].as_ref() {
            encoded[index] = sampler.eval(encoded[index]);
        }
    }
    [
        srgb_to_linear(encoded[0].clamp(0.0, 1.0)),
        srgb_to_linear(encoded[1].clamp(0.0, 1.0)),
        srgb_to_linear(encoded[2].clamp(0.0, 1.0)),
    ]
}

/// Construit l'échantillonneur de la courbe en S pour une force et une
/// interpolation données (`None` si la force est nulle).
fn curves_sampler(interpolation: CurveInterpolation, strength: f32) -> Option<CurveSampler> {
    if strength == 0.0 {
        return None;
    }
    let amplitude = 0.10 * strength.abs();
    let points: Vec<(f32, f32)> = if strength > 0.0 {
        vec![
            (0.0, 0.0),
            (0.25, 0.25 - amplitude),
            (0.5, 0.5),
            (0.75, 0.75 + amplitude),
            (1.0, 1.0),
        ]
    } else {
        vec![
            (0.0, 0.0),
            (0.25, 0.25 + amplitude),
            (0.5, 0.5),
            (0.75, 0.75 - amplitude),
            (1.0, 1.0),
        ]
    };
    Some(CurveSampler::new(&points, interpolation))
}

/// Courbes : black/white point puis courbe en S optionnelle, en sRGB encodé,
/// avec un échantillonneur préconstruit.
///
/// `strength` positif renforce le contraste (S classique), négatif l'inverse.
/// L'interpolation choisie pilote l'évaluation des points de la courbe en S.
fn apply_curves_prepared(
    rgb: [f32; 3],
    channel: RgbChannel,
    black_point: f32,
    white_point: f32,
    sampler: Option<&CurveSampler>,
) -> [f32; 3] {
    let map = |value: f32| -> f32 {
        let mut encoded = linear_to_srgb(value.clamp(0.0, 1.0));
        if black_point != 0.0 || white_point != 1.0 {
            let span = white_point - black_point;
            encoded = if span.abs() < 1e-6 {
                if encoded >= white_point {
                    1.0
                } else {
                    0.0
                }
            } else {
                ((encoded - black_point) / span).clamp(0.0, 1.0)
            };
        }
        if let Some(sampler) = sampler {
            encoded = sampler.eval(encoded);
        }
        srgb_to_linear(encoded.clamp(0.0, 1.0))
    };
    let mut out = rgb;
    for index in 0..3 {
        if channel.applies(index) {
            out[index] = map(rgb[index]);
        }
    }
    out
}

/// Application ponctuelle d'une courbe (reconstruit l'échantillonneur ; le
/// chemin tampon de `apply_buffer` le préconstruit une seule fois).
fn apply_curves(
    rgb: [f32; 3],
    channel: RgbChannel,
    black_point: f32,
    white_point: f32,
    interpolation: CurveInterpolation,
    strength: f32,
) -> [f32; 3] {
    let sampler = curves_sampler(interpolation, strength);
    apply_curves_prepared(rgb, channel, black_point, white_point, sampler.as_ref())
}

/// Teinte/saturation/luminance : espace HSL calculé sur le sRGB encodé.
/// La poids de la bande sélectionnée décroît doucement selon la distance
/// angulaire à son centre ; `overlap` élargit la fenêtre de chevauchement.
fn apply_hsl(
    rgb: [f32; 3],
    band: HslBand,
    hue_shift: f32,
    saturation: f32,
    luminance: f32,
    overlap: f32,
) -> [f32; 3] {
    let encoded = [
        linear_to_srgb(rgb[0]),
        linear_to_srgb(rgb[1]),
        linear_to_srgb(rgb[2]),
    ];
    let mut hsl = rgb_to_hsl(encoded);
    let distance = {
        let delta = (hsl[0] - band.center()).rem_euclid(360.0);
        delta.min(360.0 - delta)
    };
    let outer = 45.0 + overlap.clamp(0.0, 1.0) * 45.0;
    let inner = outer * 0.5;
    let weight = smoothstep01((outer - distance) / (outer - inner));
    if weight <= 0.0 {
        return rgb;
    }
    hsl[0] = (hsl[0] + hue_shift * weight).rem_euclid(360.0);
    let s = hsl[1];
    let s_target = if saturation >= 0.0 {
        s + saturation * (1.0 - s)
    } else {
        s * (1.0 + saturation)
    }
    .clamp(0.0, 1.0);
    let l = hsl[2];
    let l_target = if luminance >= 0.0 {
        l + luminance * (1.0 - l)
    } else {
        l * (1.0 + luminance)
    }
    .clamp(0.0, 1.0);
    hsl[1] = s + (s_target - s) * weight;
    hsl[2] = l + (l_target - l) * weight;
    let adjusted = hsl_to_rgb(hsl);
    let mut out = [0.0f32; 3];
    for index in 0..3 {
        let mixed = encoded[index] + (adjusted[index] - encoded[index]) * weight;
        out[index] = srgb_to_linear(mixed.clamp(0.0, 1.0));
    }
    out
}

/// Applique teinte/saturation/luminance à toute l'image (`master` PSD).
fn apply_hsl_master(rgb: [f32; 3], hue_shift: f32, saturation: f32, luminance: f32) -> [f32; 3] {
    let encoded = [
        linear_to_srgb(rgb[0].clamp(0.0, 1.0)),
        linear_to_srgb(rgb[1].clamp(0.0, 1.0)),
        linear_to_srgb(rgb[2].clamp(0.0, 1.0)),
    ];
    let mut hsl = rgb_to_hsl(encoded);
    hsl[0] = (hsl[0] + hue_shift).rem_euclid(360.0);
    let s = hsl[1];
    let s_target = if saturation >= 0.0 {
        s + saturation * (1.0 - s)
    } else {
        s * (1.0 + saturation)
    }
    .clamp(0.0, 1.0);
    let l = hsl[2];
    let l_target = if luminance >= 0.0 {
        l + luminance * (1.0 - l)
    } else {
        l * (1.0 + luminance)
    }
    .clamp(0.0, 1.0);
    hsl[1] = s_target;
    hsl[2] = l_target;
    let adjusted = hsl_to_rgb(hsl);
    [
        srgb_to_linear(adjusted[0].clamp(0.0, 1.0)),
        srgb_to_linear(adjusted[1].clamp(0.0, 1.0)),
        srgb_to_linear(adjusted[2].clamp(0.0, 1.0)),
    ]
}

/// Teinte/saturation/luminance PSD : maître puis six plages chromatiques.
fn apply_hsl_psd(rgb: [f32; 3], hsl: &PsdHsl) -> [f32; 3] {
    let mut out = apply_hsl_master(rgb, hsl.master[0], hsl.master[1], hsl.master[2]);
    let bands = [
        HslBand::Red,
        HslBand::Yellow,
        HslBand::Green,
        HslBand::Cyan,
        HslBand::Blue,
        HslBand::Magenta,
    ];
    for (index, band) in bands.iter().enumerate() {
        let range = hsl.ranges[index];
        if range == [0.0, 0.0, 0.0] {
            continue;
        }
        out = apply_hsl(out, *band, range[0], range[1], range[2], 0.5);
    }
    out
}

/// Mélangeur de canaux PSD : matrice RVB ou canal gris monochrome.
fn apply_channel_mixer_psd(rgb: [f32; 3], mixer: &PsdChannelMixer) -> [f32; 3] {
    if mixer.monochrome {
        let gray = (mixer.gray[0] * rgb[0] + mixer.gray[1] * rgb[1] + mixer.gray[2] * rgb[2])
            .clamp(0.0, 1.0);
        return [gray, gray, gray];
    }
    let mut out = [0.0f32; 3];
    for (index, coefficients) in mixer.outputs.iter().enumerate() {
        out[index] =
            (coefficients[0] * rgb[0] + coefficients[1] * rgb[1] + coefficients[2] * rgb[2])
                .clamp(0.0, 1.0);
    }
    out
}

fn skin_weight(hue: f32, saturation: f32, lightness: f32) -> f32 {
    let delta = (hue - 25.0).rem_euclid(360.0);
    let distance = delta.min(360.0 - delta);
    if distance > 25.0 || saturation < 0.12 || !(0.15..=0.92).contains(&lightness) {
        return 0.0;
    }
    smoothstep01((25.0 - distance) / 25.0) * smoothstep01((saturation - 0.12) / 0.2)
}

/// Vibrance : espace HSL sur sRGB encodé. La vibrance renforce d'abord les
/// couleurs peu saturées via `effet = vibrance * (1 - s)` ; la saturation est
/// ajoutée uniformément. La protection des tons de peau atténue l'effet sur
/// la plage de teinte 0–50°.
fn apply_vibrance(rgb: [f32; 3], vibrance: f32, saturation: f32, skin_protect: bool) -> [f32; 3] {
    let encoded = [
        linear_to_srgb(rgb[0]),
        linear_to_srgb(rgb[1]),
        linear_to_srgb(rgb[2]),
    ];
    let mut hsl = rgb_to_hsl(encoded);
    let mut effect = saturation + vibrance * (1.0 - hsl[1]);
    if skin_protect {
        let skin = skin_weight(hsl[0], hsl[1], hsl[2]);
        effect *= 1.0 - 0.7 * skin;
    }
    let s = hsl[1];
    let target = if effect >= 0.0 {
        s + effect * (1.0 - s)
    } else {
        s * (1.0 + effect)
    }
    .clamp(0.0, 1.0);
    hsl[1] = target;
    let adjusted = hsl_to_rgb(hsl);
    [
        srgb_to_linear(adjusted[0]),
        srgb_to_linear(adjusted[1]),
        srgb_to_linear(adjusted[2]),
    ]
}

/// Étalonnage lift/gamma/gain : espace linéaire, vecteur chromatique de teinte
/// `hue` à luminance nulle. Ombres = ajout (lift), tons moyens et hautes
/// lumières = gain multiplicatif, pondérés par la luminance d'origine.
fn apply_color_balance(
    rgb: [f32; 3],
    range: ToneRange3,
    hue: f32,
    amount: f32,
    preserve_luminosity: bool,
) -> [f32; 3] {
    let l = luma(rgb).clamp(0.0, 1.0);
    let tint_rgb = hsl_to_rgb([hue, 1.0, 0.5]);
    let tint_luma = luma(tint_rgb);
    let delta = [
        tint_rgb[0] - tint_luma,
        tint_rgb[1] - tint_luma,
        tint_rgb[2] - tint_luma,
    ];
    let (weight, style) = match range {
        ToneRange3::Shadows => ((1.0 - l) * (1.0 - l), 0),
        ToneRange3::Highlights => (l * l, 1),
        ToneRange3::Midtones => ((4.0 * l * (1.0 - l)).clamp(0.0, 1.0), 1),
    };
    let mut out = rgb;
    if style == 0 {
        for index in 0..3 {
            out[index] = (rgb[index] + delta[index] * amount * 0.25 * weight).clamp(0.0, 1.0);
        }
    } else {
        let factor = 0.5 * amount * weight;
        for index in 0..3 {
            let gain = (1.0 + delta[index] * factor).max(0.0);
            out[index] = (rgb[index] * gain).clamp(0.0, 1.0);
        }
    }
    if preserve_luminosity {
        let out_luma = luma(out);
        if out_luma > 1e-5 {
            let scale = l / out_luma;
            for channel in &mut out {
                *channel = (*channel * scale).clamp(0.0, 1.0);
            }
        }
    }
    out
}

/// Étalonnage PSD : trois plages pondérées par la luminance, décalages RVB
/// par curseur, puis compensation de luminosité optionnelle.
fn apply_color_balance_psd(rgb: [f32; 3], balance: &PsdColorBalance) -> [f32; 3] {
    let l = luma(rgb).clamp(0.0, 1.0);
    let weights = [
        (1.0 - l) * (1.0 - l),
        (4.0 * l * (1.0 - l)).clamp(0.0, 1.0),
        l * l,
    ];
    let ranges = [balance.shadows, balance.midtones, balance.highlights];
    let mut out = rgb;
    for channel in 0..3 {
        let mut delta = 0.0;
        for (range_index, weight) in weights.iter().enumerate() {
            delta += ranges[range_index][channel] * weight * 0.25;
        }
        out[channel] = (rgb[channel] + delta).clamp(0.0, 1.0);
    }
    if balance.preserve_luminosity {
        let out_luma = luma(out);
        if out_luma > 1e-5 {
            let scale = l / out_luma;
            for channel in &mut out {
                *channel = (*channel * scale).clamp(0.0, 1.0);
            }
        }
    }
    out
}

/// Noir et blanc PSD : gris de base (luma linéaire) ajusté par six plages
/// chromatiques pondérées selon la teinte sRGB et la saturation.
fn apply_black_white_psd(rgb: [f32; 3], bw: &PsdBlackWhite) -> [f32; 3] {
    let gray_base = luma(rgb).clamp(0.0, 1.0);
    let encoded = [
        linear_to_srgb(rgb[0].clamp(0.0, 1.0)),
        linear_to_srgb(rgb[1].clamp(0.0, 1.0)),
        linear_to_srgb(rgb[2].clamp(0.0, 1.0)),
    ];
    let hsl = rgb_to_hsl(encoded);
    let hue = hsl[0].rem_euclid(360.0);
    let saturation = hsl[1].clamp(0.0, 1.0);
    if saturation <= 1e-5 {
        return [gray_base, gray_base, gray_base];
    }
    let centers = [0.0f32, 60.0, 120.0, 180.0, 240.0, 300.0];
    let mut adjustment = 0.0;
    for (index, center) in centers.iter().enumerate() {
        let distance = ((hue - center + 180.0).rem_euclid(360.0) - 180.0).abs();
        let weight = (1.0 - distance / 60.0).max(0.0);
        adjustment += bw.ranges[index] * weight;
    }
    let gray = (gray_base + adjustment * saturation * 0.5).clamp(0.0, 1.0);
    [gray, gray, gray]
}

/// Mélangeur de canaux : espace linéaire. Le canal de sortie choisi reçoit
/// `red * R + green * V + blue * B` ; l'option monochrome écrit ce mélange
/// dans les trois canaux.
fn apply_channel_mixer(
    rgb: [f32; 3],
    output: MixerChannel,
    red: f32,
    green: f32,
    blue: f32,
    monochrome: bool,
) -> [f32; 3] {
    let mixed = (red * rgb[0] + green * rgb[1] + blue * rgb[2]).clamp(0.0, 1.0);
    if monochrome {
        [mixed, mixed, mixed]
    } else {
        let mut out = rgb;
        out[output.index()] = mixed;
        out
    }
}

/// Noir et blanc : pondérations linéaires Rec. 709 augmentées des réglages
/// R/V/B puis normalisées (somme non nulle). Le virage `tone` (ARGB)
/// teinte le gris en conservant sa luminance, mélangé par `toning`.
fn apply_monochrome(
    rgb: [f32; 3],
    red: f32,
    green: f32,
    blue: f32,
    tone: [u8; 4],
    toning: f32,
) -> [f32; 3] {
    let (mut wr, mut wg, mut wb) = (0.2126 + red, 0.7152 + green, 0.0722 + blue);
    let sum = wr + wg + wb;
    if sum.abs() > 1e-6 {
        wr /= sum;
        wg /= sum;
        wb /= sum;
    } else {
        wr = 0.2126;
        wg = 0.7152;
        wb = 0.0722;
    }
    let gray = (wr * rgb[0] + wg * rgb[1] + wb * rgb[2]).clamp(0.0, 1.0);
    let toning = toning.clamp(0.0, 1.0);
    if toning <= 0.0 {
        return [gray, gray, gray];
    }
    let tone_linear = [
        srgb_to_linear(tone[1] as f32 / 255.0),
        srgb_to_linear(tone[2] as f32 / 255.0),
        srgb_to_linear(tone[3] as f32 / 255.0),
    ];
    let tone_luma = luma(tone_linear);
    let tinted = if tone_luma > 1e-5 {
        [
            (gray * tone_linear[0] / tone_luma).clamp(0.0, 1.0),
            (gray * tone_linear[1] / tone_luma).clamp(0.0, 1.0),
            (gray * tone_linear[2] / tone_luma).clamp(0.0, 1.0),
        ]
    } else {
        [gray, gray, gray]
    };
    [
        (gray + (tinted[0] - gray) * toning).clamp(0.0, 1.0),
        (gray + (tinted[1] - gray) * toning).clamp(0.0, 1.0),
        (gray + (tinted[2] - gray) * toning).clamp(0.0, 1.0),
    ]
}

/// Remplacement de couleur : distance euclidienne normalisée dans le sRGB
/// encodé (`/ sqrt(3)`), poids 1 jusqu'à `tolerance`, décroissance douce sur
/// `softness`, puis mélange linéaire vers la couleur de remplacement.
fn apply_color_replace(
    rgb: [f32; 3],
    target: [u8; 4],
    replacement: [u8; 4],
    tolerance: f32,
    softness: f32,
) -> [f32; 3] {
    let encoded = [
        linear_to_srgb(rgb[0]),
        linear_to_srgb(rgb[1]),
        linear_to_srgb(rgb[2]),
    ];
    let target_srgb = [
        target[1] as f32 / 255.0,
        target[2] as f32 / 255.0,
        target[3] as f32 / 255.0,
    ];
    let replacement_linear = [
        srgb_to_linear(replacement[1] as f32 / 255.0),
        srgb_to_linear(replacement[2] as f32 / 255.0),
        srgb_to_linear(replacement[3] as f32 / 255.0),
    ];
    let mut distance_squared = 0.0f32;
    for index in 0..3 {
        let delta = encoded[index] - target_srgb[index];
        distance_squared += delta * delta;
    }
    let distance = (distance_squared.sqrt() / 3.0f32.sqrt()).clamp(0.0, 1.0);
    let tolerance = tolerance.clamp(0.0, 1.0);
    let softness = softness.clamp(0.0, 1.0);
    let weight = if distance <= tolerance {
        1.0
    } else if softness <= 1e-6 || distance >= tolerance + softness {
        0.0
    } else {
        let t = (distance - tolerance) / softness;
        1.0 - smoothstep01(t)
    };
    if weight <= 0.0 {
        return rgb;
    }
    let mut out = [0.0f32; 3];
    for index in 0..3 {
        out[index] =
            (rgb[index] + (replacement_linear[index] - rgb[index]) * weight).clamp(0.0, 1.0);
    }
    out
}

/// Inversion : espace sRGB droit pour les canaux RVB ; le mode de fusion est
/// appliqué entre l'original (fond) et l'inverse (source) puis mélangé par
/// `opacity`. Le canal `Alpha` inverse explicitement l'alpha (exception
/// documentée à la préservation d'alpha) sans toucher aux couleurs.
fn apply_invert(pixel: LinRgba, channel: InvertChannel, blend: BlendMode, opacity: f32) -> LinRgba {
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return pixel;
    }
    if channel == InvertChannel::Alpha {
        let straight = straight_of(pixel);
        let inverted_alpha = (1.0 - pixel.a).clamp(0.0, 1.0);
        let alpha = (pixel.a + (inverted_alpha - pixel.a) * opacity).clamp(0.0, 1.0);
        return LinRgba {
            r: straight[0] * alpha,
            g: straight[1] * alpha,
            b: straight[2] * alpha,
            a: alpha,
        };
    }
    map_straight(pixel, |rgb| {
        let encoded = [
            linear_to_srgb(rgb[0]),
            linear_to_srgb(rgb[1]),
            linear_to_srgb(rgb[2]),
        ];
        let mut source = encoded;
        let mut selected = [false; 3];
        match channel {
            InvertChannel::All => {
                selected = [true, true, true];
            }
            InvertChannel::Red => selected[0] = true,
            InvertChannel::Green => selected[1] = true,
            InvertChannel::Blue => selected[2] = true,
            InvertChannel::Alpha => {}
        }
        for index in 0..3 {
            if selected[index] {
                source[index] = 1.0 - encoded[index];
            }
        }
        let blended = blend.blend(encoded, source);
        let mut out = [0.0f32; 3];
        for index in 0..3 {
            if selected[index] {
                let target = blended[index].clamp(0.0, 1.0);
                let mixed = encoded[index] + (target - encoded[index]) * opacity;
                out[index] = srgb_to_linear(mixed.clamp(0.0, 1.0));
            } else {
                out[index] = rgb[index];
            }
        }
        out
    })
}

/// Postérisation PSD : quantification des canaux sRGB encodés en `levels`
/// niveaux (2..255), avec le facteur de correction 8 bits `255/256`.
fn apply_posterize(rgb: [f32; 3], levels: f32) -> [f32; 3] {
    let levels = if levels.is_finite() {
        levels.round().clamp(2.0, 255.0)
    } else {
        4.0
    };
    if levels >= 255.0 {
        return rgb;
    }
    let correction = 255.0 / 256.0;
    let quantize = |value: f32| -> f32 {
        let encoded = linear_to_srgb(value.clamp(0.0, 1.0));
        let posterized = ((correction * encoded * levels).floor() / (levels - 1.0)).clamp(0.0, 1.0);
        srgb_to_linear(posterized)
    };
    [quantize(rgb[0]), quantize(rgb[1]), quantize(rgb[2])]
}

/// Seuil PSD : binarisation noir/blanc d'après la luminance pondérée
/// (`0.3 R + 0.59 V + 0.11 B`) en sRGB encodé, comparée au seuil 1..255.
fn apply_threshold(rgb: [f32; 3], threshold: f32) -> [f32; 3] {
    let threshold = if threshold.is_finite() {
        threshold.round().clamp(1.0, 255.0)
    } else {
        128.0
    };
    let encoded = [
        linear_to_srgb(rgb[0].clamp(0.0, 1.0)),
        linear_to_srgb(rgb[1].clamp(0.0, 1.0)),
        linear_to_srgb(rgb[2].clamp(0.0, 1.0)),
    ];
    let luminance = (0.3 * encoded[0] + 0.59 * encoded[1] + 0.11 * encoded[2]) * 255.0;
    if luminance.round() >= threshold {
        [1.0, 1.0, 1.0]
    } else {
        [0.0, 0.0, 0.0]
    }
}

// ---------------------------------------------------------------------------
// Opérateurs spatiaux
// ---------------------------------------------------------------------------

fn tone_mask(range: ToneRange, lightness: f32) -> f32 {
    let l = lightness.clamp(0.0, 1.0);
    match range {
        ToneRange::Midtones => (4.0 * l * (1.0 - l)).clamp(0.0, 1.0),
        ToneRange::Shadows => (1.0 - l) * (1.0 - l),
        ToneRange::Highlights => l * l,
        ToneRange::All => 1.0,
    }
}

/// Clarté et texture : flou boîte local en linéaire. La clarté utilise un
/// grand rayon fixe de 16 px (aligné sur le halo contractuel
/// [`AdjustmentOp::tile_halo`], donc indépendant du découpage en tuiles) et la
/// texture un rayon de 2 px. Le détail de luminance (`luma - luma floue`) est
/// ajouté aux trois canaux, pondéré par le masque de plage tonale.
fn apply_clarity_spatial(
    buffer: &mut [LinRgba],
    width: u32,
    height: u32,
    clarity: f32,
    texture: f32,
    range: ToneRange,
) {
    let Some((w, h)) = dimensions_match(buffer, width, height) else {
        return;
    };
    let clarity_radius = 16usize;
    let blurred_clarity = if clarity != 0.0 {
        Some(box_blur(buffer, w, h, clarity_radius))
    } else {
        None
    };
    let blurred_texture = if texture != 0.0 {
        Some(box_blur(buffer, w, h, 2))
    } else {
        None
    };
    for index in 0..buffer.len() {
        let pixel = buffer[index];
        if !pixel.a.is_finite() || pixel.a <= 0.0 {
            continue;
        }
        let original = straight_of(pixel);
        let original_luma = luma(original);
        let mask = tone_mask(range, original_luma);
        let mut delta = 0.0f32;
        if let Some(blurred) = &blurred_clarity {
            let blurred_rgb = blurred_straight(blurred[index], original);
            let detail = original_luma - luma(blurred_rgb);
            delta += clarity * 0.8 * detail * mask;
        }
        if let Some(blurred) = &blurred_texture {
            let blurred_rgb = blurred_straight(blurred[index], original);
            let detail = original_luma - luma(blurred_rgb);
            delta += texture * 0.6 * detail * mask;
        }
        if delta == 0.0 || !delta.is_finite() {
            continue;
        }
        buffer[index] = LinRgba {
            r: (original[0] + delta).clamp(0.0, 1.0) * pixel.a,
            g: (original[1] + delta).clamp(0.0, 1.0) * pixel.a,
            b: (original[2] + delta).clamp(0.0, 1.0) * pixel.a,
            a: pixel.a,
        };
    }
}

/// Netteté (masque flou) : flou boîte de rayon `radius.round().clamp(1, 32)`
/// en linéaire. Seul le détail de luminance au-dessus de `threshold` est
/// accentué (`amount * detail`). L'option `halo` comprime doucement les
/// grandes amplitudes (`d / (1 + |d| / 0.25)`, borne ±0,25).
fn apply_sharpen_spatial(
    buffer: &mut [LinRgba],
    width: u32,
    height: u32,
    amount: f32,
    radius: f32,
    threshold: f32,
    halo: bool,
) {
    if amount == 0.0 {
        return;
    }
    let Some((w, h)) = dimensions_match(buffer, width, height) else {
        return;
    };
    let kernel_radius = (radius.round() as usize).clamp(1, 32);
    let blurred = box_blur(buffer, w, h, kernel_radius);
    let threshold = threshold.clamp(0.0, 1.0);
    for index in 0..buffer.len() {
        let pixel = buffer[index];
        if !pixel.a.is_finite() || pixel.a <= 0.0 {
            continue;
        }
        let original = straight_of(pixel);
        let blurred_rgb = blurred_straight(blurred[index], original);
        let detail = luma(original) - luma(blurred_rgb);
        if detail.abs() <= threshold || !detail.is_finite() {
            continue;
        }
        let mut delta = amount * detail;
        if halo {
            delta /= 1.0 + delta.abs() / 0.25;
        }
        if delta == 0.0 || !delta.is_finite() {
            continue;
        }
        buffer[index] = LinRgba {
            r: (original[0] + delta).clamp(0.0, 1.0) * pixel.a,
            g: (original[1] + delta).clamp(0.0, 1.0) * pixel.a,
            b: (original[2] + delta).clamp(0.0, 1.0) * pixel.a,
            a: pixel.a,
        };
    }
}

/// Débruitage classique RTC-08 : filtre bilatéral borné sur la luminance et
/// les opposants Rec. 709 dans le domaine linéaire droit.
///
/// - `Rapide` : rayon 1 (fonction 3×3), `σ_s = 1.0` ;
/// - `Qualité` et `IA locale` (repli M8 sans modèle) : rayon 2 (fonction 5×5),
///   `σ_s = 1.8` ;
/// - `σ_rY = clamp(0,08·(1 − 0,85·detail), 0,02, 0,25)` et
///   `σ_rC = clamp(0,15·(1 − 0,6·detail), 0,03, 0,35)` : plus `detail` est
///   élevé, plus le noyau de plage est étroit et plus les contours sont
///   préservés ;
/// - `Y' = lerp(Y, Y_f, luminance)`, `C' = lerp(C, C_f, chroma)` puis
///   reconstruction `R' = Y' + 1,5748·Cr'`, `B' = Y' + 1,8556·Cb'`,
///   `G' = (Y' − 0,2126·R' − 0,0722·B') / 0,7152`.
///
/// Les pixels d'alpha nul sont ignorés (poids nul, aucune fuite de couleur),
/// la couleur droite des pixels partiels est filtrée puis re-prémultipliée par
/// l'alpha d'origine (inchangé). Les bords du tampon sont clampés.
fn apply_denoise_spatial(
    buffer: &mut [LinRgba],
    width: u32,
    height: u32,
    luminance: f32,
    chroma: f32,
    detail: f32,
    engine: &str,
) {
    let luminance = luminance.clamp(0.0, 1.0);
    let chroma = chroma.clamp(0.0, 1.0);
    if luminance == 0.0 && chroma == 0.0 {
        return;
    }
    let Some((w, h)) = dimensions_match(buffer, width, height) else {
        return;
    };
    let detail = if detail.is_finite() {
        detail.clamp(0.0, 1.0)
    } else {
        0.7
    };
    let (radius, sigma_s) = match engine {
        "Qualité" | "IA locale" => (2isize, 1.8f32),
        _ => (1isize, 1.0f32),
    };
    let sigma_y = (0.08 * (1.0 - 0.85 * detail)).clamp(0.02, 0.25);
    let sigma_c = (0.15 * (1.0 - 0.6 * detail)).clamp(0.03, 0.35);
    let inv_2_sigma_s2 = 1.0 / (2.0 * sigma_s * sigma_s);
    let inv_2_sigma_y2 = 1.0 / (2.0 * sigma_y * sigma_y);
    let inv_2_sigma_c2 = 1.0 / (2.0 * sigma_c * sigma_c);
    let total = w * h;
    let mut visible = vec![false; total];
    let mut ycc = vec![[0.0f32; 3]; total];
    for (index, pixel) in buffer.iter().enumerate().take(total) {
        if !pixel.a.is_finite() || pixel.a <= 0.0 {
            continue;
        }
        let rgb = straight_of(*pixel);
        let y = luma(rgb);
        let cb = (rgb[2] - y) / 1.8556;
        let cr = (rgb[0] - y) / 1.5748;
        ycc[index] = [y, cb, cr];
        visible[index] = true;
    }
    let mut output = buffer.to_vec();
    for y in 0..h {
        for x in 0..w {
            let index = y * w + x;
            if !visible[index] {
                continue;
            }
            let center = ycc[index];
            let mut sum_y = 0.0f32;
            let mut weight_y = 0.0f32;
            let mut sum_cb = 0.0f32;
            let mut sum_cr = 0.0f32;
            let mut weight_c = 0.0f32;
            for dy in -radius..=radius {
                let ny = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                for dx in -radius..=radius {
                    let nx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    let ni = ny * w + nx;
                    if !visible[ni] {
                        continue;
                    }
                    let neighbor = ycc[ni];
                    let distance2 = (dx * dx + dy * dy) as f32;
                    let spatial = (-distance2 * inv_2_sigma_s2).exp();
                    let delta_y = center[0] - neighbor[0];
                    let range_y = (-(delta_y * delta_y) * inv_2_sigma_y2).exp();
                    let wy = spatial * range_y;
                    sum_y += neighbor[0] * wy;
                    weight_y += wy;
                    let delta_cb = center[1] - neighbor[1];
                    let delta_cr = center[2] - neighbor[2];
                    let chroma_distance2 = delta_cb * delta_cb + delta_cr * delta_cr;
                    let range_c = (-chroma_distance2 * inv_2_sigma_c2).exp();
                    let wc = spatial * range_c;
                    sum_cb += neighbor[1] * wc;
                    sum_cr += neighbor[2] * wc;
                    weight_c += wc;
                }
            }
            let filtered_y = if weight_y > 0.0 {
                sum_y / weight_y
            } else {
                center[0]
            };
            let filtered_cb = if weight_c > 0.0 {
                sum_cb / weight_c
            } else {
                center[1]
            };
            let filtered_cr = if weight_c > 0.0 {
                sum_cr / weight_c
            } else {
                center[2]
            };
            let y_new = center[0] + (filtered_y - center[0]) * luminance;
            let cb_new = center[1] + (filtered_cb - center[1]) * chroma;
            let cr_new = center[2] + (filtered_cr - center[2]) * chroma;
            let r = (y_new + 1.5748 * cr_new).clamp(0.0, 1.0);
            let b = (y_new + 1.8556 * cb_new).clamp(0.0, 1.0);
            let g = ((y_new - 0.2126 * r - 0.0722 * b) / 0.7152).clamp(0.0, 1.0);
            if !(r.is_finite() && g.is_finite() && b.is_finite()) {
                continue;
            }
            let alpha = buffer[index].a;
            output[index] = LinRgba {
                r: r * alpha,
                g: g * alpha,
                b: b * alpha,
                a: alpha,
            };
        }
    }
    buffer.copy_from_slice(&output);
}

/// Hachage entier stable splitmix64 (mélange final de SplitMix64).
fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

/// Variable pseudo-aléatoire uniforme déterministe dans `[0, 1]` dérivée des
/// coordonnées document `(x, y)`, du canal et de la voie `lane` (0 ou 1).
fn splitmix01(x: u32, y: u32, channel: u32, lane: u64) -> f32 {
    let seed = ((x as u64) << 32)
        ^ (y as u64)
        ^ (channel as u64)
            .wrapping_add(1)
            .wrapping_mul(0xD1B5_4A32_D192_ED03)
        ^ lane.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let hash = splitmix64(seed);
    let unit = ((hash >> 40) & 0x00FF_FFFF) as f32 / 16_777_215.0;
    unit.clamp(0.0, 1.0)
}

/// Magnitude de Sobel 3×3 sur la luminance encodée sRGB, normalisée par 4.
/// Les voisins transparents sont remplacés par la valeur centrale pour ne pas
/// créer de faux contour ni de fuite de couleur.
fn deband_sobel(y_enc: &[f32], visible: &[bool], w: usize, h: usize, x: usize, y: usize) -> f32 {
    let center = y_enc[y * w + x];
    let sample = |sx: isize, sy: isize| -> f32 {
        let cx = sx.clamp(0, w as isize - 1) as usize;
        let cy = sy.clamp(0, h as isize - 1) as usize;
        let index = cy * w + cx;
        if visible[index] {
            y_enc[index]
        } else {
            center
        }
    };
    let x = x as isize;
    let y = y as isize;
    let tl = sample(x - 1, y - 1);
    let tc = sample(x, y - 1);
    let tr = sample(x + 1, y - 1);
    let ml = sample(x - 1, y);
    let mr = sample(x + 1, y);
    let bl = sample(x - 1, y + 1);
    let bc = sample(x, y + 1);
    let br = sample(x + 1, y + 1);
    let gx = (tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl);
    let gy = (bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr);
    (gx * gx + gy * gy).sqrt() / 4.0
}

/// Débanding classique RTC-09 dans le domaine sRGB encodé.
///
/// Pour chaque pixel visible (alpha > 0), la couleur droite est encodée en
/// sRGB, puis :
/// 1. carte de platitude par Sobel 3×3 sur
///    `Y_enc = 0,2126·R + 0,7152·G + 0,0722·B` :
///    `g = sqrt(Gx² + Gy²) / 4`, `seuil = 0,04 + 0,08·(1 − preserveDetail)`,
///    `w_g = 1 − smoothstep01(g / seuil)` ;
/// 2. lissage gaussien séparable `[1, 2, 1] / 4` (3×3) sur chaque canal
///    encodé, puis `x₁ = lerp(x, G_3(x), λ)` avec
///    `λ = 0,25·strength·w_g` ;
/// 3. tramage TPDF déterministe : deux tirages `splitmix01` par canal et par
///    coordonnée **document** `(origin + x, origin + y)`,
///    `d = u₁ + u₂ − 1`, amplitude `A = strength·(1,5/255)·w_g`,
///    `x₂ = x₁ + A·d` (tirage indépendant par canal R/V/B) ;
/// 4. quantification finale 8 bits déterministe
///    `round(clamp(x₂, 0, 1)·255) / 255` puis retour au linéaire.
///
/// L'alpha reste strictement inchangé et n'est pas tramé ; les pixels
/// transparents sont ignorés et ne contribuent pas aux voisins. La couleur
/// droite est re-prémultipliée dans le tampon de sortie.
#[allow(clippy::too_many_arguments)]
fn apply_deband_spatial(
    buffer: &mut [LinRgba],
    width: u32,
    height: u32,
    strength: f32,
    preserve_detail: f32,
    origin_x: u32,
    origin_y: u32,
) {
    let strength = strength.clamp(0.0, 1.0);
    if strength == 0.0 {
        return;
    }
    let Some((w, h)) = dimensions_match(buffer, width, height) else {
        return;
    };
    let preserve_detail = if preserve_detail.is_finite() {
        preserve_detail.clamp(0.0, 1.0)
    } else {
        0.6
    };
    let threshold = (0.04 + 0.08 * (1.0 - preserve_detail)).clamp(0.01, 0.2);
    let total = w * h;
    let mut visible = vec![false; total];
    let mut encoded = vec![[0.0f32; 3]; total];
    let mut y_enc = vec![0.0f32; total];
    for (index, pixel) in buffer.iter().enumerate().take(total) {
        if !pixel.a.is_finite() || pixel.a <= 0.0 {
            continue;
        }
        let rgb = straight_of(*pixel);
        let enc = [
            linear_to_srgb(rgb[0]),
            linear_to_srgb(rgb[1]),
            linear_to_srgb(rgb[2]),
        ];
        encoded[index] = enc;
        y_enc[index] = 0.2126 * enc[0] + 0.7152 * enc[1] + 0.0722 * enc[2];
        visible[index] = true;
    }
    let kernel = [1.0f32, 2.0, 1.0];
    let mut output = buffer.to_vec();
    for y in 0..h {
        for x in 0..w {
            let index = y * w + x;
            if !visible[index] {
                continue;
            }
            let gradient = deband_sobel(&y_enc, &visible, w, h, x, y);
            let w_g = 1.0 - smoothstep01(gradient / threshold);
            let lambda = 0.25 * strength * w_g;
            let mut sum = [0.0f32; 3];
            let mut weight_sum = 0.0f32;
            for dy in -1isize..=1 {
                let sy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                for dx in -1isize..=1 {
                    let sx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    let ni = sy * w + sx;
                    if !visible[ni] {
                        continue;
                    }
                    let weight = kernel[(dx + 1) as usize] * kernel[(dy + 1) as usize];
                    for channel in 0..3 {
                        sum[channel] += encoded[ni][channel] * weight;
                    }
                    weight_sum += weight;
                }
            }
            let mut smoothed = encoded[index];
            if weight_sum > 0.0 {
                for channel in 0..3 {
                    let filtered = sum[channel] / weight_sum;
                    smoothed[channel] =
                        encoded[index][channel] + (filtered - encoded[index][channel]) * lambda;
                }
            }
            let amplitude = strength * (1.5 / 255.0) * w_g;
            let global_x = origin_x.wrapping_add(x as u32);
            let global_y = origin_y.wrapping_add(y as u32);
            let mut out = [0.0f32; 3];
            for channel in 0..3 {
                let u1 = splitmix01(global_x, global_y, channel as u32, 0);
                let u2 = splitmix01(global_x, global_y, channel as u32, 1);
                let dither = u1 + u2 - 1.0;
                let value = (smoothed[channel] + amplitude * dither).clamp(0.0, 1.0);
                let quantized = (value * 255.0).round().clamp(0.0, 255.0) / 255.0;
                out[channel] = srgb_to_linear(quantized);
            }
            let alpha = buffer[index].a;
            output[index] = LinRgba {
                r: out[0] * alpha,
                g: out[1] * alpha,
                b: out[2] * alpha,
                a: alpha,
            };
        }
    }
    buffer.copy_from_slice(&output);
}

/// Renforcement léger de luminance en linéaire pour `superResolution` en
/// place (masque flou borné `amount = 0,25`, `σ = 0,6 px`, clamp 3×3), aligné
/// sur l'étape 4 d'AIM-01 sans rééchantillonnage.
fn apply_light_unsharp_spatial(buffer: &mut [LinRgba], width: u32, height: u32) {
    let Some((w, h)) = dimensions_match(buffer, width, height) else {
        return;
    };
    let total = w * h;
    let mut visible = vec![false; total];
    let mut luma_values = vec![0.0f32; total];
    for (index, pixel) in buffer.iter().enumerate().take(total) {
        if !pixel.a.is_finite() || pixel.a <= 0.0 {
            continue;
        }
        let rgb = straight_of(*pixel);
        luma_values[index] = luma(rgb);
        visible[index] = true;
    }
    let sigma = 0.6f32;
    let radius = 2isize;
    let inv_2_sigma2 = 1.0 / (2.0 * sigma * sigma);
    let mut blurred = vec![0.0f32; total];
    for y in 0..h {
        for x in 0..w {
            let index = y * w + x;
            if !visible[index] {
                continue;
            }
            let mut sum = 0.0f32;
            let mut weight_sum = 0.0f32;
            for dy in -radius..=radius {
                let ny = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                for dx in -radius..=radius {
                    let nx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    let ni = ny * w + nx;
                    if !visible[ni] {
                        continue;
                    }
                    let spatial = (-((dx * dx + dy * dy) as f32) * inv_2_sigma2).exp();
                    sum += luma_values[ni] * spatial;
                    weight_sum += spatial;
                }
            }
            blurred[index] = if weight_sum > 0.0 {
                sum / weight_sum
            } else {
                luma_values[index]
            };
        }
    }
    let mut output = buffer.to_vec();
    for y in 0..h {
        for x in 0..w {
            let index = y * w + x;
            if !visible[index] {
                continue;
            }
            let pixel = buffer[index];
            let original_luma = luma_values[index];
            let mut min_neighbor = f32::INFINITY;
            let mut max_neighbor = f32::NEG_INFINITY;
            for dy in -1isize..=1 {
                let ny = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                for dx in -1isize..=1 {
                    let nx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    let ni = ny * w + nx;
                    if usable_luma(visible[ni], luma_values[ni]) {
                        min_neighbor = min_neighbor.min(luma_values[ni]);
                        max_neighbor = max_neighbor.max(luma_values[ni]);
                    }
                }
            }
            if !min_neighbor.is_finite() || !max_neighbor.is_finite() {
                continue;
            }
            let detail = original_luma - blurred[index];
            let target = (original_luma + 0.25 * detail).clamp(min_neighbor, max_neighbor);
            let scale = if original_luma > 1e-5 {
                target / original_luma
            } else {
                1.0
            };
            if !scale.is_finite() {
                continue;
            }
            let rgb = straight_of(pixel);
            output[index] = LinRgba {
                r: (rgb[0] * scale).clamp(0.0, 1.0) * pixel.a,
                g: (rgb[1] * scale).clamp(0.0, 1.0) * pixel.a,
                b: (rgb[2] * scale).clamp(0.0, 1.0) * pixel.a,
                a: pixel.a,
            };
        }
    }
    buffer.copy_from_slice(&output);
}

fn usable_luma(visible: bool, value: f32) -> bool {
    visible && value.is_finite()
}

/// Super-résolution en place pour les réglages non destructifs : sans
/// changement de dimensions dans `apply_buffer`, applique l'étape de
/// prétraitement classique d'AIM-01 (débruitage RTC-08 `Rapide` léger si
/// `denoise`, puis renforcement de luminance borné). Le moteur complet avec
/// agrandissement Lanczos-3 et garde-fous est délégué à
/// [`AdjustmentOp::apply_super_resolution`].
fn apply_super_resolution_spatial(buffer: &mut [LinRgba], width: u32, height: u32, denoise: bool) {
    if denoise {
        apply_denoise_spatial(buffer, width, height, 0.15, 0.20, 0.7, "Rapide");
    }
    apply_light_unsharp_spatial(buffer, width, height);
}
