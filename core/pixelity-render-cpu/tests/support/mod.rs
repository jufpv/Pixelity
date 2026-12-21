//! Utilitaires partagés par les tests de composition de `pixelity-render-cpu`.
//!
//! Ce module n'est pas un binaire de test à part : il est inclus par
//! `golden.rs` et `composition.rs` (`mod support;`). Il fournit :
//!
//! - la construction de documents synthétiques (`DocModel` + `ContentMap` +
//!   `Layer`), sans aucun asset externe ;
//! - l'encodage/décodage PNG RGBA8 via la dev-dependency `png` ;
//! - la comparaison aux goldens de `tests/golden/*.png` : pixel-exacte pour la
//!   géométrie, les aplats, l'alpha et les masques ; SSIM ≥ 0,995, ΔE00 moyen
//!   ≤ 1,0 et max ≤ 3,0 pour les modes de fusion et les effets
//!   (`docs/PERFORMANCE.md`) ;
//! - le mode mise à jour `PIXELITY_UPDATE_GOLDENS=1` : l'image composée remplace
//!   alors la référence au lieu d'être comparée ;
//! - des messages d'échec détaillés (premier pixel divergent, nombre de pixels
//!   différents, écart maximal, métriques et seuils, commande de régénération).
//!
//! Les documents sont volontairement petits (128² à 512²) : le corpus reste
//! rapide tout en traversant les frontières de tuiles 256².

// Chaque binaire de test n'utilise qu'une partie des utilitaires : les autres
// restent compilés pour l'autre binaire et ne doivent pas déclencher
// `dead_code`.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use pixelity_core::{
    compare_images, descriptor, AdjustmentInfo, AdjustmentOp, Affine, BlendMode, ColorProfile,
    ContentMap, ControlStore, DocModel, Frame, Layer, LayerKind, Rgba8, TileGrid,
};

/// Dossier des références PNG, versionné avec le corpus.
pub const GOLDEN_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");

/// Variable d'environnement qui bascule en mode mise à jour des goldens.
pub const UPDATE_ENV: &str = "PIXELITY_UPDATE_GOLDENS";

/// Classe de comparaison d'un scénario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tolerance {
    /// `true` : égalité octet par octet (géométrie, alpha, masques).
    /// `false` : seuils perceptuels (modes de fusion, effets).
    pub exact: bool,
}

impl Tolerance {
    /// Pixel-exacte : aucune tolérance.
    pub const EXACT: Self = Self { exact: true };
    /// Perceptuel : SSIM et ΔE00 bornés (voir les constantes ci-dessous).
    pub const PERCEPTUAL: Self = Self { exact: false };

    /// SSIM minimal d'un scénario perceptuel (`docs/PERFORMANCE.md`).
    pub const SSIM_MIN: f64 = 0.995;
    /// ΔE00 moyen maximal.
    pub const DELTA_E_MEAN_MAX: f64 = 1.0;
    /// ΔE00 maximal.
    pub const DELTA_E_MAX: f64 = 3.0;
}

/// Vrai si la variable d'environnement demande la régénération des goldens.
pub fn update_mode() -> bool {
    std::env::var(UPDATE_ENV).is_ok_and(|value| value == "1")
}

/// Image RGBA8 droite (non prémultipliée), ligne par ligne.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoldenImage {
    /// Largeur en pixels.
    pub width: u32,
    /// Hauteur en pixels.
    pub height: u32,
    /// Pixels RGBA8, ligne par ligne (`width * height * 4` octets).
    pub pixels: Vec<u8>,
}

