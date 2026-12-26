//! Tests du support PSD : écriture RLE minimale, relecture, import et
//! robustesse sur des fichiers malformés.

use pixelity_core::{Fill, LayerKind, Rgba8};
use pixelity_io::{
    has_psd_extension, import_psd, is_psd_bytes, psd_to_pixelity, read_psd, write_psd, PsdDocument,
    PsdGradientInterpolation, PsdGradientKind, PsdImportOptions, PsdImportPolicy, PsdLayer,
    PsdLayerMask, PsdSectionDivider, PSD_SIGNATURE,
};

fn sample_document() -> PsdDocument {
    let width = 4u32;
    let height = 3u32;
    let mut composite = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let offset = ((y * width + x) * 4) as usize;
            composite[offset] = (x * 60) as u8;
            composite[offset + 1] = (y * 80) as u8;
            composite[offset + 2] = 40;
            composite[offset + 3] = 255;
        }
    }
    let mut layer_pixels = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let offset = ((y * width + x) * 4) as usize;
            layer_pixels[offset] = 200;
            layer_pixels[offset + 1] = (x * 50) as u8;
            layer_pixels[offset + 2] = (y * 60) as u8;
            layer_pixels[offset + 3] = if x == 0 && y == 0 { 128 } else { 255 };
        }
    }
    let mut layer = PsdLayer::new("Calque été — 日本語", width, height, layer_pixels);
    layer.opacity = 0.75;
    layer.blend = "Produit".to_string();
    layer.clipping = true;
    layer.lock_transparency = true;
    let mut document = PsdDocument::new(width, height, composite);
    document.layers.push(layer);
    document.icc_profile = Some(vec![0, 1, 2, 3, 4, 5]);
    document.resolution = 144.0;
    document
}

#[test]
fn detection_extension_et_signature() {
    assert!(has_psd_extension("affiche.PSD"));
    assert!(!has_psd_extension("affiche.pixelity"));
    assert!(is_psd_bytes(b"8BPS\x00\x01"));
    assert!(!is_psd_bytes(b"PK\x03\x04"));
}

#[test]
fn export_minimal_en_tete_rgb_8_bits_et_ressources() {
    let document = sample_document();
    let bytes = write_psd(&document).unwrap();
    assert_eq!(&bytes[..4], PSD_SIGNATURE);
    assert_eq!(u16::from_be_bytes([bytes[4], bytes[5]]), 1);
    assert_eq!(&bytes[6..12], &[0u8; 6]);
    assert_eq!(u16::from_be_bytes([bytes[12], bytes[13]]), 3);
    assert_eq!(
        u32::from_be_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]),
        3
    );
    assert_eq!(
        u32::from_be_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]),
        4
    );
    assert_eq!(u16::from_be_bytes([bytes[22], bytes[23]]), 8);
    assert_eq!(u16::from_be_bytes([bytes[24], bytes[25]]), 3);
    assert!(!bytes.windows(4).all(|window| window == b"luni"));
    assert!(bytes.windows(4).any(|window| window == b"luni"));
}

#[test]
fn aller_retour_calque_nom_unicode_mode_opacite_et_pixels() {
    let document = sample_document();
    let bytes = write_psd(&document).unwrap();
    let parsed = read_psd(&bytes).unwrap();
    assert_eq!(
        (parsed.width, parsed.height),
        (document.width, document.height)
    );
    assert_eq!(parsed.version, 1);
    assert_eq!(parsed.channels, 3);
    assert_eq!(parsed.color_mode, 3);
    assert_eq!(parsed.bit_depth, 8);
    assert_eq!(parsed.resolution, 144.0);
    assert_eq!(parsed.icc_profile, Some(vec![0, 1, 2, 3, 4, 5]));
    assert_eq!(parsed.layers.len(), 1);
    let layer = &parsed.layers[0];
    assert_eq!(layer.name, "Calque été — 日本語");
    assert_eq!((layer.left, layer.top), (0, 0));
    assert_eq!((layer.width, layer.height), (4, 3));
    assert_eq!(layer.pixels, document.layers[0].pixels);
    assert_eq!((layer.opacity * 255.0).round() as u8, 191);
    assert_eq!(layer.blend, "Produit");
    assert!(layer.visible);
    assert!(layer.clipping);
    assert!(layer.lock_transparency);
    assert_eq!(parsed.composite, document.composite);
}

#[test]
fn calques_multiples_decalage_visibilite_et_masque() {
    let width = 3u32;
    let height = 2u32;
    let composite = vec![10u8; (width * height * 4) as usize];
    let mut document = PsdDocument::new(width, height, composite);
    let mut bottom = PsdLayer::new(
        "Bas",
        2,
        2,
        vec![1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255],
    );
    bottom.left = -1;
    bottom.top = 1;
    bottom.visible = false;
    bottom.opacity = 0.5;
    let mut top = PsdLayer::new("Haut", 1, 1, vec![250, 240, 230, 128]);
    top.mask = Some(PsdLayerMask {
        left: 0,
        top: 0,
        width: 1,
        height: 1,
        pixels: vec![77],
        disabled: true,
        inverted: true,
    });
    document.layers.push(bottom);
    document.layers.push(top);
    let bytes = write_psd(&document).unwrap();
    let parsed = read_psd(&bytes).unwrap();
    assert_eq!(parsed.layers.len(), 2);
    assert_eq!(parsed.layers[0].name, "Bas");
    assert_eq!((parsed.layers[0].left, parsed.layers[0].top), (-1, 1));
    assert!(!parsed.layers[0].visible);
    assert_eq!(parsed.layers[0].pixels, document.layers[0].pixels);
    let mask = parsed.layers[1].mask.as_ref().unwrap();
    assert_eq!((mask.left, mask.top, mask.width, mask.height), (0, 0, 1, 1));
    assert_eq!(mask.pixels, vec![77]);
    assert!(mask.disabled);
    assert!(mask.inverted);
    assert_eq!(parsed.layers[1].pixels, vec![250, 240, 230, 128]);
}

#[test]
fn groupes_lsct_aller_retour() {
    let composite = vec![0u8; 4];
    let mut document = PsdDocument::new(1, 1, composite);
    let mut group = PsdLayer::new("Groupe", 0, 0, Vec::new());
    group.section_divider = Some(PsdSectionDivider::ClosedFolder);
    let mut child = PsdLayer::new("Enfant", 1, 1, vec![9, 8, 7, 255]);
    child.name = "Enfant".to_string();
    let mut end = PsdLayer::new("</Groupe>", 0, 0, Vec::new());
    end.section_divider = Some(PsdSectionDivider::BoundingDivider);
    end.visible = false;
    document.layers.push(end);
    document.layers.push(child);
    document.layers.push(group);
    let bytes = write_psd(&document).unwrap();
    let parsed = read_psd(&bytes).unwrap();
    assert_eq!(parsed.layers.len(), 3);
    assert_eq!(
        parsed.layers.last().unwrap().section_divider,
        Some(PsdSectionDivider::ClosedFolder)
    );
    assert_eq!(
        parsed.layers.first().unwrap().section_divider,
        Some(PsdSectionDivider::BoundingDivider)
    );
}

