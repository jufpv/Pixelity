//! Conformité M8 des réglages RTC-08 (`denoise`), RTC-09 (`deband`) et AIM-01
//! (`superResolution`).

use pixelity_core::adjustments::{descriptor, AdjustmentOp};
use pixelity_core::auto_retouch::{SuperResolutionEngine, SuperResolutionError};
use pixelity_core::color::{linear_to_srgb, srgb_to_linear};
use pixelity_core::{AdjustmentInfo, ControlStore, LinRgba, Rgba8, TileGrid};

fn info(id: &str) -> AdjustmentInfo {
    let descriptor = descriptor(id).expect("descripteur");
    AdjustmentInfo::new(id, descriptor.name, descriptor.category, descriptor.summary)
}

fn resolve_with(id: &str, configure: impl FnOnce(&mut ControlStore)) -> AdjustmentOp {
    let mut store = ControlStore::new();
    configure(&mut store);
    AdjustmentOp::resolve(&info(id), "adj:test", &store)
}

fn assert_bounded(buffer: &[LinRgba], context: &str) {
    for (index, pixel) in buffer.iter().enumerate() {
        assert!(
            pixel.r.is_finite()
                && pixel.g.is_finite()
                && pixel.b.is_finite()
                && pixel.a.is_finite(),
            "{context} : pixel {index} non fini {pixel:?}"
        );
        if pixel.a > 0.0 {
            assert!(
                pixel.r >= 0.0
                    && pixel.r <= pixel.a + 1e-5
                    && pixel.g >= 0.0
                    && pixel.g <= pixel.a + 1e-5
                    && pixel.b >= 0.0
                    && pixel.b <= pixel.a + 1e-5,
                "{context} : canaux prémultipliés hors borne au pixel {index} : {pixel:?}"
            );
        }
    }
}

/// Générateur déterministe simple pour les mires bruitées.
fn noise(index: usize, salt: u32) -> f32 {
    let mut value = (index as u32)
        .wrapping_mul(747_796_405)
        .wrapping_add(salt.wrapping_mul(2_891_336_453))
        .wrapping_add(1);
    value ^= value >> 16;
    value = value.wrapping_mul(2_246_822_519);
    value ^= value >> 13;
    let unit = (value & 0x00FF_FFFF) as f32 / 16_777_215.0;
    unit * 2.0 - 1.0
}

