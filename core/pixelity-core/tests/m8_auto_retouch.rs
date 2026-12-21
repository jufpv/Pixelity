//! Tests des actions automatiques de retouche M8 (cœur pur classique).

use pixelity_core::auto_retouch::{
    analyze_auto_enhance, analyze_auto_enhance_with, auto_crop_bounds, auto_crop_rect,
    background_mask, background_mask_with_options, deband_grid, denoise_grid, denoise_rtc08_grid,
    detect_straighten_angle, detect_straighten_angle_with_confidence, largest_inscribed_rect,
    plan_auto_crop, super_resolution_grid, super_resolution_layout, upscale_bilinear, upscale_grid,
    upscale_nearest, upscale_nearest_or_bilinear, AutoCropOptions, AutoEnhanceOptions,
    AutoEnhancement, BackgroundMaskOptions, CropRatio, SuperResolutionEngine, SuperResolutionError,
    SuperResolutionOptions, UpscaleMode,
};
use pixelity_core::{CropSpec, Rect, Rgba8, TileGrid};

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
    assert!(suggestion.vibrance.is_finite());
    assert!((0.0..=0.3).contains(&suggestion.vibrance));
    assert!(suggestion.temperature.is_finite());
    assert!((2000.0..=11000.0).contains(&suggestion.temperature));
    assert!(suggestion.tint.is_finite());
    assert!((-30.0..=30.0).contains(&suggestion.tint));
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
    assert!(suggestion.contrast > 0.0);
    assert!(suggestion.black_point > 0.0);
    assert!(suggestion.white_point < 1.0);
    assert_eq!(suggestion.saturation, 0.0);
    assert_eq!(suggestion.vibrance, 0.0);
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
    // Cible linéaire 0,18 : le rouge pur (Y ≈ 0,2126) est légèrement au-dessus.
    assert!(one.exposure <= 0.0);

    // Des couleurs très saturées restent dans les bornes ; le gris reste neutre.
    let colorful = TileGrid::from_fn(16, 16, |x, y| match (x + y) % 3 {
        0 => Rgba8::rgb(255, 0, 0),
        1 => Rgba8::rgb(0, 255, 0),
        _ => Rgba8::rgb(0, 0, 255),
    });
    let colorful_suggestion = analyze_auto_enhance(&colorful, 16, 16);
    assert_bounded(&colorful_suggestion);
    assert_eq!(colorful_suggestion.saturation, 0.0);
    assert_eq!(colorful_suggestion.vibrance, 0.0);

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
    for (x, y) in [
        (0, 0),
        (63, 0),
        (0, 63),
        (63, 63),
        (8, 32),
        (54, 32),
        (32, 8),
    ] {
        assert_eq!(mask.get(x, y), Rgba8::TRANSPARENT, "fond en ({x}, {y})");
        assert_eq!(mask.get(x, y).r, 0);
    }
    // L'intérieur de l'objet est conservé (r = 255, alpha 255) et les bords
    // sont doux avec le raffinement et le feather par défaut.
    assert_eq!(mask.get(32, 32), Rgba8::rgb(255, 255, 255));
    assert!(mask.get(24, 22).r >= 250);
    let soft_edge = background_mask_with_options(&scene, 64, 64, BackgroundMaskOptions::default());
    assert_eq!(soft_edge, mask);
    let mut has_soft = false;
    for y in 0..64 {
        for x in 0..64 {
            let r = soft_edge.get(x, y).r;
            if r > 0 && r < 255 {
                has_soft = true;
            }
        }
    }
    assert!(has_soft, "le masque doit être doux sur les bords");
    // Sans raffinement ni feather, le masque est binaire.
    let hard = background_mask_with_options(
        &scene,
        64,
        64,
        BackgroundMaskOptions {
            edge_refine: false,
            feather: 0.0,
            ..BackgroundMaskOptions::default()
        },
    );
    for y in 0..64 {
        for x in 0..64 {
            let value = hard.get(x, y).r;
            assert!(value == 0 || value == 255, "masque dur en ({x}, {y})");
        }
    }
    let clamped = background_mask(&scene, 64, 64, 5.0);
    assert_eq!(clamped, background_mask(&scene, 64, 64, 1.0));
    // Tolérance bornée à 0,4 : le garde-fou réduit la sélectivité et conserve
    // le sujet contrasté au lieu de l'effacer massivement.
    assert!(clamped.get(32, 32).r > 0);
    assert_eq!(clamped.get(0, 0).r, 0);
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