#[test]
fn import_psd_vers_pixelity_calques_groupes_masque_et_pixels() {
    let composite = vec![0u8; 4];
    let mut document = PsdDocument::new(1, 1, composite);
    let mut end = PsdLayer::new("</Groupe>", 0, 0, Vec::new());
    end.section_divider = Some(PsdSectionDivider::BoundingDivider);
    let mut child = PsdLayer::new("Enfant", 1, 1, vec![9, 8, 7, 255]);
    child.mask = Some(PsdLayerMask {
        left: 0,
        top: 0,
        width: 1,
        height: 1,
        pixels: vec![128],
        disabled: false,
        inverted: false,
    });
    child.opacity = 0.5;
    child.blend = "Superposition".to_string();
    let mut group = PsdLayer::new("Groupe", 0, 0, Vec::new());
    group.section_divider = Some(PsdSectionDivider::OpenFolder);
    document.layers.push(end);
    document.layers.push(child);
    document.layers.push(group);
    // Un calque hors groupe en dessous.
    document
        .layers
        .insert(0, PsdLayer::new("Fond", 1, 1, vec![1, 2, 3, 255]));

    let bytes = write_psd(&document).unwrap();
    let archive = psd_to_pixelity(&bytes, "Mon affiche.psd").unwrap();
    let doc = archive.document.as_ref().unwrap();
    assert_eq!(doc.name, "Mon affiche");
    assert_eq!((doc.width, doc.height), (1, 1));

    let names: Vec<(&str, LayerKind, u32)> = archive
        .layers
        .iter()
        .map(|layer| (layer.name.as_str(), layer.kind, layer.depth))
        .collect();
    assert_eq!(
        names,
        vec![
            ("Groupe", LayerKind::Group, 0),
            ("Enfant", LayerKind::Raster, 1),
            ("Fond", LayerKind::Raster, 0),
        ]
    );
    let group = &archive.layers[0];
    assert!(group.expanded);
    let child_layer = &archive.layers[1];
    assert!((child_layer.opacity - 0.5).abs() < 0.01);
    assert_eq!(child_layer.blend, "Superposition");
    assert!(child_layer.has_mask);
    let child_id = &child_layer.id;
    let mask = archive.content.mask(child_id).unwrap();
    assert_eq!(mask.get(0, 0).r, 128);
    let grid = archive.content.tiles(child_id).unwrap();
    assert_eq!(
        [
            grid.get(0, 0).r,
            grid.get(0, 0).g,
            grid.get(0, 0).b,
            grid.get(0, 0).a
        ],
        [9, 8, 7, 255]
    );
}

#[test]
fn import_sans_calque_utilise_image_fusionnee() {
    let mut document = PsdDocument::new(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 128]);
    document.icc_profile = Some(vec![9, 9, 9]);
    let bytes = write_psd(&document).unwrap();
    let archive = psd_to_pixelity(&bytes, "plat.psd").unwrap();
    assert_eq!(archive.layers.len(), 1);
    assert_eq!(archive.layers[0].name, "Image fusionnée");
    let grid = archive.content.tiles(&archive.layers[0].id).unwrap();
    assert_eq!(grid.get(0, 0).r, 1);
    assert_eq!(grid.get(1, 0).a, 128);
    assert_eq!(archive.document.unwrap().icc_profile, Some(vec![9, 9, 9]));
}

#[test]
fn fichiers_invalides_tronques_et_hors_perimetre_renvoient_des_erreurs_typees() {
    assert_eq!(read_psd(b"").unwrap_err().code, "invalid_psd");
    assert_eq!(read_psd(b"8BPS").unwrap_err().code, "invalid_psd");
    let valid = write_psd(&sample_document()).unwrap();
    for cut in [10, 26, 30, 40, valid.len() - 1, valid.len() / 2] {
        let error = read_psd(&valid[..cut]).unwrap_err();
        assert!(
            matches!(
                error.code.as_str(),
                "psd_corrupt" | "invalid_psd" | "psd_missing_composite" | "unsupported_psd_feature"
            ),
            "cut {cut}: {}",
            error.code
        );
    }
    // Version PSB refusée proprement.
    let mut psb = valid.clone();
    psb[5] = 2;
    assert_eq!(read_psd(&psb).unwrap_err().code, "unsupported_psd_feature");
    // Profondeur 32 bits et mode Lab refusés proprement.
    let mut deep = valid.clone();
    deep[22] = 0;
    deep[23] = 32;
    assert_eq!(read_psd(&deep).unwrap_err().code, "unsupported_psd_feature");
    let mut lab = valid.clone();
    lab[24] = 0;
    lab[25] = 9;
    assert_eq!(read_psd(&lab).unwrap_err().code, "unsupported_psd_feature");
    // Dimensions absurdes rejetées avant allocation.
    let mut huge = valid.clone();
    huge[18..22].copy_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
    assert_eq!(read_psd(&huge).unwrap_err().code, "psd_too_large");
}

#[test]
fn write_psd_valide_les_tailles() {
    let mut document = PsdDocument::new(2, 2, vec![0u8; 3]);
    assert_eq!(write_psd(&document).unwrap_err().code, "invalid_psd");
    document.composite = vec![0u8; 16];
    document
        .layers
        .push(PsdLayer::new("bad", 2, 2, vec![0u8; 3]));
    assert_eq!(write_psd(&document).unwrap_err().code, "invalid_psd");
}

