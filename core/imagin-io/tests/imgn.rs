use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use imagin_app::SessionArchive;
use imagin_core::{
    AdjustmentInfo, Affine, AppliedAdjustment, ContentMap, CropSpec, Document, Layer, LayerKind,
    Rgba8, TileGrid,
};
use imagin_io::{
    read_archive, read_archive_file, write_archive, write_archive_file, IMGN_SCHEMA_VERSION,
};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const SPECIAL_ID: &str = "calque/../é %1";

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "imagin-io-imgn-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn full_archive() -> SessionArchive {
    let document = Document {
        name: "Été — Display P3".to_string(),
        width: 300,
        height: 260,
        resolution: 300.0,
        color_space: "Display P3".to_string(),
        bit_depth: 16,
        seed: 42,
        dirty: true,
    };

    let group = Layer::new("groupe", "Groupe principal", LayerKind::Group).with_depth(0);
    let mut group = group;
    group.expanded = false;
    group.opacity = 0.9;

    let mut raster = Layer::new(SPECIAL_ID, "Peinture", LayerKind::Raster)
        .with_subtitle("300 × 260 px")
        .with_depth(1)
        .with_transform(Affine::around(150.0, 130.0, Affine::rotation(0.35)));
    raster.opacity = 0.625;
    raster.blend = "Produit".to_string();
    raster.has_mask = true;

    let mut second = Layer::new("l-second", "Fond", LayerKind::Raster)
        .with_depth(0)
        .with_transform(Affine::translation(-12.5, 4.25));
    second.opacity = 0.8;
    second.blend = "Superposition".to_string();
    second.visible = false;
    second.locked = true;
    second.expanded = false;

    let mut adjustment = Layer::new("l-adjust", "Réglage — Étalonnage", LayerKind::Adjustment)
        .with_subtitle("Ombres · Hautes lumières")
        .with_depth(0)
        .with_adjustment_instance("adj-1");
    adjustment.opacity = 0.85;

    let layers = vec![group, raster, second, adjustment];

    let mut main_grid = TileGrid::new(300, 260);
    main_grid.set(1, 1, Rgba8::new(200, 100, 50, 128));
    main_grid.set(255, 255, Rgba8::new(10, 20, 30, 40));
    main_grid.set(270, 5, Rgba8::new(90, 80, 70, 77));
    main_grid.set(5, 259, Rgba8::new(1, 2, 3, 4));
    main_grid.set(299, 259, Rgba8::new(255, 0, 128, 255));
    // Trous : pixels transparents au milieu des tuiles.
    main_grid.set(2, 1, Rgba8::TRANSPARENT);

    let mut second_grid = TileGrid::new(100, 80);
    second_grid.set(99, 79, Rgba8::new(12, 34, 56, 200));
    second_grid.set(0, 0, Rgba8::new(1, 2, 3, 255));

    let mut mask_grid = TileGrid::new(300, 260);
    mask_grid.set(0, 0, Rgba8::new(255, 255, 255, 255));
    mask_grid.set(299, 259, Rgba8::new(128, 128, 128, 64));
    mask_grid.set(260, 10, Rgba8::new(64, 64, 64, 128));

    let mut selection_grid = TileGrid::new(300, 260);
    selection_grid.set(20, 20, Rgba8::WHITE);
    selection_grid.set(280, 100, Rgba8::new(200, 100, 50, 128));
    selection_grid.set(1, 259, Rgba8::new(10, 20, 30, 40));

    let mut content = ContentMap::new();
    content.set_raster(SPECIAL_ID, Arc::new(main_grid));
    content.set_raster("l-second", Arc::new(second_grid));
    content.set_mask(SPECIAL_ID, Arc::new(mask_grid));

    let applied_adjustments = vec![
        AppliedAdjustment::new(
            "adj-1",
            AdjustmentInfo::new(
                "colorBalance",
                "Étalonnage",
                "Couleur",
                "Roues lift / gamma / gain",
            ),
        ),
        AppliedAdjustment {
            instance_id: "adj-2".to_string(),
            info: AdjustmentInfo::new("exposure", "Exposition", "Lumière", "Luminosité globale"),
            enabled: false,
        },
    ];

    let mut controls = imagin_core::ControlStore::new();
    controls.set_number("adj:adj-1", "exposure", 1.25);
    controls.set_number("adj:adj-1", "temperature", -0.5);
    controls.set_choice("adj:adj-1", "range", "Ombres");
    controls.set_choice("brush", "mode", "Nouveau");

    SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers,
        selected_layer: Some(SPECIAL_ID.to_string()),
        content,
        applied_adjustments,
        controls,
        source_width: 300,
        source_height: 260,
        crop: Some(CropSpec::new(12.5, 8.25, 240, 180, 7.5)),
        selection: Some(Arc::new(selection_grid)),
        foreground_color: Rgba8::new(0x12, 0x34, 0x56, 0x78),
        preview_bypass: true,
    }
}