fn luma_of(pixel: LinRgba) -> f32 {
    let rgb = pixel.straight();
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn luma_stats(buffer: &[LinRgba]) -> (f32, f32) {
    let count = buffer.len() as f32;
    let values: Vec<f32> = buffer.iter().map(|pixel| luma_of(*pixel)).collect();
    let mean = values.iter().sum::<f32>() / count;
    let variance = values
        .iter()
        .map(|value| (value - mean) * (value - mean))
        .sum::<f32>()
        / count;
    (mean, variance.sqrt())
}

fn encoded_channel(pixel: LinRgba, channel: usize) -> f32 {
    linear_to_srgb(pixel.straight()[channel])
}

#[test]
fn denoise_neutre_si_luminance_et_chroma_nuls() {
    let op = resolve_with("denoise", |controls| {
        controls.set_number("adj:test", "luminance", 0.0);
        controls.set_number("adj:test", "chroma", 0.0);
        controls.set_number("adj:test", "detail", 0.0);
        controls.set_choice("adj:test", "engine", "Qualité");
    });
    assert!(op.is_neutral());
    assert_eq!(op.tile_halo(), 0);
    let mut buffer = vec![
        LinRgba::TRANSPARENT,
        LinRgba::from_straight(0.2, 0.4, 0.6, 1.0),
        LinRgba::from_straight(0.8, 0.3, 0.1, 0.35),
        LinRgba {
            r: 0.25,
            g: 0.1,
            b: 0.05,
            a: 0.0,
        },
    ];
    let before = buffer.clone();
    op.apply_buffer(&mut buffer, 4, 1);
    assert_eq!(buffer, before);

    // Un moteur inconnu retombe sur `Rapide` (défaut).
    let default_op = resolve_with("denoise", |_| {});
    let unknown_engine = resolve_with("denoise", |controls| {
        controls.set_choice("adj:test", "engine", "Moteur inexistant");
    });
    assert_eq!(default_op, unknown_engine);
    assert_eq!(default_op.tile_halo(), 1);
    for engine in ["Qualité", "IA locale"] {
        let op = resolve_with("denoise", |controls| {
            controls.set_choice("adj:test", "engine", engine);
        });
        assert_eq!(op.tile_halo(), 2, "{engine}");
    }
}

#[test]
fn denoise_bilateral_reduit_le_bruit_et_suit_les_controles() {
    let width = 32usize;
    let height = 32usize;
    let mut noisy_luma = Vec::with_capacity(width * height);
    let mut noisy_chroma = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            let base = 0.35f32;
            let noise_y = noise(index, 1) * 0.05;
            let value = (base + noise_y).clamp(0.0, 1.0);
            noisy_luma.push(LinRgba::from_straight(value, value, value, 1.0));

            let noise_r = noise(index, 2) * 0.05;
            let noise_g = noise(index, 3) * 0.05;
            let noise_b = noise(index, 4) * 0.05;
            let r = (0.40 + noise_r).clamp(0.0, 1.0);
            let g = (0.40 + noise_g).clamp(0.0, 1.0);
            let b = (0.40 + noise_b).clamp(0.0, 1.0);
            noisy_chroma.push(LinRgba::from_straight(r, g, b, 1.0));
        }
    }
    let (_, base_std) = luma_stats(&noisy_luma);
    let mut previous = base_std;
    for strength in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
        let op = resolve_with("denoise", |controls| {
            controls.set_number("adj:test", "luminance", strength as f64);
            controls.set_number("adj:test", "chroma", 0.0);
            controls.set_number("adj:test", "detail", 0.5);
        });
        let mut buffer = noisy_luma.clone();
        op.apply_buffer(&mut buffer, width as u32, height as u32);
        let (mean, std) = luma_stats(&buffer);
        assert!(
            std <= previous + 1e-4,
            "luminance {strength} : écart-type {std} > précédent {previous}"
        );
        if strength > 0.0 {
            assert!(
                std < base_std - 1e-4,
                "luminance {strength} : le bruit doit diminuer ({std} vs {base_std})"
            );
            assert!(
                (mean - 0.35).abs() < 0.02,
                "luminance {strength} : moyenne de luminance décalée ({mean})"
            );
        }
        previous = std;
    }

    let chroma_variance = |buffer: &[LinRgba]| -> f32 {
        let mut sum = 0.0f32;
        for pixel in buffer {
            let [r, g, b] = pixel.straight();
            let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let cb = (b - y) / 1.8556;
            let cr = (r - y) / 1.5748;
            sum += cb * cb + cr * cr;
        }
        sum / buffer.len() as f32
    };
    let base_chroma = chroma_variance(&noisy_chroma);
    let mut previous_chroma = base_chroma;
    for strength in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
        let op = resolve_with("denoise", |controls| {
            controls.set_number("adj:test", "luminance", 0.0);
            controls.set_number("adj:test", "chroma", strength as f64);
            controls.set_number("adj:test", "detail", 0.5);
        });
        let mut buffer = noisy_chroma.clone();
        op.apply_buffer(&mut buffer, width as u32, height as u32);
        let chroma = chroma_variance(&buffer);
        assert!(
            chroma <= previous_chroma + 1e-5,
            "chroma {strength} : variance {chroma} > précédente {previous_chroma}"
        );
        if strength > 0.0 {
            assert!(
                chroma < base_chroma - 1e-5,
                "chroma {strength} : le bruit de couleur doit diminuer"
            );
        }
        previous_chroma = chroma;
    }
}