#[test]
fn politique_import_stricte_et_confirmation_destructive() {
    let flat = write_psd(&PsdDocument::new(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255])).unwrap();
    let strict = import_psd(
        &flat,
        "plat.psd",
        PsdImportOptions {
            policy: PsdImportPolicy::Strict,
            allow_destructive: false,
        },
    )
    .unwrap_err();
    assert_eq!(strict.code, "psd_conversion_required");
    let confirm = import_psd(
        &flat,
        "plat.psd",
        PsdImportOptions {
            policy: PsdImportPolicy::VisualCompatibility,
            allow_destructive: false,
        },
    )
    .unwrap_err();
    assert_eq!(confirm.code, "psd_conversion_required");
    let result = import_psd(
        &flat,
        "plat.psd",
        PsdImportOptions {
            policy: PsdImportPolicy::VisualCompatibility,
            allow_destructive: true,
        },
    )
    .unwrap();
    let report = result.report;
    assert!(report.composite_used);
    assert!(report.destructive_allowed);
    assert!(report.source_intact);
    assert_eq!(report.layers_read, 0);
    assert_eq!(report.groups_read, 0);
    assert_eq!(report.policy, PsdImportPolicy::VisualCompatibility);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].feature, "image_fusionnée");
    assert_eq!(report.issues[0].action, "converted_destructive");
    assert_eq!(result.archive.layers[0].name, "Image fusionnée");

    let auto = import_psd(&flat, "plat.psd", PsdImportOptions::default().clone()).unwrap_err();
    assert_eq!(auto.code, "psd_conversion_required");
    let auto = import_psd(
        &flat,
        "plat.psd",
        PsdImportOptions {
            policy: PsdImportPolicy::Automatic,
            allow_destructive: false,
        },
    )
    .unwrap();
    assert_eq!(auto.report.policy, PsdImportPolicy::Automatic);
    assert!(auto.report.destructive_allowed);
    assert_eq!(
        PsdImportPolicy::parse("STRICTE"),
        Some(PsdImportPolicy::Strict)
    );
    assert_eq!(
        PsdImportPolicy::parse("visual"),
        Some(PsdImportPolicy::VisualCompatibility)
    );
    assert_eq!(
        PsdImportPolicy::parse("auto"),
        Some(PsdImportPolicy::Automatic)
    );
    assert_eq!(PsdImportPolicy::parse("inconnu"), None);
}

#[test]
fn rapport_import_psd_natif_sans_conversion() {
    let document = sample_document();
    let bytes = write_psd(&document).unwrap();
    let result = import_psd(&bytes, "natif.psd", PsdImportOptions::default()).unwrap();
    let report = &result.report;
    assert_eq!(report.file_name, "natif.psd");
    assert_eq!(report.version, 1);
    assert_eq!((report.width, report.height), (4, 3));
    assert_eq!(report.bit_depth, 8);
    assert_eq!(report.color_mode, 3);
    assert_eq!(report.layers_read, 1);
    assert_eq!(report.groups_read, 0);
    assert!(!report.composite_used);
    assert!(report.issues.is_empty());
    assert!(!report.destructive_allowed);
    assert!(report.source_intact);
    assert_eq!(result.archive.layers[0].name, "Calque été — 日本語");
}

#[test]
fn detecte_dissolve_et_le_signale_comme_approximation_non_bloquante() {
    let mut bytes = write_psd(&sample_document()).unwrap();
    let pos = bytes
        .windows(4)
        .position(|window| window == b"mul ")
        .expect("clé de fusion Produit");
    bytes[pos..pos + 4].copy_from_slice(b"diss");
    let parsed = read_psd(&bytes).unwrap();
    assert_eq!(parsed.layers[0].blend, "Normal");
    assert!(parsed.layers[0]
        .features
        .iter()
        .any(|f| f == "mode Dissolve"));
    let result = import_psd(&bytes, "dissolve.psd", PsdImportOptions::default()).unwrap();
    assert!(!result.report.destructive_allowed);
    let issue = result
        .report
        .issues
        .iter()
        .find(|issue| issue.feature == "mode Dissolve")
        .expect("issue Dissolve");
    assert_eq!(issue.action, "approximated");
    assert_eq!(issue.severity, "warning");
    assert!(issue.message.contains("Normal"));
}

fn flat_psd(
    width: u32,
    height: u32,
    channels: u16,
    depth: u16,
    color_mode: u16,
    color_mode_data: &[u8],
    planes: &[Vec<u8>],
) -> Vec<u8> {
    assert_eq!(planes.len(), channels as usize);
    let mut out = Vec::new();
    out.extend_from_slice(b"8BPS");
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&[0u8; 6]);
    out.extend_from_slice(&channels.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&depth.to_be_bytes());
    out.extend_from_slice(&color_mode.to_be_bytes());
    out.extend_from_slice(&(color_mode_data.len() as u32).to_be_bytes());
    out.extend_from_slice(color_mode_data);
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    for plane in planes {
        out.extend_from_slice(plane);
    }
    out
}

#[test]
fn lit_psd_niveaux_de_gris_et_signale_la_conversion() {
    let bytes = flat_psd(2, 1, 1, 8, 1, &[], &[vec![80, 200]]);
    let parsed = read_psd(&bytes).unwrap();
    assert_eq!(parsed.color_mode, 1);
    assert_eq!(
        &parsed.composite[..],
        &[80, 80, 80, 255, 200, 200, 200, 255]
    );
    let err = import_psd(&bytes, "gris.psd", PsdImportOptions::default()).unwrap_err();
    assert_eq!(err.code, "psd_conversion_required");
    let result = import_psd(
        &bytes,
        "gris.psd",
        PsdImportOptions {
            policy: PsdImportPolicy::Automatic,
            allow_destructive: false,
        },
    )
    .unwrap();
    assert!(result.report.issues.iter().any(|issue| {
        issue.feature.contains("Niveaux de gris") && issue.action == "converted_destructive"
    }));
}

#[test]
fn lit_psd_indexe_via_sa_palette() {
    let mut palette = vec![0u8; 768];
    palette[0..3].copy_from_slice(&[255, 0, 0]);
    palette[3..6].copy_from_slice(&[0, 255, 0]);
    let bytes = flat_psd(2, 1, 1, 8, 2, &palette, &[vec![0, 1]]);
    let parsed = read_psd(&bytes).unwrap();
    assert_eq!(parsed.color_mode, 2);
    assert_eq!(&parsed.composite[..], &[255, 0, 0, 255, 0, 255, 0, 255]);
    let report = import_psd(
        &bytes,
        "indexe.psd",
        PsdImportOptions {
            policy: PsdImportPolicy::Automatic,
            allow_destructive: false,
        },
    )
    .unwrap()
    .report;
    assert!(report
        .issues
        .iter()
        .any(|issue| issue.feature.contains("Indexé")));
    let broken = flat_psd(1, 1, 1, 8, 2, &[0u8; 12], &[vec![0]]);
    assert_eq!(read_psd(&broken).unwrap_err().code, "psd_corrupt");
}