#[test]
fn amelioration_auto_balance_exposition_et_garde_fous() {
    // Dominante chaude : la balance des blancs refroidit (température < 6500 K).
    let warm = uniform_grid(48, 48, Rgba8::rgb(220, 150, 90));
    let suggestion = analyze_auto_enhance(&warm, 48, 48);
    assert_bounded(&suggestion);
    assert!(
        suggestion.temperature < 6500.0,
        "température attendue froide, obtenue {}",
        suggestion.temperature
    );

    // Image grise neutre déjà équilibrée : gains et couleur proches de l'identité.
    let neutral = uniform_grid(32, 32, Rgba8::rgb(128, 128, 128));
    let neutral_suggestion = analyze_auto_enhance(&neutral, 32, 32);
    assert_bounded(&neutral_suggestion);
    assert_eq!(neutral_suggestion.temperature, 6500.0);
    assert_eq!(neutral_suggestion.tint, 0.0);
    assert_eq!(neutral_suggestion.saturation, 0.0);
    assert_eq!(neutral_suggestion.vibrance, 0.0);

    // Image pastel peu chromatique : vibrance/saturation positives bornées.
    let pastel = uniform_grid(32, 32, Rgba8::rgb(180, 165, 150));
    let pastel_suggestion = analyze_auto_enhance(&pastel, 32, 32);
    assert_bounded(&pastel_suggestion);
    assert!(pastel_suggestion.vibrance > 0.0);
    assert!(pastel_suggestion.saturation > 0.0);

    // Force nulle : paramètres neutres.
    let zero = analyze_auto_enhance_with(
        &warm,
        48,
        48,
        AutoEnhanceOptions {
            strength: 0.0,
            preserve_tone: true,
        },
    );
    assert!(zero.is_neutral());
    assert_eq!(zero.temperature, 6500.0);
    assert_eq!(zero.tint, 0.0);

    // preserveTone limite l'exposition quand 1 % des pixels sont blancs.
    let clipped = TileGrid::from_fn(64, 64, |x, y| {
        if y * 64 + x < 128 {
            Rgba8::rgb(255, 255, 255)
        } else {
            Rgba8::rgb(25, 25, 25)
        }
    });
    let protected = analyze_auto_enhance_with(
        &clipped,
        64,
        64,
        AutoEnhanceOptions {
            strength: 0.7,
            preserve_tone: true,
        },
    );
    let unprotected = analyze_auto_enhance_with(
        &clipped,
        64,
        64,
        AutoEnhanceOptions {
            strength: 0.7,
            preserve_tone: false,
        },
    );
    assert_bounded(&protected);
    assert_bounded(&unprotected);
    assert!(protected.exposure <= unprotected.exposure);
    assert!(unprotected.exposure > 0.0);

    // Alpha < 0,5 ignoré ; alpha >= 0,5 analysé.
    let low_alpha = uniform_grid(16, 16, Rgba8::new(255, 0, 0, 100));
    assert_eq!(
        analyze_auto_enhance(&low_alpha, 16, 16),
        AutoEnhancement::neutral()
    );
    let half_alpha = uniform_grid(16, 16, Rgba8::new(200, 120, 80, 128));
    let half = analyze_auto_enhance(&half_alpha, 16, 16);
    assert_eq!(half.sample_count, 16 * 16);
    assert_bounded(&half);

    // Options non finies ramenées aux défauts.
    let nan = analyze_auto_enhance_with(
        &dark_grid(),
        32,
        32,
        AutoEnhanceOptions {
            strength: f32::NAN,
            preserve_tone: true,
        },
    );
    assert_eq!(nan, analyze_auto_enhance(&dark_grid(), 32, 32));
}

fn dark_grid() -> TileGrid {
    uniform_grid(32, 32, Rgba8::rgb(30, 30, 30))
}

#[test]
fn redressement_auto_hough_precision_et_petites_images() {
    for expected in [5.0f32, -7.0, 0.0] {
        let grid = tilted_horizon(240, 180, expected);
        let (measured, confidence) = detect_straighten_angle_with_confidence(&grid, 240, 180);
        assert!(
            (measured - expected).abs() < 0.5,
            "attendu {expected}°, mesuré {measured}° (confiance {confidence})"
        );
        if expected == 0.0 {
            assert_eq!(measured, 0.0);
        } else {
            assert!(confidence >= 0.35, "confiance trop faible : {confidence}");
        }
    }
    // Image trop petite (< 32 px) : aucun redressement.
    let tiny_tilted = tilted_horizon(28, 24, 7.0);
    assert_eq!(detect_straighten_angle(&tiny_tilted, 28, 24), 0.0);

    // Damier sans horizon dominant : angle nul.
    let checker = TileGrid::from_fn(96, 96, |x, y| {
        let dark = ((x / 12) + (y / 12)) % 2 == 0;
        Rgba8::rgb(
            if dark { 30 } else { 220 },
            if dark { 30 } else { 220 },
            200,
        )
    });
    assert_eq!(detect_straighten_angle(&checker, 96, 96), 0.0);
}