fn rewrite_zip(
    bytes: &[u8],
    transform: impl FnOnce(Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)>,
) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().expect("nom d'entrée").to_string();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        entries.push((name, data));
    }
    drop(archive);
    let entries = transform(entries);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn aller_retour_complet_sans_perte() {
    let original = full_archive();
    let bytes = write_archive(&original).unwrap();
    // Déterminisme strict des octets produits.
    assert_eq!(write_archive(&original).unwrap(), bytes);

    let decoded = read_archive(&bytes).unwrap();
    assert_eq!(decoded, original);

    // Vérifications champ par champ explicites.
    assert_eq!(decoded.schema_version, 1);
    let document = decoded.document.as_ref().unwrap();
    assert_eq!(document.name, "Été — Display P3");
    assert_eq!((document.width, document.height), (300, 260));
    assert_eq!(document.resolution, 300.0);
    assert_eq!(document.color_space, "Display P3");
    assert_eq!(document.bit_depth, 16);
    assert_eq!(document.seed, 42);
    assert!(document.dirty);
    assert_eq!(decoded.layers.len(), 4);
    assert_eq!(decoded.layers[1].id, SPECIAL_ID);
    assert_eq!(decoded.layers[1].kind, LayerKind::Raster);
    assert_eq!(decoded.layers[1].opacity, 0.625);
    assert_eq!(decoded.layers[1].blend, "Produit");
    assert_eq!(decoded.layers[1].transform, original.layers[1].transform);
    assert_eq!(
        decoded.layers[3].adjustment_instance.as_deref(),
        Some("adj-1")
    );
    assert_eq!(decoded.selected_layer.as_deref(), Some(SPECIAL_ID));
    assert_eq!(decoded.applied_adjustments, original.applied_adjustments);
    assert_eq!(decoded.controls, original.controls);
    assert_eq!(decoded.controls.number("adj:adj-1", "exposure"), Some(1.25));
    assert_eq!(decoded.controls.choice("brush", "mode"), Some("Nouveau"));
    assert_eq!((decoded.source_width, decoded.source_height), (300, 260));
    assert_eq!(decoded.crop, original.crop);
    assert_eq!(decoded.foreground_color, Rgba8::new(0x12, 0x34, 0x56, 0x78));
    assert!(decoded.preview_bypass);
    assert!(decoded.selection.is_some());

    // Exactitude des pixels des tuiles (pas seulement les dimensions).
    let original_grid = original.content.tiles(SPECIAL_ID).unwrap();
    let decoded_grid = decoded.content.tiles(SPECIAL_ID).unwrap();
    assert_eq!((decoded_grid.width(), decoded_grid.height()), (300, 260));
    assert_eq!(decoded_grid.tile_count(), 4);
    for (id, tile) in original_grid.iter_tiles() {
        let decoded_tile = decoded_grid.tile(id).expect("tuile présente");
        assert_eq!(decoded_tile.as_bytes(), tile.as_bytes());
        assert_eq!(decoded_tile.as_bytes().len(), 262_144);
    }
    assert_eq!(decoded_grid.get(1, 1), Rgba8::new(200, 100, 50, 128));
    assert_eq!(decoded_grid.get(2, 1), Rgba8::TRANSPARENT);
    assert_eq!(decoded_grid.get(255, 255), Rgba8::new(10, 20, 30, 40));
    assert_eq!(decoded_grid.get(270, 5), Rgba8::new(90, 80, 70, 77));
    assert_eq!(decoded_grid.get(5, 259), Rgba8::new(1, 2, 3, 4));
    assert_eq!(decoded_grid.get(299, 259), Rgba8::new(255, 0, 128, 255));

    let second_original = original.content.tiles("l-second").unwrap();
    let second_decoded = decoded.content.tiles("l-second").unwrap();
    for (id, tile) in second_original.iter_tiles() {
        assert_eq!(second_decoded.tile(id).unwrap().as_bytes(), tile.as_bytes());
    }
    assert_eq!(second_decoded.get(99, 79), Rgba8::new(12, 34, 56, 200));

    // Masque (identifiant spécial) et sélection : pixels exacts.
    let mask_original = original.content.mask(SPECIAL_ID).unwrap();
    let mask_decoded = decoded.content.mask(SPECIAL_ID).unwrap();
    for (id, tile) in mask_original.iter_tiles() {
        assert_eq!(mask_decoded.tile(id).unwrap().as_bytes(), tile.as_bytes());
    }
    assert_eq!(mask_decoded.get(299, 259), Rgba8::new(128, 128, 128, 64));

    let sel_original = original.selection.as_ref().unwrap();
    let sel_decoded = decoded.selection.as_ref().unwrap();
    for (id, tile) in sel_original.iter_tiles() {
        assert_eq!(sel_decoded.tile(id).unwrap().as_bytes(), tile.as_bytes());
    }
    assert_eq!(sel_decoded.get(280, 100), Rgba8::new(200, 100, 50, 128));
}

