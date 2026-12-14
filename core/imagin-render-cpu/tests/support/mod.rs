//! Utilitaires partagés par les tests de composition de `imagin-render-cpu`.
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
//!   (`docs/PLAN.md` §7.1) ;
//! - le mode mise à jour `IMAGIN_UPDATE_GOLDENS=1` : l'image composée remplace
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

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use imagin_core::{
    compare_images, Affine, BlendMode, ContentMap, DocModel, Frame, Layer, LayerKind, Rgba8,
    TileGrid,
};

/// Dossier des références PNG, versionné avec le corpus.
pub const GOLDEN_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");

/// Variable d'environnement qui bascule en mode mise à jour des goldens.
pub const UPDATE_ENV: &str = "IMAGIN_UPDATE_GOLDENS";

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

    /// SSIM minimal d'un scénario perceptuel (`docs/PLAN.md` §7.1).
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
/// En mode mise à jour (`IMAGIN_UPDATE_GOLDENS=1`) la référence est remplacée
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
             régénérez-le avec {UPDATE_ENV}=1 cargo test -p imagin-render-cpu --test golden",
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
        "si le changement est voulu : {UPDATE_ENV}=1 cargo test -p imagin-render-cpu --test golden"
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

/// Seuils perceptuels de `docs/PLAN.md` §7.1.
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
    shapes: &[(imagin_core::Rect, Rgba8)],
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
