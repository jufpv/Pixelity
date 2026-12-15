//! Tests des actions automatiques de retouche M8 (cœur pur classique).

use imagin_core::auto_retouch::{
    analyze_auto_enhance, auto_crop_bounds, background_mask, deband_grid, denoise_grid,
    detect_straighten_angle, upscale_bilinear, upscale_grid, upscale_nearest,
    upscale_nearest_or_bilinear, AutoEnhancement, UpscaleMode,
};
use imagin_core::{Rect, Rgba8, TileGrid};

fn uniform_grid(width: u32, height: u32, color: Rgba8) -> TileGrid {
    TileGrid::from_fn(width, height, |_, _| color)
}

fn opaque_count(grid: &TileGrid, width: u32, height: u32) -> u64 {
    let mut count = 0u64;
    for y in 0..height {
        for x in 0..width {
            if grid.get(x as i32, y as i32).a != 0 {
                count += 1;
            }
        }
    }
    count
}

fn assert_bounded(suggestion: &AutoEnhancement) {
    assert!(suggestion.exposure.is_finite());
    assert!(suggestion.contrast.is_finite());
    assert!(suggestion.saturation.is_finite());
    assert!(suggestion.black_point.is_finite());
    assert!(suggestion.white_point.is_finite());
    assert!(suggestion.mean_luminance.is_finite());
    assert!((-2.0..=2.0).contains(&suggestion.exposure));
    assert!((0.0..=1.0).contains(&suggestion.contrast));
    assert!((-0.2..=0.3).contains(&suggestion.saturation));
    assert!((0.0..=0.25).contains(&suggestion.black_point));
    assert!((0.75..=1.0).contains(&suggestion.white_point));
    assert!(suggestion.black_point < suggestion.white_point);
    assert!((0.0..=1.0).contains(&suggestion.mean_luminance));
}

fn tilted_horizon(width: u32, height: u32, angle_degrees: f32) -> TileGrid {
    let center_x = width as f32 * 0.5;
    let center_y = height as f32 * 0.5;
    let slope = angle_degrees.to_radians().tan();
    TileGrid::from_fn(width, height, |x, y| {
        let horizon = center_y + (x as f32 - center_x) * slope;
        if (y as f32) < horizon {
            Rgba8::rgb(235, 232, 225)
        } else {
            Rgba8::rgb(25, 29, 36)
        }
    })
}

fn total_variation(grid: &TileGrid, width: u32, height: u32) -> u64 {
    let mut sum = 0u64;
    for y in 0..height {
        for x in 0..width {
            let luma = |px: u32, py: u32| -> u64 {
                let p = grid.get(px as i32, py as i32);
                (p.r as u64 + p.g as u64 + p.b as u64) / 3
            };
            let center = luma(x, y);
            if x + 1 < width {
                sum += center.abs_diff(luma(x + 1, y));
            }
            if y + 1 < height {
                sum += center.abs_diff(luma(x, y + 1));
            }
        }
    }
    sum
}

#[test]
fn amelioration_auto_deterministe_et_bornee() {
    let grid = TileGrid::from_fn(48, 32, |x, y| {
        let alpha = if (x + y) % 17 == 0 { 0 } else { 255 };
        Rgba8::new((x * 5) as u8, (y * 7) as u8, ((x + y) * 3) as u8, alpha)
    });
    let first = analyze_auto_enhance(&grid, 48, 32);
    let second = analyze_auto_enhance(&grid, 48, 32);
    assert_eq!(first, second);
    assert_bounded(&first);
    assert_eq!(first.sample_count, opaque_count(&grid, 48, 32));
    assert!(first.sample_count > 0);
    assert!(first.sample_count < 48 * 32);
}

#[test]
fn amelioration_auto_sombre_claire_et_peu_contrastee() {
    let dark = uniform_grid(64, 64, Rgba8::rgb(40, 40, 40));
    let dark_suggestion = analyze_auto_enhance(&dark, 64, 64);
    assert_bounded(&dark_suggestion);
    assert!(dark_suggestion.exposure > 0.0);
    assert_eq!(dark_suggestion.saturation, 0.0);
    assert_eq!(dark_suggestion.sample_count, 64 * 64);

    let bright = uniform_grid(64, 64, Rgba8::rgb(220, 220, 220));
    let bright_suggestion = analyze_auto_enhance(&bright, 64, 64);
    assert_bounded(&bright_suggestion);
    assert!(bright_suggestion.exposure < 0.0);

    // Mire grise à faible écart de luminance : contraste positif et niveaux
    // d'entrée resserrés pour étendre la plage dynamique.
    let low_contrast = TileGrid::from_fn(64, 64, |x, y| {
        let value = if (x + y) % 2 == 0 { 110 } else { 140 };
        Rgba8::rgb(value, value, value)
    });
    let suggestion = analyze_auto_enhance(&low_contrast, 64, 64);
    assert_bounded(&suggestion);
    assert!(suggestion.contrast > 0.4);
    assert!(suggestion.black_point > 0.0);
    assert!(suggestion.white_point < 1.0);
    assert_eq!(suggestion.saturation, 0.0);
}