#[test]
fn denoise_detail_preserve_les_contours() {
    let width = 24usize;
    let height = 9usize;
    let mut step = Vec::with_capacity(width * height);
    for _y in 0..height {
        for x in 0..width {
            let value = if x < width / 2 { 0.30f32 } else { 0.35f32 };
            step.push(LinRgba::from_straight(value, value, value, 1.0));
        }
    }
    let contrast_at_edge = |detail: f64| -> f32 {
        let op = resolve_with("denoise", |controls| {
            controls.set_number("adj:test", "luminance", 1.0);
            controls.set_number("adj:test", "chroma", 0.0);
            controls.set_number("adj:test", "detail", detail);
            controls.set_choice("adj:test", "engine", "Rapide");
        });
        let mut buffer = step.clone();
        op.apply_buffer(&mut buffer, width as u32, height as u32);
        let left = luma_of(buffer[(height / 2) * width + width / 2 - 1]);
        let right = luma_of(buffer[(height / 2) * width + width / 2]);
        right - left
    };
    let smooth = contrast_at_edge(0.0);
    let preserved = contrast_at_edge(1.0);
    assert!(
        preserved > smooth + 1e-3,
        "detail = 1 doit mieux préserver le contour : {preserved} vs {smooth}"
    );
    assert!(
        (preserved - 0.05).abs() < 0.01,
        "contraste préservé attendu proche de 0,05 : {preserved}"
    );
}

#[test]
fn denoise_moteurs_rapide_qualite_ia_locale() {
    let width = 28usize;
    let height = 24usize;
    let mut noisy = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            let base = 0.4f32;
            let value = (base + noise(index, 7) * 0.06).clamp(0.0, 1.0);
            noisy.push(LinRgba::from_straight(value, value, value, 1.0));
        }
    }
    let run = |engine: &str| -> Vec<LinRgba> {
        let op = resolve_with("denoise", |controls| {
            controls.set_number("adj:test", "luminance", 0.9);
            controls.set_number("adj:test", "chroma", 0.6);
            controls.set_number("adj:test", "detail", 0.4);
            controls.set_choice("adj:test", "engine", engine);
        });
        let mut buffer = noisy.clone();
        op.apply_buffer(&mut buffer, width as u32, height as u32);
        buffer
    };
    let rapid = run("Rapide");
    let quality = run("Qualité");
    let ia = run("IA locale");
    let unknown = run("Inconnu");
    assert_eq!(ia, quality, "IA locale doit être exactement Qualité en M8");
    assert_eq!(unknown, rapid, "un moteur inconnu retombe sur Rapide");
    let (_, rapid_std) = luma_stats(&rapid);
    let (_, quality_std) = luma_stats(&quality);
    assert!(
        quality_std <= rapid_std + 1e-4,
        "Qualité doit réduire au moins autant le bruit que Rapide : {quality_std} vs {rapid_std}"
    );
    let _ = SuperResolutionEngine::Local;
}

