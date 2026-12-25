use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use pixelity_app::SessionArchive;
use pixelity_core::{
    AdjustmentInfo, Affine, AppliedAdjustment, Bevel, ContentMap, CropSpec, Document, DropShadow,
    Fill, FillRule, Glow, GradientStop, InnerShadow, Layer, LayerKind, LayerStyle, LineCap,
    LineJoin, PathNode, PathStroke, Rect, Rgba8, Satin, ShapeGeometry, ShapeKind, StrokePosition,
    StyleStroke, Subpath, TextAlign, TextCharacterRun, TextCharacterStyle, TextData, TextDirection,
    TextOrigin, TextOverflow, TextParagraphRun, TextParagraphStyle, TextRange, TileGrid, Vec2,
    VectorData, VectorPath,
};
use pixelity_io::{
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
        "pixelity-io-imgn-{label}-{}-{nanos}",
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
        icc_profile: None,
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

    let mut controls = pixelity_core::ControlStore::new();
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
        .tile(pixelity_core::TileId::new(1, 1))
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
    let path = dir.join("nested/deeper/session.pixelity");
    let archive = full_archive();

    write_archive_file(&path, &archive).unwrap();
    assert_eq!(read_archive_file(&path).unwrap(), archive);

    let parent = path.parent().unwrap();
    let names: Vec<String> = fs::read_dir(parent)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["session.pixelity".to_string()]);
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
    assert_eq!(names, vec!["session.pixelity".to_string()]);

    // Lecture d'un fichier absent → erreur typée io_error.
    let error = read_archive_file(&dir.join("absent.pixelity")).unwrap_err();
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

