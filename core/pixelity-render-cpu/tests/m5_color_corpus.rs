//! Corpus couleur M5 : les 20 réglages du catalogue, références analytiques,
//! cohérence multi-tuiles, profils et scénario canonique masqué.
//!
//! # Nature des validations (honnêteté méthodologique)
//!
//! - **Références analytiques indépendantes** : les six opérateurs
//!   colorimétriques ponctuels clés (`exposure`, `levels`, `curves`,
//!   `monochrome`, `channelMixer`, `invert`) et — en complément — les quatre
//!   opérateurs `hsl`, `vibrance`, `colorBalance` et `colorReplace` sont
//!   comparés à une réimplémentation `f64` écrite dans ce fichier, sans appel
//!   au moteur (`pixelity_core::adjustments`). Pour les six premiers il s'agit
//!   des formules simples et documentées dans `docs/PERFORMANCE.md` (gain `2^EV`,
//!   mapping de niveaux, courbe en S linéaire, luminance Rec. 709, matrice de
//!   canaux, inversion sRGB). Pour les quatre suivants, il s'agit d'une
//!   seconde implémentation des formules internes définies par le moteur
//!   (spécification maison, pas une référence tierce comme Little CMS).
//! - **Seuils de non-régression golden** : les PNG `tests/golden/m5_*.png`
//!   sont produits par notre propre moteur. Les comparer au rendu courant est
//!   un seuil de non-régression perceptuel (`SSIM ≥ 0,995`, `ΔE00 moyen ≤ 1,0`,
//!   `ΔE00 max ≤ 3,0`), pas une validation externe.
//! - **Bornes, déterminisme, alpha** : vérifiés opérateur par opérateur sur le
//!   corpus synthétique déterministe 128 × 128 (dégradés RGB/CMJ, rampe de
//!   gris, teintes saturées, tons de peau, aplats sombres/clairs,
//!   transparence partielle).
//!
//! # Cohérence multi-tuiles des opérations spatiales
//!
//! Toutes les opérations — ponctuelles comme spatiales (`clarity`, `sharpen`,
//! `denoise`, `deband`, `superResolution` local) — donnent exactement le même
//! résultat en séquentiel 1:1, par tuiles (`compose_tile`) et via
//! `CpuRenderer` sur une image 300 × 300 qui chevauche x/y = 256. Le rendu
//! tuilé utilise le tampon étendu du halo (`tile_halo` / `apply_buffer_at`) et
//! coïncide avec l'application plein buffer (au plus 1 niveau d'écart dû à la
//! conversion linéaire depuis la mire 8 bits de référence), y compris aux
//! frontières de tuiles et pour le tramage global de `deband`.

mod support;

use std::sync::Arc;

use pixelity_app::ports::{RenderRequest, Renderer};
use pixelity_core::{
    compare_images, compose_document, compose_tile, descriptor, AdjustmentInfo, AdjustmentOp,
    ColorProfile, ContentMap, ControlStore, DocModel, Frame, Rgba8, TileId, Viewport, DESCRIPTORS,
};
use pixelity_render_cpu::CpuRenderer;

use support::frame_pixel;

const CORPUS_SIZE: u32 = 128;

// --- générateur du corpus synthétique --------------------------------------