#[test]
fn manifeste_et_chemins_zip_inspectables() {
    let archive = full_archive();
    let bytes = write_archive(&archive).unwrap();
    let mut zip = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();

    // Le manifeste est du JSON lisible avec schema_version/canvas/layers.
    let mut manifest_text = String::new();
    zip.by_name("manifest.json")
        .unwrap()
        .read_to_string(&mut manifest_text)
        .unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest_text).unwrap();
    assert_eq!(
        manifest["schema_version"].as_str(),
        Some(IMGN_SCHEMA_VERSION)
    );
    assert_eq!(manifest["canvas"]["color_space"], "Display P3");
    assert_eq!(manifest["canvas"]["width"], 300);
    assert_eq!(manifest["layers"].as_array().unwrap().len(), 4);
    assert_eq!(manifest["layers"][2]["id"], "l-second");
    assert_eq!(manifest["has_selection"], true);
    assert_eq!(manifest["crop"]["angle_degrees"], 7.5);

    // Tous les noms d'entrées sont sûrs (pas de traversée).
    for index in 0..zip.len() {
        let entry = zip.by_index(index).unwrap();
        let name = entry.name().expect("nom d'entrée").to_string();
        assert!(!name.contains(".."), "nom dangereux : {name}");
        assert!(!name.contains('\\'), "séparateur interdit : {name}");
        assert!(!name.starts_with('/'), "chemin absolu : {name}");
    }

    // Identifiant spécial encodé en segment sûr.
    let encoded = "calque%2F%2E%2E%2F%C3%A9%20%251";
    let mut index_text = String::new();
    zip.by_name(&format!("layers/{encoded}/tiles.json"))
        .unwrap()
        .read_to_string(&mut index_text)
        .unwrap();
    let index: serde_json::Value = serde_json::from_str(&index_text).unwrap();
    assert_eq!(index["width"], 300);
    assert_eq!(index["height"], 260);
    assert_eq!(index["tiles"].as_array().unwrap().len(), 4);

    // Une tuile décompressée via zip fait exactement 262 144 octets et
    // correspond aux pixels d'origine.
    let mut tile_bytes = Vec::new();
    zip.by_name(&format!("layers/{encoded}/1_1.imgnr"))
        .unwrap()
        .read_to_end(&mut tile_bytes)
        .unwrap();
    assert_eq!(tile_bytes.len(), 262_144);
    let original_tile = archive
        .content
        .tiles(SPECIAL_ID)
        .unwrap()
        .tile(imagin_core::TileId::new(1, 1))
        .unwrap();
    assert_eq!(tile_bytes, original_tile.as_bytes());
}