#[test]
fn denoise_alpha_determinisme_et_cas_limites() {
    let width = 7u32;
    let height = 5u32;
    let mut buffer = Vec::new();
    for y in 0..height {
        for x in 0..width {
            if x == 0 && y == 0 {
                buffer.push(LinRgba {
                    r: 0.9,
                    g: 0.1,
                    b: 0.3,
                    a: 0.0,
                });
            } else if (x + y) % 3 == 0 {
                buffer.push(LinRgba::from_straight(0.5, 0.3, 0.7, 0.4));
            } else {
                buffer.push(LinRgba::from_straight(0.5, 0.3, 0.7, 1.0));
            }
        }
    }
    let op = resolve_with("denoise", |controls| {
        controls.set_number("adj:test", "luminance", 1.0);
        controls.set_number("adj:test", "chroma", 0.8);
        controls.set_number("adj:test", "detail", 0.2);
        controls.set_choice("adj:test", "engine", "Qualité");
    });
    let mut a = buffer.clone();
    let mut b = buffer.clone();
    op.apply_buffer(&mut a, width, height);
    op.apply_buffer(&mut b, width, height);
    assert_eq!(a, b, "denoise doit être déterministe");
    assert_bounded(&a, "denoise");
    for (before, after) in buffer.iter().zip(a.iter()) {
        assert_eq!(before.a, after.a, "alpha modifié par denoise");
        if before.a <= 0.0 {
            assert_eq!(before, after, "pixel transparent modifié par denoise");
        }
    }

    for (w, h, data) in [
        (1u32, 1u32, vec![LinRgba::from_straight(0.3, 0.4, 0.5, 0.8)]),
        (
            1,
            6,
            (0..6)
                .map(|index| LinRgba::from_straight(0.2 + 0.1 * index as f32, 0.4, 0.6, 1.0))
                .collect(),
        ),
        (
            6,
            1,
            (0..6)
                .map(|index| LinRgba::from_straight(0.2 + 0.1 * index as f32, 0.4, 0.6, 1.0))
                .collect(),
        ),
    ] {
        let mut data = data;
        op.apply_buffer(&mut data, w, h);
        assert_bounded(&data, "denoise cas limite");
        assert_eq!(data.len(), (w * h) as usize);
    }
    let mut mismatch = vec![LinRgba::from_straight(0.2, 0.4, 0.6, 1.0); 3];
    let before = mismatch.clone();
    op.apply_buffer(&mut mismatch, 10, 10);
    assert_eq!(mismatch, before);
}

#[test]
fn deband_neutre_quantifie_alpha_et_deterministe() {
    let neutral = resolve_with("deband", |controls| {
        controls.set_number("adj:test", "strength", 0.0);
        controls.set_number("adj:test", "preserveDetail", 0.0);
    });
    assert!(neutral.is_neutral());
    assert_eq!(neutral.tile_halo(), 0);
    let mut buffer = vec![
        LinRgba::TRANSPARENT,
        LinRgba::from_straight(0.2, 0.4, 0.6, 1.0),
        LinRgba::from_straight(0.8, 0.3, 0.1, 0.35),
        LinRgba {
            r: 0.5,
            g: 0.2,
            b: 0.1,
            a: 0.0,
        },
    ];
    let before = buffer.clone();
    neutral.apply_buffer(&mut buffer, 4, 1);
    assert_eq!(buffer, before, "strength = 0 doit être l'identité exacte");

    let op = resolve_with("deband", |controls| {
        controls.set_number("adj:test", "strength", 0.8);
        controls.set_number("adj:test", "preserveDetail", 0.3);
    });
    assert!(!op.is_neutral());
    assert_eq!(op.tile_halo(), 1);
    let mut a = before.clone();
    let mut b = before.clone();
    op.apply_buffer(&mut a, 4, 1);
    op.apply_buffer(&mut b, 4, 1);
    assert_eq!(a, b, "deband doit être déterministe");
    assert_bounded(&a, "deband");
    for (before, after) in before.iter().zip(a.iter()) {
        assert_eq!(before.a, after.a, "alpha modifié par deband");
        if before.a <= 0.0 {
            assert_eq!(before, after, "pixel transparent modifié par deband");
            continue;
        }
        for channel in 0..3 {
            let quantized = encoded_channel(*after, channel) * 255.0;
            assert!(
                (quantized - quantized.round()).abs() < 2e-3,
                "deband doit quantifier en 8 bits sRGB : canal {channel} = {quantized}"
            );
        }
    }
}