#[test]
fn lit_psd_cmjn_et_applique_la_formule_approximative() {
    let bytes = flat_psd(
        2,
        1,
        4,
        8,
        4,
        &[],
        &[vec![0, 255], vec![0, 0], vec![0, 0], vec![0, 0]],
    );
    let parsed = read_psd(&bytes).unwrap();
    assert_eq!(parsed.color_mode, 4);
    assert_eq!(
        &parsed.composite[..],
        &[255, 255, 255, 255, 0, 255, 255, 255]
    );
    let report = import_psd(
        &bytes,
        "cmjn.psd",
        PsdImportOptions {
            policy: PsdImportPolicy::Automatic,
            allow_destructive: false,
        },
    )
    .unwrap()
    .report;
    assert!(report.issues.iter().any(|issue| {
        issue.feature.contains("CMJN") && issue.message.contains("approximative")
    }));
}

#[test]
fn lit_psd_16_bits_en_tronquant_les_octets_de_poids_faible() {
    let bytes = flat_psd(
        2,
        1,
        3,
        16,
        3,
        &[],
        &[
            vec![0x12, 0x34, 0xAB, 0xCD],
            vec![0x00, 0xFF, 0x80, 0x00],
            vec![0xFF, 0xFF, 0x00, 0x01],
        ],
    );
    let parsed = read_psd(&bytes).unwrap();
    assert_eq!(parsed.bit_depth, 16);
    assert_eq!(
        &parsed.composite[..],
        &[0x12, 0x00, 0xFF, 255, 0xAB, 0x80, 0x00, 255]
    );
    let report = import_psd(
        &bytes,
        "seize.psd",
        PsdImportOptions {
            policy: PsdImportPolicy::Automatic,
            allow_destructive: false,
        },
    )
    .unwrap()
    .report;
    assert!(report
        .issues
        .iter()
        .any(|issue| issue.feature.contains("16 bits")));
}

#[test]
fn fallback_image_fusionnee_si_les_calques_sont_vides() {
    let mut document = PsdDocument::new(2, 1, vec![200, 10, 20, 255, 30, 40, 50, 255]);
    document
        .layers
        .push(PsdLayer::new("Calque vide", 2, 1, vec![0u8; 8]));
    let bytes = write_psd(&document).unwrap();
    let result = import_psd(
        &bytes,
        "vide.psd",
        PsdImportOptions {
            policy: PsdImportPolicy::Automatic,
            allow_destructive: false,
        },
    )
    .unwrap();
    assert!(result.report.composite_used);
    assert!(result.report.issues.iter().any(|issue| {
        issue.feature == "image_fusionnée" && issue.message.contains("pixels exploitables")
    }));
    assert_eq!(result.archive.layers.len(), 1);
    assert_eq!(result.archive.layers[0].name, "Image fusionnée");
    let grid = result
        .archive
        .content
        .tiles(&result.archive.layers[0].id)
        .unwrap();
    assert_eq!(
        [
            grid.get(0, 0).r,
            grid.get(0, 0).g,
            grid.get(0, 0).b,
            grid.get(0, 0).a
        ],
        [200, 10, 20, 255]
    );
    let strict = import_psd(
        &bytes,
        "vide.psd",
        PsdImportOptions {
            policy: PsdImportPolicy::Strict,
            allow_destructive: false,
        },
    )
    .unwrap_err();
    assert_eq!(strict.code, "psd_conversion_required");
}

#[test]
fn lit_fixture_psd_reference_psd_tools_groupe_et_masques() {
    let bytes = include_bytes!("fixtures/psd/group_mask.psd");
    let parsed = read_psd(bytes).unwrap();
    assert_eq!((parsed.width, parsed.height), (16, 12));
    assert_eq!(parsed.color_mode, 3);
    assert_eq!(parsed.bit_depth, 8);
    assert!(parsed.layers.iter().any(|layer| {
        layer.name == "Calque été"
            && layer.mask.as_ref().is_some_and(|mask| {
                mask.width == 16 && mask.height == 12 && mask.pixels.len() == 192
            })
    }));
    assert!(parsed.layers.iter().any(|layer| {
        layer.name == "Mon groupe" && layer.section_divider == Some(PsdSectionDivider::OpenFolder)
    }));
    assert!(parsed
        .layers
        .iter()
        .any(|layer| { layer.section_divider == Some(PsdSectionDivider::BoundingDivider) }));
    let archive = psd_to_pixelity(bytes, "reference.psd").unwrap();
    let names: Vec<&str> = archive.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, vec!["Mon groupe", "Enfant", "Calque été"]);
    assert_eq!(archive.layers[0].kind, LayerKind::Group);
    assert_eq!(archive.layers[1].depth, 1);
    assert!(archive.layers[1].has_mask);
}