#[test]
fn recadrage_auto_bords_uniformes_et_rectangle_inscrit() {
    // Bordure opaque uniforme blanc cassé autour d'un contenu contrasté.
    let bordered = TileGrid::from_fn(80, 60, |x, y| {
        if (20..60).contains(&x) && (10..50).contains(&y) {
            if (x + y) % 2 == 0 {
                Rgba8::rgb(80, 90, 100)
            } else {
                Rgba8::rgb(180, 170, 160)
            }
        } else {
            Rgba8::rgb(240, 240, 240)
        }
    });
    assert_eq!(
        auto_crop_bounds(&bordered, 80, 60),
        Rect::new(20, 10, 40, 40)
    );
    let options = AutoCropOptions::default();
    let plan = plan_auto_crop(&bordered, 80, 60, options);
    assert_eq!(plan.bounds, Rect::new(20, 10, 40, 40));
    assert_eq!(plan.rect, Rect::new(20, 10, 40, 40));
    assert_eq!(
        auto_crop_rect(&bordered, 80, 60, 0.0, CropRatio::Free),
        Rect::new(20, 10, 40, 40)
    );
    // Image entièrement uniforme : rectangle entier conservé.
    let uniform = uniform_grid(64, 48, Rgba8::rgb(200, 200, 200));
    assert_eq!(auto_crop_bounds(&uniform, 64, 48), Rect::from_size(64, 48));

    // Rectangle inscrit sans rotation avec ratio imposé 16:9.
    let full = largest_inscribed_rect(160, 100, 0.0, CropRatio::Free);
    assert_eq!(full, Rect::from_size(160, 100));
    let ratio_rect = largest_inscribed_rect(160, 100, 0.0, CropRatio::SixteenNine);
    assert!((ratio_rect.width as f32 / ratio_rect.height as f32 - 16.0 / 9.0).abs() < 0.02);
    assert!(ratio_rect.width <= 160 && ratio_rect.height <= 100);

    // Avec rotation +5°, le rectangle inscrit tient dans l'image source et le
    // ratio 16:9 est respecté à ±1 px.
    for (ratio, check_ratio) in [
        (CropRatio::Free, None),
        (CropRatio::SixteenNine, Some(16.0f32 / 9.0)),
        (CropRatio::Square, Some(1.0)),
    ] {
        let angle = 5.0f32;
        let rect = largest_inscribed_rect(200, 140, angle, ratio);
        assert!(!rect.is_empty());
        let spec = CropSpec::new(
            rect.x as f32,
            rect.y as f32,
            rect.width as u32,
            rect.height as u32,
            angle,
        );
        let map = spec.output_to_source();
        for (u, v) in [
            (0.0f32, 0.0f32),
            (rect.width as f32, 0.0),
            (0.0, rect.height as f32),
            (rect.width as f32, rect.height as f32),
        ] {
            let (sx, sy) = map.apply(u, v);
            assert!(
                (-0.01..=200.01).contains(&sx) && (-0.01..=140.01).contains(&sy),
                "coin hors image ({sx}, {sy}) ratio {ratio:?}"
            );
        }
        if let Some(expected) = check_ratio {
            let actual = rect.width as f32 / rect.height as f32;
            let diff_px = (rect.width as f32 - expected * rect.height as f32).abs();
            assert!(
                (actual - expected).abs() < 0.05 || diff_px <= 1.0,
                "ratio {ratio:?}: {}×{} (attendu {expected})",
                rect.width,
                rect.height
            );
            assert!(diff_px <= 1.0, "ratio {ratio:?} écart {diff_px} px");
        }
    }

    // Angle borné et non fini ramené à zéro.
    let nan_plan = plan_auto_crop(
        &bordered,
        80,
        60,
        AutoCropOptions {
            angle_degrees: f32::NAN,
            auto_crop: true,
            ratio: CropRatio::Free,
        },
    );
    assert_eq!(nan_plan.angle_degrees, 0.0);
    let bounded = largest_inscribed_rect(120, 120, 80.0, CropRatio::Free);
    assert!(!bounded.is_empty());
    assert_eq!(
        plan_auto_crop(
            &bordered,
            80,
            60,
            AutoCropOptions {
                angle_degrees: 0.0,
                auto_crop: false,
                ratio: CropRatio::Free,
            },
        )
        .bounds,
        Rect::from_size(80, 60)
    );
}

