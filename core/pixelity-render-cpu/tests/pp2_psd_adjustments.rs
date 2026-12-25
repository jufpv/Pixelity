//! Goldens dédiés PP.2 : réglages compatibles PSD à contrôles structurés.
//!
//! Chaque scénario construit un `AdjustmentOp` par `AdjustmentOp::resolve` +
//! `ControlStore` (propriétaire `adj:test`), avec uniquement des clés `psd.*`,
//! puis compose un document CPU via `DocModel::from_layers_with_render`. Les
//! références PNG `tests/golden/pp2_*.png` sont générées par le moteur et
//! comparées avec `Tolerance::PERCEPTUAL` (SSIM ≥ 0,995, ΔE00 moyen ≤ 1,0,
//! max ≤ 3,0), comme les goldens M5. Des assertions explicites vérifient en
//! plus des pixels de référence (patchs primaires/gris/blanc/noir de la mire)
//! pour que le golden ne soit pas la seule source de vérité.
//!
//! Mire déterministe 128 × 128 : roue chromatique, quatre dégradés, rampe de
//! gris et teintes saturées, patchs fixes (noir, blanc, R, V, B, gris 128,
//! jaune, cyan) puis bande semi-transparente (alpha 0 à 255).
//!
//! Régénération :
//! ```sh
//! PIXELITY_UPDATE_GOLDENS=1 cargo test -p pixelity-render-cpu --test pp2_psd_adjustments
//! cargo test -p pixelity-render-cpu --test pp2_psd_adjustments
//! ```

mod support;

use pixelity_core::{
    compose_document, linear_to_srgb_u8, AdjustmentOp, ColorProfile, ContentMap, ControlStore,
    DocModel, Frame, Rgba8,
};

use support::{frame_pixel, grid, Tolerance};

const SIZE: u32 = 128;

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

/// Patchs fixes de la bande `96..120` (un patch de 16 px par couleur).
const PATCH_ROW: u32 = 108;
const PATCH_BLACK: (u32, u32) = (8, PATCH_ROW);
const PATCH_WHITE: (u32, u32) = (24, PATCH_ROW);
const PATCH_RED: (u32, u32) = (40, PATCH_ROW);
const PATCH_GREEN: (u32, u32) = (56, PATCH_ROW);
const PATCH_BLUE: (u32, u32) = (72, PATCH_ROW);
const PATCH_GRAY: (u32, u32) = (88, PATCH_ROW);

fn pp2_mire(x: u32, y: u32) -> Rgba8 {
    if y < 32 {
        // Roue chromatique : teinte en x, valeur croissante en y.
        hsv_rgb(
            x as f32 * 360.0 / (SIZE - 1) as f32,
            0.90,
            0.20 + 0.78 * (y as f32 / 31.0),
        )
    } else if y < 64 {
        let t = x as f32 / (SIZE - 1) as f32;
        match (y - 32) / 8 {
            0 => Rgba8::lerp(Rgba8::rgb(18, 42, 92), Rgba8::rgb(242, 198, 86), t),
            1 => Rgba8::lerp(Rgba8::rgb(64, 168, 118), Rgba8::rgb(206, 58, 178), t),
            2 => Rgba8::rgb(
                (t * 255.0).round() as u8,
                ((1.0 - t) * 255.0).round() as u8,
                ((t * 0.5 + 0.25) * 255.0).round() as u8,
            ),
            _ => Rgba8::lerp(Rgba8::rgb(240, 236, 226), Rgba8::rgb(32, 28, 26), t),
        }
    } else if y < 96 {
        if x < 64 {
            let level = (x as f32 / 63.0 * 255.0).round() as u8;
            Rgba8::rgb(level, level, level)
        } else {
            hsv_rgb(
                (x - 64) as f32 * 360.0 / 63.0,
                0.78,
                0.25 + 0.72 * ((y - 64) as f32 / 31.0),
            )
        }
    } else if y < 120 {
        const PATCHES: [Rgba8; 8] = [
            Rgba8::rgb(0, 0, 0),
            Rgba8::rgb(255, 255, 255),
            Rgba8::rgb(255, 0, 0),
            Rgba8::rgb(0, 255, 0),
            Rgba8::rgb(0, 0, 255),
            Rgba8::rgb(128, 128, 128),
            Rgba8::rgb(255, 255, 0),
            Rgba8::rgb(0, 255, 255),
        ];
        PATCHES[((x / 16) as usize) % PATCHES.len()]
    } else {
        // Transparence : couleur saturée, alpha 0 à 255 (x = 0 transparent,
        // y = 120..127 ; un cas alpha = 1 en haut à gauche).
        let color = hsv_rgb(
            x as f32 * 360.0 / (SIZE - 1) as f32,
            0.85,
            0.30 + 0.65 * ((y - 120) as f32 / 7.0),
        );
        let alpha = if x < 8 {
            if y == 120 {
                0
            } else {
                1
            }
        } else {
            ((x - 8) * 255 / (SIZE - 9)).min(255) as u8
        };
        Rgba8::new(color.r, color.g, color.b, alpha)
    }
}