#[test]
fn fuzzing_deterministe_mutations_psd_sans_panique() {
    let mut palette = vec![0u8; 768];
    palette[0..6].copy_from_slice(&[255, 0, 0, 0, 255, 0]);
    let seeds: Vec<Vec<u8>> = vec![
        write_psd(&sample_document()).unwrap(),
        include_bytes!("fixtures/psd/group_mask.psd").to_vec(),
        include_bytes!("fixtures/psd/solid_fill_red.psd").to_vec(),
        include_bytes!("fixtures/psd/invert_adjustment.psd").to_vec(),
        include_bytes!("fixtures/psd/levels_adjustment.psd").to_vec(),
        include_bytes!("fixtures/psd/color_balance_adjustment.psd").to_vec(),
        include_bytes!("fixtures/psd/hsl_adjustment.psd").to_vec(),
        include_bytes!("fixtures/psd/curves_adjustment.psd").to_vec(),
        include_bytes!("fixtures/psd/vibrance_adjustment.psd").to_vec(),
        include_bytes!("fixtures/psd/black_white_adjustment.psd").to_vec(),
        include_bytes!("fixtures/psd/channel_mixer_adjustment.psd").to_vec(),
        include_bytes!("fixtures/psd/exposure_adjustment.psd").to_vec(),
        include_bytes!("fixtures/psd/gradient_fill_linear.psd").to_vec(),
        include_bytes!("fixtures/psd/gradient_fill_radial.psd").to_vec(),
        include_bytes!("fixtures/psd/posterize_adjustment.psd").to_vec(),
        include_bytes!("fixtures/psd/threshold_adjustment.psd").to_vec(),
        flat_psd(2, 1, 1, 8, 1, &[], &[vec![80, 200]]),
        flat_psd(2, 1, 1, 8, 2, &palette, &[vec![0, 1]]),
        flat_psd(
            2,
            1,
            4,
            8,
            4,
            &[],
            &[vec![0, 255], vec![0, 0], vec![0, 0], vec![0, 0]],
        ),
        flat_psd(
            2,
            1,
            3,
            16,
            3,
            &[],
            &[
                vec![0x12, 0x34, 0xAB, 0xCD],
                vec![0x00, 0xFF, 0x80, 0x00],
                vec![0xFF, 0xFF, 0x00, 0x01],
            ],
        ),
    ];
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let allowed = [
        "invalid_psd",
        "psd_corrupt",
        "psd_too_large",
        "psd_missing_composite",
        "unsupported_psd_feature",
    ];
    let mut parsed_ok = 0usize;
    for seed in &seeds {
        for case in 0..120 {
            let mut mutated = seed.clone();
            match case % 5 {
                0 => {
                    let cut = (next() as usize) % mutated.len().max(1);
                    mutated.truncate(cut);
                }
                1 => {
                    if !mutated.is_empty() {
                        let pos = (next() as usize) % mutated.len();
                        mutated[pos] ^= 1 << ((next() % 8) as u32);
                    }
                }
                2 => {
                    if mutated.len() >= 4 {
                        let pos = (next() as usize) % (mutated.len() - 3);
                        for offset in 0..4 {
                            mutated[pos + offset] = (next() & 0xFF) as u8;
                        }
                    }
                }
                3 => {
                    if !mutated.is_empty() {
                        let start = (next() as usize) % mutated.len();
                        let end = (start + 1 + (next() as usize) % 16).min(mutated.len());
                        for byte in &mut mutated[start..end] {
                            *byte = 0;
                        }
                    }
                }
                _ => {
                    if !mutated.is_empty() {
                        let pos = (next() as usize) % mutated.len();
                        mutated[pos] = 0xFF;
                    }
                }
            }
            let result = std::panic::catch_unwind(|| read_psd(&mutated));
            assert!(
                result.is_ok(),
                "panic sur le seed {} cas {case}",
                seed.len()
            );
            let result = result.unwrap();
            match result {
                Ok(_) => {
                    parsed_ok += 1;
                    // Le convertisseur ne doit pas paniquer non plus.
                    let converted =
                        std::panic::catch_unwind(|| psd_to_pixelity(&mutated, "fuzz.psd"));
                    assert!(converted.is_ok(), "panic import cas {case}");
                }
                Err(error) => {
                    assert!(
                        allowed.contains(&error.code.as_str()),
                        "code inattendu {} : {}",
                        error.code,
                        error.message
                    );
                    assert!(!error.message.is_empty());
                }
            }
        }
    }
    assert!(parsed_ok > 0, "aucune mutation valide relue");
}

#[test]
fn import_strict_et_automatique_coherents_apres_mutations() {
    // Vérifie qu'une erreur d'import ne laisse jamais panic et reste typée.
    let mut seed = write_psd(&sample_document()).unwrap();
    let mut state = 0xD1B5_4A32_D192_ED03u64;
    for index in 0..80usize {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let pos = (state as usize) % seed.len();
        seed[pos] ^= 0x5A;
        let parsed = std::panic::catch_unwind(|| {
            import_psd(
                &seed,
                "mute.psd",
                PsdImportOptions {
                    policy: PsdImportPolicy::Strict,
                    allow_destructive: false,
                },
            )
        });
        assert!(parsed.is_ok(), "panic import strict cas {index}");
        if let Err(error) = parsed.unwrap() {
            let allowed = [
                "invalid_psd",
                "psd_corrupt",
                "psd_too_large",
                "psd_missing_composite",
                "unsupported_psd_feature",
                "psd_conversion_required",
            ];
            assert!(
                allowed.contains(&error.code.as_str()),
                "cas {index}: code inattendu {}",
                error.code
            );
        }
    }
}

#[test]
fn composite_alpha_ecrit_quatre_canaux_et_compte_negatif() {
    let mut document = PsdDocument::new(2, 1, vec![200, 10, 20, 128, 30, 40, 50, 0]);
    document
        .layers
        .push(PsdLayer::new("Calque", 1, 1, vec![9, 8, 7, 200]));
    let bytes = write_psd(&document).unwrap();
    assert_eq!(u16::from_be_bytes([bytes[12], bytes[13]]), 4);
    // Le compte de calques (i16) est négatif quand le composite a un alpha.
    let color_mode_len = u32::from_be_bytes([bytes[26], bytes[27], bytes[28], bytes[29]]) as usize;
    assert_eq!(color_mode_len, 0);
    let resources_start = 30 + color_mode_len;
    let resources_len = u32::from_be_bytes([
        bytes[resources_start],
        bytes[resources_start + 1],
        bytes[resources_start + 2],
        bytes[resources_start + 3],
    ]) as usize;
    let layer_mask_start = resources_start + 4 + resources_len;
    let section_len = u32::from_be_bytes([
        bytes[layer_mask_start],
        bytes[layer_mask_start + 1],
        bytes[layer_mask_start + 2],
        bytes[layer_mask_start + 3],
    ]) as usize;
    assert!(section_len > 0);
    let count = i16::from_be_bytes([bytes[layer_mask_start + 8], bytes[layer_mask_start + 9]]);
    assert_eq!(count, -1);

    let parsed = read_psd(&bytes).unwrap();
    assert_eq!(parsed.channels, 4);
    assert_eq!(parsed.composite, document.composite);
    assert_eq!(parsed.layers.len(), 1);
    assert_eq!(parsed.layers[0].pixels, vec![9, 8, 7, 200]);
}

#[test]
fn composite_alpha_sans_calque_est_preserve() {
    let composite = vec![200, 10, 20, 128, 30, 40, 50, 0];
    let document = PsdDocument::new(2, 1, composite.clone());
    let bytes = write_psd(&document).unwrap();
    let parsed = read_psd(&bytes).unwrap();
    assert_eq!(parsed.channels, 4);
    assert_eq!(parsed.composite, composite);
}

#[test]
fn importe_remplissage_couleur_soco_en_calque_fill_natif() {
    let bytes = include_bytes!("fixtures/psd/solid_fill_red.psd");
    let parsed = read_psd(bytes).unwrap();
    assert_eq!(parsed.layers.len(), 1);
    let layer = &parsed.layers[0];
    assert_eq!(layer.name, "Remplissage rouge");
    assert_eq!(layer.solid_fill, Some([255, 0, 0, 255]));
    assert!(layer.features.iter().any(|f| f == "remplissage couleur"));

    // La couleur unie est native : aucune conversion destructive nécessaire.
    let result = import_psd(bytes, "rouge.psd", PsdImportOptions::default()).unwrap();
    assert!(!result.report.composite_used);
    assert!(result.report.issues.is_empty());
    assert_eq!(result.archive.layers.len(), 1);
    let fill_layer = &result.archive.layers[0];
    assert_eq!(fill_layer.kind, LayerKind::Fill);
    assert_eq!(
        fill_layer.fill,
        Some(Fill::Solid(Rgba8::new(255, 0, 0, 255)))
    );
    let mask = result
        .archive
        .content
        .mask(&fill_layer.id)
        .expect("masque conservé");
    assert_eq!(mask.get(0, 0).r, 255);
}