#[test]
fn deband_tpd_lisse_les_bandes_et_preserve_les_contours() {
    // Aplat exactement quantifié à un niveau 8 bits : le tramage doit
    // produire de légères variations reproductibles.
    let level = 100u8;
    let encoded = level as f32 / 255.0;
    let linear = srgb_to_linear(encoded);
    let width = 48usize;
    let height = 48usize;
    let flat = vec![LinRgba::from_straight(linear, linear, linear, 1.0); width * height];
    let op = resolve_with("deband", |controls| {
        controls.set_number("adj:test", "strength", 1.0);
        controls.set_number("adj:test", "preserveDetail", 0.0);
    });
    let mut dithered = flat.clone();
    op.apply_buffer(&mut dithered, width as u32, height as u32);
    let mut changed = 0usize;
    for pixel in &dithered {
        for channel in 0..3 {
            let value = (encoded_channel(*pixel, channel) * 255.0).round() as i32;
            let delta = (value - level as i32).abs();
            assert!(
                delta <= 2,
                "tramage borné à ~1,5/255 attendu, delta {delta}"
            );
            if delta > 0 {
                changed += 1;
            }
        }
    }
    assert!(changed > 0, "le tramage TPDF doit modifier l'aplat");
    // Les canaux ont des hachages indépendants.
    let any_channel_difference = dithered.iter().any(|pixel| {
        let values = [
            linear_to_srgb(pixel.straight()[0]),
            linear_to_srgb(pixel.straight()[1]),
            linear_to_srgb(pixel.straight()[2]),
        ];
        (values[0] - values[1]).abs() > 1e-6 || (values[1] - values[2]).abs() > 1e-6
    });
    assert!(
        any_channel_difference,
        "le tramage doit être indépendant par canal R/V/B"
    );

    // Marche douce de 13 niveaux : preserveDetail = 1 neutralise `w_g` au
    // contour, preserveDetail = 0 agit davantage.
    let step_width = 32usize;
    let step_height = 7usize;
    let left = srgb_to_linear(102.0 / 255.0);
    let right = srgb_to_linear(115.0 / 255.0);
    let mut step = Vec::with_capacity(step_width * step_height);
    for _y in 0..step_height {
        for x in 0..step_width {
            let value = if x < step_width / 2 { left } else { right };
            step.push(LinRgba::from_straight(value, value, value, 1.0));
        }
    }
    let edge_delta = |preserve: f64| -> f32 {
        let op = resolve_with("deband", |controls| {
            controls.set_number("adj:test", "strength", 1.0);
            controls.set_number("adj:test", "preserveDetail", preserve);
        });
        let mut buffer = step.clone();
        op.apply_buffer(&mut buffer, step_width as u32, step_height as u32);
        let mut max_delta = 0.0f32;
        for y in 0..step_height {
            for x in [step_width / 2 - 1, step_width / 2] {
                let before = step[y * step_width + x];
                let after = buffer[y * step_width + x];
                for channel in 0..3 {
                    max_delta = max_delta.max(
                        (encoded_channel(before, channel) - encoded_channel(after, channel)).abs(),
                    );
                }
            }
        }
        max_delta
    };
    let preserved = edge_delta(1.0);
    let smoothed = edge_delta(0.0);
    assert!(
        preserved < 1.0 / 255.0,
        "preserveDetail = 1 doit laisser le contour intact : {preserved}"
    );
    assert!(
        smoothed > preserved,
        "preserveDetail = 0 doit agir davantage sur le contour : {smoothed} vs {preserved}"
    );
}

