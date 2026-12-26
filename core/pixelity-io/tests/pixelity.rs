//! Format natif `.pixelity` et convertisseur factice `.imgn` → `.pixelity` :
//! aller-retour sans perte, constantes d'extension/MIME, conversion legacy et
//! persistance atomique.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use pixelity_app::SessionArchive;
use pixelity_core::{
    ContentMap, Document, Fill, FillRule, GradientStop, Layer, LayerKind, PathNode, RecentDocument,
    Rgba8, Subpath, TileGrid, Vec2, VectorData, VectorPath,
};
use pixelity_io::{
    convert_legacy_imgn_to_pixelity, has_legacy_imgn_extension, has_pixelity_extension,
    load_recent_projects, read_pixelity, read_pixelity_file, save_recent_projects, write_archive,
    write_pixelity, write_pixelity_file, LegacyImgnToPixelityConverter, LEGACY_IMGN_MIME_TYPE,
    PIXELITY_EXTENSION, PIXELITY_MIME_TYPE, PIXELITY_SCHEMA_VERSION,
};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "pixelity-io-pixelity-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_archive() -> SessionArchive {
    let document = Document {
        name: "Projet Pixelity".to_string(),
        width: 32,
        height: 24,
        resolution: 144.0,
        color_space: "sRGB".to_string(),
        bit_depth: 8,
        icc_profile: Some(vec![0x00, 0x01, 0x02, 0x03, 0xFF, 0x10]),
        dirty: false,
        seed: 7,
    };
    let mut grid = TileGrid::new(32, 24);
    grid.set(3, 4, Rgba8::new(10, 20, 30, 128));
    grid.set(31, 23, Rgba8::new(255, 0, 128, 255));
    let mut content = ContentMap::new();
    content.set_raster("l-1", Arc::new(grid));
    let mut layer =
        Layer::new("l-1", "Calque", LayerKind::Raster).with_mask_settings(0.6, 1.5, true);
    layer.fill_opacity = 0.75;
    layer.clipping = true;
    layer.mask_linked = false;
    layer.mask_disabled = true;
    layer.lock_transparency = true;
    layer.lock_position = true;
    let mut controls = pixelity_core::ControlStore::new();
    controls.set_number("adj:adj-1", "psd.curves.rgb.0.x", 0.0);
    controls.set_number("adj:adj-1", "psd.curves.rgb.0.y", 0.0);
    controls.set_number("adj:adj-1", "psd.levels.red.inBlack", 0.2);
    SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers: vec![layer],
        selected_layer: Some("l-1".to_string()),
        content,
        controls,
        source_width: 32,
        source_height: 24,
        ..SessionArchive::default()
    }
}

#[test]
fn constantes_natives_et_extensions() {
    assert_eq!(PIXELITY_EXTENSION, "pixelity");
    assert_eq!(PIXELITY_MIME_TYPE, "application/x-pixelity");
    assert_eq!(LEGACY_IMGN_MIME_TYPE, "application/x-imgn");
    assert_eq!(PIXELITY_SCHEMA_VERSION, "1.0");

    assert!(has_pixelity_extension("dessin.pixelity"));
    assert!(has_pixelity_extension("DESSIN.PIXELITY"));
    assert!(!has_pixelity_extension("dessin.imgn"));
    assert!(has_legacy_imgn_extension("ancien.imgn"));
    assert!(has_legacy_imgn_extension("ANCIEN.IMGN"));
    assert!(!has_legacy_imgn_extension("dessin.pixelity"));
}

#[test]
fn aller_retour_natif_pixelity_sans_perte() {
    let archive = sample_archive();
    let bytes = write_pixelity(&archive).unwrap();
    assert_eq!(bytes, write_archive(&archive).unwrap());
    let decoded = read_pixelity(&bytes).unwrap();
    assert_eq!(decoded, archive);
    let document = decoded.document.as_ref().unwrap();
    assert_eq!(
        document.icc_profile,
        Some(vec![0x00, 0x01, 0x02, 0x03, 0xFF, 0x10])
    );
    let layer = &decoded.layers[0];
    assert_eq!(layer.fill_opacity, 0.75);
    assert!(layer.clipping);
    assert_eq!(layer.mask_density, 0.6);
    assert_eq!(layer.mask_feather, 1.5);
    assert!(layer.mask_inverted);
    assert!(!layer.mask_linked);
    assert!(layer.mask_disabled);
    assert!(layer.lock_transparency);
    assert!(layer.lock_position);
    assert_eq!(
        decoded.controls.number("adj:adj-1", "psd.curves.rgb.0.y"),
        Some(0.0)
    );
    assert_eq!(
        decoded
            .controls
            .number("adj:adj-1", "psd.levels.red.inBlack"),
        Some(0.2)
    );
    assert_eq!(write_pixelity(&archive).unwrap(), bytes);
}

#[test]
fn conversion_factice_imgn_vers_pixelity() {
    let archive = sample_archive();
    let legacy_bytes = write_archive(&archive).unwrap();

    // Le convertisseur factice valide l'ancienne archive et la ré-émet à
    // l'identique sous forme d'archive `.pixelity` (même schéma 1.0).
    let converted = LegacyImgnToPixelityConverter::new()
        .convert(&legacy_bytes)
        .unwrap();
    assert_eq!(converted, write_pixelity(&archive).unwrap());
    assert_eq!(
        convert_legacy_imgn_to_pixelity(&legacy_bytes).unwrap(),
        converted
    );
    assert_eq!(read_pixelity(&converted).unwrap(), archive);

    // Les erreurs typées du lecteur sont propagées sans panic.
    assert_eq!(
        LegacyImgnToPixelityConverter::new()
            .convert(&[])
            .unwrap_err()
            .code,
        "empty_archive"
    );
    assert_eq!(
        LegacyImgnToPixelityConverter::new()
            .convert(b"pas une archive")
            .unwrap_err()
            .code,
        "corrupt_archive"
    );
}