fn m7_archive() -> SessionArchive {
    let document = Document {
        name: "M7 — vecteurs et texte".to_string(),
        width: 640,
        height: 480,
        resolution: 300.0,
        color_space: "sRGB".to_string(),
        bit_depth: 8,
        icc_profile: None,
        seed: 11,
        dirty: true,
    };

    let vector = Layer::new("l-vector", "Étoile", LayerKind::Vector)
        .with_subtitle("Vecteur")
        .with_depth(0)
        .with_vector(VectorData {
            shape: Some(ShapeGeometry {
                kind: ShapeKind::Star,
                rect: Rect::new(20, 30, 200, 180),
                corner_radius: 4.5,
                sides: 7,
                inner_ratio: 0.42,
            }),
            path: VectorPath {
                subpaths: vec![
                    Subpath {
                        nodes: vec![
                            PathNode {
                                point: Vec2::new(10.5, 20.25),
                                in_handle: Some(Vec2::new(-3.0, 1.5)),
                                out_handle: Some(Vec2::new(4.0, -2.0)),
                                smooth: true,
                            },
                            PathNode::corner(Vec2::new(110.0, 20.0)),
                        ],
                        closed: true,
                    },
                    Subpath {
                        nodes: vec![PathNode::corner(Vec2::new(50.0, 50.0))],
                        closed: false,
                    },
                ],
            },
            fill: Some(Fill::LinearGradient {
                start: Vec2::new(20.0, 30.0),
                end: Vec2::new(220.0, 210.0),
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: Rgba8::new(0xFF, 0x00, 0x00, 0xFF),
                    },
                    GradientStop {
                        offset: 0.55,
                        color: Rgba8::new(0x00, 0xFF, 0x80, 0xCC),
                    },
                    GradientStop {
                        offset: 1.0,
                        color: Rgba8::new(0x00, 0x00, 0xFF, 0x00),
                    },
                ],
            }),
            stroke: Some(PathStroke {
                color: Rgba8::rgb(12, 34, 56),
                width: 3.25,
                cap: LineCap::Round,
                join: LineJoin::Bevel,
                dash: vec![6.0, 2.5, 1.0],

                gradient: None,

                opacity: 1.0,
            }),
            fill_rule: FillRule::EvenOdd,

            fills: Vec::new(),
            strokes: Vec::new(),
        });

    let text = Layer::new("l-text", "Texte — Bonjour", LayerKind::Text)
        .with_subtitle("Archivo · 64 px")
        .with_depth(0)
        .with_text(TextData {
            content: "Bonjour\nsur un tracé".to_string(),
            font_family: "Archivo".to_string(),
            font_size: 64.0,
            font_weight: 700,
            color: Rgba8::new(0x12, 0x34, 0x56, 0xAB),
            align: TextAlign::Justify,
            tracking: 0.075,
            line_height: 1.35,
            ligatures: false,
            position: Vec2::new(42.5, 84.25),
            box_width: 320.0,
            box_height: 180.0,
            overflow: TextOverflow::Visible,
            italic: true,
            kerning: 0.02,
            baseline_shift: 1.5,
            horizontal_scale: 1.1,
            vertical_scale: 0.95,
            underline: true,
            strikethrough: true,
            space_before: 4.0,
            space_after: 8.0,
            first_line_indent: 12.0,
            start_indent: 6.0,
            end_indent: 3.0,
            hyphenation: true,
            direction: TextDirection::Rtl,
            origin: TextOrigin::Point,
            point_origin: Some(Vec2::new(50.5, 90.25)),
            character_runs: vec![TextCharacterRun {
                range: TextRange::new(0, 3),
                style: TextCharacterStyle {
                    font_family: "Inter".to_string(),
                    font_size: 48.0,
                    font_weight: 600,
                    italic: true,
                    color: Rgba8::rgb(200, 10, 20),
                    tracking: 0.1,
                    underline: true,
                    strikethrough: true,
                    ..TextCharacterStyle::default()
                },
            }],
            paragraph_runs: vec![TextParagraphRun {
                range: TextRange::new(0, 5),
                style: TextParagraphStyle {
                    align: TextAlign::Right,
                    line_height: 1.6,
                    space_before: 2.0,
                    space_after: 4.0,
                    first_line_indent: 5.0,
                    start_indent: 1.0,
                    end_indent: 2.0,
                    hyphenation: true,
                    direction: TextDirection::Rtl,
                },
            }],
            path_layer_id: Some("l-vector".to_string()),
            path_offset: 0.125,
            path_flip: true,
            path_spacing: 0.05,
        });

    let mut styled = Layer::new("l-style", "Raster stylé", LayerKind::Raster)
        .with_subtitle("640 × 480 px")
        .with_depth(0);
    styled.styles = Some(LayerStyle {
        stroke: Some(StyleStroke {
            color: Rgba8::new(0x10, 0x20, 0x30, 0xF0),
            width: 5.5,
            position: StrokePosition::Inside,
        }),
        shadows: vec![
            DropShadow {
                color: Rgba8::new(0, 0, 0, 0x90),
                offset_x: 2.0,
                offset_y: 4.0,
                blur: 8.0,
                spread: 1.5,
            },
            DropShadow {
                color: Rgba8::new(30, 60, 90, 0x40),
                offset_x: -1.0,
                offset_y: 2.0,
                blur: 3.0,
                spread: 0.0,
            },
        ],
        fill: Some(Fill::RadialGradient {
            center: Vec2::new(160.0, 120.0),
            radius: 90.0,
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: Rgba8::WHITE,
                },
                GradientStop {
                    offset: 1.0,
                    color: Rgba8::new(0, 0, 0, 0x33),
                },
            ],
        }),

        ..LayerStyle::default()
    });

    let mut grid = TileGrid::new(640, 480);
    grid.set(3, 4, Rgba8::new(9, 8, 7, 6));
    let mut content = ContentMap::new();
    content.set_raster("l-style", Arc::new(grid));

    SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers: vec![vector, text, styled],
        selected_layer: Some("l-vector".to_string()),
        content,
        applied_adjustments: Vec::new(),
        controls: pixelity_core::ControlStore::new(),
        source_width: 640,
        source_height: 480,
        crop: None,
        selection: None,
        preview_bypass: false,
    }
}