fn pp2_base_doc() -> DocModel {
    let mut content = ContentMap::new();
    content.set_raster("mire", grid(SIZE, SIZE, pp2_mire));
    let layers = [support::raster("mire")];
    support::adjustment_document(SIZE, SIZE, ColorProfile::Srgb, &layers, &content, &[], 1)
}

fn pp2_adjusted_doc(op: AdjustmentOp) -> DocModel {
    let mut content = ContentMap::new();
    content.set_raster("mire", grid(SIZE, SIZE, pp2_mire));
    let layers = [support::adjustment_layer("adj"), support::raster("mire")];
    let adjustments = vec![("adj".to_string(), op)];
    support::adjustment_document(
        SIZE,
        SIZE,
        ColorProfile::Srgb,
        &layers,
        &content,
        &adjustments,
        1,
    )
}

/// Compose le document ajusté, vérifie les garde-fous (couleurs, pixels
/// modifiés, alpha et transparence) puis compare/écrit le golden `name`.
fn check_pp2(name: &str, op: AdjustmentOp, min_colors: usize, min_changed: usize) -> Frame {
    assert!(
        !op.is_neutral(),
        "golden `{name}` : l'opérateur PSD résolu ne doit pas être neutre"
    );
    let base_frame = compose_document(&pp2_base_doc());
    let frame = compose_document(&pp2_adjusted_doc(op));
    let colors = support::distinct_colors(&frame);
    assert!(
        colors >= min_colors,
        "golden `{name}` trop uniforme : {colors} couleurs distinctes (< {min_colors})"
    );
    let changed = support::changed_pixels(&base_frame, &frame);
    assert!(
        changed >= min_changed,
        "golden `{name}` : seulement {changed} pixel(s) modifié(s) (< {min_changed})"
    );
    for (index, (before, after)) in base_frame
        .pixels
        .chunks_exact(4)
        .zip(frame.pixels.chunks_exact(4))
        .enumerate()
    {
        assert_eq!(
            before[3], after[3],
            "golden `{name}` : alpha modifié au pixel {index}"
        );
        if before[3] == 0 {
            assert_eq!(
                before, after,
                "golden `{name}` : pixel transparent {index} modifié"
            );
        }
    }
    support::check_golden(name, &frame, Tolerance::PERCEPTUAL);
    frame
}

fn assert_rgb_near(actual: Rgba8, expected: Rgba8, tolerance: i32, label: &str) {
    assert_eq!(
        actual.a, expected.a,
        "{label} : alpha attendu {}, obtenu {}",
        expected.a, actual.a
    );
    let channels = [
        ("R", actual.r, expected.r),
        ("V", actual.g, expected.g),
        ("B", actual.b, expected.b),
    ];
    for (name, got, want) in channels {
        assert!(
            (got as i32 - want as i32).abs() <= tolerance,
            "{label} : canal {name} attendu {want} ±{tolerance}, obtenu {got} ({actual:?} vs {expected:?})"
        );
    }
}