#[test]
fn importe_reglage_inversion_nvrt_en_calque_adjustment_natif() {
    let bytes = include_bytes!("fixtures/psd/invert_adjustment.psd");
    let parsed = read_psd(bytes).unwrap();
    assert_eq!(parsed.layers.len(), 2);
    let invert = parsed
        .layers
        .iter()
        .find(|layer| layer.features.iter().any(|f| f == "réglage Inversion"))
        .expect("calque inversion");
    assert_eq!(invert.name, "Inversion");

    let result = import_psd(bytes, "invert.psd", PsdImportOptions::default()).unwrap();
    assert!(!result.report.composite_used);
    assert!(result.report.issues.is_empty());
    assert_eq!(result.archive.layers.len(), 2);
    let adjustment = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Adjustment)
        .expect("calque de réglage natif");
    let instance = adjustment
        .adjustment_instance
        .as_ref()
        .expect("instance liée");
    let applied = result
        .archive
        .applied_adjustments
        .iter()
        .find(|item| &item.instance_id == instance)
        .expect("réglage appliqué");
    assert_eq!(applied.info.id, "invert");
    assert_eq!(applied.info.name, "Inversion");
    let raster = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Raster)
        .expect("fond raster");
    let grid = result.archive.content.tiles(&raster.id).unwrap();
    assert_eq!(
        [
            grid.get(0, 0).r,
            grid.get(0, 0).g,
            grid.get(0, 0).b,
            grid.get(0, 0).a
        ],
        [100, 150, 200, 255]
    );
}

#[test]
fn importe_reglage_niveaux_levl_en_calque_adjustment_et_controles_psd() {
    let bytes = include_bytes!("fixtures/psd/levels_adjustment.psd");
    let parsed = read_psd(bytes).unwrap();
    assert_eq!(parsed.layers.len(), 2);
    let levels_layer = parsed
        .layers
        .iter()
        .find(|layer| layer.psd_levels.is_some())
        .expect("calque niveaux");
    let levels = levels_layer.psd_levels.unwrap();
    assert!((levels[0][0] - 64.0 / 255.0).abs() < 1e-4);
    assert!((levels[0][1] - 192.0 / 255.0).abs() < 1e-4);
    assert!((levels[0][2] - 1.0).abs() < 1e-4);

    let result = import_psd(bytes, "niveaux.psd", PsdImportOptions::default()).unwrap();
    assert!(!result.report.composite_used);
    assert!(result.report.issues.is_empty());
    let adjustment = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Adjustment)
        .expect("calque de réglage niveaux");
    let instance = adjustment.adjustment_instance.as_ref().expect("instance");
    let applied = result
        .archive
        .applied_adjustments
        .iter()
        .find(|item| &item.instance_id == instance)
        .expect("réglage appliqué");
    assert_eq!(applied.info.id, "levels");
    let owner = format!("adj:{instance}");
    let in_black = result
        .archive
        .controls
        .number(&owner, "psd.levels.rgb.inBlack")
        .expect("contrôle inBlack");
    assert!((in_black - 64.0 / 255.0).abs() < 1e-4);
    let in_white = result
        .archive
        .controls
        .number(&owner, "psd.levels.rgb.inWhite")
        .expect("contrôle inWhite");
    assert!((in_white - 192.0 / 255.0).abs() < 1e-4);
    assert_eq!(
        result
            .archive
            .controls
            .number(&owner, "psd.levels.red.gamma"),
        Some(1.0)
    );
}

#[test]
fn importe_balance_couleur_blnc_en_adjustment_et_controles_psd() {
    let bytes = include_bytes!("fixtures/psd/color_balance_adjustment.psd");
    let parsed = read_psd(bytes).unwrap();
    let balance = parsed
        .layers
        .iter()
        .find_map(|layer| layer.psd_color_balance.as_ref())
        .expect("balance couleur");
    assert!((balance.ranges[0][0] - 0.2).abs() < 1e-4);
    assert!((balance.ranges[0][1] + 0.1).abs() < 1e-4);
    assert!((balance.ranges[2][2] + 0.15).abs() < 1e-4);
    assert!(balance.preserve_luminosity);

    let result = import_psd(bytes, "etalonnage.psd", PsdImportOptions::default()).unwrap();
    assert!(result.report.issues.is_empty());
    let adjustment = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Adjustment)
        .expect("calque adjustment");
    let instance = adjustment.adjustment_instance.as_ref().unwrap();
    let applied = result
        .archive
        .applied_adjustments
        .iter()
        .find(|item| &item.instance_id == instance)
        .expect("applied");
    assert_eq!(applied.info.id, "colorBalance");
    let owner = format!("adj:{instance}");
    assert!(
        (result
            .archive
            .controls
            .number(&owner, "psd.colorBalance.shadows.cyanRed")
            .unwrap()
            - 0.2)
            .abs()
            < 1e-4
    );
    assert_eq!(
        result
            .archive
            .controls
            .number(&owner, "psd.colorBalance.preserveLuminosity"),
        Some(1.0)
    );
}

#[test]
fn importe_teinte_saturation_hue2_en_adjustment_et_controles_psd() {
    let bytes = include_bytes!("fixtures/psd/hsl_adjustment.psd");
    let parsed = read_psd(bytes).unwrap();
    let hsl = parsed
        .layers
        .iter()
        .find_map(|layer| layer.psd_hsl.as_ref())
        .expect("HSL");
    assert!(!hsl.colorize);
    assert!((hsl.master[0] - 10.0).abs() < 1e-4);
    assert!((hsl.master[1] - 0.2).abs() < 1e-4);
    assert!((hsl.master[2] + 0.1).abs() < 1e-4);
    assert!((hsl.ranges[0][1] - 0.3).abs() < 1e-4);

    let result = import_psd(bytes, "hsl.psd", PsdImportOptions::default()).unwrap();
    assert!(result.report.issues.is_empty());
    let adjustment = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Adjustment)
        .expect("jamais");
    let instance = adjustment.adjustment_instance.as_ref().unwrap();
    let owner = format!("adj:{instance}");
    let applied = result
        .archive
        .applied_adjustments
        .iter()
        .find(|item| &item.instance_id == instance)
        .unwrap();
    assert_eq!(applied.info.id, "hsl");
    assert!(
        (result
            .archive
            .controls
            .number(&owner, "psd.hsl.master.hue")
            .unwrap()
            - 10.0)
            .abs()
            < 1e-4
    );
    assert!(
        (result
            .archive
            .controls
            .number(&owner, "psd.hsl.reds.saturation")
            .unwrap()
            - 0.3)
            .abs()
            < 1e-4
    );
}

