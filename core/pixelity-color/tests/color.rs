//! Tests d'intégration colorimétrie M5 : ICC, transformations lcms2 et
//! comparaison ΔE00 avec l'implémentation pure de `pixelity-core`.

use pixelity_app::ports::{ColorEngine, DecodedImage, IccProfile};
use pixelity_color::{
    convert_icc_rgba8, convert_rgba8, icc_bytes, transform_rgba8, ColorProfile, LcmsColorEngine,
    ProfileId,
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

/// Corpus synthétique élargi (2600 pixels) : roue chromatique 24×24 (576),
/// cube RVB 10×10×10 (1000), quatre dégradés de 128 (512), rampes de gris et
/// de teints de peau (2×128 = 256) et transparence 16×16 (256) avec alpha
/// nul, partiel et opaque. Tous les pixels sont RGBA8 non prémultipliés.
fn enlarged_corpus() -> Vec<u8> {
    let mut pixels = Vec::with_capacity(2600 * 4);
    let mut push = |r: u8, g: u8, b: u8, a: u8| {
        pixels.extend_from_slice(&[r, g, b, a]);
    };
    // Roue chromatique : teinte en x, valeur en y, saturation maximale.
    for y in 0..24u32 {
        for x in 0..24u32 {
            let [r, g, b] = hsv_to_rgb(
                x as f32 * 360.0 / 24.0,
                1.0,
                0.15 + 0.85 * (y as f32 / 23.0),
            );
            push(r, g, b, 255);
        }
    }
    // Cube RVB : 10 niveaux par canal de 0 à 255.
    for r in 0..10u32 {
        for g in 0..10u32 {
            for b in 0..10u32 {
                push(
                    (r * 255 / 9) as u8,
                    (g * 255 / 9) as u8,
                    (b * 255 / 9) as u8,
                    255,
                );
            }
        }
    }
    // Dégradés : rouge→bleu, vert→magenta, noir→jaune, cyan→rouge.
    for i in 0..128u32 {
        let v = (i * 255 / 127) as u8;
        push(v, 0, 255 - v, 255);
    }
    for i in 0..128u32 {
        let v = (i * 255 / 127) as u8;
        push(255 - v, v, 255 - v, 255);
    }
    for i in 0..128u32 {
        let v = (i * 255 / 127) as u8;
        push(v, v, 0, 255);
    }
    for i in 0..128u32 {
        let v = (i * 255 / 127) as u8;
        push(v, 255 - v, 128, 255);
    }
    // Rampe de gris.
    for i in 0..128u32 {
        let v = (i * 255 / 127) as u8;
        push(v, v, v, 255);
    }
    // Teints de peau clairs → foncés.
    for i in 0..128u32 {
        let t = i as f32 / 127.0;
        let r = (250.0 + (88.0 - 250.0) * t).round() as u8;
        let g = (214.0 + (56.0 - 214.0) * t).round() as u8;
        let b = (186.0 + (42.0 - 186.0) * t).round() as u8;
        push(r, g, b, 255);
    }
    // Transparence : ligne y = 0 entièrement transparente (couleurs variées),
    // cas alpha = 1, puis alpha partiel croissant jusqu'à 255.
    for y in 0..16u32 {
        for x in 0..16u32 {
            let [r, g, b] = hsv_to_rgb(
                x as f32 * 360.0 / 16.0,
                0.85,
                0.25 + 0.75 * (y as f32 / 15.0),
            );
            let alpha = if y == 0 {
                0
            } else if y == 1 && x == 0 {
                1
            } else {
                (x * 17) as u8
            };
            push(r, g, b, alpha);
        }
    }
    assert_eq!(pixels.len(), 2600 * 4);
    pixels
}

/// Référence pure vers sRGB qui laisse strictement inchangés les pixels
/// transparents, comme le chemin `lcms2`.
fn pure_to_srgb_alpha_aware(pixels: &[u8], profile: ColorProfile) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len());
    for pixel in pixels.chunks_exact(4) {
        if pixel[3] == 0 {
            out.extend_from_slice(pixel);
            continue;
        }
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

fn assert_alpha_and_transparence(
    source: &[u8],
    converted: &[u8],
    from: ColorProfile,
    to: ColorProfile,
) {
    assert_eq!(converted.len(), source.len());
    for (index, (before, after)) in source
        .chunks_exact(4)
        .zip(converted.chunks_exact(4))
        .enumerate()
    {
        assert_eq!(
            before[3], after[3],
            "{from:?}→{to:?} : alpha du pixel {index} modifié"
        );
        if before[3] == 0 {
            assert_eq!(
                before, after,
                "{from:?}→{to:?} : pixel transparent {index} modifié"
            );
        }
    }
}

#[test]
fn corpus_elargi_tous_profils_alpha_et_transparence() {
    let corpus = enlarged_corpus();
    let transparent = corpus.chunks_exact(4).filter(|pixel| pixel[3] == 0).count();
    let partial = corpus
        .chunks_exact(4)
        .filter(|pixel| pixel[3] > 0 && pixel[3] < 255)
        .count();
    assert!(
        transparent >= 30,
        "corpus élargi : {transparent} pixels transparents, 30 attendus"
    );
    assert!(
        partial >= 128,
        "corpus élargi : {partial} pixels à alpha partiel, 128 attendus"
    );

    // Toutes les paires ordonnées des 5 profils du catalogue (25 paires,
    // identité comprise) : dimensions, alpha, transparence et déterminisme.
    let mut changed_pairs = 0usize;
    for from in ColorProfile::ALL {
        for to in ColorProfile::ALL {
            let converted = convert_rgba8(&corpus, from, to)
                .unwrap_or_else(|error| panic!("{from:?}→{to:?} : {error}"));
            assert_alpha_and_transparence(&corpus, &converted, from, to);
            if from == to {
                assert_eq!(converted, corpus, "{from:?} : identité exacte attendue");
            } else {
                let differs = corpus
                    .chunks_exact(4)
                    .zip(converted.chunks_exact(4))
                    .any(|(before, after)| before != after);
                assert!(
                    differs,
                    "{from:?}→{to:?} : la conversion n'a modifié aucun pixel"
                );
                changed_pairs += 1;
            }
            // Deux conversions successives du même tampon donnent le même
            // résultat (déterminisme de `lcms2` et du chemin Gray pur).
            let again = convert_rgba8(&corpus, from, to).expect("seconde conversion");
            assert_eq!(converted, again, "{from:?}→{to:?} : non déterministe");
        }
    }
    assert_eq!(changed_pairs, 20);
}

#[test]
fn corpus_elargi_pure_contre_lcms2_et_metriques() {
    let corpus = enlarged_corpus();
    let mut report = Vec::new();
    for profile in ColorProfile::ALL {
        let reference = pure_to_srgb_alpha_aware(&corpus, profile);
        let lcms = convert_rgba8(&corpus, profile, ColorProfile::Srgb)
            .unwrap_or_else(|error| panic!("{profile:?}→sRGB : {error}"));
        assert_alpha_and_transparence(&corpus, &lcms, profile, ColorProfile::Srgb);
        let metrics = compare_images(&reference, &lcms).expect("métriques ΔE00");
        assert_eq!(
            metrics.pixels, 2600,
            "{profile:?} : nombre de pixels comparés"
        );
        report.push(format!(
            "{profile:?}: ΔE00 moyen={:.3} p95={:.3} max={:.3}",
            metrics.delta_e_mean, metrics.delta_e_p95, metrics.delta_e_max
        ));
        // Seuils documentés repris du corpus M5 (ΔE00 moyen ≤ 1,0 et max
        // ≤ 3,0) : l'écart entre la conversion pure (f32) et Little CMS
        // (16 bits internes) provient uniquement de la quantification.
        // ProPhoto RGB est également borné, le corpus élargi confirmant
        // l'absence de dérive sur ses primaires hors sRGB.
        assert!(
            metrics.delta_e_mean <= 1.0,
            "{profile:?} ΔE00 moyen {:.3} > 1,0 ({})",
            metrics.delta_e_mean,
            report.join("; ")
        );
        assert!(
            metrics.delta_e_max <= 3.0,
            "{profile:?} ΔE00 max {:.3} > 3,0 ({})",
            metrics.delta_e_max,
            report.join("; ")
        );
    }
    println!("{}", report.join("\n"));
}

#[test]
fn corpus_elargi_aller_retour_par_prophoto() {
    let corpus = enlarged_corpus();
    let rgb_profiles = [
        ColorProfile::Srgb,
        ColorProfile::DisplayP3,
        ColorProfile::AdobeRgb,
        ColorProfile::ProPhotoRgb,
    ];
    let mut report = Vec::new();
    for profile in rgb_profiles {
        // ProPhoto RGB est le plus large : aucun écrêtage à l'aller, donc
        // l'aller-retour profil → ProPhoto → profil doit être quasi exact.
        let wide = convert_rgba8(&corpus, profile, ColorProfile::ProPhotoRgb)
            .unwrap_or_else(|error| panic!("{profile:?}→ProPhoto : {error}"));
        assert_alpha_and_transparence(&corpus, &wide, profile, ColorProfile::ProPhotoRgb);
        let back = convert_rgba8(&wide, ColorProfile::ProPhotoRgb, profile)
            .unwrap_or_else(|error| panic!("ProPhoto→{profile:?} : {error}"));
        assert_alpha_and_transparence(&corpus, &back, profile, profile);
        let metrics = compare_images(&corpus, &back).expect("métriques aller-retour");
        assert_eq!(metrics.pixels, 2600);
        report.push(format!(
            "{profile:?}↔ProPhotoRGB: ΔE00 moyen={:.3} p95={:.3} max={:.3}",
            metrics.delta_e_mean, metrics.delta_e_p95, metrics.delta_e_max
        ));
        assert!(
            metrics.delta_e_mean <= 1.0,
            "{profile:?}↔ProPhoto ΔE00 moyen {:.3} > 1,0 ({})",
            metrics.delta_e_mean,
            report.join("; ")
        );
        assert!(
            metrics.delta_e_max <= 3.0,
            "{profile:?}↔ProPhoto ΔE00 max {:.3} > 3,0 ({})",
            metrics.delta_e_max,
            report.join("; ")
        );
    }
    println!("{}", report.join("\n"));
}

#[test]
fn corpus_elargi_convert_icc_aller_retour_et_catalogue() {
    let corpus = enlarged_corpus();
    for profile in [
        ColorProfile::DisplayP3,
        ColorProfile::AdobeRgb,
        ColorProfile::ProPhotoRgb,
    ] {
        let icc = icc_bytes(profile).expect("ICC du catalogue");
        // Image sRGB encodée dans le profil source (toutes les couleurs sont
        // dans le gamut sRGB, donc réversibles sans écrêtage) : elle sert de
        // corpus RGBA8 large au chemin ICC arbitraire.
        let encoded = convert_rgba8(&corpus, ColorProfile::Srgb, profile)
            .unwrap_or_else(|error| panic!("sRGB→{profile:?} : {error}"));
        assert_alpha_and_transparence(&corpus, &encoded, ColorProfile::Srgb, profile);

        let via_icc = convert_icc_rgba8(&encoded, &icc, ColorProfile::Srgb)
            .unwrap_or_else(|error| panic!("ICC {profile:?}→sRGB : {error}"));
        assert_alpha_and_transparence(&encoded, &via_icc, profile, ColorProfile::Srgb);
        let reference = convert_rgba8(&encoded, profile, ColorProfile::Srgb)
            .unwrap_or_else(|error| panic!("catalogue {profile:?}→sRGB : {error}"));
        let direct = compare_images(&reference, &via_icc).expect("métriques ICC vs catalogue");
        assert_eq!(direct.pixels, 2600);
        println!(
            "ICC {profile:?} vs catalogue: ΔE00 moyen={:.3} max={:.3}",
            direct.delta_e_mean, direct.delta_e_max
        );
        assert!(
            direct.delta_e_mean <= 0.1 && direct.delta_e_max <= 1.0,
            "ICC {profile:?} vs convert_rgba8 catalogue : {direct:?}"
        );

        // Retour au profil d'origine par le catalogue (l'API ICC est
        // unidirectionnelle) : l'image d'origine doit être retrouvée.
        let back = convert_rgba8(&via_icc, ColorProfile::Srgb, profile)
            .unwrap_or_else(|error| panic!("sRGB→{profile:?} retour : {error}"));
        assert_alpha_and_transparence(&encoded, &back, profile, profile);
        let roundtrip = compare_images(&encoded, &back).expect("métriques aller-retour ICC");
        println!(
            "ICC {profile:?}→sRGB→{profile:?}: ΔE00 moyen={:.3} p95={:.3} max={:.3}",
            roundtrip.delta_e_mean, roundtrip.delta_e_p95, roundtrip.delta_e_max
        );
        assert!(
            roundtrip.delta_e_mean <= 1.0,
            "aller-retour ICC {profile:?} : ΔE00 moyen {:.3} > 1,0",
            roundtrip.delta_e_mean
        );
        assert!(
            roundtrip.delta_e_max <= 3.0,
            "aller-retour ICC {profile:?} : ΔE00 max {:.3} > 3,0",
            roundtrip.delta_e_max
        );

        // Le résultat ICC doit aussi se comparer au corpus sRGB d'origine.
        let original = compare_images(&corpus, &via_icc).expect("métriques vs corpus");
        assert!(
            original.delta_e_mean <= 1.0 && original.delta_e_max <= 3.0,
            "ICC {profile:?}→sRGB vs corpus d'origine : {original:?}"
        );
    }
}

#[test]
fn conversion_icc_arbitraire_vers_catalogue() {
    // Un ICC P3 fourni en octets bruts doit donner le même résultat que la
    // conversion P3 → sRGB du catalogue, en préservant l'alpha et les pixels
    // transparents.
    let p3_icc = pixelity_color::icc_bytes(pixelity_color::ColorProfile::DisplayP3).unwrap();
    let pixels = vec![
        200, 40, 80, 255, 60, 180, 240, 128, 12, 34, 56, 0, 250, 250, 250, 64,
    ];
    let from_icc =
        pixelity_color::convert_icc_rgba8(&pixels, &p3_icc, pixelity_color::ColorProfile::Srgb)
            .expect("ICC P3 valide");
    let reference = pixelity_color::convert_rgba8(
        &pixels,
        pixelity_color::ColorProfile::DisplayP3,
        pixelity_color::ColorProfile::Srgb,
    )
    .expect("conversion catalogue");
    assert_eq!(from_icc, reference);
    for (converted, source) in from_icc.chunks_exact(4).zip(pixels.chunks_exact(4)) {
        assert_eq!(converted[3], source[3]);
        if source[3] == 0 {
            assert_eq!(converted, source);
        }
    }

    // Erreurs typées : longueur invalide et ICC illisible.
    assert_eq!(
        pixelity_color::convert_icc_rgba8(&[1, 2, 3], &p3_icc, pixelity_color::ColorProfile::Srgb)
            .unwrap_err()
            .code,
        "invalid_length"
    );
    assert_eq!(
        pixelity_color::convert_icc_rgba8(
            &pixels,
            b"pas un icc",
            pixelity_color::ColorProfile::Srgb
        )
        .unwrap_err()
        .code,
        "icc_parse"
    );
    assert!(
        pixelity_color::convert_icc_rgba8(&[], b"", pixelity_color::ColorProfile::Srgb)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn conversion_catalogue_vers_icc_arbitraire() {
    let corpus = enlarged_corpus();
    let mut report = Vec::new();
    for profile in [
        ColorProfile::DisplayP3,
        ColorProfile::AdobeRgb,
        ColorProfile::ProPhotoRgb,
    ] {
        let target_icc = icc_bytes(profile).expect("ICC cible");
        let converted =
            pixelity_color::convert_to_icc_rgba8(&corpus, ColorProfile::Srgb, &target_icc)
                .unwrap_or_else(|error| panic!("sRGB→ICC {profile:?} : {error}"));
        assert_alpha_and_transparence(&corpus, &converted, ColorProfile::Srgb, profile);
        let reference = convert_rgba8(&corpus, ColorProfile::Srgb, profile)
            .unwrap_or_else(|error| panic!("sRGB→{profile:?} catalogue : {error}"));
        let metrics = compare_images(&reference, &converted).expect("métriques ICC cible");
        assert_eq!(metrics.pixels, 2600);
        report.push(format!(
            "sRGB→ICC {profile:?}: ΔE00 moyen={:.3} p95={:.3} max={:.3}",
            metrics.delta_e_mean, metrics.delta_e_p95, metrics.delta_e_max
        ));
        assert!(
            metrics.delta_e_mean <= 0.1,
            "sRGB→ICC {profile:?} ΔE00 moyen {:.3} > 0,1",
            metrics.delta_e_mean
        );
        assert!(
            metrics.delta_e_max <= 1.0,
            "sRGB→ICC {profile:?} ΔE00 max {:.3} > 1,0",
            metrics.delta_e_max
        );
    }
    println!("{}", report.join("\n"));

    // Source Gray du catalogue : décodage pur vers sRGB puis ICC cible.
    let p3_icc = icc_bytes(ColorProfile::DisplayP3).expect("ICC P3");
    let gray = convert_rgba8(&corpus, ColorProfile::Srgb, ColorProfile::Gray).expect("sRGB→Gray");
    let gray_to_icc = pixelity_color::convert_to_icc_rgba8(&gray, ColorProfile::Gray, &p3_icc)
        .expect("Gray→ICC P3");
    assert_alpha_and_transparence(
        &gray,
        &gray_to_icc,
        ColorProfile::Gray,
        ColorProfile::DisplayP3,
    );
    let reference = convert_rgba8(&gray, ColorProfile::Gray, ColorProfile::DisplayP3)
        .expect("Gray→P3 catalogue");
    let metrics = compare_images(&reference, &gray_to_icc).expect("métriques Gray→ICC");
    println!(
        "Gray→ICC P3: ΔE00 moyen={:.3} p95={:.3} max={:.3}",
        metrics.delta_e_mean, metrics.delta_e_p95, metrics.delta_e_max
    );
    assert!(
        metrics.delta_e_mean <= 0.5 && metrics.delta_e_max <= 2.0,
        "Gray→ICC P3 vs catalogue : {metrics:?}"
    );
}

#[test]
fn conversion_icc_arbitraire_vers_icc_arbitraire() {
    let p3_icc = icc_bytes(ColorProfile::DisplayP3).expect("ICC P3");
    let adobe_icc = icc_bytes(ColorProfile::AdobeRgb).expect("ICC Adobe RGB");
    let corpus = enlarged_corpus();
    // Pixels étiquetés Display P3 (profil du catalogue) puis convertis vers un
    // ICC Adobe RGB brut : doit coïncider avec la conversion catalogue.
    let labeled_p3 =
        convert_rgba8(&corpus, ColorProfile::Srgb, ColorProfile::DisplayP3).expect("sRGB→P3");
    let via_icc = pixelity_color::convert_icc_to_icc_rgba8(&labeled_p3, &p3_icc, &adobe_icc)
        .expect("ICC P3→ICC Adobe RGB");
    assert_alpha_and_transparence(
        &labeled_p3,
        &via_icc,
        ColorProfile::DisplayP3,
        ColorProfile::AdobeRgb,
    );
    let reference = convert_rgba8(&labeled_p3, ColorProfile::DisplayP3, ColorProfile::AdobeRgb)
        .expect("P3→Adobe RGB catalogue");
    let metrics = compare_images(&reference, &via_icc).expect("métriques ICC→ICC");
    println!(
        "ICC P3→ICC Adobe RGB vs catalogue : ΔE00 moyen={:.3} p95={:.3} max={:.3}",
        metrics.delta_e_mean, metrics.delta_e_p95, metrics.delta_e_max
    );
    assert!(
        metrics.delta_e_mean <= 0.1 && metrics.delta_e_max <= 1.0,
        "ICC P3→ICC Adobe RGB vs catalogue : {metrics:?}"
    );

    // ICC source Gray brut → ICC cible RGB arbitraire.
    let gray_icc = icc_bytes(ColorProfile::Gray).expect("ICC Gray");
    let gray_pixels =
        convert_rgba8(&corpus, ColorProfile::Srgb, ColorProfile::Gray).expect("sRGB→Gray");
    let gray_to_p3 = pixelity_color::convert_icc_to_icc_rgba8(&gray_pixels, &gray_icc, &p3_icc)
        .expect("ICC Gray→ICC P3");
    assert_alpha_and_transparence(
        &gray_pixels,
        &gray_to_p3,
        ColorProfile::Gray,
        ColorProfile::DisplayP3,
    );
    let gray_reference = convert_rgba8(&gray_pixels, ColorProfile::Gray, ColorProfile::DisplayP3)
        .expect("Gray→P3 catalogue");
    let gray_metrics = compare_images(&gray_reference, &gray_to_p3).expect("métriques Gray ICC");
    assert!(
        gray_metrics.delta_e_mean <= 0.5 && gray_metrics.delta_e_max <= 2.0,
        "ICC Gray→ICC P3 vs catalogue : {gray_metrics:?}"
    );
}

#[test]
fn conversion_icc_arbitraire_erreurs_typees() {
    let p3_icc = icc_bytes(ColorProfile::DisplayP3).expect("ICC P3");
    pixelity_color::validate_icc(&p3_icc).expect("ICC valide");
    assert_eq!(
        pixelity_color::validate_icc(b"pas un icc")
            .unwrap_err()
            .code(),
        "icc_parse"
    );
    assert_eq!(
        pixelity_color::validate_icc(&[]).unwrap_err().code(),
        "icc_parse"
    );

    // Longueur non multiple de 4 prioritaire sur la validation ICC.
    assert_eq!(
        pixelity_color::convert_to_icc_rgba8(&[1, 2, 3], ColorProfile::Srgb, &p3_icc)
            .unwrap_err()
            .code(),
        "invalid_length"
    );
    assert_eq!(
        pixelity_color::convert_icc_to_icc_rgba8(&[1, 2, 3], &p3_icc, &p3_icc)
            .unwrap_err()
            .code(),
        "invalid_length"
    );
    assert_eq!(
        pixelity_color::convert_to_icc_rgba8(&[1, 2, 3, 255], ColorProfile::Srgb, b"pas un icc")
            .unwrap_err()
            .code(),
        "icc_parse"
    );
    assert_eq!(
        pixelity_color::convert_icc_to_icc_rgba8(&[1, 2, 3, 255], b"pas un icc", &p3_icc)
            .unwrap_err()
            .code(),
        "icc_parse"
    );
    assert_eq!(
        pixelity_color::convert_icc_to_icc_rgba8(&[1, 2, 3, 255], &p3_icc, b"pas un icc")
            .unwrap_err()
            .code(),
        "icc_parse"
    );
    // Un ICC invalide est refusé même sur un tampon vide ; un ICC valide
    // renvoie un tampon vide.
    assert_eq!(
        pixelity_color::convert_to_icc_rgba8(&[], ColorProfile::Srgb, b"pas un icc")
            .unwrap_err()
            .code(),
        "icc_parse"
    );
    assert!(
        pixelity_color::convert_to_icc_rgba8(&[], ColorProfile::Srgb, &p3_icc)
            .unwrap()
            .is_empty()
    );
    assert!(
        pixelity_color::convert_icc_to_icc_rgba8(&[], &p3_icc, &p3_icc)
            .unwrap()
            .is_empty()
    );
}