#[test]
fn pp2_psd_curves_multicanaux_golden() {
    let op = support::adjustment_op("curves", "adj:test", |controls| {
        controls.set_choice("adj:test", "interpolation", "Monotone");
        // Composite RGB : léger contraste en S.
        for (index, (x, y)) in [(0.0, 0.0), (0.5, 0.58), (1.0, 1.0)].iter().enumerate() {
            controls.set_number("adj:test", &format!("psd.curves.rgb.{index}.x"), *x);
            controls.set_number("adj:test", &format!("psd.curves.rgb.{index}.y"), *y);
        }
        // Rouge : compression [0,08 ; 0,92] (points extrêmes).
        controls.set_number("adj:test", "psd.curves.red.0.x", 0.0);
        controls.set_number("adj:test", "psd.curves.red.0.y", 0.08);
        controls.set_number("adj:test", "psd.curves.red.1.x", 1.0);
        controls.set_number("adj:test", "psd.curves.red.1.y", 0.92);
        // Vert : assombrissement des tons moyens.
        controls.set_number("adj:test", "psd.curves.green.0.x", 0.0);
        controls.set_number("adj:test", "psd.curves.green.0.y", 0.0);
        controls.set_number("adj:test", "psd.curves.green.1.x", 0.5);
        controls.set_number("adj:test", "psd.curves.green.1.y", 0.42);
        controls.set_number("adj:test", "psd.curves.green.2.x", 1.0);
        controls.set_number("adj:test", "psd.curves.green.2.y", 1.0);
        // Bleu : relèvement des noirs à 0,15.
        controls.set_number("adj:test", "psd.curves.blue.0.x", 0.0);
        controls.set_number("adj:test", "psd.curves.blue.0.y", 0.15);
        controls.set_number("adj:test", "psd.curves.blue.1.x", 1.0);
        controls.set_number("adj:test", "psd.curves.blue.1.y", 1.0);
    });
    let frame = check_pp2("pp2_psd_curves", op, 800, 10_000);

    // Aux points extrêmes (entrée 0 ou 1), les courbes sont exactes dans
    // l'espace sRGB encodé : composite 1→1, rouge 1→0,92 / 0→0,08, vert
    // 0→0 / 1→1, bleu 0→0,15 / 1→1.
    assert_rgb_near(
        frame_pixel(&frame, PATCH_RED.0, PATCH_RED.1),
        Rgba8::rgb(
            (0.92f32 * 255.0).round() as u8,
            0,
            (0.15f32 * 255.0).round() as u8,
        ),
        1,
        "patch rouge",
    );
    assert_rgb_near(
        frame_pixel(&frame, PATCH_GREEN.0, PATCH_GREEN.1),
        Rgba8::rgb(
            (0.08f32 * 255.0).round() as u8,
            255,
            (0.15f32 * 255.0).round() as u8,
        ),
        1,
        "patch vert",
    );
    assert_rgb_near(
        frame_pixel(&frame, PATCH_BLUE.0, PATCH_BLUE.1),
        Rgba8::rgb((0.08f32 * 255.0).round() as u8, 0, 255),
        1,
        "patch bleu",
    );
    assert_rgb_near(
        frame_pixel(&frame, PATCH_BLACK.0, PATCH_BLACK.1),
        Rgba8::rgb(
            (0.08f32 * 255.0).round() as u8,
            0,
            (0.15f32 * 255.0).round() as u8,
        ),
        1,
        "patch noir",
    );
    assert_rgb_near(
        frame_pixel(&frame, PATCH_WHITE.0, PATCH_WHITE.1),
        Rgba8::rgb((0.92f32 * 255.0).round() as u8, 255, 255),
        1,
        "patch blanc",
    );
}