#[test]
fn importe_courbes_curv_en_adjustment_et_controles_psd() {
    let bytes = include_bytes!("fixtures/psd/curves_adjustment.psd");
    let parsed = read_psd(bytes).unwrap();
    let curves = parsed
        .layers
        .iter()
        .find_map(|layer| layer.psd_curves.as_ref())
        .expect("Courbes");
    assert_eq!(curves.channels[0].len(), 3);
    assert!((curves.channels[0][1].0 - 128.0 / 255.0).abs() < 1e-4);
    assert!((curves.channels[0][1].1 - 160.0 / 255.0).abs() < 1e-4);
    assert_eq!(curves.channels[1].len(), 2);

    let result = import_psd(bytes, "courbes.psd", PsdImportOptions::default()).unwrap();
    assert!(result.report.issues.is_empty());
    let adjustment = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Adjustment)
        .expect("calque courbes");
    let instance = adjustment.adjustment_instance.as_ref().unwrap();
    let owner = format!("adj:{instance}");
    let applied = result
        .archive
        .applied_adjustments
        .iter()
        .find(|item| &item.instance_id == instance)
        .unwrap();
    assert_eq!(applied.info.id, "curves");
    let x = result
        .archive
        .controls
        .number(&owner, "psd.curves.rgb.1.x")
        .unwrap();
    let y = result
        .archive
        .controls
        .number(&owner, "psd.curves.rgb.1.y")
        .unwrap();
    assert!((x - 128.0 / 255.0).abs() < 1e-4);
    assert!((y - 160.0 / 255.0).abs() < 1e-4);
}

#[test]
fn importe_vibrance_viba_en_adjustment_et_controles() {
    let bytes = include_bytes!("fixtures/psd/vibrance_adjustment.psd");
    let parsed = read_psd(bytes).unwrap();
    let vibrance = parsed
        .layers
        .iter()
        .find_map(|layer| layer.psd_vibrance)
        .expect("vibrance");
    assert!((vibrance.vibrance - 0.4).abs() < 1e-4);
    assert!((vibrance.saturation + 0.2).abs() < 1e-4);

    let result = import_psd(bytes, "vibrance.psd", PsdImportOptions::default()).unwrap();
    assert!(result.report.issues.is_empty());
    let adjustment = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Adjustment)
        .expect("calque vibrance");
    let instance = adjustment.adjustment_instance.as_ref().unwrap();
    let owner = format!("adj:{instance}");
    let applied = result
        .archive
        .applied_adjustments
        .iter()
        .find(|item| &item.instance_id == instance)
        .unwrap();
    assert_eq!(applied.info.id, "vibrance");
    assert!((result.archive.controls.number(&owner, "vibrance").unwrap() - 0.4).abs() < 1e-4);
    assert!(
        (result
            .archive
            .controls
            .number(&owner, "saturation")
            .unwrap()
            + 0.2)
            .abs()
            < 1e-4
    );
}

#[test]
fn importe_noir_et_blanc_blwh_en_adjustment_et_controles() {
    let bytes = include_bytes!("fixtures/psd/black_white_adjustment.psd");
    let parsed = read_psd(bytes).unwrap();
    let bw = parsed
        .layers
        .iter()
        .find_map(|layer| layer.psd_black_white)
        .expect("noir et blanc");
    assert!(!bw.use_tint);
    assert!((bw.ranges[0] - 0.2).abs() < 1e-4);
    assert!((bw.ranges[2] + 0.2).abs() < 1e-4);

    let result = import_psd(bytes, "nb.psd", PsdImportOptions::default()).unwrap();
    assert!(result.report.issues.is_empty());
    let adjustment = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Adjustment)
        .expect("calque monochrome");
    let instance = adjustment.adjustment_instance.as_ref().unwrap();
    let owner = format!("adj:{instance}");
    let applied = result
        .archive
        .applied_adjustments
        .iter()
        .find(|item| &item.instance_id == instance)
        .unwrap();
    assert_eq!(applied.info.id, "monochrome");
    assert!(
        (result
            .archive
            .controls
            .number(&owner, "psd.bw.red")
            .unwrap()
            - 0.2)
            .abs()
            < 1e-4
    );
    assert!(
        (result
            .archive
            .controls
            .number(&owner, "psd.bw.green")
            .unwrap()
            + 0.2)
            .abs()
            < 1e-4
    );
}

#[test]
fn importe_melangeur_de_canaux_mixr_en_adjustment_et_controles() {
    let bytes = include_bytes!("fixtures/psd/channel_mixer_adjustment.psd");
    let parsed = read_psd(bytes).unwrap();
    let mixer = parsed
        .layers
        .iter()
        .find_map(|layer| layer.psd_channel_mixer)
        .expect("mélangeur");
    assert!(!mixer.monochrome);
    assert!((mixer.rows[0][1] - 0.2).abs() < 1e-4);

    let result = import_psd(bytes, "mixer.psd", PsdImportOptions::default()).unwrap();
    assert!(result.report.issues.is_empty());
    let adjustment = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Adjustment)
        .expect("calque mélangeur");
    let instance = adjustment.adjustment_instance.as_ref().unwrap();
    let owner = format!("adj:{instance}");
    let applied = result
        .archive
        .applied_adjustments
        .iter()
        .find(|item| &item.instance_id == instance)
        .unwrap();
    assert_eq!(applied.info.id, "channelMixer");
    assert!(
        (result
            .archive
            .controls
            .number(&owner, "psd.mixer.red.green")
            .unwrap()
            - 0.2)
            .abs()
            < 1e-4
    );
    assert_eq!(
        result
            .archive
            .controls
            .number(&owner, "psd.mixer.monochrome"),
        Some(0.0)
    );
}