#[test]
fn ecriture_fichier_pixelity_atomique() {
    let dir = temp_dir("file");
    let path = dir.join("nested/session.pixelity");
    let archive = sample_archive();

    write_pixelity_file(&path, &archive).unwrap();
    assert_eq!(read_pixelity_file(&path).unwrap(), archive);
    let parent = path.parent().unwrap();
    let names: Vec<String> = fs::read_dir(parent)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["session.pixelity".to_string()]);
    assert!(names.iter().all(|name| !name.ends_with(".tmp")));

    // L'extension historique reste lisible par le lecteur natif.
    let legacy_path = dir.join("ancien.imgn");
    write_pixelity_file(&legacy_path, &archive).unwrap();
    assert_eq!(read_pixelity_file(&legacy_path).unwrap(), archive);

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn recents_ecrivent_en_pixelity_et_lisent_les_anciens_fichiers() {
    let dir = temp_dir("recents");
    let dir = dir.join("storage");
    let archive = sample_archive();
    let recent = RecentDocument::new("Projet Pixelity", "32 × 24 px", "à l'instant", 7);

    save_recent_projects(&dir, &[(recent.clone(), Some(archive.clone()))]).unwrap();
    assert!(dir.join("recents/recent-0.pixelity").exists());
    let loaded = load_recent_projects(&dir);
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].0.name, "Projet Pixelity");
    assert!(loaded[0].0.temporary);
    assert_eq!(loaded[0].1, Some(archive.clone()));

    // Un projet enregistré ne stocke que son emplacement système.
    let saved = RecentDocument::saved(
        "Projet enregistré",
        "32 × 24 px",
        "à l'instant",
        8,
        "content://documents/42",
    );
    save_recent_projects(&dir, &[(saved.clone(), None)]).unwrap();
    assert!(!dir.join("recents/recent-0.pixelity").exists());
    let loaded = load_recent_projects(&dir);
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].0, saved);
    assert!(loaded[0].1.is_none());
    save_recent_projects(&dir, &[(recent.clone(), Some(archive.clone()))]).unwrap();

    // Ancien index pointant vers `recent-0.imgn` : toujours chargé.
    let legacy_dir = temp_dir("recents-legacy").join("storage");
    let recents_dir = legacy_dir.join("recents");
    fs::create_dir_all(&recents_dir).unwrap();
    write_pixelity_file(&recents_dir.join("recent-0.imgn"), &archive).unwrap();
    let index = serde_json::json!([{
        "name": recent.name,
        "size": recent.size,
        "age": recent.age,
        "seed": recent.seed,
        "file": "recent-0.imgn",
    }]);
    fs::write(
        recents_dir.join("index.json"),
        serde_json::to_vec_pretty(&index).unwrap(),
    )
    .unwrap();
    let loaded = load_recent_projects(&legacy_dir);
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].1, Some(archive));

    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(legacy_dir.parent().unwrap()).unwrap();
}

#[test]
fn archive_persiste_calque_de_remplissage_et_masque_vectoriel() {
    let path = VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(2.0, 3.0)),
                PathNode::corner(Vec2::new(20.0, 3.0)),
                PathNode::corner(Vec2::new(20.0, 18.0)),
                PathNode::corner(Vec2::new(2.0, 18.0)),
            ],
            closed: true,
        }],
    };
    let vector_mask = VectorData {
        shape: None,
        path,
        fill: None,
        stroke: None,
        fill_rule: FillRule::EvenOdd,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let fill = Fill::LinearGradient {
        start: Vec2::new(2.0, 3.0),
        end: Vec2::new(20.0, 18.0),
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Rgba8::rgb(255, 128, 0),
            },
            GradientStop {
                offset: 1.0,
                color: Rgba8::rgb(20, 40, 220),
            },
        ],
    };
    let layer = Layer::new("fill-1", "Forme", LayerKind::Fill)
        .with_fill(fill.clone())
        .with_vector_mask(vector_mask.clone());
    let archive = SessionArchive {
        schema_version: 1,
        document: Some(Document {
            name: "Remplissage".to_string(),
            width: 32,
            height: 24,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            icc_profile: None,
            dirty: false,
            seed: 1,
        }),
        layers: vec![layer],
        selected_layer: Some("fill-1".to_string()),
        source_width: 32,
        source_height: 24,
        ..SessionArchive::default()
    };
    let bytes = write_pixelity(&archive).unwrap();
    let decoded = read_pixelity(&bytes).unwrap();
    assert_eq!(decoded, archive);
    let decoded_layer = &decoded.layers[0];
    assert_eq!(decoded_layer.kind, LayerKind::Fill);
    assert_eq!(decoded_layer.fill, Some(fill));
    assert_eq!(decoded_layer.vector_mask, Some(vector_mask));
    assert_eq!(write_pixelity(&decoded).unwrap(), bytes);
}
