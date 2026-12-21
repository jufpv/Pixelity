//! Tests d'intégration colorimétrie M5 : ICC, transformations lcms2 et
//! comparaison ΔE00 avec l'implémentation pure de `pixelity-core`.

use pixelity_app::ports::{ColorEngine, DecodedImage, IccProfile};
use pixelity_color::{
    convert_rgba8, icc_bytes, transform_rgba8, ColorProfile, LcmsColorEngine, ProfileId,
};
use pixelity_core::{compare_images, linear_to_srgb_u8};

fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> [u8; 3] {
    let h = (hue.rem_euclid(360.0)) / 60.0;
    let c = value * saturation;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = value - c;
    let (r, g, b) = match h.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Corpus synthétique d'environ 1000 pixels : roue chromatique 16×16 (256),
/// cube RVB 8×8×8 (512) et dégradés (256) = 1024 pixels opaques.
fn synthetic_corpus() -> Vec<u8> {
    let mut pixels = Vec::with_capacity((256 + 512 + 256) * 4);
    let mut push = |r: u8, g: u8, b: u8| {
        pixels.extend_from_slice(&[r, g, b, 255]);
    };
    // Roue chromatique : teinte en x, valeur en y.
    for y in 0..16 {
        for x in 0..16 {
            let [r, g, b] = hsv_to_rgb(x as f32 * 360.0 / 16.0, 1.0, 0.25 + 0.75 * y as f32 / 15.0);
            push(r, g, b);
        }
    }
    // Cube RVB (mires).
    for r in 0..8 {
        for g in 0..8 {
            for b in 0..8 {
                push(
                    (r * 255 / 7) as u8,
                    (g * 255 / 7) as u8,
                    (b * 255 / 7) as u8,
                );
            }
        }
    }
    // Dégradés : rampant rouge, vert, bleu et thermique.
    for i in 0..64 {
        let v = (i * 255 / 63) as u8;
        push(v, 0, 255 - v);
    }
    for i in 0..64 {
        let v = (i * 255 / 63) as u8;
        push(255 - v, v, 255 - v);
    }
    for i in 0..64 {
        let v = (i * 255 / 63) as u8;
        push(v, v, 0);
    }
    for i in 0..64 {
        let v = (i * 255 / 63) as u8;
        push(v, 255 - v, 128);
    }
    assert_eq!(pixels.len(), 1024 * 4);
    pixels
}

/// Conversion pure de référence : décodage du profil vers le linéaire sRGB puis
/// ré-encodage sRGB 8 bits.
fn pure_to_srgb(pixels: &[u8], profile: ColorProfile) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len());
    for pixel in pixels.chunks_exact(4) {
        let [r, g, b] = profile.decode_rgb_to_linear_srgb(
            pixel[0] as f32 / 255.0,
            pixel[1] as f32 / 255.0,
            pixel[2] as f32 / 255.0,
        );
        out.extend_from_slice(&[
            linear_to_srgb_u8(r),
            linear_to_srgb_u8(g),
            linear_to_srgb_u8(b),
            pixel[3],
        ]);
    }
    out
}

#[test]
fn icc_bytes_valides_pour_les_cinq_profils() {
    assert_eq!(ColorProfile::ALL.len(), 5);
    let mut sizes = Vec::new();
    for profile in ColorProfile::ALL {
        let bytes = icc_bytes(profile).expect("profil ICC généré");
        assert!(
            bytes.len() >= 132,
            "{profile:?} trop petit : {}",
            bytes.len()
        );
        assert_eq!(&bytes[36..40], b"acsp", "{profile:?} sans signature acsp");
        let declared = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        assert_eq!(declared, bytes.len(), "{profile:?} taille déclarée");
        let color_space = &bytes[16..20];
        match profile {
            ColorProfile::Gray => assert_eq!(color_space, b"GRAY"),
            _ => assert_eq!(color_space, b"RGB "),
        }
        let tag_count = u32::from_be_bytes([bytes[128], bytes[129], bytes[130], bytes[131]]);
        assert!(tag_count >= 3, "{profile:?} tag_count={tag_count}");
        sizes.push(bytes.len());
        // Le profil doit être relisible par Little CMS.
        let parsed = lcms2::Profile::new_icc(&bytes).expect("ICC relisible");
        let expected_space = if profile == ColorProfile::Gray {
            lcms2::ColorSpaceSignature::GrayData
        } else {
            lcms2::ColorSpaceSignature::RgbData
        };
        assert_eq!(parsed.color_space(), expected_space);
    }
    assert!(sizes.iter().all(|&size| (300..100_000).contains(&size)));
}