#[test]
fn deband_tuiles_avec_halo_et_coordonnees_document() {
    let width = 40usize;
    let height = 24usize;
    let mut full = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let u = x as f32 / (width - 1) as f32;
            let v = y as f32 / (height - 1) as f32;
            let r = (0.1 + 0.6 * u + noise(y * width + x, 11) * 0.03).clamp(0.0, 1.0);
            let g = (0.2 + 0.5 * v).clamp(0.0, 1.0);
            let b = (0.3 + 0.2 * u * v).clamp(0.0, 1.0);
            let alpha = if x == 0 && y == 0 {
                0.0
            } else if x % 5 == 0 {
                0.6
            } else {
                1.0
            };
            full.push(LinRgba::from_straight(r, g, b, alpha));
        }
    }
    let op = resolve_with("deband", |controls| {
        controls.set_number("adj:test", "strength", 0.9);
        controls.set_number("adj:test", "preserveDetail", 0.4);
    });
    let mut full_out = full.clone();
    op.apply_buffer(&mut full_out, width as u32, height as u32);

    // Tuile intérieure 16×12 avec halo de 1 px : l'origine document est (7, 5).
    let tile_x = 8usize;
    let tile_y = 6usize;
    let tile_w = 16usize;
    let tile_h = 12usize;
    let halo = 1usize;
    let ext_w = tile_w + 2 * halo;
    let ext_h = tile_h + 2 * halo;
    let origin_x = (tile_x - halo) as u32;
    let origin_y = (tile_y - halo) as u32;
    let mut tile = Vec::with_capacity(ext_w * ext_h);
    for y in 0..ext_h {
        for x in 0..ext_w {
            tile.push(full[(tile_y - halo + y) * width + (tile_x - halo + x)]);
        }
    }
    op.apply_buffer_at(&mut tile, ext_w as u32, ext_h as u32, origin_x, origin_y);
    for y in 0..tile_h {
        for x in 0..tile_w {
            let tile_pixel = tile[(y + halo) * ext_w + (x + halo)];
            let full_pixel = full_out[(tile_y + y) * width + (tile_x + x)];
            assert_eq!(
                tile_pixel, full_pixel,
                "deband tuilé doit être identique au plein buffer en ({x}, {y})"
            );
        }
    }
}

#[test]
fn deband_cas_limites_1x1_et_1xn() {
    let op = resolve_with("deband", |controls| {
        controls.set_number("adj:test", "strength", 1.0);
        controls.set_number("adj:test", "preserveDetail", 0.5);
    });
    for (w, h, mut data) in [
        (1u32, 1u32, vec![LinRgba::from_straight(0.4, 0.5, 0.6, 0.7)]),
        (
            1,
            5,
            (0..5)
                .map(|index| LinRgba::from_straight(0.1 * index as f32, 0.3, 0.5, 1.0))
                .collect(),
        ),
        (
            5,
            1,
            (0..5)
                .map(|index| LinRgba::from_straight(0.1 * index as f32, 0.3, 0.5, 0.6))
                .collect(),
        ),
    ] {
        let before: Vec<f32> = data.iter().map(|pixel| pixel.a).collect();
        op.apply_buffer(&mut data, w, h);
        assert_bounded(&data, "deband cas limite");
        for (pixel, alpha) in data.iter().zip(before.iter()) {
            assert_eq!(pixel.a, *alpha);
        }
    }
    let mut mismatch = vec![LinRgba::from_straight(0.2, 0.4, 0.6, 1.0); 3];
    let before = mismatch.clone();
    op.apply_buffer(&mut mismatch, 10, 10);
    assert_eq!(mismatch, before);
}