#[test]
fn pp2_psd_levels_composite_et_canaux_golden() {
    let op = support::adjustment_op("levels", "adj:test", |controls| {
        // Composite RGB puis enregistrement propre à chaque canal.
        controls.set_number("adj:test", "psd.levels.rgb.inBlack", 0.05);
        controls.set_number("adj:test", "psd.levels.rgb.inWhite", 0.95);
        controls.set_number("adj:test", "psd.levels.rgb.gamma", 1.25);
        controls.set_number("adj:test", "psd.levels.rgb.outBlack", 0.02);
        controls.set_number("adj:test", "psd.levels.rgb.outWhite", 0.98);
        controls.set_number("adj:test", "psd.levels.red.inBlack", 0.10);
        controls.set_number("adj:test", "psd.levels.red.inWhite", 0.85);
        controls.set_number("adj:test", "psd.levels.red.gamma", 1.0);
        controls.set_number("adj:test", "psd.levels.red.outBlack", 0.05);
        controls.set_number("adj:test", "psd.levels.red.outWhite", 0.95);
        controls.set_number("adj:test", "psd.levels.green.gamma", 1.4);
        controls.set_number("adj:test", "psd.levels.blue.inWhite", 0.80);
        controls.set_number("adj:test", "psd.levels.blue.gamma", 0.80);
        controls.set_number("adj:test", "psd.levels.blue.outWhite", 0.90);
    });
    let frame = check_pp2("pp2_psd_levels", op, 800, 10_000);

    // Blanc linéaire (1,1,1) : composite → 0,98 ; rouge → 0,95 ; vert
    // 0,98^(1/1,4) ; bleu → 0,90 (la valeur 0,98 dépasse inWhite = 0,80,
    // donc t = 1). Les niveaux PSD travaillent en linéaire.
    let expected_white = Rgba8::rgb(
        linear_to_srgb_u8(0.95),
        linear_to_srgb_u8(0.98f32.powf(1.0 / 1.4)),
        linear_to_srgb_u8(0.90),
    );
    assert_rgb_near(
        frame_pixel(&frame, PATCH_WHITE.0, PATCH_WHITE.1),
        expected_white,
        1,
        "niveaux PSD : blanc",
    );
    // Un gris moyen est étiré par le composite et les canaux séparément :
    // le rouge reste sous le vert/bleu (outBlack rouge plus élevé compensé
    // par inBlack 0,10, mais gamma vert 1,4 éclaircit les tons moyens).
    let gray = frame_pixel(&frame, PATCH_GRAY.0, PATCH_GRAY.1);
    assert!(
        gray.r != gray.g || gray.g != gray.b || gray.r != 128,
        "niveaux PSD : le gris moyen doit être transformé : {gray:?}"
    );
}

#[test]
fn pp2_psd_hsl_maitre_et_plages_golden() {
    let op = support::adjustment_op("hsl", "adj:test", |controls| {
        controls.set_number("adj:test", "psd.hsl.master.hue", 10.0);
        controls.set_number("adj:test", "psd.hsl.master.saturation", -0.12);
        controls.set_number("adj:test", "psd.hsl.master.luminance", 0.04);
        // Plages chromatiques : verts et bleus (teinte, saturation, luminance).
        controls.set_number("adj:test", "psd.hsl.greens.hue", 35.0);
        controls.set_number("adj:test", "psd.hsl.greens.saturation", -0.18);
        controls.set_number("adj:test", "psd.hsl.greens.luminance", 0.06);
        controls.set_number("adj:test", "psd.hsl.blues.hue", -22.0);
        controls.set_number("adj:test", "psd.hsl.blues.saturation", 0.28);
        controls.set_number("adj:test", "psd.hsl.blues.luminance", -0.05);
    });
    let frame = check_pp2("pp2_psd_hsl", op, 800, 10_000);

    // Le gris 128 a une teinte 0°, hors de portée des plages verts/bleus :
    // seul le maître s'applique. La luminance HSL 0,04 élève l encodé de
    // 0,50196 à 0,50196 + 0,04 × 0,49804 = 0,52188, soit 133,08/255.
    let expected_gray = (0.501_960_8_f32 + 0.04 * (1.0 - 0.501_960_8_f32)) * 255.0;
    let expected_gray = expected_gray.round() as u8;
    assert_rgb_near(
        frame_pixel(&frame, PATCH_GRAY.0, PATCH_GRAY.1),
        Rgba8::rgb(expected_gray, expected_gray, expected_gray),
        1,
        "HSL PSD : gris maître",
    );
    let red = frame_pixel(&frame, PATCH_RED.0, PATCH_RED.1);
    let green = frame_pixel(&frame, PATCH_GREEN.0, PATCH_GREEN.1);
    let blue = frame_pixel(&frame, PATCH_BLUE.0, PATCH_BLUE.1);
    assert!(
        green.g > green.r && green.g > green.b,
        "HSL PSD : le vert doit rester dominant : {green:?}"
    );
    assert!(
        blue.b > blue.r && blue.b > blue.g,
        "HSL PSD : le bleu doit rester dominant : {blue:?}"
    );
    assert!(
        red.r > red.g && red.r > red.b,
        "HSL PSD : le rouge doit rester dominant : {red:?}"
    );
}