fn hsv_rgb(hue: f32, saturation: f32, value: f32) -> Rgba8 {
    let h = hue.rem_euclid(360.0) / 60.0;
    let s = saturation.clamp(0.0, 1.0);
    let v = value.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Rgba8::rgb(
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

fn argb(r: u8, g: u8, b: u8) -> f64 {
    (0xFF00_0000u32 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32) as f64
}

/// Corpus synthétique 128 × 128 : huit bandes horizontales de 16 px.
fn corpus_pixel(x: u32, y: u32) -> Rgba8 {
    let band = y / 16;
    let u = x as f32 / (CORPUS_SIZE - 1) as f32;
    let v = (y % 16) as f32 / 15.0;
    match band {
        0 => Rgba8::rgb(
            (u * 255.0).round().clamp(0.0, 255.0) as u8,
            (v * 255.0).round().clamp(0.0, 255.0) as u8,
            ((1.0 - u) * 255.0).round().clamp(0.0, 255.0) as u8,
        ),
        1 => {
            // Dégradés cyan → magenta → jaune → cyan.
            let phase = (u * 3.0).min(2.999);
            let local = phase.fract();
            let (from, to) = match phase.floor() as i32 {
                0 => (Rgba8::rgb(0, 220, 230), Rgba8::rgb(230, 40, 200)),
                1 => (Rgba8::rgb(230, 40, 200), Rgba8::rgb(244, 224, 60)),
                _ => (Rgba8::rgb(244, 224, 60), Rgba8::rgb(0, 220, 230)),
            };
            let mixed = Rgba8::lerp(from, to, local);
            Rgba8::lerp(Rgba8::rgb(18, 22, 30), mixed, 0.35 + 0.65 * v)
        }
        2 => {
            let level = (u * 255.0).round().clamp(0.0, 255.0) as u8;
            Rgba8::rgb(level, level, level)
        }
        3 => hsv_rgb(u * 360.0, 0.95, 0.35 + 0.65 * v),
        4 => {
            // Tons de peau clairs → foncés + variation verticale.
            let skin = Rgba8::lerp(Rgba8::rgb(250, 218, 192), Rgba8::rgb(86, 52, 38), u);
            Rgba8::lerp(skin, Rgba8::rgb(232, 176, 146), v * 0.25)
        }
        5 => {
            const FLATS: [Rgba8; 8] = [
                Rgba8::rgb(8, 10, 14),
                Rgba8::rgb(22, 26, 32),
                Rgba8::rgb(40, 30, 24),
                Rgba8::rgb(66, 64, 62),
                Rgba8::rgb(150, 148, 144),
                Rgba8::rgb(238, 236, 230),
                Rgba8::rgb(250, 246, 236),
                Rgba8::rgb(226, 214, 190),
            ];
            FLATS[((x / 16) as usize) % FLATS.len()]
        }
        6 => {
            // Transparence partielle : alpha 0..254 et couleur saturée.
            let alpha = ((x * 2).min(255)) as u8;
            let color = hsv_rgb(u * 360.0, 0.75, 0.55 + 0.40 * v);
            Rgba8::new(color.r, color.g, color.b, alpha)
        }
        _ => {
            const PATCHES: [[u8; 3]; 16] = [
                [255, 0, 0],
                [0, 255, 0],
                [0, 0, 255],
                [0, 255, 255],
                [255, 0, 255],
                [255, 255, 0],
                [255, 255, 255],
                [0, 0, 0],
                [238, 206, 170],
                [192, 132, 96],
                [112, 72, 54],
                [64, 164, 92],
                [44, 122, 196],
                [200, 84, 128],
                [120, 120, 128],
                [28, 34, 42],
            ];
            let patch = PATCHES[((x / 8) as usize) % PATCHES.len()];
            Rgba8::rgb(patch[0], patch[1], patch[2])
        }
    }
}

fn corpus_content() -> ContentMap {
    let mut content = ContentMap::new();
    content.set_raster(
        "corpus",
        support::grid(CORPUS_SIZE, CORPUS_SIZE, corpus_pixel),
    );
    content
}

fn base_doc(profile: ColorProfile) -> DocModel {
    let content = corpus_content();
    let layers = [support::raster("corpus")];
    support::adjustment_document(CORPUS_SIZE, CORPUS_SIZE, profile, &layers, &content, &[], 1)
}

fn adjusted_doc(profile: ColorProfile, op: AdjustmentOp, opacity: f32) -> DocModel {
    let content = corpus_content();
    let mut adjustment = support::adjustment_layer("adj");
    adjustment.opacity = opacity;
    let layers = [adjustment, support::raster("corpus")];
    let adjustments = vec![("adj".to_string(), op)];
    support::adjustment_document(
        CORPUS_SIZE,
        CORPUS_SIZE,
        profile,
        &layers,
        &content,
        &adjustments,
        1,
    )
}

fn frame_to_linear(frame: &Frame) -> Vec<pixelity_core::LinRgba> {
    frame
        .pixels
        .chunks_exact(4)
        .map(|pixel| Rgba8::new(pixel[0], pixel[1], pixel[2], pixel[3]).to_linear_premultiplied())
        .collect()
}

fn encode_linear(buffer: &[pixelity_core::LinRgba]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(buffer.len() * 4);
    for pixel in buffer {
        let encoded = Rgba8::from_linear_premultiplied(*pixel);
        pixels.extend_from_slice(&[encoded.r, encoded.g, encoded.b, encoded.a]);
    }
    pixels
}

fn assert_linear_bounded(buffer: &[pixelity_core::LinRgba], context: &str) {
    for (index, pixel) in buffer.iter().enumerate() {
        assert!(
            pixel.r.is_finite()
                && pixel.g.is_finite()
                && pixel.b.is_finite()
                && pixel.a.is_finite(),
            "{context} : pixel {index} non fini {pixel:?}"
        );
        assert!(
            pixel.a >= 0.0 && pixel.a <= 1.0 + 1e-6,
            "{context} : alpha hors borne {pixel:?}"
        );
        let bound = pixel.a + 1e-6;
        assert!(
            pixel.r >= 0.0
                && pixel.r <= bound
                && pixel.g >= 0.0
                && pixel.g <= bound
                && pixel.b >= 0.0
                && pixel.b <= bound,
            "{context} : canaux prémultipliés hors borne {pixel:?}"
        );
    }
}

// --- recettes des 20 réglages ----------------------------------------------

const IDENTITY_DEFAULT_IDS: [&str; 3] = ["lut", "colorMatch", "superResolution"];
const NEUTRAL_DEFAULT_IDS: [&str; 12] = [
    "exposure",
    "whiteBalance",
    "levels",
    "curves",
    "clarity",
    "hsl",
    "vibrance",
    "colorBalance",
    "channelMixer",
    "colorReplace",
    "lut",
    "colorMatch",
];

fn recipe_info(id: &str) -> AdjustmentInfo {
    let descriptor = descriptor(id).unwrap_or_else(|| panic!("descripteur manquant : {id}"));
    AdjustmentInfo::new(
        descriptor.id,
        descriptor.name,
        descriptor.category,
        descriptor.summary,
    )
}

fn configure_recipe(id: &str, controls: &mut ControlStore) {
    match id {
        "exposure" => {
            controls.set_number("adj:test", "exposure", 0.70);
            controls.set_number("adj:test", "brightness", 0.05);
            controls.set_number("adj:test", "contrast", 0.25);
            controls.set_number("adj:test", "blackPoint", 0.02);
            controls.set_number("adj:test", "recovery", 0.30);
            controls.set_number("adj:test", "preserveLuminance", 0.0);
        }
        "whiteBalance" => {
            controls.set_number("adj:test", "temperature", 9000.0);
            controls.set_number("adj:test", "tint", 20.0);
        }
        "levels" => {
            controls.set_number("adj:test", "inBlack", 0.05);
            controls.set_number("adj:test", "inWhite", 0.92);
            controls.set_number("adj:test", "gamma", 1.30);
            controls.set_number("adj:test", "outBlack", 0.02);
            controls.set_number("adj:test", "outWhite", 0.97);
        }
        "curves" => {
            controls.set_number("adj:test", "strength", 0.85);
        }
        "clarity" => {
            controls.set_number("adj:test", "clarity", 0.60);
            controls.set_number("adj:test", "texture", 0.40);
            controls.set_choice("adj:test", "range", "Tout");
        }
        "hsl" => {
            controls.set_choice("adj:test", "band", "Vert");
            controls.set_number("adj:test", "hue", -25.0);
            controls.set_number("adj:test", "saturation", 0.35);
            controls.set_number("adj:test", "luminance", 0.10);
            controls.set_number("adj:test", "overlap", 0.5);
        }
        "vibrance" => {
            controls.set_number("adj:test", "vibrance", 0.60);
            controls.set_number("adj:test", "saturation", 0.15);
            controls.set_number("adj:test", "skinProtect", 1.0);
        }
        "colorBalance" => {
            controls.set_choice("adj:test", "range", "Ombres");
            controls.set_number("adj:test", "hue", 210.0);
            controls.set_number("adj:test", "amount", 0.50);
            controls.set_number("adj:test", "preserveLuminosity", 1.0);
        }
        "channelMixer" => {
            controls.set_choice("adj:test", "output", "Rouge");
            controls.set_number("adj:test", "red", 0.70);
            controls.set_number("adj:test", "green", 0.20);
            controls.set_number("adj:test", "blue", 0.10);
        }
        "monochrome" => {
            controls.set_number("adj:test", "toning", 0.35);
            controls.set_number("adj:test", "tone", argb(180, 138, 100));
        }
        "colorReplace" => {
            controls.set_number("adj:test", "target", argb(230, 58, 42));
            controls.set_number("adj:test", "replacement", argb(40, 150, 235));
            controls.set_number("adj:test", "tolerance", 0.14);
            controls.set_number("adj:test", "softness", 0.25);
        }
        "invert" => {
            // Défauts : canal RVB, Normal, opacité 1.
        }
        "posterize" => {
            controls.set_number("adj:test", "levels", 6.0);
        }
        "threshold" => {
            controls.set_number("adj:test", "threshold", 128.0);
        }
        "lut" => {
            controls.set_number("adj:test", "intensity", 0.40);
            controls.set_choice("adj:test", "interpolation", "Tétraédrique");
        }
        "sharpen" => {
            controls.set_number("adj:test", "amount", 0.80);
            controls.set_number("adj:test", "radius", 1.2);
            controls.set_number("adj:test", "threshold", 0.0);
            controls.set_number("adj:test", "halo", 1.0);
        }
        "denoise" => {
            controls.set_number("adj:test", "luminance", 0.50);
            controls.set_number("adj:test", "chroma", 0.40);
            controls.set_number("adj:test", "detail", 0.50);
        }
        "deband" => {
            controls.set_number("adj:test", "strength", 0.80);
            controls.set_number("adj:test", "preserveDetail", 0.30);
        }
        "colorMatch" => {
            controls.set_number("adj:test", "strength", 0.30);
            controls.set_choice("adj:test", "method", "Histogramme");
        }
        "superResolution" => {
            controls.set_choice("adj:test", "factor", "×4");
            controls.set_number("adj:test", "denoise", 0.0);
            controls.set_number("adj:test", "face", 1.0);
            controls.set_choice("adj:test", "engine", "Serveur");
        }
        other => panic!("recette manquante pour le réglage `{other}`"),
    }
}

fn recipe_op(id: &str) -> AdjustmentOp {
    support::adjustment_op(id, "adj:test", |controls| {
        configure_recipe(id, controls);
    })
}

// --- 1. couverture des 20 réglages -----------------------------------------

#[test]
fn les_20_reglages_sur_le_corpus() {
    assert_eq!(DESCRIPTORS.len(), 20);
    let base_frame = compose_document(&base_doc(ColorProfile::Srgb));
    let mut covered = Vec::new();
    for descriptor in DESCRIPTORS {
        let id = descriptor.id;
        covered.push(id);
        let op = recipe_op(id);
        assert_eq!(op.id, id);
        let identity = IDENTITY_DEFAULT_IDS.contains(&id);
        if identity {
            assert!(op.is_neutral(), "{id} doit rester neutre/identité");
        } else {
            assert!(!op.is_neutral(), "{id} : recette non neutre attendue");
        }

        let doc = adjusted_doc(ColorProfile::Srgb, op.clone(), 1.0);
        let frame_a = compose_document(&doc);
        let frame_b = compose_document(&doc);
        assert_eq!(
            frame_a.pixels, frame_b.pixels,
            "{id} : deux passes de composition doivent être identiques"
        );
        // Alpha préservé par le calque de réglage (hors inversion Alpha
        // explicite, testée séparément via `apply_buffer`).
        for (index, (base_pixel, adjusted_pixel)) in base_frame
            .pixels
            .chunks_exact(4)
            .zip(frame_a.pixels.chunks_exact(4))
            .enumerate()
        {
            assert_eq!(
                base_pixel[3], adjusted_pixel[3],
                "{id} : alpha modifié au pixel {index} par le calque de réglage"
            );
        }
        if identity {
            assert_eq!(
                frame_a.pixels, base_frame.pixels,
                "{id} : identité exacte attendue sur le corpus"
            );
        } else {
            let changed = support::changed_pixels(&base_frame, &frame_a);
            assert!(
                changed > 0,
                "{id} : aucun pixel modifié par le réglage sur le corpus"
            );
        }

        // Application directe sur le tampon linéaire : déterminisme, bornes,
        // alpha préservé et transparence totale inchangée.
        let mut buffer = frame_to_linear(&base_frame);
        let original = buffer.clone();
        op.apply_buffer(&mut buffer, CORPUS_SIZE, CORPUS_SIZE);
        let mut second = original.clone();
        op.apply_buffer(&mut second, CORPUS_SIZE, CORPUS_SIZE);
        assert_eq!(buffer, second, "{id} : apply_buffer doit être déterministe");
        assert_linear_bounded(&buffer, id);
        for (index, (before, after)) in original.iter().zip(buffer.iter()).enumerate() {
            assert!(
                (before.a - after.a).abs() < 1e-6,
                "{id} : alpha modifié par apply_buffer au pixel {index}"
            );
            if before.a <= 0.0 {
                assert_eq!(
                    before, after,
                    "{id} : pixel transparent modifié au pixel {index}"
                );
            }
        }
        if identity {
            assert_eq!(buffer, original, "{id} : identité exacte sur le tampon");
        }
    }
    assert_eq!(covered.len(), 20);
    assert!(
        DESCRIPTORS
            .iter()
            .all(|descriptor| covered.contains(&descriptor.id)),
        "les 20 identifiants du catalogue doivent être couverts"
    );
}

#[test]
fn inversion_du_canal_alpha_inverse_explicitement_l_alpha() {
    let op = support::adjustment_op("invert", "adj:test", |controls| {
        controls.set_choice("adj:test", "channel", "Alpha");
    });
    assert!(!op.is_neutral());
    let base_frame = compose_document(&base_doc(ColorProfile::Srgb));
    let mut buffer = frame_to_linear(&base_frame);
    let before = buffer.clone();
    op.apply_buffer(&mut buffer, CORPUS_SIZE, CORPUS_SIZE);
    assert_linear_bounded(&buffer, "invert/Alpha");
    let mut inversed = 0usize;
    for (before, after) in before.iter().zip(buffer.iter()) {
        if before.a <= 0.0 {
            assert_eq!(
                before, after,
                "les pixels transparents restent inchangés par l'inversion Alpha"
            );
        } else {
            assert!(
                (after.a - (1.0 - before.a)).abs() < 1e-5,
                "alpha attendu {} obtenu {}",
                1.0 - before.a,
                after.a
            );
            inversed += 1;
        }
    }
    assert!(inversed > 0, "aucun pixel opaque/partiel à inverser");
    // Les couleurs droites sont conservées : la nouvelle prémultiplication
    // suit le nouvel alpha.
    let sample = before
        .iter()
        .zip(buffer.iter())
        .find(|(before, _)| before.a > 0.2 && before.a < 0.8)
        .expect("pixel partiellement transparent dans le corpus");
    let source_straight = sample.0.straight();
    let target_straight = sample.1.straight();
    for channel in 0..3 {
        assert!(
            (source_straight[channel] - target_straight[channel]).abs() < 1e-4,
            "couleur droite modifiée par l'inversion Alpha"
        );
    }
}

// --- 2. références analytiques f64 -----------------------------------------

fn map_linear_pixel(pixel: Rgba8, transform: impl Fn([f64; 3]) -> [f64; 3]) -> Rgba8 {
    if pixel.a == 0 {
        return Rgba8::TRANSPARENT;
    }
    let linear = [
        support::srgb_to_linear_f64(pixel.r as f64 / 255.0),
        support::srgb_to_linear_f64(pixel.g as f64 / 255.0),
        support::srgb_to_linear_f64(pixel.b as f64 / 255.0),
    ];
    let output = transform(linear);
    Rgba8 {
        r: support::linear_to_srgb_u8_f64(output[0]),
        g: support::linear_to_srgb_u8_f64(output[1]),
        b: support::linear_to_srgb_u8_f64(output[2]),
        a: pixel.a,
    }
}

fn smoothstep_f64(value: f64) -> f64 {
    let t = value.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn luma_f64(rgb: [f64; 3]) -> f64 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn rgb_to_hsl_f64(rgb: [f64; 3]) -> [f64; 3] {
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

fn hue_to_rgb_f64(p: f64, q: f64, mut t: f64) -> f64 {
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

fn hsl_to_rgb_f64(hsl: [f64; 3]) -> [f64; 3] {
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
        hue_to_rgb_f64(p, q, h + 1.0 / 3.0).clamp(0.0, 1.0),
        hue_to_rgb_f64(p, q, h).clamp(0.0, 1.0),
        hue_to_rgb_f64(p, q, h - 1.0 / 3.0).clamp(0.0, 1.0),
    ]
}

type PointReference = fn(Rgba8) -> Rgba8;
type ControlConfig = fn(&mut ControlStore);

fn configure_exposure_analytic(controls: &mut ControlStore) {
    controls.set_number("adj:test", "exposure", 0.75);
    controls.set_number("adj:test", "preserveLuminance", 0.0);
}

fn reference_exposure(pixel: Rgba8) -> Rgba8 {
    map_linear_pixel(pixel, |rgb| {
        let gain = 2.0f64.powf(0.75);
        [
            (rgb[0] * gain).clamp(0.0, 1.0),
            (rgb[1] * gain).clamp(0.0, 1.0),
            (rgb[2] * gain).clamp(0.0, 1.0),
        ]
    })
}

fn configure_levels_analytic(controls: &mut ControlStore) {
    controls.set_number("adj:test", "inBlack", 0.08);
    controls.set_number("adj:test", "inWhite", 0.92);
    controls.set_number("adj:test", "gamma", 1.25);
    controls.set_number("adj:test", "outBlack", 0.03);
    controls.set_number("adj:test", "outWhite", 0.96);
}

fn reference_levels(pixel: Rgba8) -> Rgba8 {
    map_linear_pixel(pixel, |rgb| {
        let map = |value: f64| {
            let t = ((value - 0.08) / (0.92 - 0.08)).clamp(0.0, 1.0);
            let shaped = t.powf(1.0 / 1.25);
            (0.03 + shaped * (0.96 - 0.03)).clamp(0.0, 1.0)
        };
        [map(rgb[0]), map(rgb[1]), map(rgb[2])]
    })
}

fn configure_curves_analytic(controls: &mut ControlStore) {
    controls.set_number("adj:test", "strength", 0.80);
    controls.set_choice("adj:test", "interpolation", "Linéaire");
}

fn reference_curves(pixel: Rgba8) -> Rgba8 {
    map_linear_pixel(pixel, |rgb| {
        let amplitude = 0.10 * 0.80;
        let points = [
            (0.0, 0.0),
            (0.25, 0.25 - amplitude),
            (0.5, 0.5),
            (0.75, 0.75 + amplitude),
            (1.0, 1.0),
        ];
        let evaluate = |value: f64| {
            let encoded = support::linear_to_srgb_f64(value);
            let mut result = encoded;
            for segment in points.windows(2) {
                let (x0, y0) = segment[0];
                let (x1, y1) = segment[1];
                if encoded <= x1 {
                    let t = ((encoded - x0) / (x1 - x0)).clamp(0.0, 1.0);
                    result = y0 + (y1 - y0) * t;
                    break;
                }
            }
            support::srgb_to_linear_f64(result.clamp(0.0, 1.0))
        };
        [evaluate(rgb[0]), evaluate(rgb[1]), evaluate(rgb[2])]
    })
}

fn configure_monochrome_analytic(_controls: &mut ControlStore) {}

fn reference_monochrome(pixel: Rgba8) -> Rgba8 {
    map_linear_pixel(pixel, |rgb| {
        let gray = (0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]).clamp(0.0, 1.0);
        [gray, gray, gray]
    })
}

fn configure_mixer_analytic(controls: &mut ControlStore) {
    controls.set_choice("adj:test", "output", "Bleu");
    controls.set_number("adj:test", "red", 0.20);
    controls.set_number("adj:test", "green", 0.30);
    controls.set_number("adj:test", "blue", 0.60);
}

fn reference_mixer(pixel: Rgba8) -> Rgba8 {
    map_linear_pixel(pixel, |rgb| {
        let mixed = (0.20 * rgb[0] + 0.30 * rgb[1] + 0.60 * rgb[2]).clamp(0.0, 1.0);
        [rgb[0], rgb[1], mixed]
    })
}

fn configure_invert_analytic(_controls: &mut ControlStore) {}

fn reference_invert(pixel: Rgba8) -> Rgba8 {
    map_linear_pixel(pixel, |rgb| {
        let encoded = [
            support::linear_to_srgb_f64(rgb[0]),
            support::linear_to_srgb_f64(rgb[1]),
            support::linear_to_srgb_f64(rgb[2]),
        ];
        [
            support::srgb_to_linear_f64(1.0 - encoded[0]),
            support::srgb_to_linear_f64(1.0 - encoded[1]),
            support::srgb_to_linear_f64(1.0 - encoded[2]),
        ]
    })
}

fn configure_hsl_analytic(controls: &mut ControlStore) {
    controls.set_choice("adj:test", "band", "Vert");
    controls.set_number("adj:test", "hue", 35.0);
    controls.set_number("adj:test", "saturation", 0.40);
    controls.set_number("adj:test", "luminance", 0.15);
    controls.set_number("adj:test", "overlap", 0.5);
}

fn reference_hsl(pixel: Rgba8) -> Rgba8 {
    map_linear_pixel(pixel, |rgb| {
        let encoded = [
            support::linear_to_srgb_f64(rgb[0]),
            support::linear_to_srgb_f64(rgb[1]),
            support::linear_to_srgb_f64(rgb[2]),
        ];
        let mut hsl = rgb_to_hsl_f64(encoded);
        let distance = {
            let delta = (hsl[0] - 120.0).rem_euclid(360.0);
            delta.min(360.0 - delta)
        };
        let outer = 45.0 + 0.5 * 45.0;
        let inner = outer * 0.5;
        let weight = smoothstep_f64((outer - distance) / (outer - inner));
        if weight <= 0.0 {
            return rgb;
        }
        hsl[0] = (hsl[0] + 35.0 * weight).rem_euclid(360.0);
        let s = hsl[1];
        let s_target = (s + 0.40 * (1.0 - s)).clamp(0.0, 1.0);
        let l = hsl[2];
        let l_target = (l + 0.15 * (1.0 - l)).clamp(0.0, 1.0);
        hsl[1] = s + (s_target - s) * weight;
        hsl[2] = l + (l_target - l) * weight;
        let adjusted = hsl_to_rgb_f64(hsl);
        let mut out = [0.0; 3];
        for index in 0..3 {
            let mixed = encoded[index] + (adjusted[index] - encoded[index]) * weight;
            out[index] = support::srgb_to_linear_f64(mixed.clamp(0.0, 1.0));
        }
        out
    })
}

fn configure_vibrance_analytic(controls: &mut ControlStore) {
    controls.set_number("adj:test", "vibrance", 0.60);
    controls.set_number("adj:test", "saturation", 0.15);
    controls.set_number("adj:test", "skinProtect", 1.0);
}

fn reference_vibrance(pixel: Rgba8) -> Rgba8 {
    map_linear_pixel(pixel, |rgb| {
        let encoded = [
            support::linear_to_srgb_f64(rgb[0]),
            support::linear_to_srgb_f64(rgb[1]),
            support::linear_to_srgb_f64(rgb[2]),
        ];
        let mut hsl = rgb_to_hsl_f64(encoded);
        let mut effect = 0.15 + 0.60 * (1.0 - hsl[1]);
        // Protection des tons de peau (teinte 0–50°, saturation ≥ 0,12).
        let delta = (hsl[0] - 25.0).rem_euclid(360.0);
        let distance = delta.min(360.0 - delta);
        let skin = if distance > 25.0 || hsl[1] < 0.12 || !(0.15..=0.92).contains(&hsl[2]) {
            0.0
        } else {
            smoothstep_f64((25.0 - distance) / 25.0) * smoothstep_f64((hsl[1] - 0.12) / 0.2)
        };
        effect *= 1.0 - 0.7 * skin;
        let s = hsl[1];
        let target = if effect >= 0.0 {
            s + effect * (1.0 - s)
        } else {
            s * (1.0 + effect)
        }
        .clamp(0.0, 1.0);
        hsl[1] = target;
        let adjusted = hsl_to_rgb_f64(hsl);
        [
            support::srgb_to_linear_f64(adjusted[0]),
            support::srgb_to_linear_f64(adjusted[1]),
            support::srgb_to_linear_f64(adjusted[2]),
        ]
    })
}

fn configure_balance_analytic(controls: &mut ControlStore) {
    controls.set_choice("adj:test", "range", "Ombres");
    controls.set_number("adj:test", "hue", 210.0);
    controls.set_number("adj:test", "amount", 0.50);
    controls.set_number("adj:test", "preserveLuminosity", 1.0);
}

fn reference_balance(pixel: Rgba8) -> Rgba8 {
    map_linear_pixel(pixel, |rgb| {
        let l = luma_f64(rgb).clamp(0.0, 1.0);
        let tint = hsl_to_rgb_f64([210.0, 1.0, 0.5]);
        let tint_luma = luma_f64(tint);
        let delta = [
            tint[0] - tint_luma,
            tint[1] - tint_luma,
            tint[2] - tint_luma,
        ];
        let weight = (1.0 - l) * (1.0 - l);
        let mut out = [0.0; 3];
        for index in 0..3 {
            out[index] = (rgb[index] + delta[index] * 0.50 * 0.25 * weight).clamp(0.0, 1.0);
        }
        let out_luma = luma_f64(out);
        if out_luma > 1e-5 {
            let scale = l / out_luma;
            for channel in &mut out {
                *channel = (*channel * scale).clamp(0.0, 1.0);
            }
        }
        out
    })
}

fn configure_replace_analytic(controls: &mut ControlStore) {
    controls.set_number("adj:test", "target", argb(230, 58, 42));
    controls.set_number("adj:test", "replacement", argb(40, 150, 235));
    controls.set_number("adj:test", "tolerance", 0.14);
    controls.set_number("adj:test", "softness", 0.25);
}

fn reference_replace(pixel: Rgba8) -> Rgba8 {
    map_linear_pixel(pixel, |rgb| {
        let encoded = [
            support::linear_to_srgb_f64(rgb[0]),
            support::linear_to_srgb_f64(rgb[1]),
            support::linear_to_srgb_f64(rgb[2]),
        ];
        let target = [230.0 / 255.0, 58.0 / 255.0, 42.0 / 255.0];
        let replacement = [
            support::srgb_to_linear_f64(40.0 / 255.0),
            support::srgb_to_linear_f64(150.0 / 255.0),
            support::srgb_to_linear_f64(235.0 / 255.0),
        ];
        let mut distance_squared = 0.0;
        for index in 0..3 {
            let delta = encoded[index] - target[index];
            distance_squared += delta * delta;
        }
        let distance = (distance_squared.sqrt() / 3.0f64.sqrt()).clamp(0.0, 1.0);
        let weight = if distance <= 0.14 {
            1.0
        } else if distance >= 0.14 + 0.25 {
            0.0
        } else {
            let t = (distance - 0.14) / 0.25;
            1.0 - smoothstep_f64(t)
        };
        if weight <= 0.0 {
            return rgb;
        }
        let mut out = [0.0; 3];
        for index in 0..3 {
            out[index] = (rgb[index] + (replacement[index] - rgb[index]) * weight).clamp(0.0, 1.0);
        }
        out
    })
}

#[test]
fn references_analytiques_f64_et_seuils_colorimetriques() {
    let base_doc = base_doc(ColorProfile::Srgb);
    let base_frame = compose_document(&base_doc);
    let cases: [(&str, ControlConfig, PointReference); 10] = [
        ("exposure", configure_exposure_analytic, reference_exposure),
        ("levels", configure_levels_analytic, reference_levels),
        ("curves", configure_curves_analytic, reference_curves),
        (
            "monochrome",
            configure_monochrome_analytic,
            reference_monochrome,
        ),
        ("channelMixer", configure_mixer_analytic, reference_mixer),
        ("invert", configure_invert_analytic, reference_invert),
        ("hsl", configure_hsl_analytic, reference_hsl),
        ("vibrance", configure_vibrance_analytic, reference_vibrance),
        (
            "colorBalance",
            configure_balance_analytic,
            reference_balance,
        ),
        (
            "colorReplace",
            configure_replace_analytic,
            reference_replace,
        ),
    ];

    for (id, configure, reference) in cases {
        let info = recipe_info(id);
        let mut controls = ControlStore::new();
        configure(&mut controls);
        let op = AdjustmentOp::resolve(&info, "adj:test", &controls);
        assert!(!op.is_neutral(), "{id} : recette analytique non neutre");

        let doc = adjusted_doc(ColorProfile::Srgb, op, 1.0);
        let frame = compose_document(&doc);
        let mut expected = Vec::with_capacity(frame.pixels.len());
        for pixel in base_frame.pixels.chunks_exact(4) {
            let source = Rgba8::new(pixel[0], pixel[1], pixel[2], pixel[3]);
            let output = reference(source);
            expected.extend_from_slice(&[output.r, output.g, output.b, output.a]);
        }
        let metrics = compare_images(&expected, &frame.pixels).expect("métriques analytiques");
        println!(
            "{id}: SSIM={:.6} ΔE00 moyen={:.4} p95={:.4} max={:.4}",
            metrics.ssim, metrics.delta_e_mean, metrics.delta_e_p95, metrics.delta_e_max
        );
        assert!(
            metrics.ssim >= 0.995,
            "{id} : SSIM {:.6} < 0,995",
            metrics.ssim
        );
        assert!(
            metrics.delta_e_mean <= 1.0,
            "{id} : ΔE00 moyen {:.4} > 1,0",
            metrics.delta_e_mean
        );
        assert!(
            metrics.delta_e_max <= 3.0,
            "{id} : ΔE00 max {:.4} > 3,0",
            metrics.delta_e_max
        );
    }
}

// --- 3. effets directionnels ------------------------------------------------

fn linear_pixel(r: u8, g: u8, b: u8) -> pixelity_core::LinRgba {
    Rgba8::rgb(r, g, b).to_linear_premultiplied()
}

fn channel_spread(pixel: pixelity_core::LinRgba) -> f32 {
    let straight = pixel.straight();
    straight[0].max(straight[1]).max(straight[2]) - straight[0].min(straight[1]).min(straight[2])
}

fn pixel_difference(first: pixelity_core::LinRgba, second: pixelity_core::LinRgba) -> f32 {
    (first.r - second.r).abs() + (first.g - second.g).abs() + (first.b - second.b).abs()
}

#[test]
fn effets_directionnels_hsl_vibrance_balance_remplacement_invert() {
    // HSL : la bande Verte désature le vert saturé sans toucher le bleu.
    let hsl_green = support::adjustment_op("hsl", "adj:test", |controls| {
        controls.set_choice("adj:test", "band", "Vert");
        controls.set_number("adj:test", "saturation", -0.6);
    });
    let green = linear_pixel(0, 220, 20);
    let blue = linear_pixel(20, 40, 230);
    let hsl_green_out = hsl_green.apply_pixel(green);
    let hsl_blue_out = hsl_green.apply_pixel(blue);
    assert!(
        channel_spread(hsl_green_out) < channel_spread(green) * 0.8,
        "HSL/Vert devrait désaturer le vert"
    );
    assert!(
        pixel_difference(blue, hsl_blue_out) < 1e-5,
        "HSL/Vert ne doit pas toucher le bleu"
    );

    // Vibrance : renforce une couleur peu saturée ; la protection des peaux
    // atténue l'effet sur un ton de peau.
    let vibrance_op = support::adjustment_op("vibrance", "adj:test", |controls| {
        controls.set_number("adj:test", "vibrance", 0.8);
        controls.set_number("adj:test", "skinProtect", 0.0);
    });
    let muted = linear_pixel(150, 132, 110);
    let vibrance_out = vibrance_op.apply_pixel(muted);
    assert!(
        channel_spread(vibrance_out) > channel_spread(muted) * 1.05,
        "vibrance positive devrait augmenter la saturation"
    );
    let skin = linear_pixel(224, 166, 132);
    let without_protect = vibrance_op.apply_pixel(skin);
    let vibrance_protected = support::adjustment_op("vibrance", "adj:test", |controls| {
        controls.set_number("adj:test", "vibrance", 0.8);
        controls.set_number("adj:test", "skinProtect", 1.0);
    });
    let with_protect = vibrance_protected.apply_pixel(skin);
    assert!(
        pixel_difference(skin, with_protect) < pixel_difference(skin, without_protect),
        "la protection des peaux devrait réduire l'effet"
    );

    // Étalonnage : en Ombres, un pixel sombre reçoit surtout la teinte bleue.
    let balance = support::adjustment_op("colorBalance", "adj:test", |controls| {
        controls.set_choice("adj:test", "range", "Ombres");
        controls.set_number("adj:test", "hue", 210.0);
        controls.set_number("adj:test", "amount", 0.8);
        controls.set_number("adj:test", "preserveLuminosity", 1.0);
    });
    let dark = linear_pixel(40, 40, 44);
    let dark_out = balance.apply_pixel(dark);
    assert!(
        dark_out.b > dark_out.r,
        "les ombres teintées à 210° doivent pencher vers le bleu"
    );
    let bright = linear_pixel(230, 230, 230);
    let bright_out = balance.apply_pixel(bright);
    assert!(
        pixel_difference(bright, bright_out) < pixel_difference(dark, dark_out),
        "la plage Ombres doit peser davantage sur un pixel sombre"
    );

    // Remplacement de couleur : la cible est remplacée, une couleur voisine
    // hors tolérance reste inchangée.
    let replace = support::adjustment_op("colorReplace", "adj:test", |controls| {
        controls.set_number("adj:test", "target", argb(230, 58, 42));
        controls.set_number("adj:test", "replacement", argb(40, 170, 235));
        controls.set_number("adj:test", "tolerance", 0.10);
        controls.set_number("adj:test", "softness", 0.20);
    });
    let target = linear_pixel(230, 58, 42);
    let replaced = replace.apply_pixel(target);
    assert!(
        replaced.b > target.b * 5.0 && replaced.r < target.r * 0.5,
        "la cible rouge doit devenir bleue"
    );
    let unrelated = linear_pixel(60, 190, 90);
    let unrelated_out = replace.apply_pixel(unrelated);
    assert!(
        pixel_difference(unrelated, unrelated_out) < 1e-5,
        "une couleur hors tolérance ne doit pas changer"
    );

    // Inversion partielle par canal : seul le canal Rouge est inversé.
    let partial = support::adjustment_op("invert", "adj:test", |controls| {
        controls.set_choice("adj:test", "channel", "Rouge");
        controls.set_number("adj:test", "opacity", 0.5);
    });
    let source = linear_pixel(50, 130, 210);
    let partial_out = partial.apply_pixel(source);
    let source_srgb = [
        support::linear_to_srgb_f64(support::srgb_to_linear_f64(50.0 / 255.0)),
        130.0 / 255.0,
        210.0 / 255.0,
    ];
    let expected_red = support::srgb_to_linear_f64(
        source_srgb[0] + ((1.0 - source_srgb[0]) - source_srgb[0]) * 0.5,
    );
    assert!(
        (partial_out.r - expected_red as f32).abs() < 2e-3,
        "inversion rouge partielle : attendu {expected_red}, obtenu {}",
        partial_out.r
    );
    assert!(
        (partial_out.g - source.g).abs() < 1e-5 && (partial_out.b - source.b).abs() < 1e-5,
        "les canaux non sélectionnés doivent rester identiques"
    );
}

// --- 4. cohérence multi-tuiles ---------------------------------------------

fn multi_tile_pixel(x: u32, y: u32) -> Rgba8 {
    let horizontal = Rgba8::lerp(
        Rgba8::rgb(24, 42, 86),
        Rgba8::rgb(240, 188, 96),
        x as f32 / 299.0,
    );
    let vertical = Rgba8::lerp(
        horizontal,
        Rgba8::rgb(74, 176, 132),
        (y as f32 / 299.0) * 0.45,
    );
    if ((x / 16) + (y / 16)) % 2 == 0 {
        vertical
    } else {
        Rgba8::lerp(vertical, Rgba8::rgb(26, 30, 38), 0.18)
    }
}

fn multi_tile_doc(op: Option<AdjustmentOp>) -> DocModel {
    let (width, height) = (300u32, 300u32);
    let mut content = ContentMap::new();
    content.set_raster("mire", support::grid(width, height, multi_tile_pixel));
    let layers = if op.is_some() {
        vec![support::adjustment_layer("adj"), support::raster("mire")]
    } else {
        vec![support::raster("mire")]
    };
    let adjustments: Vec<(String, AdjustmentOp)> = op
        .map(|op| vec![("adj".to_string(), op)])
        .unwrap_or_default();
    support::adjustment_document(
        width,
        height,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        2,
    )
}

#[test]
fn operations_ponctuelles_sans_couture_multituile() {
    let (width, height) = (300u32, 300u32);
    let exposure = support::adjustment_op("exposure", "adj:test", |controls| {
        controls.set_number("adj:test", "exposure", 0.8);
        controls.set_number("adj:test", "preserveLuminance", 0.0);
    });
    let curves = support::adjustment_op("curves", "adj:test", |controls| {
        controls.set_number("adj:test", "strength", 0.75);
        controls.set_choice("adj:test", "interpolation", "Linéaire");
    });
    for (name, op) in [("exposure", exposure), ("curves", curves)] {
        let base_doc = multi_tile_doc(None);
        let base_frame = compose_document(&base_doc);
        let doc = multi_tile_doc(Some(op.clone()));
        let frame = compose_document(&doc);

        // Recomposition manuelle tuile par tuile : identique au séquentiel.
        let mut tiles_pixels = vec![0u8; (width * height * 4) as usize];
        for row in 0..2u32 {
            for column in 0..2u32 {
                let tile = compose_tile(&doc, TileId::new(column, row)).expect("tuile couverte");
                let x0 = column * 256;
                let y0 = row * 256;
                let usable_width = (width - x0).min(256);
                let usable_height = (height - y0).min(256);
                for local_y in 0..usable_height {
                    let destination = ((y0 + local_y) as usize * width as usize + x0 as usize) * 4;
                    let source = local_y as usize * 256 * 4;
                    let length = usable_width as usize * 4;
                    tiles_pixels[destination..destination + length]
                        .copy_from_slice(&tile.as_bytes()[source..source + length]);
                }
            }
        }
        assert_eq!(
            tiles_pixels, frame.pixels,
            "{name} : compose_tile et compose_document diffèrent"
        );

        let mut renderer = CpuRenderer::new();
        let request = RenderRequest {
            viewport: Viewport::fit(width, height, width, height),
            dirty: Vec::new(),
        };
        let rendered = renderer
            .render_viewport(&doc, &request)
            .expect("rendu viewport 1:1");
        assert_eq!(
            rendered.pixels, frame.pixels,
            "{name} : le renderer parallèle diffère du compositeur séquentiel"
        );

        // Autour des frontières x = 256 et y = 256, la sortie est exactement
        // l'opérateur ponctuel appliqué au pixel de base : aucune dépendance
        // au voisin ni couture.
        for (x, y) in [
            (254, 254),
            (255, 255),
            (256, 254),
            (254, 256),
            (256, 256),
            (257, 257),
            (299, 299),
        ] {
            let base_pixel = frame_pixel(&base_frame, x, y);
            let expected = Rgba8::from_linear_premultiplied(
                op.apply_pixel(base_pixel.to_linear_premultiplied()),
            );
            assert_eq!(
                frame_pixel(&frame, x, y),
                expected,
                "{name} : couture ou dépendance au voisin en ({x}, {y})"
            );
            assert_ne!(
                frame_pixel(&frame, x, y),
                base_pixel,
                "{name} : le réglage doit modifier ({x}, {y})"
            );
        }
    }
}

#[test]
fn operations_spatiales_sans_couture_multituile() {
    let (width, height) = (300u32, 300u32);
    let ops: Vec<(&str, AdjustmentOp)> = vec![
        (
            "clarity",
            support::adjustment_op("clarity", "adj:test", |controls| {
                controls.set_number("adj:test", "clarity", 0.80);
                controls.set_number("adj:test", "texture", 0.50);
                controls.set_choice("adj:test", "range", "Tout");
            }),
        ),
        (
            "sharpen",
            support::adjustment_op("sharpen", "adj:test", |controls| {
                controls.set_number("adj:test", "amount", 0.80);
                controls.set_number("adj:test", "radius", 1.4);
                controls.set_number("adj:test", "threshold", 0.0);
                controls.set_number("adj:test", "halo", 1.0);
            }),
        ),
        (
            "denoise-rapide",
            support::adjustment_op("denoise", "adj:test", |controls| {
                controls.set_number("adj:test", "luminance", 0.50);
                controls.set_number("adj:test", "chroma", 0.40);
                controls.set_number("adj:test", "detail", 0.50);
                controls.set_choice("adj:test", "engine", "Rapide");
            }),
        ),
        (
            "denoise-qualite",
            support::adjustment_op("denoise", "adj:test", |controls| {
                controls.set_number("adj:test", "luminance", 0.50);
                controls.set_number("adj:test", "chroma", 0.40);
                controls.set_number("adj:test", "detail", 0.50);
                controls.set_choice("adj:test", "engine", "Qualité");
            }),
        ),
        (
            "denoise-ia-locale",
            support::adjustment_op("denoise", "adj:test", |controls| {
                controls.set_number("adj:test", "luminance", 0.40);
                controls.set_number("adj:test", "chroma", 0.30);
                controls.set_choice("adj:test", "engine", "IA locale");
            }),
        ),
        (
            "deband",
            support::adjustment_op("deband", "adj:test", |controls| {
                controls.set_number("adj:test", "strength", 0.80);
                controls.set_number("adj:test", "preserveDetail", 0.30);
            }),
        ),
        (
            "superResolution",
            support::adjustment_op("superResolution", "adj:test", |controls| {
                controls.set_choice("adj:test", "engine", "Local (recommandé)");
                controls.set_number("adj:test", "denoise", 1.0);
            }),
        ),
    ];
    let base_doc = multi_tile_doc(None);
    let base_frame = compose_document(&base_doc);
    // Tampon linéaire plein buffer construit exactement comme le compositeur
    // lit la mire (sans passer par la frame 8 bits intermédiaire) : la
    // référence plein buffer est donc bit à bit comparable aux tuiles.
    let base_linear: Vec<pixelity_core::LinRgba> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| multi_tile_pixel(x, y).to_linear_premultiplied())
        .collect();
    let mut full_linear = base_linear.clone();

    for (name, op) in ops {
        assert!(op.tile_halo() > 0, "{name} : halo spatial attendu");
        let doc = multi_tile_doc(Some(op.clone()));
        let frame = compose_document(&doc);
        assert_ne!(
            frame.pixels, base_frame.pixels,
            "{name} : le réglage spatial doit modifier la mire"
        );

        // Recomposition explicite tuile par tuile : identique au séquentiel.
        let mut tiles_pixels = vec![0u8; (width * height * 4) as usize];
        for row in 0..2u32 {
            for column in 0..2u32 {
                let tile = compose_tile(&doc, TileId::new(column, row)).expect("tuile couverte");
                let x0 = column * 256;
                let y0 = row * 256;
                let usable_width = (width - x0).min(256);
                let usable_height = (height - y0).min(256);
                for local_y in 0..usable_height {
                    let destination = ((y0 + local_y) as usize * width as usize + x0 as usize) * 4;
                    let source = local_y as usize * 256 * 4;
                    let length = usable_width as usize * 4;
                    tiles_pixels[destination..destination + length]
                        .copy_from_slice(&tile.as_bytes()[source..source + length]);
                }
            }
        }
        assert_eq!(
            tiles_pixels, frame.pixels,
            "{name} : compose_tile et compose_document diffèrent"
        );

        // Le renderer parallèle doit produire exactement le même buffer.
        let mut renderer = CpuRenderer::new();
        let request = RenderRequest {
            viewport: Viewport::fit(width, height, width, height),
            dirty: Vec::new(),
        };
        let rendered = renderer
            .render_viewport(&doc, &request)
            .expect("rendu viewport 1:1");
        assert_eq!(
            rendered.pixels, frame.pixels,
            "{name} : le renderer parallèle diffère du compositeur séquentiel"
        );

        // Référence « image entière » : opérateur appliqué d'un seul bloc au
        // tampon linéaire 300 × 300 issu de la mire de base.
        full_linear.clone_from(&base_linear);
        op.apply_buffer(&mut full_linear, width, height);
        let full_pixels = encode_linear(&full_linear);
        assert_eq!(
            frame.pixels, full_pixels,
            "{name} : le rendu tuilé doit être identique au plein buffer"
        );

        // Aux frontières de tuiles x = 256 et y = 256, le halo supprime la
        // couture : les pixels coïncident exactement avec le plein buffer.
        let pixel_at = |x: u32, y: u32| -> Rgba8 {
            let offset = ((y * width + x) * 4) as usize;
            Rgba8::new(
                full_pixels[offset],
                full_pixels[offset + 1],
                full_pixels[offset + 2],
                full_pixels[offset + 3],
            )
        };
        for (x, y) in [
            (254, 254),
            (255, 255),
            (256, 254),
            (254, 256),
            (256, 256),
            (257, 257),
            (299, 299),
        ] {
            assert_eq!(
                frame_pixel(&frame, x, y),
                pixel_at(x, y),
                "{name} : couture en ({x}, {y})"
            );
        }
    }
}

// --- 5. profils Display P3 et Adobe RGB ------------------------------------

#[test]
fn profils_display_p3_et_adobe_rgb_sur_le_corpus() {
    let srgb_doc = base_doc(ColorProfile::Srgb);
    assert_eq!(srgb_doc.profile, ColorProfile::Srgb);
    let srgb_frame = compose_document(&srgb_doc);
    for profile in [ColorProfile::DisplayP3, ColorProfile::AdobeRgb] {
        let doc = base_doc(profile);
        assert_eq!(
            doc.profile, profile,
            "le profil du document doit être conservé"
        );
        let frame = compose_document(&doc);
        assert_ne!(
            frame.pixels, srgb_frame.pixels,
            "{profile:?} : compose_document doit tenir compte de doc.profile"
        );

        let mut expected = Vec::with_capacity(frame.pixels.len());
        let mut colored = 0usize;
        let mut colored_differing = 0usize;
        let mut gray_pixels = 0usize;
        for y in 0..CORPUS_SIZE {
            for x in 0..CORPUS_SIZE {
                let raw = corpus_pixel(x, y);
                let analytic = support::analytic_profile_to_srgb(profile, raw);
                expected.extend_from_slice(&[analytic.r, analytic.g, analytic.b, analytic.a]);

                let actual = frame_pixel(&frame, x, y);
                if raw.a > 0 && raw.r == raw.g && raw.g == raw.b {
                    gray_pixels += 1;
                    let spread = actual
                        .r
                        .max(actual.g)
                        .max(actual.b)
                        .abs_diff(actual.r.min(actual.g).min(actual.b));
                    assert!(
                        spread <= 1,
                        "{profile:?} : le gris ({}, {}, {}) doit rester neutre, obtenu {actual:?}",
                        raw.r,
                        raw.g,
                        raw.b
                    );
                }
                let raw_spread = raw
                    .r
                    .max(raw.g)
                    .max(raw.b)
                    .abs_diff(raw.r.min(raw.g).min(raw.b));
                if raw.a > 0 && raw_spread > 12 {
                    colored += 1;
                    let srgb_pixel = frame_pixel(&srgb_frame, x, y);
                    let delta = actual
                        .r
                        .abs_diff(srgb_pixel.r)
                        .max(actual.g.abs_diff(srgb_pixel.g))
                        .max(actual.b.abs_diff(srgb_pixel.b));
                    if delta > 4 {
                        colored_differing += 1;
                    }
                }
            }
        }
        assert!(gray_pixels > 100, "{profile:?} : peu de pixels gris testés");
        assert!(colored > 1_000, "{profile:?} : peu de pixels colorés");
        assert!(
            colored_differing > colored / 2,
            "{profile:?} : seulement {colored_differing}/{colored} pixels colorés diffèrent de l'interprétation sRGB"
        );
        let metrics = compare_images(&expected, &frame.pixels).expect("métriques profil");
        println!(
            "{profile:?}: SSIM={:.6} ΔE00 moyen={:.4} p95={:.4} max={:.4}",
            metrics.ssim, metrics.delta_e_mean, metrics.delta_e_p95, metrics.delta_e_max
        );
        assert!(
            metrics.ssim >= 0.995,
            "{profile:?} : SSIM {:.6} < 0,995",
            metrics.ssim
        );
        assert!(
            metrics.delta_e_mean <= 1.0,
            "{profile:?} : ΔE00 moyen {:.4} > 1,0",
            metrics.delta_e_mean
        );
        assert!(
            metrics.delta_e_max <= 3.0,
            "{profile:?} : ΔE00 max {:.4} > 3,0",
            metrics.delta_e_max
        );
    }
}

// --- 6. scénario canonique masqué et neutralité exacte ---------------------

#[test]
fn scenario_canonique_courbe_en_s_sur_calque_masque() {
    let (width, height) = (128u32, 128u32);
    let mask_grid = support::grid(width, height, |x, y| {
        let value = if (32..96).contains(&x) && (24..104).contains(&y) {
            255
        } else {
            0
        };
        Rgba8::rgb(value, value, value)
    });
    let raster_pixels = support::grid(width, height, |x, y| {
        // Dégradé et teintes variées : aucun pixel n'est un point fixe de la
        // courbe en S (ni noir, ni blanc, ni gris 50 %).
        let r = (24 + (x * 3) / 2).min(235) as u8;
        let g = (36 + (y * 3) / 2).min(225) as u8;
        let b = (48 + ((x + y) * 2) / 3).min(215) as u8;
        Rgba8::rgb(r, g, b)
    });
    let mut content = ContentMap::new();
    content.set_raster("photo", Arc::clone(&raster_pixels));
    content.set_mask("adj", Arc::clone(&mask_grid));
    let base_layers = [support::raster("photo")];
    let base = support::adjustment_document(
        width,
        height,
        ColorProfile::Srgb,
        &base_layers,
        &content,
        &[],
        3,
    );
    let op = support::adjustment_op("curves", "adj:test", |controls| {
        controls.set_number("adj:test", "strength", 0.85);
    });
    let layers = [support::adjustment_layer("adj"), support::raster("photo")];
    let adjustments = vec![("adj".to_string(), op)];
    let adjusted = support::adjustment_document(
        width,
        height,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        3,
    );
    let base_frame = compose_document(&base);
    let frame = compose_document(&adjusted);
    let mut changed_inside = 0usize;
    let mut covered = 0usize;
    for y in 0..height {
        for x in 0..width {
            let mask_value = mask_grid.get(x as i32, y as i32).r;
            let before = frame_pixel(&base_frame, x, y);
            let after = frame_pixel(&frame, x, y);
            if mask_value == 0 {
                assert_eq!(
                    before, after,
                    "pixel hors masque ({x}, {y}) modifié par la courbe en S"
                );
            } else {
                covered += 1;
                if before != after {
                    changed_inside += 1;
                }
            }
        }
    }
    assert!(covered > 0, "le masque doit couvrir des pixels");
    assert_eq!(
        changed_inside, covered,
        "tous les pixels couverts par le masque devraient changer"
    );
}

#[test]
fn valeurs_par_defaut_neutres_ne_modifient_aucun_pixel() {
    let base_frame = compose_document(&base_doc(ColorProfile::Srgb));
    let info_controls = ControlStore::new();
    for id in NEUTRAL_DEFAULT_IDS {
        let info = recipe_info(id);
        let op = AdjustmentOp::resolve(&info, "adj:test", &info_controls);
        assert!(op.is_neutral(), "{id} : défaut neutre attendu");
        let doc = adjusted_doc(ColorProfile::Srgb, op.clone(), 1.0);
        let frame = compose_document(&doc);
        assert_eq!(
            frame.pixels, base_frame.pixels,
            "{id} : un réglage neutre par défaut ne doit modifier aucun pixel"
        );
        let mut buffer = frame_to_linear(&base_frame);
        let before = buffer.clone();
        op.apply_buffer(&mut buffer, CORPUS_SIZE, CORPUS_SIZE);
        assert_eq!(buffer, before, "{id} : tampon modifié par le défaut neutre");
    }

    // Neutralisations explicites des réglages non neutres par défaut
    // (`monochrome` ne possède pas de configuration neutre : il convertit
    // toujours en niveaux de gris).
    let neutral_explicit: [(&str, ControlConfig); 4] = [
        ("invert", |controls| {
            controls.set_number("adj:test", "opacity", 0.0);
        }),
        ("sharpen", |controls| {
            controls.set_number("adj:test", "amount", 0.0);
        }),
        ("denoise", |controls| {
            controls.set_number("adj:test", "luminance", 0.0);
            controls.set_number("adj:test", "chroma", 0.0);
        }),
        ("deband", |controls| {
            controls.set_number("adj:test", "strength", 0.0);
        }),
    ];
    for (id, configure) in neutral_explicit {
        let info = recipe_info(id);
        let mut controls = ControlStore::new();
        configure(&mut controls);
        let op = AdjustmentOp::resolve(&info, "adj:test", &controls);
        assert!(op.is_neutral(), "{id} : neutralisation explicite attendue");
        let doc = adjusted_doc(ColorProfile::Srgb, op, 1.0);
        assert_eq!(
            compose_document(&doc).pixels,
            base_frame.pixels,
            "{id} : le réglage neutralisé ne doit modifier aucun pixel"
        );
    }
}