#[test]
fn super_resolution_non_neutre_delegue_et_garde_fous() {
    let local = resolve_with("superResolution", |_| {});
    assert!(!local.is_neutral(), "superResolution local doit agir");
    assert_eq!(local.tile_halo(), 2);
    let options = local.super_resolution_options().expect("options");
    assert_eq!(options.engine, SuperResolutionEngine::Local);
    assert!((options.factor - 1.5).abs() < 1e-6);
    assert!(options.denoise);
    assert!(options.face);

    // Tampon texturé avec transparence partielle et pixel transparent.
    let width = 24u32;
    let height = 16u32;
    let mut textured = Vec::new();
    for y in 0..height {
        for x in 0..width {
            if x == 0 && y == 0 {
                textured.push(LinRgba {
                    r: 0.7,
                    g: 0.2,
                    b: 0.1,
                    a: 0.0,
                });
                continue;
            }
            let checker = if (x / 3 + y / 3) % 2 == 0 { 0.25 } else { 0.75 };
            let r = (checker + noise((y * width + x) as usize, 21) * 0.04).clamp(0.0, 1.0);
            let g = (0.5 + 0.2 * x as f32 / width as f32).clamp(0.0, 1.0);
            let b = (0.2 + 0.6 * y as f32 / height as f32).clamp(0.0, 1.0);
            let alpha = if (x + y) % 7 == 0 { 0.5 } else { 1.0 };
            textured.push(LinRgba::from_straight(r, g, b, alpha));
        }
    }
    let mut a = textured.clone();
    let mut b = textured.clone();
    local.apply_buffer(&mut a, width, height);
    local.apply_buffer(&mut b, width, height);
    assert_eq!(a, b, "superResolution en place doit être déterministe");
    assert_bounded(&a, "superResolution");
    let mut changed = 0usize;
    for (before, after) in textured.iter().zip(a.iter()) {
        assert_eq!(before.a, after.a, "alpha modifié par superResolution");
        if before.a <= 0.0 {
            assert_eq!(before, after, "pixel transparent modifié");
        } else if before != after {
            changed += 1;
        }
    }
    assert!(changed > 0, "superResolution local doit modifier le tampon");

    // denoise = 0 reste non neutre (renforcement léger borné).
    let without_denoise = resolve_with("superResolution", |controls| {
        controls.set_number("adj:test", "denoise", 0.0);
    });
    assert!(!without_denoise.is_neutral());
    let mut enhanced = textured.clone();
    without_denoise.apply_buffer(&mut enhanced, width, height);
    assert_bounded(&enhanced, "superResolution sans débruitage");
    assert!(
        enhanced
            .iter()
            .zip(textured.iter())
            .any(|(before, after)| before.a > 0.0 && before != after),
        "le renforcement léger doit agir même sans débruitage"
    );

    // Le moteur serveur est refusé en M8 : identité sans mutation.
    let server = resolve_with("superResolution", |controls| {
        controls.set_choice("adj:test", "engine", "Serveur");
    });
    assert!(server.is_neutral());
    assert_eq!(server.tile_halo(), 0);
    assert_eq!(
        server.super_resolution_options().expect("options").engine,
        SuperResolutionEngine::Server
    );
    let mut untouched = textured.clone();
    server.apply_buffer(&mut untouched, width, height);
    assert_eq!(untouched, textured);
    let grid = TileGrid::from_fn(4, 3, |x, y| {
        Rgba8::rgb((x * 60) as u8, (y * 80) as u8, ((x + y) * 30) as u8)
    });
    assert_eq!(
        server.apply_super_resolution(&grid, 4, 3),
        Some(Err(SuperResolutionError::ServerUnavailable))
    );

    // Délégation au moteur classique : dimensions et garde-fous.
    let double = resolve_with("superResolution", |controls| {
        controls.set_choice("adj:test", "factor", "×2");
    });
    let upscaled = double
        .apply_super_resolution(&grid, 4, 3)
        .expect("superResolution")
        .expect("×2 valide");
    assert_eq!((upscaled.width(), upscaled.height()), (8, 6));
    let too_large = double
        .apply_super_resolution(&TileGrid::new(1, 1), 20_000, 20_000)
        .expect("superResolution");
    assert!(matches!(
        too_large,
        Err(SuperResolutionError::TooLarge { .. })
    ));
    let empty = double
        .apply_super_resolution(&TileGrid::new(0, 0), 0, 3)
        .expect("superResolution");
    assert_eq!(empty, Err(SuperResolutionError::EmptyInput));

    // `apply_pixel` reste neutre pour cet opérateur spatial.
    let sample = LinRgba::from_straight(0.3, 0.5, 0.7, 1.0);
    assert_eq!(local.apply_pixel(sample), sample);
    // Un autre réglage n'expose pas d'options de super-résolution.
    let exposure = resolve_with("exposure", |_| {});
    assert!(exposure.super_resolution_options().is_none());
    assert!(exposure.apply_super_resolution(&grid, 4, 3).is_none());
}