#[test]
fn aller_retour_vector_text_et_styles() {
    let original = m7_archive();
    let bytes = write_archive(&original).unwrap();
    assert_eq!(write_archive(&original).unwrap(), bytes);

    // Le manifeste contient des objets typés lisibles.
    let mut zip = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
    let mut manifest_text = String::new();
    zip.by_name("manifest.json")
        .unwrap()
        .read_to_string(&mut manifest_text)
        .unwrap();
    drop(zip);
    let manifest: serde_json::Value = serde_json::from_str(&manifest_text).unwrap();
    let layers = manifest["layers"].as_array().unwrap();
    assert_eq!(layers[0]["kind"], "vector");
    assert_eq!(layers[0]["vector"]["shape"]["kind"], "star");
    assert_eq!(layers[0]["vector"]["path"]["subpaths"][0]["closed"], true);
    assert_eq!(layers[0]["vector"]["fill"]["type"], "linear_gradient");
    assert_eq!(
        layers[0]["vector"]["fill"]["stops"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(layers[0]["vector"]["stroke"]["cap"], "round");
    assert_eq!(layers[0]["vector"]["fill_rule"], "evenodd");
    assert_eq!(layers[1]["kind"], "text");
    assert_eq!(layers[1]["text"]["align"], "justify");
    assert_eq!(layers[1]["text"]["path_layer_id"], "l-vector");
    assert_eq!(layers[1]["text"]["max_width"], 320.0);
    assert_eq!(layers[1]["text"]["box_width"], 320.0);
    assert_eq!(layers[1]["text"]["box_height"], 180.0);
    assert_eq!(layers[1]["text"]["overflow"], "visible");
    assert_eq!(layers[1]["text"]["origin"], "point");
    assert_eq!(layers[1]["text"]["direction"], "rtl");
    assert_eq!(
        layers[1]["text"]["character_runs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        layers[1]["text"]["paragraph_runs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(layers[2]["styles"]["stroke"]["position"], "inside");
    assert_eq!(layers[2]["styles"]["shadows"].as_array().unwrap().len(), 2);
    assert_eq!(layers[2]["styles"]["fill"]["type"], "radial_gradient");
    assert!(layers[0].get("text").is_none());
    assert!(layers[1].get("vector").is_none());

    let decoded = read_archive(&bytes).unwrap();
    assert_eq!(decoded, original);
    let vector_layer = decoded
        .layers
        .iter()
        .find(|layer| layer.id == "l-vector")
        .unwrap();
    assert_eq!(vector_layer.vector, original.layers[0].vector);
    let text_layer = decoded
        .layers
        .iter()
        .find(|layer| layer.id == "l-text")
        .unwrap();
    assert_eq!(text_layer.text, original.layers[1].text);
    let styled_layer = decoded
        .layers
        .iter()
        .find(|layer| layer.id == "l-style")
        .unwrap();
    assert_eq!(styled_layer.styles, original.layers[2].styles);
    assert!(styled_layer.vector.is_none());
    assert!(styled_layer.text.is_none());
}

#[test]
fn ancien_manifeste_sans_champs_m7_reste_lisible() {
    // Archive sans champ M7 : le manifeste écrit ne contient déjà aucune clé
    // vector/text/styles (skip_serializing_if) et reste lisible tel quel.
    let original = full_archive();
    let bytes = write_archive(&original).unwrap();
    let mut zip = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
    let mut manifest_text = String::new();
    zip.by_name("manifest.json")
        .unwrap()
        .read_to_string(&mut manifest_text)
        .unwrap();
    drop(zip);
    let manifest: serde_json::Value = serde_json::from_str(&manifest_text).unwrap();
    for layer in manifest["layers"].as_array().unwrap() {
        assert!(layer.get("vector").is_none());
        assert!(layer.get("text").is_none());
        assert!(layer.get("styles").is_none());
    }

    // Ancien manifeste schéma 1.0 sans ces clés explicites : lisible.
    let legacy = rewrite_zip(&bytes, |mut entries| {
        for (name, data) in &mut entries {
            if name == "manifest.json" {
                let mut value: serde_json::Value = serde_json::from_slice(data).unwrap();
                value["schema_version"] = serde_json::Value::String("1.0".to_string());
                if let Some(canvas) = value["canvas"].as_object_mut() {
                    canvas.remove("icc_profile");
                }
                for layer in value["layers"].as_array_mut().unwrap() {
                    if let Some(object) = layer.as_object_mut() {
                        object.remove("vector");
                        object.remove("text");
                        object.remove("styles");
                        for key in [
                            "fill_opacity",
                            "clipping",
                            "lock_transparency",
                            "lock_position",
                            "mask_density",
                            "mask_feather",
                            "mask_inverted",
                            "mask_linked",
                            "mask_disabled",
                        ] {
                            object.remove(key);
                        }
                    }
                }
                *data = serde_json::to_vec(&value).unwrap();
            }
        }
        entries
    });
    let decoded = read_archive(&legacy).unwrap();
    assert_eq!(decoded, original);
    let first_layer = &decoded.layers[0];
    assert_eq!(first_layer.fill_opacity, 1.0);
    assert!(!first_layer.clipping);
    assert_eq!(first_layer.mask_density, 1.0);
    assert_eq!(first_layer.mask_feather, 0.0);
    assert!(!first_layer.mask_inverted);
    assert!(first_layer.mask_linked);
    assert!(!first_layer.mask_disabled);
    assert!(!first_layer.lock_transparency);
    assert!(!first_layer.lock_position);
    assert!(decoded
        .layers
        .iter()
        .all(|layer| layer.vector.is_none() && layer.text.is_none() && layer.styles.is_none()));

    // Même opération sur une archive M7 : lisible, champs M7 absents (None).
    let m7 = m7_archive();
    let m7_bytes = write_archive(&m7).unwrap();
    let legacy_m7 = rewrite_zip(&m7_bytes, |mut entries| {
        for (name, data) in &mut entries {
            if name == "manifest.json" {
                let mut value: serde_json::Value = serde_json::from_slice(data).unwrap();
                value["schema_version"] = serde_json::Value::String("1.0".to_string());
                for layer in value["layers"].as_array_mut().unwrap() {
                    if let Some(object) = layer.as_object_mut() {
                        object.remove("vector");
                        object.remove("text");
                        object.remove("styles");
                    }
                }
                *data = serde_json::to_vec(&value).unwrap();
            }
        }
        entries
    });
    let decoded = read_archive(&legacy_m7).unwrap();
    assert_eq!(decoded.layers.len(), 3);
    assert!(decoded
        .layers
        .iter()
        .all(|layer| layer.vector.is_none() && layer.text.is_none() && layer.styles.is_none()));
    assert!(decoded.content.tiles("l-style").is_some());
}

#[test]
fn ancien_texte_max_width_devient_box_width_et_garde_origine_paragraphe() {
    let original = m7_archive();
    let bytes = write_archive(&original).unwrap();
    let legacy = rewrite_manifest(&bytes, |value| {
        let text = value["layers"][1]["text"].as_object_mut().unwrap();
        for key in [
            "box_width",
            "box_height",
            "overflow",
            "italic",
            "kerning",
            "baseline_shift",
            "horizontal_scale",
            "vertical_scale",
            "underline",
            "strikethrough",
            "space_before",
            "space_after",
            "first_line_indent",
            "start_indent",
            "end_indent",
            "hyphenation",
            "direction",
            "origin",
            "point_origin",
            "character_runs",
            "paragraph_runs",
        ] {
            text.remove(key);
        }
    });
    let decoded = read_archive(&legacy).unwrap();
    let text = decoded
        .layers
        .iter()
        .find(|layer| layer.id == "l-text")
        .and_then(|layer| layer.text.as_ref())
        .expect("texte legacy lisible");
    assert_eq!(text.box_width, 320.0);
    assert_eq!(text.box_height, 160.0);
    assert_eq!(text.overflow, TextOverflow::Clip);
    assert_eq!(text.origin, TextOrigin::Paragraph);
    assert_eq!(text.direction, TextDirection::Ltr);
    assert!(text.character_runs.is_empty());
    assert!(text.paragraph_runs.is_empty());
}

#[test]
fn manifeste_m7_invalide_renvoie_une_erreur_typee() {
    let m7 = m7_archive();
    let bytes = write_archive(&m7).unwrap();
    let broken = rewrite_zip(&bytes, |mut entries| {
        for (name, data) in &mut entries {
            if name == "manifest.json" {
                let mut value: serde_json::Value = serde_json::from_slice(data).unwrap();
                value["layers"][0]["vector"]["shape"]["kind"] =
                    serde_json::Value::String("inconnue".to_string());
                *data = serde_json::to_vec(&value).unwrap();
            }
        }
        entries
    });
    assert_eq!(read_archive(&broken).unwrap_err().code, "corrupt_archive");
}

fn rewrite_manifest(bytes: &[u8], transform: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let mut transform = Some(transform);
    rewrite_zip(bytes, |mut entries| {
        for (name, data) in &mut entries {
            if name == "manifest.json" {
                let mut value: serde_json::Value = serde_json::from_slice(data).unwrap();
                if let Some(transform) = transform.take() {
                    transform(&mut value);
                }
                *data = serde_json::to_vec(&value).unwrap();
            }
        }
        entries
    })
}

fn enriched_vector_archive(multiple: bool) -> SessionArchive {
    let document = Document {
        name: "Vecteurs enrichis".to_string(),
        width: 64,
        height: 64,
        resolution: 72.0,
        color_space: "sRGB".to_string(),
        bit_depth: 8,
        icc_profile: None,
        seed: 13,
        dirty: false,
    };
    let first_fill = Fill::Solid(Rgba8::new(220, 40, 30, 255));
    let second_fill = Fill::LinearGradient {
        start: Vec2::new(0.0, 0.0),
        end: Vec2::new(64.0, 64.0),
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Rgba8::new(20, 120, 255, 180),
            },
            GradientStop {
                offset: 1.0,
                color: Rgba8::new(40, 230, 90, 255),
            },
        ],
    };
    let first_stroke = PathStroke {
        color: Rgba8::rgb(15, 25, 35),
        width: 4.5,
        cap: LineCap::Round,
        join: LineJoin::Bevel,
        dash: vec![5.0, 2.0],
        gradient: None,
        opacity: 0.35,
    };
    let second_stroke = PathStroke {
        color: Rgba8::rgb(250, 230, 50),
        width: 2.0,
        cap: LineCap::Square,
        join: LineJoin::Miter,
        dash: Vec::new(),
        gradient: Some(Fill::RadialGradient {
            center: Vec2::new(32.0, 32.0),
            radius: 30.0,
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: Rgba8::rgb(255, 255, 255),
                },
                GradientStop {
                    offset: 1.0,
                    color: Rgba8::rgb(0, 80, 255),
                },
            ],
        }),
        opacity: 0.8,
    };
    let (fill, fills, stroke, strokes) = if multiple {
        (
            Some(first_fill.clone()),
            vec![first_fill, second_fill],
            Some(first_stroke.clone()),
            vec![first_stroke, second_stroke],
        )
    } else {
        (Some(first_fill), Vec::new(), Some(first_stroke), Vec::new())
    };
    let vector = VectorData {
        shape: None,
        path: VectorPath {
            subpaths: vec![Subpath {
                nodes: vec![
                    PathNode::corner(Vec2::new(2.0, 2.0)),
                    PathNode::corner(Vec2::new(60.0, 2.0)),
                    PathNode::corner(Vec2::new(60.0, 60.0)),
                    PathNode::corner(Vec2::new(2.0, 60.0)),
                ],
                closed: true,
            }],
        },
        fill,
        stroke,
        fills,
        strokes,
        fill_rule: FillRule::EvenOdd,
    };
    let layer = Layer::new("l-vector", "Vecteur enrichi", LayerKind::Vector).with_vector(vector);
    SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers: vec![layer],
        selected_layer: Some("l-vector".to_string()),
        source_width: 64,
        source_height: 64,
        ..SessionArchive::default()
    }
}