#[test]
fn pp2_psd_mixer_matrice_golden() {
    // Matrice 3×3 : sortie R = 0,72 R + 0,22 V + 0,06 B, etc.
    let op = support::adjustment_op("channelMixer", "adj:test", |controls| {
        controls.set_number("adj:test", "psd.mixer.red.red", 0.72);
        controls.set_number("adj:test", "psd.mixer.red.green", 0.22);
        controls.set_number("adj:test", "psd.mixer.red.blue", 0.06);
        controls.set_number("adj:test", "psd.mixer.green.red", 0.05);
        controls.set_number("adj:test", "psd.mixer.green.green", 0.88);
        controls.set_number("adj:test", "psd.mixer.green.blue", 0.07);
        controls.set_number("adj:test", "psd.mixer.blue.red", 0.0);
        controls.set_number("adj:test", "psd.mixer.blue.green", 0.18);
        controls.set_number("adj:test", "psd.mixer.blue.blue", 0.82);
    });
    let frame = check_pp2("pp2_psd_mixer_matrice", op, 800, 10_000);

    let expected_from_primary = |r: f32, g: f32, b: f32| {
        Rgba8::rgb(
            linear_to_srgb_u8(0.72 * r + 0.22 * g + 0.06 * b),
            linear_to_srgb_u8(0.05 * r + 0.88 * g + 0.07 * b),
            linear_to_srgb_u8(0.18 * g + 0.82 * b),
        )
    };
    assert_rgb_near(
        frame_pixel(&frame, PATCH_RED.0, PATCH_RED.1),
        expected_from_primary(1.0, 0.0, 0.0),
        1,
        "mélangeur PSD : rouge",
    );
    assert_rgb_near(
        frame_pixel(&frame, PATCH_GREEN.0, PATCH_GREEN.1),
        expected_from_primary(0.0, 1.0, 0.0),
        1,
        "mélangeur PSD : vert",
    );
    assert_rgb_near(
        frame_pixel(&frame, PATCH_BLUE.0, PATCH_BLUE.1),
        expected_from_primary(0.0, 0.0, 1.0),
        1,
        "mélangeur PSD : bleu",
    );
    // Les lignes somment à 1 : le blanc reste blanc.
    assert_rgb_near(
        frame_pixel(&frame, PATCH_WHITE.0, PATCH_WHITE.1),
        Rgba8::rgb(255, 255, 255),
        1,
        "mélangeur PSD : blanc",
    );
}

#[test]
fn pp2_psd_mixer_monochrome_golden() {
    let op = support::adjustment_op("channelMixer", "adj:test", |controls| {
        controls.set_number("adj:test", "psd.mixer.monochrome", 1.0);
        controls.set_number("adj:test", "psd.mixer.gray.red", 0.40);
        controls.set_number("adj:test", "psd.mixer.gray.green", 0.45);
        controls.set_number("adj:test", "psd.mixer.gray.blue", 0.15);
    });
    let frame = check_pp2("pp2_psd_mixer_monochrome", op, 200, 10_000);

    let expected = |gray: f32| {
        let level = linear_to_srgb_u8(gray);
        Rgba8::rgb(level, level, level)
    };
    assert_rgb_near(
        frame_pixel(&frame, PATCH_RED.0, PATCH_RED.1),
        expected(0.40),
        1,
        "monochrome PSD : rouge",
    );
    assert_rgb_near(
        frame_pixel(&frame, PATCH_GREEN.0, PATCH_GREEN.1),
        expected(0.45),
        1,
        "monochrome PSD : vert",
    );
    assert_rgb_near(
        frame_pixel(&frame, PATCH_BLUE.0, PATCH_BLUE.1),
        expected(0.15),
        1,
        "monochrome PSD : bleu",
    );
    assert_rgb_near(
        frame_pixel(&frame, PATCH_WHITE.0, PATCH_WHITE.1),
        Rgba8::rgb(255, 255, 255),
        1,
        "monochrome PSD : blanc (0,40 + 0,45 + 0,15 = 1)",
    );
}