impl GoldenImage {
    /// Construit une image en vérifiant la taille du tampon.
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        assert_eq!(
            pixels.len(),
            width as usize * height as usize * 4,
            "tampon RGBA incohérent pour {width}x{height}"
        );
        Self {
            width,
            height,
            pixels,
        }
    }

    /// Copie les pixels d'une frame composée.
    pub fn from_frame(frame: &Frame) -> Self {
        Self::new(frame.width, frame.height, frame.pixels.clone())
    }

    /// Lit un pixel (coordonnées en pixels).
    pub fn pixel(&self, x: u32, y: u32) -> Rgba8 {
        assert!(
            x < self.width && y < self.height,
            "pixel ({x}, {y}) hors image"
        );
        let offset = ((y * self.width + x) as usize) * 4;
        Rgba8::new(
            self.pixels[offset],
            self.pixels[offset + 1],
            self.pixels[offset + 2],
            self.pixels[offset + 3],
        )
    }

    /// Encode l'image en PNG RGBA8 (sans perte, sans métadonnée).
    pub fn to_png(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, self.width, self.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("en-tête PNG");
            writer
                .write_image_data(&self.pixels)
                .expect("données PNG RGBA8");
            writer.finish().expect("fin du PNG");
        }
        bytes
    }

    /// Décode un PNG RGBA8 produit par [`GoldenImage::to_png`].
    pub fn from_png(bytes: &[u8]) -> Self {
        let mut reader = png::Decoder::new(bytes)
            .read_info()
            .expect("en-tête PNG de référence illisible");
        let mut buffer = vec![0u8; reader.output_buffer_size()];
        let info = reader
            .next_frame(&mut buffer)
            .expect("pixels du PNG de référence illisibles");
        assert_eq!(
            info.color_type,
            png::ColorType::Rgba,
            "golden attendu en RGBA8, trouvé {:?}",
            info.color_type
        );
        assert_eq!(
            info.bit_depth,
            png::BitDepth::Eight,
            "golden attendu en 8 bits, trouvé {:?}",
            info.bit_depth
        );
        buffer.truncate(info.buffer_size());
        Self::new(info.width, info.height, buffer)
    }
}

/// Chemin d'un golden (`tests/golden/<nom>.png`).
pub fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(GOLDEN_DIR).join(format!("{name}.png"))
}

/// Compare une frame au golden `name`, ou l'écrit en mode mise à jour.
///
/// En mode mise à jour (`PIXELITY_UPDATE_GOLDENS=1`) la référence est remplacée
/// et le test réussit. Sinon la comparaison est stricte : toute absence de
/// fichier, tout changement de dimensions et tout écart hors seuil échoue avec
/// un message qui indique la commande de régénération.
pub fn check_golden(name: &str, frame: &Frame, tolerance: Tolerance) {
    let image = GoldenImage::from_frame(frame);
    let path = golden_path(name);
    if update_mode() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("création du dossier tests/golden");
        }
        fs::write(&path, image.to_png()).expect("écriture du golden");
        println!("golden mis à jour : {}", path.display());
        return;
    }

    let bytes = fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "golden `{name}` introuvable ({}) : {error}\n\
             régénérez-le avec {UPDATE_ENV}=1 cargo test -p pixelity-render-cpu --test golden",
            path.display()
        )
    });
    let reference = GoldenImage::from_png(&bytes);
    assert_eq!(
        (reference.width, reference.height),
        (image.width, image.height),
        "golden `{name}` : dimensions {}x{} attendues, {}x{} obtenues",
        reference.width,
        reference.height,
        image.width,
        image.height
    );

    if tolerance.exact {
        assert_exact(name, &reference, &image);
    } else {
        assert_perceptual(name, &reference, &image);
    }
}

fn regeneration_hint() -> String {
    format!(
        "si le changement est voulu : {UPDATE_ENV}=1 cargo test -p pixelity-render-cpu --test golden"
    )
}

/// Égalité octet par octet, avec un diagnostic localisé.
fn assert_exact(name: &str, reference: &GoldenImage, candidate: &GoldenImage) {
    if reference.pixels == candidate.pixels {
        return;
    }
    let mut differing = 0usize;
    let mut max_delta = 0i32;
    let mut first: Option<usize> = None;
    for (index, (expected, actual)) in reference
        .pixels
        .chunks_exact(4)
        .zip(candidate.pixels.chunks_exact(4))
        .enumerate()
    {
        if expected == actual {
            continue;
        }
        differing += 1;
        first.get_or_insert(index);
        for (channel, other) in expected.iter().zip(actual) {
            max_delta = max_delta.max((*channel as i32 - *other as i32).abs());
        }
    }
    let index = first.unwrap_or(0);
    let x = (index % reference.width as usize) as u32;
    let y = (index / reference.width as usize) as u32;
    panic!(
        "golden `{name}` : {differing} pixel(s) diffèrent (écart maximal {max_delta} sur 255).\n\
         premier écart en ({x}, {y}) : attendu {:?}, obtenu {:?}.\n{}",
        reference.pixel(x, y),
        candidate.pixel(x, y),
        regeneration_hint()
    );
}