#[test]
fn aller_retour_vecteurs_enrichis_remplissages_contours_et_opacite() {
    let archive = enriched_vector_archive(true);
    let bytes = write_archive(&archive).unwrap();
    let decoded = read_archive(&bytes).unwrap();
    assert_eq!(decoded, archive);
    let vector = decoded.layers[0].vector.as_ref().unwrap();
    assert_eq!(vector.effective_fills().len(), 2);
    assert_eq!(vector.effective_strokes().len(), 2);
    assert_eq!(vector.fills.len(), 2);
    assert_eq!(vector.strokes.len(), 2);
    assert_eq!(vector.strokes[0].opacity, 0.35);
    assert_eq!(vector.strokes[1].opacity, 0.8);
    assert!(vector.strokes[1].gradient.is_some());
    assert_eq!(write_archive(&decoded).unwrap(), bytes);
}

#[test]
fn ancien_manifeste_vectoriel_sans_listes_ni_opacite_reste_lisible() {
    let archive = enriched_vector_archive(false);
    let bytes = write_archive(&archive).unwrap();
    let stripped = rewrite_manifest(&bytes, |value| {
        let vector = &mut value["layers"][0]["vector"];
        assert!(vector["fills"].is_null() || vector.get("fills").is_none());
        assert!(vector["strokes"].is_null() || vector.get("strokes").is_none());
        if let Some(stroke) = vector["stroke"].as_object_mut() {
            assert!(stroke.remove("opacity").is_some());
        }
        vector.as_object_mut().unwrap().remove("fills");
        vector.as_object_mut().unwrap().remove("strokes");
    });
    let decoded = read_archive(&stripped).unwrap();
    let vector = decoded.layers[0].vector.as_ref().unwrap();
    assert!(vector.fills.is_empty());
    assert!(vector.strokes.is_empty());
    assert_eq!(vector.effective_fills().len(), 1);
    assert_eq!(vector.effective_strokes().len(), 1);
    assert_eq!(vector.stroke.as_ref().unwrap().opacity, 1.0);
    assert_eq!(vector.fill, archive.layers[0].vector.as_ref().unwrap().fill);
}