#[test]
fn pp2_psd_color_balance_golden() {
    let op = support::adjustment_op("colorBalance", "adj:test", |controls| {
        controls.set_number("adj:test", "psd.colorBalance.shadows.cyanRed", 0.35);
        controls.set_number("adj:test", "psd.colorBalance.shadows.magentaGreen", -0.15);
        controls.set_number("adj:test", "psd.colorBalance.shadows.yellowBlue", 0.10);
        controls.set_number("adj:test", "psd.colorBalance.midtones.cyanRed", -0.10);
        controls.set_number("adj:test", "psd.colorBalance.midtones.magentaGreen", 0.20);
        controls.set_number("adj:test", "psd.colorBalance.midtones.yellowBlue", 0.15);
        controls.set_number("adj:test", "psd.colorBalance.highlights.cyanRed", 0.15);
        controls.set_number("adj:test", "psd.colorBalance.highlights.magentaGreen", 0.10);
        controls.set_number("adj:test", "psd.colorBalance.highlights.yellowBlue", -0.25);
        controls.set_number("adj:test", "psd.colorBalance.preserveLuminosity", 1.0);
    });
    let frame = check_pp2("pp2_psd_color_balance", op, 800, 10_000);

    // Le noir a une luminance nulle : la compensation de luminosité annule
    // les décalages des ombres, le pixel reste noir.
    assert_eq!(
        frame_pixel(&frame, PATCH_BLACK.0, PATCH_BLACK.1),
        Rgba8::rgb(0, 0, 0),
        "étalonnage PSD : le noir doit rester noir avec préservation de luminosité"
    );
    // Sur un gris moyen non écrêté, la luminance linéaire est conservée par
    // la compensation (l'écart résiduel vient de la quantification 8 bits).
    let luma = |pixel: Rgba8| {
        let linear = pixel.to_linear_premultiplied();
        0.2126 * linear.r + 0.7152 * linear.g + 0.0722 * linear.b
    };
    let base_gray = Rgba8::rgb(128, 128, 128);
    let adjusted_gray = frame_pixel(&frame, PATCH_GRAY.0, PATCH_GRAY.1);
    assert!(
        (luma(base_gray) - luma(adjusted_gray)).abs() < 0.01,
        "étalonnage PSD : luminance non conservée ({:.4} vs {:.4})",
        luma(base_gray),
        luma(adjusted_gray)
    );
}

#[test]
fn pp2_psd_bw_six_plages_golden() {
    let op = support::adjustment_op("monochrome", "adj:test", |controls| {
        controls.set_number("adj:test", "psd.bw.red", 0.35);
        controls.set_number("adj:test", "psd.bw.yellow", 0.20);
        controls.set_number("adj:test", "psd.bw.green", 0.15);
        controls.set_number("adj:test", "psd.bw.cyan", -0.10);
        controls.set_number("adj:test", "psd.bw.blue", -0.25);
        controls.set_number("adj:test", "psd.bw.magenta", 0.10);
    });
    let frame = check_pp2("pp2_psd_bw", op, 100, 10_000);

    // Gris 128 : teinte neutre, aucune plage chromatique ne s'applique, le
    // gris de base (luma linéaire) est restitué.
    assert_rgb_near(
        frame_pixel(&frame, PATCH_GRAY.0, PATCH_GRAY.1),
        Rgba8::rgb(128, 128, 128),
        1,
        "noir et blanc PSD : gris",
    );
    // Rouge pur : luma linéaire 0,2126 + 0,35 × 0,5 = 0,3876, gris neutre.
    let red_level = linear_to_srgb_u8(0.2126 + 0.35 * 0.5);
    assert_rgb_near(
        frame_pixel(&frame, PATCH_RED.0, PATCH_RED.1),
        Rgba8::rgb(red_level, red_level, red_level),
        1,
        "noir et blanc PSD : rouge",
    );
    // Vert pur : luma linéaire 0,7152 + 0,15 × 0,5 = 0,7902.
    let green_level = linear_to_srgb_u8(0.7152 + 0.15 * 0.5);
    assert_rgb_near(
        frame_pixel(&frame, PATCH_GREEN.0, PATCH_GREEN.1),
        Rgba8::rgb(green_level, green_level, green_level),
        1,
        "noir et blanc PSD : vert",
    );
    // Bleu pur : luma linéaire 0,0722 - 0,25 × 0,5 = -0,0528 borné à 0.
    assert_rgb_near(
        frame_pixel(&frame, PATCH_BLUE.0, PATCH_BLUE.1),
        Rgba8::rgb(0, 0, 0),
        1,
        "noir et blanc PSD : bleu (curseur négatif borné)",
    );
}