#[test]
fn transformation_srgb_p3_srgb_dans_le_gamut() {
    let corpus = synthetic_corpus();
    let mut roundtrip =
        convert_rgba8(&corpus, ColorProfile::Srgb, ColorProfile::DisplayP3).expect("sRGB → P3");
    transform_rgba8(&mut roundtrip, ColorProfile::DisplayP3, ColorProfile::Srgb)
        .expect("P3 → sRGB");
    let metrics = compare_images(&corpus, &roundtrip).expect("métriques");
    println!(
        "sRGB→P3→sRGB: ΔE00 moyen={:.3} p95={:.3} max={:.3}",
        metrics.delta_e_mean, metrics.delta_e_p95, metrics.delta_e_max
    );
    assert_eq!(metrics.pixels, 1024);
    assert!(
        metrics.delta_e_mean <= 1.0,
        "ΔE00 moyen {:.3} > 1,0 (max {:.3})",
        metrics.delta_e_mean,
        metrics.delta_e_max
    );
    assert!(
        metrics.delta_e_max <= 3.0,
        "ΔE00 max {:.3} > 3,0",
        metrics.delta_e_max
    );
}

#[test]
fn corpus_synthetique_pure_contre_lcms2() {
    let corpus = synthetic_corpus();
    let profiles = [
        ColorProfile::Srgb,
        ColorProfile::DisplayP3,
        ColorProfile::AdobeRgb,
        ColorProfile::ProPhotoRgb,
    ];
    let mut report = Vec::new();
    for profile in profiles {
        let reference = pure_to_srgb(&corpus, profile);
        let mut lcms = corpus.clone();
        transform_rgba8(&mut lcms, profile, ColorProfile::Srgb).expect("conversion lcms2");
        let metrics = compare_images(&reference, &lcms).expect("métriques");
        report.push(format!(
            "{profile:?}: ΔE00 moyen={:.3} p95={:.3} max={:.3}",
            metrics.delta_e_mean, metrics.delta_e_p95, metrics.delta_e_max
        ));
        if !matches!(profile, ColorProfile::ProPhotoRgb) {
            assert!(
                metrics.delta_e_mean <= 1.0,
                "{profile:?} ΔE00 moyen {:.3} > 1,0 ({report:?})",
                metrics.delta_e_mean
            );
            assert!(
                metrics.delta_e_max <= 3.0,
                "{profile:?} ΔE00 max {:.3} > 3,0 ({report:?})",
                metrics.delta_e_max
            );
        }
    }
    println!("{}", report.join("\n"));
}

#[test]
fn prophoto_pure_contre_lcms2() {
    let corpus = synthetic_corpus();
    let reference = pure_to_srgb(&corpus, ColorProfile::ProPhotoRgb);
    let lcms = convert_rgba8(&corpus, ColorProfile::ProPhotoRgb, ColorProfile::Srgb)
        .expect("ProPhoto → sRGB");
    let metrics = compare_images(&reference, &lcms).expect("métriques");
    println!(
        "ProPhoto: ΔE00 moyen={:.3} p95={:.3} max={:.3}",
        metrics.delta_e_mean, metrics.delta_e_p95, metrics.delta_e_max
    );
    assert!(metrics.delta_e_mean <= 1.0, "{metrics:?}");
    assert!(metrics.delta_e_max <= 3.0, "{metrics:?}");
}