fn corrupt_tile_payload(bytes: &[u8]) -> Vec<u8> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut target = None;
    for index in 0..zip.len() {
        let entry = zip.by_index(index).unwrap();
        let name = entry.name().expect("nom d'entrée").to_string();
        if name.ends_with(".imgnr") {
            let start = entry.data_start().expect("début des données de tuile");
            target = Some((name, start as usize));
            break;
        }
    }
    drop(zip);
    let (_name, start) = target.expect("une tuile dans l'archive");
    let mut corrupted = bytes.to_vec();
    assert!(start + 1 < corrupted.len());
    corrupted[start + 1] ^= 0xFF;
    corrupted
}

#[test]
fn corpus_malforme_sans_panique_ni_allocation_non_bornee() {
    let archive = full_archive();
    let valid = write_archive(&archive).unwrap();

    // ZIP tronqué à de nombreux endroits : toujours une erreur typée.
    for cut in [
        0,
        1,
        2,
        4,
        8,
        24,
        33,
        valid.len() / 4,
        valid.len() / 2,
        valid.len() - 1,
    ] {
        let slice = &valid[..cut.min(valid.len())];
        let error = read_archive(slice).expect_err("archive tronquée refusée");
        assert!(
            matches!(
                error.code.as_str(),
                "empty_archive" | "corrupt_archive" | "archive_too_large"
            ),
            "code inattendu pour troncature {cut} : {error:?}"
        );
    }

    // Manifeste géant (compressé en quelques kilo-octets dans le ZIP) : la
    // borne de taille décompressée est vérifiée avant toute analyse JSON.
    let giant_manifest_size = pixelity_io::imgn::MAX_MANIFEST_BYTES + 1;
    let giant_manifest = rewrite_zip(&valid, |mut entries| {
        for (name, data) in &mut entries {
            if name == "manifest.json" {
                *data = vec![b' '; giant_manifest_size];
            }
        }
        entries
    });
    let error = read_archive(&giant_manifest).unwrap_err();
    assert_eq!(error.code, "archive_too_large");

    // Index de tuiles géant : borne propre à `tiles.json`.
    let encoded = "calque%2F%2E%2E%2F%C3%A9%20%251";
    let index_name = format!("layers/{encoded}/tiles.json");
    let giant_index = rewrite_zip(&valid, |mut entries| {
        for (name, data) in &mut entries {
            if *name == index_name {
                *data = vec![b' '; pixelity_io::imgn::MAX_INDEX_BYTES + 1];
            }
        }
        entries
    });
    assert_eq!(
        read_archive(&giant_index).unwrap_err().code,
        "archive_too_large"
    );

    // Tuile corrompue (flux compressé altéré → CRC/décompression en erreur).
    let corrupted_tile = corrupt_tile_payload(&valid);
    let error = read_archive(&corrupted_tile).unwrap_err();
    assert!(
        matches!(error.code.as_str(), "corrupt_archive" | "invalid_tile"),
        "code inattendu pour tuile corrompue : {error:?}"
    );

    // Manifeste syntaxiquement valide mais dimensions démesurées.
    let huge_canvas = rewrite_manifest(&valid, |value| {
        value["canvas"]["width"] = serde_json::json!(20_000);
        value["canvas"]["height"] = serde_json::json!(20_000);
    });
    assert_eq!(
        read_archive(&huge_canvas).unwrap_err().code,
        "archive_too_large"
    );
    let huge_dimension = rewrite_manifest(&valid, |value| {
        value["canvas"]["width"] = serde_json::json!(40_000);
        value["canvas"]["height"] = serde_json::json!(1);
    });
    assert_eq!(
        read_archive(&huge_dimension).unwrap_err().code,
        "archive_too_large"
    );

    // Dimensions de grille hors limites dans l'index de tuiles.
    let huge_grid = rewrite_zip(&valid, |mut entries| {
        for (name, data) in &mut entries {
            if *name == index_name {
                let mut value: serde_json::Value = serde_json::from_slice(data).unwrap();
                value["width"] = serde_json::json!(20_000);
                value["height"] = serde_json::json!(20_000);
                *data = serde_json::to_vec(&value).unwrap();
            }
        }
        entries
    });
    assert_eq!(
        read_archive(&huge_grid).unwrap_err().code,
        "archive_too_large"
    );

    // Manifeste non UTF-8 : erreur typée, pas de panique.
    let invalid_utf8 = rewrite_zip(&valid, |mut entries| {
        for (name, data) in &mut entries {
            if name == "manifest.json" {
                *data = vec![0xFF, 0xFE, 0x00, 0x01];
            }
        }
        entries
    });
    assert_eq!(
        read_archive(&invalid_utf8).unwrap_err().code,
        "corrupt_archive"
    );

    // Nombre d'entrées excessif : refus avant lecture du contenu.
    let too_many_entries = rewrite_zip(&valid, |mut entries| {
        for index in 0..=pixelity_io::imgn::MAX_ARCHIVE_ENTRIES {
            entries.push((format!("selection/100000_{index}.imgnr"), Vec::new()));
        }
        entries
    });
    assert_eq!(
        read_archive(&too_many_entries).unwrap_err().code,
        "archive_too_large"
    );
}