#[test]
fn amelioration_auto_vide_transparente_et_couleurs() {
    let empty = TileGrid::new(32, 32);
    assert_eq!(
        analyze_auto_enhance(&empty, 32, 32),
        AutoEnhancement::neutral()
    );
    assert!(AutoEnhancement::default().is_neutral());

    let transparent = TileGrid::from_fn(16, 16, |_, _| Rgba8::new(0, 0, 0, 0));
    let suggestion = analyze_auto_enhance(&transparent, 16, 16);
    assert_eq!(suggestion, AutoEnhancement::neutral());
    assert_eq!(suggestion.sample_count, 0);

    assert_eq!(
        analyze_auto_enhance(&transparent, 0, 16),
        AutoEnhancement::neutral()
    );
    assert_eq!(
        analyze_auto_enhance(&transparent, 16, 0),
        AutoEnhancement::neutral()
    );

    // Un seul pixel visible (rouge) : les pixels transparents sont ignorés.
    let mut single = TileGrid::new(10, 10);
    single.set(4, 5, Rgba8::rgb(255, 0, 0));
    let one = analyze_auto_enhance(&single, 10, 10);
    assert_bounded(&one);
    assert_eq!(one.sample_count, 1);
    assert!((one.mean_luminance - 0.2126).abs() < 1e-3);
    assert!(one.exposure > 0.0);

    // Des couleurs très saturées restent dans les bornes ; le gris reste neutre.
    let colorful = TileGrid::from_fn(16, 16, |x, y| match (x + y) % 3 {
        0 => Rgba8::rgb(255, 0, 0),
        1 => Rgba8::rgb(0, 255, 0),
        _ => Rgba8::rgb(0, 0, 255),
    });
    let colorful_suggestion = analyze_auto_enhance(&colorful, 16, 16);
    assert_bounded(&colorful_suggestion);
    assert!(colorful_suggestion.saturation < 0.0);

    let gray = uniform_grid(8, 8, Rgba8::rgb(128, 128, 128));
    let gray_suggestion = analyze_auto_enhance(&gray, 8, 8);
    assert_bounded(&gray_suggestion);
    assert_eq!(gray_suggestion.saturation, 0.0);
}

#[test]
fn redressement_auto_detecte_les_horizons_inclines() {
    let level = detect_straighten_angle(&tilted_horizon(160, 120, 0.0), 160, 120);
    assert!(level.abs() < 0.75, "horizon horizontal: {level}");

    for expected in [8.0f32, -6.0, 12.0, -15.0] {
        let grid = tilted_horizon(200, 160, expected);
        let measured = detect_straighten_angle(&grid, 200, 160);
        assert!(
            (measured - expected).abs() < 1.5,
            "attendu {expected}°, mesuré {measured}°"
        );
        assert!((-45.0..=45.0).contains(&measured));
        // Déterminisme strict.
        assert_eq!(measured, detect_straighten_angle(&grid, 200, 160));
    }

    let uniform = uniform_grid(32, 32, Rgba8::rgb(90, 120, 150));
    assert_eq!(detect_straighten_angle(&uniform, 32, 32), 0.0);
    let tiny = uniform_grid(2, 2, Rgba8::rgb(0, 0, 0));
    assert_eq!(detect_straighten_angle(&tiny, 2, 2), 0.0);
    assert_eq!(detect_straighten_angle(&uniform, 0, 0), 0.0);
    assert_eq!(detect_straighten_angle(&uniform, 16, 0), 0.0);
}

#[test]
fn redressement_auto_borne_les_orientations_raides() {
    // Une pente très raide (> 45° visuels) est ramenée dans la plage ±45°.
    let steep = tilted_horizon(120, 120, 60.0);
    let measured = detect_straighten_angle(&steep, 120, 120);
    assert!(measured.is_finite());
    assert!((-45.0..=45.0).contains(&measured));
}