#[test]
fn alpha_et_pixels_transparents_preserves() {
    let source = vec![
        10, 20, 30, 0, // transparent
        255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 1, 128, 128, 128, 64,
    ];
    for (from, to) in [
        (ColorProfile::Srgb, ColorProfile::DisplayP3),
        (ColorProfile::DisplayP3, ColorProfile::Srgb),
        (ColorProfile::AdobeRgb, ColorProfile::Srgb),
        (ColorProfile::Srgb, ColorProfile::Gray),
        (ColorProfile::Gray, ColorProfile::Srgb),
    ] {
        let converted = convert_rgba8(&source, from, to).expect("conversion");
        assert_eq!(converted.len(), source.len());
        for (index, (before, after)) in source
            .chunks_exact(4)
            .zip(converted.chunks_exact(4))
            .enumerate()
        {
            assert_eq!(before[3], after[3], "{from:?}→{to:?} alpha pixel {index}");
            if before[3] == 0 {
                assert_eq!(before, after, "{from:?}→{to:?} pixel transparent {index}");
            }
        }
    }
}

#[test]
fn erreurs_et_identite() {
    let mut invalid = vec![1, 2, 3];
    let error = transform_rgba8(&mut invalid, ColorProfile::Srgb, ColorProfile::DisplayP3)
        .expect_err("longueur non multiple de 4");
    assert_eq!(error.code(), "invalid_length");
    assert!(error.to_string().contains("invalid_length"));
    let error = convert_rgba8(&invalid, ColorProfile::Srgb, ColorProfile::DisplayP3)
        .expect_err("longueur non multiple de 4");
    assert_eq!(error.code(), "invalid_length");

    let mut empty = Vec::new();
    transform_rgba8(&mut empty, ColorProfile::Srgb, ColorProfile::DisplayP3)
        .expect("tampon vide accepté");
    assert!(empty.is_empty());
    assert!(
        convert_rgba8(&[], ColorProfile::Srgb, ColorProfile::DisplayP3)
            .expect("vide")
            .is_empty()
    );

    let identity = vec![1, 2, 3, 4, 250, 200, 100, 0, 10, 20, 30, 255];
    let copy =
        convert_rgba8(&identity, ColorProfile::AdobeRgb, ColorProfile::AdobeRgb).expect("identité");
    assert_eq!(copy, identity);
}

#[test]
fn profil_id_alias_et_moteur_port() {
    let profile: ProfileId = ColorProfile::DisplayP3;
    assert_eq!(profile, ColorProfile::DisplayP3);

    let source = synthetic_corpus();
    let mut image = DecodedImage {
        width: 32,
        height: 32,
        pixels: source.clone(),
    };
    let destination = IccProfile {
        bytes: icc_bytes(ColorProfile::DisplayP3).expect("ICC P3"),
    };
    LcmsColorEngine::new()
        .transform(&mut image, &destination)
        .expect("transformation du port");
    assert_eq!(image.pixels.len(), source.len());
    for (before, after) in source.chunks_exact(4).zip(image.pixels.chunks_exact(4)) {
        assert_eq!(before[3], after[3], "alpha préservé par le moteur");
    }
    let mut direct = source.clone();
    transform_rgba8(&mut direct, ColorProfile::Srgb, ColorProfile::DisplayP3)
        .expect("conversion directe");
    // Le profil relu depuis l'ICC est quantifié en 16 bits : écart perceptuel nul.
    let metrics = compare_images(&direct, &image.pixels).expect("métriques moteur");
    assert!(
        metrics.delta_e_mean <= 0.1 && metrics.delta_e_max <= 1.0,
        "moteur vs direct : {metrics:?}"
    );

    let mut wrong = DecodedImage {
        width: 2,
        height: 2,
        pixels: vec![0; 12],
    };
    let error = LcmsColorEngine
        .transform(&mut wrong, &destination)
        .expect_err("dimensions incohérentes");
    assert_eq!(error.code, "invalid_image");

    let invalid_profile = IccProfile { bytes: vec![0; 64] };
    let mut image = DecodedImage {
        width: 1,
        height: 1,
        pixels: vec![1, 2, 3, 255],
    };
    let error = LcmsColorEngine
        .transform(&mut image, &invalid_profile)
        .expect_err("profil invalide");
    assert_eq!(error.code, "icc_parse");
}
