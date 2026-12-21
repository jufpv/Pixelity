//! Persistance rétrocompatible des préférences d'interface dans un fichier de
//! configuration JSON (aller-retour, fichier ancien sans champ, erreurs typées).

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use pixelity_app::archive::PersistedPreferences;
use pixelity_app::{SessionCommand, SessionState};
use pixelity_io::imgn::{
    decode_preferences, encode_preferences, read_preferences_file, write_preferences_file,
    MAX_CONFIG_BYTES,
};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "pixelity-io-preferences-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn aller_retour_preferences_session_et_fichier() {
    let mut state = SessionState::seeded();
    for command in [
        SessionCommand::SetLanguage("English".to_string()),
        SessionCommand::SetThemeName("Clair".to_string()),
        SessionCommand::SetAutosave(false),
        SessionCommand::SetAutosaveSeconds(15),
        SessionCommand::SetUndoDepth(45),
        SessionCommand::SetInterpolation("Nearest".to_string()),
        SessionCommand::SetBrushCursor(false),
        SessionCommand::SetToolRailSide("Droite".to_string()),
        SessionCommand::SetCompactPanels(true),
    ] {
        state.apply(command).expect("préférence appliquée");
    }

    let exported = state.persisted_preferences();
    assert!(!exported.autosave);
    assert_eq!(exported.autosave_seconds, 15);
    assert_eq!(exported.undo_depth, 45);
    assert_eq!(exported.language, "English");
    assert_eq!(exported.theme_name, "Clair");
    assert_eq!(exported.interpolation, "Nearest");
    assert!(!exported.brush_cursor);
    assert_eq!(exported.tool_rail_side, "Droite");
    assert!(exported.compact_panels);

    // Encodage déterministe et décodage en mémoire.
    let encoded = encode_preferences(&exported).unwrap();
    assert_eq!(encode_preferences(&exported).unwrap(), encoded);
    assert_eq!(decode_preferences(&encoded).unwrap(), exported);

    // Aller-retour par fichier atomique (parents créés, aucun temporaire).
    let dir = temp_dir("roundtrip");
    let path = dir.join("nested/preferences.json");
    write_preferences_file(&path, &exported).unwrap();
    assert_eq!(
        read_preferences_file(&path).unwrap(),
        Some(exported.clone())
    );
    let parent = path.parent().unwrap();
    let names: Vec<String> = fs::read_dir(parent)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["preferences.json".to_string()]);

    // Restauration dans une session neuve : préférences et profondeur.
    let mut restored = SessionState::seeded();
    restored.restore_preferences(read_preferences_file(&path).unwrap().unwrap());
    assert_eq!(restored.persisted_preferences(), exported);
    let snapshot = restored.snapshot();
    assert_eq!(snapshot.preferences, state.snapshot().preferences);
    assert_eq!(snapshot.undo_depth, 45);
    // Le document et l'historique ne sont pas modifiés par la restauration.
    assert_eq!(snapshot.document, state.snapshot().document);
    assert_eq!(snapshot.layers, state.snapshot().layers);

    // Fichier absent : aucun fichier de config n'est anormal.
    assert_eq!(
        read_preferences_file(&dir.join("absent.json")).unwrap(),
        None
    );

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ancien_fichier_sans_champs_prend_les_defauts() {
    // Ancien fichier minimal : seuls deux champs, tous les autres absents.
    let legacy = br#"{"language":"English","autosave":false}"#;
    let decoded = decode_preferences(legacy).unwrap();
    let defaults = PersistedPreferences::default();
    assert!(!decoded.autosave);
    assert_eq!(decoded.language, "English");
    assert_eq!(decoded.autosave_seconds, defaults.autosave_seconds);
    assert_eq!(decoded.undo_depth, defaults.undo_depth);
    assert_eq!(decoded.theme_name, defaults.theme_name);
    assert_eq!(decoded.interpolation, defaults.interpolation);
    assert_eq!(decoded.brush_cursor, defaults.brush_cursor);
    assert_eq!(decoded.tool_rail_side, defaults.tool_rail_side);
    assert_eq!(decoded.compact_panels, defaults.compact_panels);

    // Fichier totalement vide d'objets (`{}`) et champs inconnus ignorés.
    assert_eq!(
        decode_preferences(b"{}").unwrap(),
        PersistedPreferences::default()
    );
    let with_future_field =
        decode_preferences(br#"{"schema_version":1,"champ_futur":{"x":1},"theme_name":"Clair"}"#)
            .unwrap();
    assert_eq!(with_future_field.theme_name, "Clair");
    assert_eq!(
        with_future_field.autosave_seconds,
        defaults.autosave_seconds
    );

    // Un ancien fichier sans aucun schéma reste lisible.
    let legacy_dir = temp_dir("legacy");
    let legacy_path = legacy_dir.join("preferences.json");
    fs::write(&legacy_path, r#"{"theme_name":"Ancien thème"}"#.as_bytes()).unwrap();
    let read = read_preferences_file(&legacy_path).unwrap().unwrap();
    assert_eq!(read.theme_name, "Ancien thème");
    assert_eq!(read.undo_depth, defaults.undo_depth);
    fs::remove_dir_all(&legacy_dir).unwrap();
}

#[test]
fn erreurs_typees_configuration_invalide() {
    assert_eq!(
        decode_preferences(b"{ pas du json").unwrap_err().code,
        "corrupt_config"
    );
    assert_eq!(
        decode_preferences(b"[]").unwrap_err().code,
        "corrupt_config"
    );
    assert_eq!(
        decode_preferences(&[0xFF, 0xFE, 0xFD]).unwrap_err().code,
        "corrupt_config"
    );

    // Taille bornée : un fichier géant est refusé avant analyse JSON.
    let oversized = vec![b' '; MAX_CONFIG_BYTES + 1];
    assert_eq!(
        decode_preferences(&oversized).unwrap_err().code,
        "config_too_large"
    );
}