#[test]
fn archive_vide_refusee() {
    let empty = SessionArchive::default();
    let error = write_archive(&empty).unwrap_err();
    assert_eq!(error.code, "empty_archive");

    let error = read_archive(&[]).unwrap_err();
    assert_eq!(error.code, "empty_archive");
}

#[test]
fn ecriture_atomique_et_ecrasement() {
    let dir = temp_dir("atomic");
    let path = dir.join("nested/deeper/session.imgn");
    let archive = full_archive();

    write_archive_file(&path, &archive).unwrap();
    assert_eq!(read_archive_file(&path).unwrap(), archive);

    let parent = path.parent().unwrap();
    let names: Vec<String> = fs::read_dir(parent)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["session.imgn".to_string()]);
    assert!(names.iter().all(|name| !name.ends_with(".tmp")));

    // Écrasement atomique d'une archive modifiée.
    let mut modified = archive.clone();
    modified.document.as_mut().unwrap().name = "Modifié".to_string();
    modified.preview_bypass = false;
    write_archive_file(&path, &modified).unwrap();
    assert_eq!(read_archive_file(&path).unwrap(), modified);

    let names: Vec<String> = fs::read_dir(parent)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["session.imgn".to_string()]);

    // Lecture d'un fichier absent → erreur typée io_error.
    let error = read_archive_file(&dir.join("absent.imgn")).unwrap_err();
    assert_eq!(error.code, "io_error");

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn erreurs_typees_archive_corrompue() {
    let archive = full_archive();
    let valid = write_archive(&archive).unwrap();

    // JSON du manifeste corrompu.
    let corrupted_manifest = rewrite_zip(&valid, |mut entries| {
        for (name, data) in &mut entries {
            if name == "manifest.json" {
                *data = b"{ ceci n'est pas du JSON".to_vec();
            }
        }
        entries
    });
    assert_eq!(
        read_archive(&corrupted_manifest).unwrap_err().code,
        "corrupt_archive"
    );

    // Mauvaise taille de tuile.
    let truncated_tile = rewrite_zip(&valid, |mut entries| {
        for (name, data) in &mut entries {
            if name.ends_with(".imgnr") {
                data.truncate(100_000);
                break;
            }
        }
        entries
    });
    assert_eq!(
        read_archive(&truncated_tile).unwrap_err().code,
        "invalid_tile"
    );

    // Octets aléatoires / non-ZIP.
    assert_eq!(
        read_archive(b"\x00\x01\x02 pas un zip \xff\xfe")
            .unwrap_err()
            .code,
        "corrupt_archive"
    );
    let mut truncated_archive = valid.clone();
    truncated_archive.truncate(valid.len() / 2);
    assert_eq!(
        read_archive(&truncated_archive).unwrap_err().code,
        "corrupt_archive"
    );

    // MAJOR inconnu → unsupported_schema.
    let unknown_major = rewrite_zip(&valid, |mut entries| {
        for (name, data) in &mut entries {
            if name == "manifest.json" {
                let mut value: serde_json::Value = serde_json::from_slice(data).unwrap();
                value["schema_version"] = serde_json::Value::String("2.0".to_string());
                *data = serde_json::to_vec(&value).unwrap();
            }
        }
        entries
    });
    assert_eq!(
        read_archive(&unknown_major).unwrap_err().code,
        "unsupported_schema"
    );

    // MINOR supérieur accepté si les champs connus sont valides (extra ignoré).
    let future_minor = rewrite_zip(&valid, |mut entries| {
        for (name, data) in &mut entries {
            if name == "manifest.json" {
                let mut value: serde_json::Value = serde_json::from_slice(data).unwrap();
                value["schema_version"] = serde_json::Value::String("1.7".to_string());
                value["champ_futur"] = serde_json::Value::String("ignoré".to_string());
                *data = serde_json::to_vec(&value).unwrap();
            }
        }
        entries
    });
    assert_eq!(read_archive(&future_minor).unwrap(), archive);

    // Chemin dangereux ajouté au ZIP.
    let dangerous_path = rewrite_zip(&valid, |mut entries| {
        entries.push(("../evil.txt".to_string(), b"x".to_vec()));
        entries
    });
    assert_eq!(
        read_archive(&dangerous_path).unwrap_err().code,
        "corrupt_archive"
    );
}