/// Seuils perceptuels de `docs/PERFORMANCE.md`.
fn assert_perceptual(name: &str, reference: &GoldenImage, candidate: &GoldenImage) {
    let metrics = compare_images(&reference.pixels, &candidate.pixels)
        .expect("comparaison impossible : tampons de tailles différentes");
    let mut failures = Vec::new();
    if !metrics.ssim.is_finite() || metrics.ssim < Tolerance::SSIM_MIN {
        failures.push(format!(
            "SSIM {:.6} < {}",
            metrics.ssim,
            Tolerance::SSIM_MIN
        ));
    }
    if !metrics.delta_e_mean.is_finite() || metrics.delta_e_mean > Tolerance::DELTA_E_MEAN_MAX {
        failures.push(format!(
            "ΔE00 moyen {:.4} > {}",
            metrics.delta_e_mean,
            Tolerance::DELTA_E_MEAN_MAX
        ));
    }
    if !metrics.delta_e_max.is_finite() || metrics.delta_e_max > Tolerance::DELTA_E_MAX {
        failures.push(format!(
            "ΔE00 max {:.4} > {}",
            metrics.delta_e_max,
            Tolerance::DELTA_E_MAX
        ));
    }
    assert!(
        failures.is_empty(),
        "golden `{name}` hors seuil : {}.\n\
         mesures : SSIM {:.6}, ΔE00 moyen {:.4}, p95 {:.4}, max {:.4}, PSNR {:.2} dB.\n\
         {}",
        failures.join(", "),
        metrics.ssim,
        metrics.delta_e_mean,
        metrics.delta_e_p95,
        metrics.delta_e_max,
        metrics.psnr,
        regeneration_hint()
    );
}

// --- construction de documents synthétiques -------------------------------

/// Calque raster nommé comme son identifiant.
pub fn raster(id: &str) -> Layer {
    Layer::new(id, id, LayerKind::Raster)
}

/// Groupe nommé comme son identifiant.
pub fn group(id: &str) -> Layer {
    Layer::new(id, id, LayerKind::Group)
}

/// Calque de réglage nommé comme son identifiant.
pub fn adjustment_layer(id: &str) -> Layer {
    Layer::new(id, id, LayerKind::Adjustment)
}

/// Résout un réglage du catalogue avec des dérogations de contrôles.
///
/// Les contrôles non renseignés retombent sur les défauts du descripteur.
pub fn adjustment_op(
    id: &str,
    owner_id: &str,
    configure: impl FnOnce(&mut ControlStore),
) -> AdjustmentOp {
    let descriptor = descriptor(id).unwrap_or_else(|| panic!("réglage inconnu : {id}"));
    let info = AdjustmentInfo::new(
        descriptor.id,
        descriptor.name,
        descriptor.category,
        descriptor.summary,
    );
    let mut controls = ControlStore::new();
    configure(&mut controls);
    AdjustmentOp::resolve(&info, owner_id, &controls)
}

/// Construit un document avec profil colorimétrique et réglages résolus.
pub fn adjustment_document(
    width: u32,
    height: u32,
    profile: ColorProfile,
    layers: &[Layer],
    content: &ContentMap,
    adjustments: &[(String, AdjustmentOp)],
    revision: u64,
) -> DocModel {
    DocModel::from_layers_with_render(
        width,
        height,
        width,
        height,
        Affine::IDENTITY,
        profile,
        layers,
        content,
        adjustments,
        revision,
    )
}

/// Nombre de couleurs RGBA distinctes dans une frame composée.
pub fn distinct_colors(frame: &Frame) -> usize {
    let mut colors = BTreeSet::new();
    for pixel in frame.pixels.chunks_exact(4) {
        colors.insert([pixel[0], pixel[1], pixel[2], pixel[3]]);
    }
    colors.len()
}