type Config = fn(&mut ControlStore);

fn minimal_curves(controls: &mut ControlStore) {
    controls.set_number("adj:test", "psd.curves.rgb.0.x", 0.0);
    controls.set_number("adj:test", "psd.curves.rgb.0.y", 0.75);
    controls.set_number("adj:test", "psd.curves.rgb.1.x", 1.0);
    controls.set_number("adj:test", "psd.curves.rgb.1.y", 0.25);
}

fn minimal_levels(controls: &mut ControlStore) {
    controls.set_number("adj:test", "psd.levels.rgb.inWhite", 0.60);
}

fn minimal_hsl(controls: &mut ControlStore) {
    controls.set_number("adj:test", "psd.hsl.master.saturation", -0.50);
}

fn minimal_mixer(controls: &mut ControlStore) {
    controls.set_number("adj:test", "psd.mixer.red.green", 1.0);
}

fn minimal_color_balance(controls: &mut ControlStore) {
    controls.set_number("adj:test", "psd.colorBalance.shadows.cyanRed", 0.50);
}

fn minimal_bw(controls: &mut ControlStore) {
    controls.set_number("adj:test", "psd.bw.red", 0.50);
}

#[test]
fn pp2_psd_operateurs_reconnus_et_non_neutres() {
    // Chaque famille `psd.*` est résolue depuis le `ControlStore` (propriétaire
    // `adj:test`) et produit un opérateur non neutre qui modifie réellement
    // l'image par rapport au défaut du descripteur (neutre sauf monochrome,
    // dont le défaut reste un gris non réglé).
    let families: [(&str, &str, Config); 6] = [
        ("curves", "psd.curves.*", minimal_curves),
        ("levels", "psd.levels.*", minimal_levels),
        ("hsl", "psd.hsl.*", minimal_hsl),
        ("channelMixer", "psd.mixer.*", minimal_mixer),
        ("colorBalance", "psd.colorBalance.*", minimal_color_balance),
        ("monochrome", "psd.bw.*", minimal_bw),
    ];
    let base_frame = compose_document(&pp2_base_doc());
    for (id, prefix, configure) in families {
        let psd_op = support::adjustment_op(id, "adj:test", configure);
        assert!(
            !psd_op.is_neutral(),
            "{id} : les contrôles {prefix} doivent être reconnus et non neutres"
        );
        let default_op = support::adjustment_op(id, "adj:test", |_| {});
        let psd_frame = compose_document(&pp2_adjusted_doc(psd_op));
        let default_frame = compose_document(&pp2_adjusted_doc(default_op));
        let changed_from_default = support::changed_pixels(&default_frame, &psd_frame);
        assert!(
            changed_from_default >= 64,
            "{id} : {prefix} n'ont modifié que {changed_from_default} pixel(s) par rapport au défaut"
        );
        // Les réglages PSD restent bornés dans l'image et préservent l'alpha.
        for (index, (before, after)) in base_frame
            .pixels
            .chunks_exact(4)
            .zip(psd_frame.pixels.chunks_exact(4))
            .enumerate()
        {
            assert_eq!(before[3], after[3], "{id} : alpha modifié au pixel {index}");
            if before[3] == 0 {
                assert_eq!(before, after, "{id} : pixel transparent {index} modifié");
            }
        }
        if id != "monochrome" {
            let changed_from_base = support::changed_pixels(&base_frame, &psd_frame);
            assert!(
                changed_from_base >= 64,
                "{id} : seulement {changed_from_base} pixel(s) modifié(s) vs base"
            );
        }
    }

    // Contrôle négatif : les clés `psd.*` appartiennent au propriétaire
    // `adj:test` ; un autre propriétaire ne doit pas les lire.
    let mut controls = ControlStore::new();
    minimal_levels(&mut controls);
    let info = pixelity_core::descriptor("levels").expect("descripteur levels");
    let info = pixelity_core::AdjustmentInfo::new(info.id, info.name, info.category, info.summary);
    let other_owner = AdjustmentOp::resolve(&info, "adj:autre", &controls);
    assert!(
        other_owner.is_neutral(),
        "les contrôles psd.levels.* ne doivent pas fuiter vers un autre propriétaire"
    );
}