#[test]
fn masque_de_fond_geodesique_et_isolement() {
    // Sujet de couleur proche du fond, entouré d'un anneau sombre : il n'est
    // pas accessible depuis la bordure à faible coût et reste conservé.
    let scene = TileGrid::from_fn(64, 64, |x, y| {
        let in_ring = (14..50).contains(&x)
            && (14..50).contains(&y)
            && !((17..47).contains(&x) && (17..47).contains(&y));
        if in_ring {
            Rgba8::rgb(20, 20, 20)
        } else {
            Rgba8::rgb(200, 210, 220)
        }
    });
    let mask = background_mask(&scene, 64, 64, 0.1);
    assert_eq!(mask.get(32, 32).r, 255, "sujet isolé par l'anneau conservé");
    assert!(mask.get(15, 32).r >= 240, "anneau conservé (bord adouci)");
    assert_eq!(mask.get(4, 32).r, 0, "fond extérieur retiré");

    // Le masque est identique octet pour octet entre deux exécutions.
    assert_eq!(mask, background_mask(&scene, 64, 64, 0.1));

    // Options : feather 0/edgeRefine 0 reste binaire et transparent hors sujet.
    let hard = background_mask_with_options(
        &scene,
        64,
        64,
        BackgroundMaskOptions {
            tolerance: 0.1,
            edge_refine: false,
            feather: 0.0,
            sample_all: false,
        },
    );
    for y in 0..64 {
        for x in 0..64 {
            let value = hard.get(x, y).r;
            assert!(value == 0 || value == 255);
        }
    }
    let nan_options = background_mask_with_options(
        &scene,
        64,
        64,
        BackgroundMaskOptions {
            tolerance: f32::NAN,
            edge_refine: true,
            feather: f32::NAN,
            sample_all: false,
        },
    );
    assert_eq!(nan_options, mask);

    // Canevas transparent : les pixels transparents restent du fond.
    let blob = TileGrid::from_fn(32, 32, |x, y| {
        if (8..24).contains(&x) && (8..24).contains(&y) {
            Rgba8::rgb(180, 60, 40)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let blob_mask = background_mask(&blob, 32, 32, 0.1);
    assert_eq!(blob_mask.get(16, 16).r, 255);
    assert_eq!(blob_mask.get(0, 0).r, 0);

    // Sujet texturé touchant tous les bords : garde-fou conservateur, pas de
    // masque vide.
    let full_subject = TileGrid::from_fn(48, 48, |x, y| {
        let light = ((x / 6) + (y / 6)) % 2 == 0;
        if light {
            Rgba8::rgb(230, 230, 230)
        } else {
            Rgba8::rgb(20, 20, 20)
        }
    });
    let guarded = background_mask(&full_subject, 48, 48, 0.1);
    let kept = opaque_count(&guarded, 48, 48);
    assert!(kept > 0, "garde-fou : le sujet ne doit pas être effacé");
}

#[test]
fn super_resolution_facteurs_regles_et_determinisme() {
    let source = TileGrid::from_fn(3, 2, |x, y| {
        Rgba8::new((x * 80) as u8, (y * 120) as u8, 200, 255)
    });
    // Facteur ×1,5 : dimensions arrondies round(w·f).
    let layout = super_resolution_layout(5, 3, SuperResolutionOptions::default_with_factor(1.5));
    assert_eq!(layout, Ok((8, 5, 1.5)));
    // Facteur invalide/non fini : défaut ×2.
    let invalid = super_resolution_layout(
        5,
        3,
        SuperResolutionOptions {
            factor: f32::NAN,
            ..SuperResolutionOptions::default()
        },
    );
    assert_eq!(invalid, Ok((10, 6, 2.0)));
    let invalid_finite = super_resolution_layout(
        5,
        3,
        SuperResolutionOptions {
            factor: 7.0,
            ..SuperResolutionOptions::default()
        },
    );
    assert_eq!(invalid_finite, Ok((10, 6, 2.0)));

    // Moteur serveur refusé en M8, sans mutation/appel réseau.
    let server = super_resolution_grid(
        &source,
        3,
        2,
        SuperResolutionOptions {
            engine: SuperResolutionEngine::Server,
            ..SuperResolutionOptions::default()
        },
    );
    assert_eq!(server, Err(SuperResolutionError::ServerUnavailable));
    // Entrée vide et garde-fou > 100 MP.
    assert_eq!(
        super_resolution_grid(&source, 0, 2, SuperResolutionOptions::default()),
        Err(SuperResolutionError::EmptyInput)
    );
    let huge = super_resolution_grid(
        &source,
        6000,
        6000,
        SuperResolutionOptions {
            factor: 4.0,
            ..SuperResolutionOptions::default()
        },
    );
    assert!(matches!(huge, Err(SuperResolutionError::TooLarge { .. })));

    // ×2 exactement 2w × 2h, déterministe.
    let options = SuperResolutionOptions {
        factor: 2.0,
        denoise: false,
        face: false,
        engine: SuperResolutionEngine::Local,
    };
    let up = super_resolution_grid(&source, 3, 2, options).expect("×2 valide");
    assert_eq!((up.width(), up.height()), (6, 4));
    assert_eq!(up, super_resolution_grid(&source, 3, 2, options).unwrap());

    // face sans effet en M8.
    let with_face = super_resolution_grid(
        &source,
        3,
        2,
        SuperResolutionOptions {
            face: true,
            ..options
        },
    )
    .unwrap();
    assert_eq!(with_face, up);

    // Aplat opaque conservé exactement (au moins au centre et globalement).
    let flat = uniform_grid(4, 3, Rgba8::rgb(90, 140, 210));
    let up_flat = super_resolution_grid(&flat, 4, 3, options).unwrap();
    assert_eq!((up_flat.width(), up_flat.height()), (8, 6));
    for y in 0..6 {
        for x in 0..8 {
            assert_eq!(up_flat.get(x, y), Rgba8::rgb(90, 140, 210));
        }
    }

    // 1×1 ×4 valide.
    let single = uniform_grid(1, 1, Rgba8::rgb(12, 34, 56));
    let four = super_resolution_grid(
        &single,
        1,
        1,
        SuperResolutionOptions {
            factor: 4.0,
            ..options
        },
    )
    .unwrap();
    assert_eq!((four.width(), four.height()), (4, 4));

    // Alpha transparent rééchantillonné en prémultiplié sans halo coloré.
    let red_dot = TileGrid::from_fn(4, 4, |x, y| {
        if (1..3).contains(&x) && (1..3).contains(&y) {
            Rgba8::rgb(255, 0, 0)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let up_red = super_resolution_grid(&red_dot, 4, 4, options).unwrap();
    assert_eq!((up_red.width(), up_red.height()), (8, 8));
    let mut saw_partial_alpha = false;
    for y in 0..8 {
        for x in 0..8 {
            let pixel = up_red.get(x, y);
            assert_eq!(pixel.g, 0, "halo vert en ({x}, {y})");
            assert_eq!(pixel.b, 0, "halo bleu en ({x}, {y})");
            if pixel.a > 0 && pixel.a < 255 {
                saw_partial_alpha = true;
            }
        }
    }
    assert!(saw_partial_alpha);

    // Débruitage optionnel déterministe : sortie différente sur image bruitée
    // et réduction de la variation du débruitage RTC-08.
    let noisy = TileGrid::from_fn(16, 16, |x, y| {
        let value = if (x + y) % 2 == 0 { 120 } else { 128 };
        Rgba8::rgb(value, value, value)
    });
    let denoised = denoise_rtc08_grid(&noisy, 16, 16, 0.8, 0.8, 0.2);
    assert_eq!(denoised, denoise_rtc08_grid(&noisy, 16, 16, 0.8, 0.8, 0.2));
    assert!(total_variation(&denoised, 16, 16) < total_variation(&noisy, 16, 16));
    let with_denoise = super_resolution_grid(
        &noisy,
        16,
        16,
        SuperResolutionOptions {
            factor: 2.0,
            denoise: true,
            ..options
        },
    )
    .unwrap();
    let without_denoise = super_resolution_grid(
        &noisy,
        16,
        16,
        SuperResolutionOptions {
            factor: 2.0,
            denoise: false,
            ..options
        },
    )
    .unwrap();
    assert_eq!(
        with_denoise,
        super_resolution_grid(
            &noisy,
            16,
            16,
            SuperResolutionOptions {
                factor: 2.0,
                denoise: true,
                ..options
            }
        )
        .unwrap()
    );
    assert_ne!(with_denoise, without_denoise);
}

trait OptionsExt {
    fn default_with_factor(factor: f32) -> Self;
}

impl OptionsExt for SuperResolutionOptions {
    fn default_with_factor(factor: f32) -> Self {
        Self {
            factor,
            ..Self::default()
        }
    }
}