#[test]
fn recadrage_auto_boite_englobante_et_repli() {
    let grid = TileGrid::from_fn(100, 80, |x, y| {
        if (20..60).contains(&x) && (10..50).contains(&y) {
            Rgba8::rgb(200, 100, 50)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    assert_eq!(auto_crop_bounds(&grid, 100, 80), Rect::new(20, 10, 40, 40));

    // Un alpha partiel compte comme du contenu.
    let mut partial = TileGrid::new(20, 20);
    partial.set(3, 7, Rgba8::new(10, 20, 30, 1));
    partial.set(9, 12, Rgba8::new(10, 20, 30, 128));
    assert_eq!(auto_crop_bounds(&partial, 20, 20), Rect::new(3, 7, 7, 6));

    // Repli sur le document complet si aucun pixel visible.
    let empty = TileGrid::new(50, 40);
    assert_eq!(auto_crop_bounds(&empty, 50, 40), Rect::from_size(50, 40));
    assert_eq!(
        auto_crop_bounds(&TileGrid::new(0, 40), 0, 40),
        Rect::from_size(0, 40)
    );
    assert!(auto_crop_bounds(&TileGrid::new(0, 40), 0, 40).is_empty());

    // Image entièrement opaque : tout le document.
    let full = uniform_grid(30, 20, Rgba8::rgb(1, 2, 3));
    assert_eq!(auto_crop_bounds(&full, 30, 20), Rect::from_size(30, 20));
}

#[test]
fn masque_de_fond_detoure_le_sujet_central() {
    let scene = TileGrid::from_fn(64, 64, |x, y| {
        if (20..44).contains(&x) && (18..48).contains(&y) {
            Rgba8::rgb(30, 160, 70)
        } else {
            Rgba8::rgb(180, 205, 230)
        }
    });
    let mask = background_mask(&scene, 64, 64, 0.08);
    assert_eq!((mask.width(), mask.height()), (64, 64));

    // Les coins et le fond sont retirés (r = 0, pixel transparent).
    for (x, y) in [(0, 0), (63, 0), (0, 63), (63, 63), (19, 32), (44, 10)] {
        assert_eq!(mask.get(x, y), Rgba8::TRANSPARENT, "fond en ({x}, {y})");
        assert_eq!(mask.get(x, y).r, 0);
    }
    // L'objet central est conservé (r = 255, alpha 255).
    for (x, y) in [(32, 32), (20, 18), (43, 47)] {
        assert_eq!(mask.get(x, y), Rgba8::rgb(255, 255, 255));
        assert_eq!(mask.get(x, y).r, 255);
    }
    let clamped = background_mask(&scene, 64, 64, 5.0);
    assert_eq!(clamped, background_mask(&scene, 64, 64, 1.0));
    assert_eq!(clamped.get(32, 32).r, 0);
    assert_eq!(mask, background_mask(&scene, 64, 64, f32::NAN));
}

#[test]
fn masque_de_fond_tolerance_et_canevas_transparent() {
    // Objet proche du fond : retiré avec une forte tolérance, conservé sinon.
    let close_scene = TileGrid::from_fn(48, 48, |x, y| {
        if (16..32).contains(&x) && (16..32).contains(&y) {
            Rgba8::rgb(110, 110, 110)
        } else {
            Rgba8::rgb(100, 100, 100)
        }
    });
    let strict = background_mask(&close_scene, 48, 48, 0.02);
    assert_eq!(strict.get(24, 24).r, 255);
    assert_eq!(strict.get(0, 0).r, 0);
    let loose = background_mask(&close_scene, 48, 48, 0.1);
    assert_eq!(loose.get(24, 24).r, 0);
    assert_eq!(loose.get(0, 0).r, 0);
    // Tolérance négative bornée à zéro : le fond exact reste retiré.
    let negative = background_mask(&close_scene, 48, 48, -3.0);
    assert_eq!(negative.get(24, 24).r, 255);
    assert_eq!(negative.get(0, 0).r, 0);

    // Canevas transparent avec un objet opaque : l'objet est conservé.
    let blob = TileGrid::from_fn(40, 40, |x, y| {
        if (10..30).contains(&x) && (10..30).contains(&y) {
            Rgba8::rgb(220, 60, 40)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let blob_mask = background_mask(&blob, 40, 40, 0.15);
    assert_eq!(blob_mask.get(20, 20).r, 255);
    assert_eq!(blob_mask.get(0, 0).r, 0);
    assert_eq!(blob_mask.get(39, 39).r, 0);

    // Image uniforme : tout est fond, masque vide.
    let uniform = uniform_grid(16, 16, Rgba8::rgb(70, 80, 90));
    let uniform_mask = background_mask(&uniform, 16, 16, 0.05);
    assert_eq!(uniform_mask.get(0, 0).r, 0);
    assert_eq!(uniform_mask.get(8, 8).r, 0);
    assert!(uniform_mask.is_empty());

    // Dimensions nulles.
    let zero = background_mask(&uniform, 0, 0, 0.1);
    assert_eq!((zero.width(), zero.height()), (0, 0));
    let zero_height = background_mask(&uniform, 8, 0, 0.1);
    assert_eq!((zero_height.width(), zero_height.height()), (8, 0));
}

fn noisy_scene(width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        let noise = (((x * 13 + y * 7) % 5) as i32 - 2) * 6;
        let base = 120 + ((x + y) % 3) as i32 * 2;
        let value = (base + noise).clamp(0, 255) as u8;
        let alpha = if (x + y) % 29 == 0 { 128 } else { 255 };
        Rgba8::new(
            value,
            value.saturating_add(10),
            value.saturating_sub(5),
            alpha,
        )
    })
}

#[test]
fn debruitage_deterministe_et_reduit_le_bruit() {
    let noisy = TileGrid::from_fn(32, 32, |x, y| {
        let sign = if (x + y) % 2 == 0 { 8 } else { -8 };
        let base = 100 + x as i32 + 2 * y as i32;
        let value = (base + sign).clamp(0, 255) as u8;
        Rgba8::rgb(value, value, value)
    });
    let before = total_variation(&noisy, 32, 32);
    let denoised = denoise_grid(&noisy, 32, 32, 0.8);
    let after = total_variation(&denoised, 32, 32);
    assert!(after < before, "variation {after} >= {before}");
    assert_eq!(denoised, denoise_grid(&noisy, 32, 32, 0.8));
    assert_eq!((denoised.width(), denoised.height()), (32, 32));

    let scene = noisy_scene(24, 20);
    let filtered = denoise_grid(&scene, 24, 20, 0.6);
    assert_eq!(filtered, denoise_grid(&scene, 24, 20, 0.6));
    for y in 0..20 {
        for x in 0..24 {
            let input = scene.get(x, y);
            let output = filtered.get(x, y);
            assert_eq!(output.a, input.a);
            if input.a == 0 {
                assert_eq!(output, Rgba8::TRANSPARENT);
            }
        }
    }

    // Aplat uniforme conservé exactement, alpha partiel compris.
    let flat = uniform_grid(12, 10, Rgba8::new(123, 87, 200, 173));
    let flat_denoised = denoise_grid(&flat, 12, 10, 1.0);
    for y in 0..10 {
        for x in 0..12 {
            assert_eq!(flat_denoised.get(x, y), Rgba8::new(123, 87, 200, 173));
        }
    }

    // Contrôles neutres ou invalides : copie exacte.
    let scene = noisy_scene(18, 14);
    for strength in [0.0f32, -2.3, f32::NAN, f32::INFINITY] {
        let neutral = denoise_grid(&scene, 18, 14, strength);
        assert_eq!(neutral, scene);
    }
    assert_eq!(
        denoise_grid(&scene, 18, 14, 5.0),
        denoise_grid(&scene, 18, 14, 1.0)
    );
    let zero = denoise_grid(&scene, 0, 0, 0.5);
    assert_eq!((zero.width(), zero.height()), (0, 0));
    let zero_height = denoise_grid(&scene, 10, 0, 0.5);
    assert_eq!((zero_height.width(), zero_height.height()), (10, 0));
}

#[test]
fn debanding_deterministe_et_conserve_alpha() {
    let scene = noisy_scene(28, 22);
    let first = deband_grid(&scene, 28, 22, 0.7);
    let second = deband_grid(&scene, 28, 22, 0.7);
    assert_eq!(first, second);
    assert_eq!((first.width(), first.height()), (28, 22));
    for y in 0..22 {
        for x in 0..28 {
            let input = scene.get(x, y);
            let output = first.get(x, y);
            assert_eq!(output.a, input.a);
            if input.a == 0 {
                assert_eq!(output, Rgba8::TRANSPARENT);
            }
        }
    }

    // Aplat : le tramage reste à ±1 niveau du fait de l'arrondi.
    let flat = uniform_grid(10, 10, Rgba8::new(123, 87, 200, 255));
    let flat_debanded = deband_grid(&flat, 10, 10, 1.0);
    for y in 0..10 {
        for x in 0..10 {
            let pixel = flat_debanded.get(x, y);
            assert_eq!(pixel.a, 255);
            assert!((pixel.r as i32 - 123).abs() <= 1);
            assert!((pixel.g as i32 - 87).abs() <= 1);
            assert!((pixel.b as i32 - 200).abs() <= 1);
        }
    }

    // Contrôles neutres ou invalides : copie exacte.
    let scene = noisy_scene(18, 14);
    for strength in [0.0f32, -1.0, f32::NAN, f32::INFINITY] {
        let neutral = deband_grid(&scene, 18, 14, strength);
        assert_eq!(neutral, scene);
    }
    assert_eq!(
        deband_grid(&scene, 18, 14, 9.0),
        deband_grid(&scene, 18, 14, 1.0)
    );
    let zero = deband_grid(&scene, 0, 0, 0.5);
    assert_eq!((zero.width(), zero.height()), (0, 0));
    let zero_width = deband_grid(&scene, 0, 9, 0.5);
    assert_eq!((zero_width.width(), zero_width.height()), (0, 9));
}

#[test]
fn agrandissement_plus_proche_voisin_et_bilineaire() {
    let source = TileGrid::from_fn(4, 3, |x, y| {
        if x == 1 && y == 1 {
            Rgba8::TRANSPARENT
        } else {
            Rgba8::new((x * 50) as u8, (y * 60) as u8, 128, 255)
        }
    });

    let nearest = upscale_nearest(&source, 4, 3, 2);
    assert_eq!((nearest.width(), nearest.height()), (8, 6));
    assert_eq!(nearest, upscale_nearest(&source, 4, 3, 2));
    for y in 0..6 {
        for x in 0..8 {
            assert_eq!(nearest.get(x, y), source.get(x / 2, y / 2));
        }
    }

    let bilinear = upscale_bilinear(&source, 4, 3, 2);
    assert_eq!((bilinear.width(), bilinear.height()), (8, 6));
    assert_eq!(bilinear, upscale_bilinear(&source, 4, 3, 2));
    // Autour du pixel transparent source, l'alpha bilinéaire est partiel.
    let near_transparent = bilinear.get(2, 2);
    assert!(near_transparent.a > 0 && near_transparent.a < 255);
    let transparent_source = TileGrid::new(2, 2);
    let transparent_up = upscale_bilinear(&transparent_source, 2, 2, 2);
    assert!(transparent_up.is_empty());
    assert_eq!(transparent_up.get(3, 3), Rgba8::TRANSPARENT);

    // Facteur 1 : identité en plus proche voisin, coins exacts en bilinéaire.
    let identity = upscale_nearest(&source, 4, 3, 1);
    for y in 0..3 {
        for x in 0..4 {
            assert_eq!(identity.get(x, y), source.get(x, y));
        }
    }
    let bilinear_one = upscale_bilinear(&source, 4, 3, 1);
    for y in 0..3 {
        for x in 0..4 {
            assert_eq!(bilinear_one.get(x, y), source.get(x, y));
        }
    }

    // Facteur nul ramené à l'identité de taille ; facteur énorme borné à 16.
    let zero_factor = upscale_nearest(&source, 4, 3, 0);
    assert_eq!((zero_factor.width(), zero_factor.height()), (4, 3));
    let clamped = upscale_nearest(&source, 1, 1, 100);
    assert_eq!((clamped.width(), clamped.height()), (16, 16));

    // Un aplat opaque uni reste identique en bilinéaire.
    let flat = uniform_grid(3, 2, Rgba8::rgb(90, 140, 210));
    let upscaled = upscale_bilinear(&flat, 3, 2, 3);
    assert_eq!((upscaled.width(), upscaled.height()), (9, 6));
    for y in 0..6 {
        for x in 0..9 {
            assert_eq!(upscaled.get(x, y), Rgba8::rgb(90, 140, 210));
        }
    }

    // Choix booléen et mode explicite cohérents.
    assert_eq!(
        upscale_nearest_or_bilinear(&source, 4, 3, 2, false),
        upscale_grid(&source, 4, 3, 2, UpscaleMode::Nearest)
    );
    assert_eq!(
        upscale_nearest_or_bilinear(&source, 4, 3, 2, true),
        upscale_grid(&source, 4, 3, 2, UpscaleMode::Bilinear)
    );

    // Dimensions nulles et débordement de dimensions.
    let empty_width = upscale_nearest(&source, 0, 5, 2);
    assert_eq!((empty_width.width(), empty_width.height()), (0, 10));
    let empty_height = upscale_bilinear(&source, 4, 0, 3);
    assert_eq!((empty_height.width(), empty_height.height()), (12, 0));
    let overflowing = upscale_grid(&source, u32::MAX, 1, 16, UpscaleMode::Nearest);
    assert_eq!((overflowing.width(), overflowing.height()), (0, 0));
}
