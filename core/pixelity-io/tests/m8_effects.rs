//! Sérialisation `.pixelity` (héritée `.imgn`) et WAL de la pile d'effets non destructifs M8 :
//! aller-retour sans perte, ordre, activation, contrôles et rétrocompatibilité.

use std::io::{Cursor, Read, Write};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use pixelity_app::SessionArchive;
use pixelity_core::{
    ContentMap, ControlStore, Document, EffectInstance, Layer, LayerKind, Rgba8, TileGrid,
};
use pixelity_io::{read_archive, write_archive, WalJournal};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

fn temp_path(label: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "pixelity-io-m8-effects-{label}-{}-{nanos}.wal",
        std::process::id()
    ))
}

fn archive_with_effects() -> SessionArchive {
    let document = Document {
        name: "Effets M8".to_string(),
        width: 64,
        height: 48,
        resolution: 72.0,
        color_space: "sRGB".to_string(),
        bit_depth: 8,
        icc_profile: None,
        seed: 9,
        dirty: true,
    };
    let layer = Layer::new("l-1", "Peinture", LayerKind::Raster).with_effects(vec![
        EffectInstance::new("fx-1", "posterize"),
        EffectInstance {
            id: "fx-2".to_string(),
            effect_id: "gaussian".to_string(),
            enabled: false,
        },
        EffectInstance::new("fx-3", "inconnuVersionFuture"),
    ]);
    let grid = TileGrid::from_fn(64, 48, |x, y| Rgba8::new(x as u8, y as u8, 90, 255));
    let mut content = ContentMap::new();
    content.set_raster("l-1", Arc::new(grid));
    let mut controls = ControlStore::new();
    controls.set_number("effect:fx-1", "levels", 5.0);
    controls.set_number("effect:fx-2", "radius", 12.0);
    controls.set_choice("effect:fx-2", "quality", "Haute");
    SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers: vec![layer],
        selected_layer: Some("l-1".to_string()),
        content,
        applied_adjustments: Vec::new(),
        controls,
        source_width: 64,
        source_height: 48,
        crop: None,
        selection: None,
        preview_bypass: false,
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
fn aller_retour_imgn_conserve_pile_ordre_et_controles() {
    let original = archive_with_effects();
    let bytes = write_archive(&original).expect("écriture");
    assert_eq!(write_archive(&original).unwrap(), bytes);

    let mut zip = ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut manifest_text = String::new();
    zip.by_name("manifest.json")
        .unwrap()
        .read_to_string(&mut manifest_text)
        .unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest_text).unwrap();
    let effects = &manifest["layers"][0]["effects"];
    assert_eq!(effects.as_array().unwrap().len(), 3);
    assert_eq!(effects[0]["id"], "fx-1");
    assert_eq!(effects[0]["effect_id"], "posterize");
    assert_eq!(effects[0]["enabled"], true);
    assert_eq!(effects[1]["id"], "fx-2");
    assert_eq!(effects[1]["effect_id"], "gaussian");
    assert_eq!(effects[1]["enabled"], false);
    assert_eq!(effects[2]["effect_id"], "inconnuVersionFuture");

    let decoded = read_archive(&bytes).expect("lecture");
    assert_eq!(decoded, original);
    let layer = &decoded.layers[0];
    assert_eq!(layer.effects.len(), 3);
    assert_eq!(layer.effects[0].effect_id, "posterize");
    assert!(layer.effects[0].enabled);
    assert!(!layer.effects[1].enabled);
    assert_eq!(decoded.controls.number("effect:fx-1", "levels"), Some(5.0));
    assert_eq!(
        decoded.controls.choice("effect:fx-2", "quality"),
        Some("Haute")
    );
}

#[test]
fn ancien_manifeste_sans_champ_effects_reste_lisible() {
    let bytes = write_archive(&archive_with_effects()).unwrap();
    let legacy = rewrite_zip(&bytes, |mut entries| {
        for (name, data) in entries.iter_mut() {
            if name == "manifest.json" {
                let mut manifest: serde_json::Value = serde_json::from_slice(data).unwrap();
                for layer in manifest["layers"].as_array_mut().unwrap() {
                    layer.as_object_mut().unwrap().remove("effects");
                }
                *data = serde_json::to_vec_pretty(&manifest).unwrap();
            }
        }
        entries
    });
    let decoded = read_archive(&legacy).expect("archive antérieure lisible");
    assert!(decoded.layers[0].effects.is_empty());
    assert_eq!(decoded.controls.number("effect:fx-1", "levels"), Some(5.0));
}

#[test]
fn wal_conserve_et_restaure_les_effets() {
    let path = temp_path("roundtrip");
    let original = archive_with_effects();
    let mut journal = WalJournal::new(&path);
    journal.append(1, &original).expect("append WAL");
    let recovered = journal
        .recover_archive()
        .expect("récupération")
        .expect("archive WAL");
    assert_eq!(recovered, original);
    assert_eq!(recovered.layers[0].effects.len(), 3);
    assert!(!recovered.layers[0].effects[1].enabled);
    let _ = std::fs::remove_file(&path);
}