#[test]
fn importe_remplissage_degrade_lineaire_gdfl_en_fill_natif() {
    let bytes = include_bytes!("fixtures/psd/gradient_fill_linear.psd");
    let parsed = read_psd(bytes).unwrap();
    let gradient = parsed
        .layers
        .iter()
        .find_map(|layer| layer.psd_gradient_fill.clone())
        .expect("dégradé linéaire");
    assert_eq!(gradient.kind, PsdGradientKind::Linear);
    assert!((gradient.angle).abs() < 1e-4);
    assert!((gradient.scale - 1.0).abs() < 1e-4);
    assert!(!gradient.reverse);
    assert_eq!(gradient.interpolation, PsdGradientInterpolation::Classic);
    assert!((gradient.smoothness - 1.0).abs() < 1e-4);
    assert!(gradient.custom_stops);
    assert_eq!(gradient.color_stops.len(), 2);
    assert_eq!(gradient.color_stops[0].color, [255, 0, 0, 255]);
    assert_eq!(gradient.color_stops[1].color, [0, 0, 255, 255]);
    assert_eq!(gradient.opacity_stops.len(), 2);
    assert!((gradient.opacity_stops[0].opacity - 1.0).abs() < 1e-4);

    let result = import_psd(bytes, "degrade.psd", PsdImportOptions::default()).unwrap();
    assert!(result.report.issues.is_empty());
    let layer = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Fill)
        .expect("calque Fill dégradé");
    let Some(Fill::LinearGradient { start, end, stops }) = layer.fill.as_ref() else {
        panic!("dégradé linéaire natif attendu");
    };
    assert!((start.x - 0.0).abs() < 1e-3 && (start.y - 4.0).abs() < 1e-3);
    assert!((end.x - 8.0).abs() < 1e-3 && (end.y - 4.0).abs() < 1e-3);
    assert!(stops.len() > 2, "lissage échantillonné en arrêts");
    assert_eq!(stops.first().unwrap().color, Rgba8::new(255, 0, 0, 255));
    assert_eq!(stops.last().unwrap().color, Rgba8::new(0, 0, 255, 255));
}

#[test]
fn importe_remplissage_degrade_radial_gdfl_en_fill_natif() {
    let bytes = include_bytes!("fixtures/psd/gradient_fill_radial.psd");
    let parsed = read_psd(bytes).unwrap();
    let gradient = parsed
        .layers
        .iter()
        .find_map(|layer| layer.psd_gradient_fill.clone())
        .expect("dégradé radial");
    assert_eq!(gradient.kind, PsdGradientKind::Radial);
    assert!((gradient.scale - 0.5).abs() < 1e-4);
    assert_eq!(gradient.color_stops[0].color, [0, 255, 0, 255]);
    assert_eq!(gradient.color_stops[1].color, [0, 0, 255, 255]);
    assert!((gradient.opacity_stops[0].opacity - 1.0).abs() < 1e-4);
    assert!(gradient.opacity_stops[1].opacity.abs() < 1e-4);

    let result = import_psd(bytes, "radial.psd", PsdImportOptions::default()).unwrap();
    assert!(result.report.issues.is_empty());
    let layer = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Fill)
        .expect("calque Fill radial");
    let Some(Fill::RadialGradient {
        center,
        radius,
        stops,
    }) = layer.fill.as_ref()
    else {
        panic!("dégradé radial natif attendu");
    };
    assert!((center.x - 4.0).abs() < 1e-3 && (center.y - 4.0).abs() < 1e-3);
    assert!((radius - 2.0).abs() < 1e-3);
    assert!(stops.len() > 2);
    assert_eq!(stops.first().unwrap().color, Rgba8::new(0, 255, 0, 255));
    assert_eq!(stops.last().unwrap().color.r, 0);
    assert_eq!(stops.last().unwrap().color.g, 0);
    assert_eq!(stops.last().unwrap().color.b, 255);
    assert_eq!(stops.last().unwrap().color.a, 0);
}

#[test]
fn importe_posterisation_post_en_adjustment_natif() {
    let bytes = include_bytes!("fixtures/psd/posterize_adjustment.psd");
    let parsed = read_psd(bytes).unwrap();
    let levels = parsed
        .layers
        .iter()
        .find_map(|layer| layer.psd_posterize)
        .expect("postérisation");
    assert_eq!(levels, 4);

    let result = import_psd(bytes, "post.psd", PsdImportOptions::default()).unwrap();
    assert!(result.report.issues.is_empty());
    let adjustment = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Adjustment)
        .expect("calque postérisation");
    let instance = adjustment.adjustment_instance.as_ref().unwrap();
    let owner = format!("adj:{instance}");
    let applied = result
        .archive
        .applied_adjustments
        .iter()
        .find(|item| &item.instance_id == instance)
        .unwrap();
    assert_eq!(applied.info.id, "posterize");
    assert_eq!(result.archive.controls.number(&owner, "levels"), Some(4.0));
}

#[test]
fn importe_seuil_thrs_en_adjustment_natif() {
    let bytes = include_bytes!("fixtures/psd/threshold_adjustment.psd");
    let parsed = read_psd(bytes).unwrap();
    let threshold = parsed
        .layers
        .iter()
        .find_map(|layer| layer.psd_threshold)
        .expect("seuil");
    assert_eq!(threshold, 128);

    let result = import_psd(bytes, "seuil.psd", PsdImportOptions::default()).unwrap();
    assert!(result.report.issues.is_empty());
    let adjustment = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Adjustment)
        .expect("calque seuil");
    let instance = adjustment.adjustment_instance.as_ref().unwrap();
    let owner = format!("adj:{instance}");
    let applied = result
        .archive
        .applied_adjustments
        .iter()
        .find(|item| &item.instance_id == instance)
        .unwrap();
    assert_eq!(applied.info.id, "threshold");
    assert_eq!(
        result.archive.controls.number(&owner, "threshold"),
        Some(128.0)
    );
}

#[test]
fn importe_exposition_expa_en_adjustment_et_controles() {
    let bytes = include_bytes!("fixtures/psd/exposure_adjustment.psd");
    let parsed = read_psd(bytes).unwrap();
    let exposure = parsed
        .layers
        .iter()
        .find_map(|layer| layer.psd_exposure)
        .expect("exposition");
    assert!((exposure.exposure - 1.0).abs() < 1e-4);
    assert!((exposure.offset + 0.1).abs() < 1e-4);
    assert!((exposure.gamma - 1.0).abs() < 1e-4);

    let result = import_psd(bytes, "expo.psd", PsdImportOptions::default()).unwrap();
    assert!(result.report.issues.is_empty());
    let adjustment = result
        .archive
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Adjustment)
        .expect("calque exposition");
    let instance = adjustment.adjustment_instance.as_ref().unwrap();
    let owner = format!("adj:{instance}");
    let applied = result
        .archive
        .applied_adjustments
        .iter()
        .find(|item| &item.instance_id == instance)
        .unwrap();
    assert_eq!(applied.info.id, "exposure");
    assert!((result.archive.controls.number(&owner, "exposure").unwrap() - 1.0).abs() < 1e-4);
    assert!(
        (result
            .archive
            .controls
            .number(&owner, "blackPoint")
            .unwrap()
            - 0.1)
            .abs()
            < 1e-4
    );
    assert_eq!(
        result.archive.controls.number(&owner, "preserveLuminance"),
        Some(0.0)
    );
}