/// Nombre de pixels (RGBA) différents entre deux frames de même taille.
pub fn changed_pixels(first: &Frame, second: &Frame) -> usize {
    assert_eq!(
        (first.width, first.height),
        (second.width, second.height),
        "frames de tailles différentes"
    );
    first
        .pixels
        .chunks_exact(4)
        .zip(second.pixels.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count()
}

/// Renseigne le mode de fusion d'un calque depuis le catalogue.
pub fn with_blend(mut layer: Layer, mode: BlendMode) -> Layer {
    layer.blend = mode.label().to_string();
    layer
}

/// Grille de tuiles générée pixel par pixel.
pub fn grid(width: u32, height: u32, pixel: impl FnMut(u32, u32) -> Rgba8) -> Arc<TileGrid> {
    Arc::new(TileGrid::from_fn(width, height, pixel))
}

/// Grille de tuiles d'une couleur unie.
pub fn solid(width: u32, height: u32, color: Rgba8) -> Arc<TileGrid> {
    grid(width, height, move |_, _| color)
}

/// Peint des rectangles opaques ou translucides sur un fond.
///
/// Les formes sont appliquées dans l'ordre : la dernière gagne.
pub fn paint(
    width: u32,
    height: u32,
    base: Rgba8,
    shapes: &[(pixelity_core::Rect, Rgba8)],
) -> Arc<TileGrid> {
    grid(width, height, move |x, y| {
        let (px, py) = (x as i32, y as i32);
        shapes
            .iter()
            .rev()
            .find(|(rect, _)| rect.contains(px, py))
            .map_or(base, |(_, color)| *color)
    })
}

/// Construit un `DocModel` depuis la vue aplatie et le contenu.
pub fn document(
    width: u32,
    height: u32,
    layers: &[Layer],
    content: &ContentMap,
    revision: u64,
) -> DocModel {
    DocModel::from_layers(width, height, layers, content, revision)
}

/// Translation entière (seule géométrie de calque appliquée en M3).
pub fn translate(dx: f32, dy: f32) -> Affine {
    Affine::translation(dx, dy)
}

/// Lit un pixel d'une frame composée.
pub fn frame_pixel(frame: &Frame, x: u32, y: u32) -> Rgba8 {
    assert!(x < frame.width && y < frame.height, "pixel hors frame");
    let offset = ((y * frame.width + x) as usize) * 4;
    Rgba8::new(
        frame.pixels[offset],
        frame.pixels[offset + 1],
        frame.pixels[offset + 2],
        frame.pixels[offset + 3],
    )
}

// --- référence colorimétrique analytique f64 --------------------------------
//
// Implémentation indépendante des conversions de profils (primaires CIE et
// blancs standards, matrices calculées en f64 à partir des coordonnées
// chromatiques). Elle ne fait aucun appel au moteur de couleur et sert de
// référence analytique dans les tests de rendu.

/// Décodage sRGB normalisé → linéaire en f64.
pub fn srgb_to_linear_f64(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Encodage linéaire → sRGB normalisé en f64.
pub fn linear_to_srgb_f64(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// Encodage linéaire → sRGB 8 bits arrondi en f64.
pub fn linear_to_srgb_u8_f64(value: f64) -> u8 {
    (linear_to_srgb_f64(value) * 255.0)
        .round()
        .clamp(0.0, 255.0) as u8
}

type Mat3F64 = [[f64; 3]; 3];

fn mat3_mul_vec(matrix: Mat3F64, vector: [f64; 3]) -> [f64; 3] {
    [
        matrix[0][0] * vector[0] + matrix[0][1] * vector[1] + matrix[0][2] * vector[2],
        matrix[1][0] * vector[0] + matrix[1][1] * vector[1] + matrix[1][2] * vector[2],
        matrix[2][0] * vector[0] + matrix[2][1] * vector[1] + matrix[2][2] * vector[2],
    ]
}

fn mat3_mul(left: Mat3F64, right: Mat3F64) -> Mat3F64 {
    let mut out = [[0.0; 3]; 3];
    for row in 0..3 {
        for column in 0..3 {
            out[row][column] = (0..3)
                .map(|index| left[row][index] * right[index][column])
                .sum();
        }
    }
    out
}

fn mat3_inverse(matrix: Mat3F64) -> Mat3F64 {
    let [[a, b, c], [d, e, f], [g, h, i]] = matrix;
    let determinant = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    assert!(determinant.abs() > 1e-12, "matrice non inversible");
    let inverse = determinant.recip();
    [
        [
            (e * i - f * h) * inverse,
            (c * h - b * i) * inverse,
            (b * f - c * e) * inverse,
        ],
        [
            (f * g - d * i) * inverse,
            (a * i - c * g) * inverse,
            (c * d - a * f) * inverse,
        ],
        [
            (d * h - e * g) * inverse,
            (b * g - a * h) * inverse,
            (a * e - b * d) * inverse,
        ],
    ]
}

fn rgb_to_xyz_f64(primaries: [(f64, f64); 3], white: (f64, f64)) -> Mat3F64 {
    let mut columns = [[0.0; 3]; 3];
    for (index, (x, y)) in primaries.into_iter().enumerate() {
        columns[0][index] = x / y;
        columns[1][index] = 1.0;
        columns[2][index] = (1.0 - x - y) / y;
    }
    // `columns[canal][primaire]` : chaque primaire occupe une colonne de la
    // matrice RVB → XYZ.
    let primary_matrix: Mat3F64 = [
        [columns[0][0], columns[0][1], columns[0][2]],
        [columns[1][0], columns[1][1], columns[1][2]],
        [columns[2][0], columns[2][1], columns[2][2]],
    ];
    let white_xyz = [white.0 / white.1, 1.0, (1.0 - white.0 - white.1) / white.1];
    let scales = mat3_mul_vec(mat3_inverse(primary_matrix), white_xyz);
    let mut matrix = [[0.0; 3]; 3];
    for row in 0..3 {
        for column in 0..3 {
            matrix[row][column] = primary_matrix[row][column] * scales[column];
        }
    }
    matrix
}

const D65: (f64, f64) = (0.3127, 0.3290);
const SRGB_PRIMARIES: [(f64, f64); 3] = [(0.64, 0.33), (0.30, 0.60), (0.15, 0.06)];
const P3_PRIMARIES: [(f64, f64); 3] = [(0.68, 0.32), (0.265, 0.69), (0.15, 0.06)];
const ADOBE_PRIMARIES: [(f64, f64); 3] = [(0.64, 0.33), (0.21, 0.71), (0.15, 0.06)];

fn p3_to_srgb_f64() -> Mat3F64 {
    static MATRIX: OnceLock<Mat3F64> = OnceLock::new();
    *MATRIX.get_or_init(|| {
        let srgb_xyz = rgb_to_xyz_f64(SRGB_PRIMARIES, D65);
        let p3_xyz = rgb_to_xyz_f64(P3_PRIMARIES, D65);
        mat3_mul(mat3_inverse(srgb_xyz), p3_xyz)
    })
}

fn adobe_to_srgb_f64() -> Mat3F64 {
    static MATRIX: OnceLock<Mat3F64> = OnceLock::new();
    *MATRIX.get_or_init(|| {
        let srgb_xyz = rgb_to_xyz_f64(SRGB_PRIMARIES, D65);
        let adobe_xyz = rgb_to_xyz_f64(ADOBE_PRIMARIES, D65);
        mat3_mul(mat3_inverse(srgb_xyz), adobe_xyz)
    })
}

/// Convertit un pixel du profil `profile` vers la sortie sRGB 8 bits.
///
/// Référence analytique indépendante pour sRGB, Display P3, Adobe RGB (1998)
/// et niveaux de gris. Les pixels transparents restent transparents.
pub fn analytic_profile_to_srgb(profile: ColorProfile, pixel: Rgba8) -> Rgba8 {
    if pixel.a == 0 {
        return Rgba8::TRANSPARENT;
    }
    let source = [
        pixel.r as f64 / 255.0,
        pixel.g as f64 / 255.0,
        pixel.b as f64 / 255.0,
    ];
    let linear = match profile {
        ColorProfile::Srgb => [
            srgb_to_linear_f64(source[0]),
            srgb_to_linear_f64(source[1]),
            srgb_to_linear_f64(source[2]),
        ],
        ColorProfile::DisplayP3 => {
            let decoded = [
                srgb_to_linear_f64(source[0]),
                srgb_to_linear_f64(source[1]),
                srgb_to_linear_f64(source[2]),
            ];
            mat3_mul_vec(p3_to_srgb_f64(), decoded)
        }
        ColorProfile::AdobeRgb => {
            const GAMMA: f64 = 563.0 / 256.0;
            let decoded = [
                source[0].powf(GAMMA),
                source[1].powf(GAMMA),
                source[2].powf(GAMMA),
            ];
            mat3_mul_vec(adobe_to_srgb_f64(), decoded)
        }
        ColorProfile::Gray => {
            let decoded = [
                srgb_to_linear_f64(source[0]),
                srgb_to_linear_f64(source[1]),
                srgb_to_linear_f64(source[2]),
            ];
            let luma = 0.2126 * decoded[0] + 0.7152 * decoded[1] + 0.0722 * decoded[2];
            [luma, luma, luma]
        }
        ColorProfile::ProPhotoRgb => {
            panic!("référence analytique ProPhoto non implémentée dans les tests de rendu")
        }
    };
    Rgba8 {
        r: linear_to_srgb_u8_f64(linear[0]),
        g: linear_to_srgb_u8_f64(linear[1]),
        b: linear_to_srgb_u8_f64(linear[2]),
        a: pixel.a,
    }
}