#[test]
fn aller_retour_styles_etendus_et_compatibilite() {
    let document = Document {
        name: "Styles étendus".to_string(),
        width: 64,
        height: 64,
        resolution: 72.0,
        color_space: "sRGB".to_string(),
        bit_depth: 8,
        icc_profile: None,
        seed: 7,
        dirty: false,
    };
    let first_stroke = StyleStroke {
        color: Rgba8::rgb(255, 0, 0),
        width: 3.0,
        position: StrokePosition::Outside,
    };
    let second_stroke = StyleStroke {
        color: Rgba8::rgb(0, 255, 0),
        width: 2.0,
        position: StrokePosition::Inside,
    };
    let extended = LayerStyle {
        stroke: Some(first_stroke.clone()),
        strokes: vec![first_stroke.clone(), second_stroke.clone()],
        shadows: vec![DropShadow {
            color: Rgba8::new(0, 0, 0, 128),
            offset_x: 2.0,
            offset_y: 4.0,
            blur: 6.0,
            spread: 1.0,
        }],
        fill: Some(Fill::Solid(Rgba8::new(10, 20, 30, 200))),
        inner_shadows: vec![InnerShadow {
            color: Rgba8::new(0, 0, 0, 170),
            offset_x: 3.0,
            offset_y: -2.0,
            blur: 5.0,
            spread: 1.5,
        }],
        outer_glow: Some(Glow {
            color: Rgba8::new(255, 200, 0, 180),
            blur: 9.0,
            spread: 2.0,
        }),
        inner_glow: Some(Glow {
            color: Rgba8::new(0, 200, 255, 160),
            blur: 7.0,
            spread: -1.0,
        }),
        bevel: Some(Bevel {
            size: 5.0,
            angle_degrees: 135.0,
            altitude: 40.0,
            soften: 1.5,
            highlight_color: Rgba8::new(255, 255, 255, 220),
            shadow_color: Rgba8::new(0, 0, 0, 180),
        }),
        satin: Some(Satin {
            color: Rgba8::new(200, 100, 255, 150),
            angle_degrees: 30.0,
            distance: 4.0,
            size: 8.0,
            blur: 3.0,
        }),
    };
    let legacy_only = LayerStyle {
        stroke: Some(second_stroke.clone()),
        ..LayerStyle::default()
    };
    let layer = Layer::new("l1", "Étendu", LayerKind::Raster).with_styles(extended);
    let legacy_layer =
        Layer::new("l2", "Ancien", LayerKind::Raster).with_styles(legacy_only.clone());
    let archive = SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers: vec![layer, legacy_layer],
        selected_layer: None,
        content: ContentMap::new(),
        applied_adjustments: Vec::new(),
        controls: pixelity_core::ControlStore::new(),
        source_width: 64,
        source_height: 64,
        crop: None,
        selection: None,
        preview_bypass: false,
    };
    let bytes = write_archive(&archive).unwrap();
    let decoded = read_archive(&bytes).unwrap();
    assert_eq!(
        decoded.layers[0].styles.as_ref(),
        archive.layers[0].styles.as_ref()
    );
    assert_eq!(decoded.layers[1].styles, Some(legacy_only));

    // Vérifie le manifeste : contours multiples, effets étendus et absence de
    // clé `strokes` pour un style à contour unique (compatibilité anciens
    // lecteurs).
    let mut zip = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
    let mut manifest_text = String::new();
    zip.by_name("manifest.json")
        .unwrap()
        .read_to_string(&mut manifest_text)
        .unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest_text).unwrap();
    let styles = &manifest["layers"][0]["styles"];
    assert_eq!(styles["stroke"]["color"]["r"], 255);
    assert_eq!(styles["strokes"].as_array().unwrap().len(), 2);
    assert_eq!(styles["inner_shadows"].as_array().unwrap().len(), 1);
    assert_eq!(styles["outer_glow"]["blur"], 9.0);
    assert_eq!(styles["inner_glow"]["spread"], -1.0);
    assert_eq!(styles["bevel"]["angle_degrees"], 135.0);
    assert_eq!(styles["bevel"]["highlight_color"]["r"], 255);
    assert_eq!(styles["satin"]["distance"], 4.0);
    let legacy_styles = &manifest["layers"][1]["styles"];
    assert!(legacy_styles.get("strokes").is_none());
    assert!(legacy_styles.get("inner_shadows").is_none());
    assert!(legacy_styles.get("outer_glow").is_none());

    // Ancien manifeste (sans aucun champ étendu) : relu avec des défauts vides.
    let stripped = {
        let mut zip = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        for index in 0..zip.len() {
            let mut file = zip.by_index(index).unwrap();
            let name = file.name().unwrap().to_string();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            if name == "manifest.json" {
                let mut value: serde_json::Value = serde_json::from_slice(&data).unwrap();
                for layer in value["layers"].as_array_mut().unwrap() {
                    if let Some(obj) = layer["styles"].as_object_mut() {
                        for key in [
                            "strokes",
                            "inner_shadows",
                            "outer_glow",
                            "inner_glow",
                            "bevel",
                            "satin",
                        ] {
                            obj.remove(key);
                        }
                    }
                }
                data = serde_json::to_vec(&value).unwrap();
            }
            entries.push((name, data));
        }
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in entries {
            writer
                .start_file(
                    name,
                    SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated),
                )
                .unwrap();
            writer.write_all(&data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    };
    let old = read_archive(&stripped).unwrap();
    let old_style = old.layers[0].styles.as_ref().unwrap();
    assert_eq!(old_style.stroke, Some(first_stroke));
    assert!(old_style.strokes.is_empty());
    assert!(old_style.inner_shadows.is_empty());
    assert!(old_style.outer_glow.is_none());
    assert!(old_style.inner_glow.is_none());
    assert!(old_style.bevel.is_none());
    assert!(old_style.satin.is_none());
}
