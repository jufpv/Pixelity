use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use pixelity_app::ports::DocumentJournal;
use pixelity_app::{SessionArchive, SessionCommand, SessionState};
use pixelity_core::{Document, Layer, LayerKind, Rgba8, TileGrid};
use pixelity_io::{write_archive, WalJournal};

const MAGIC: &[u8; 8] = b"IMGWAL1\n";

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "pixelity-io-wal-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn archive_named(name: &str) -> SessionArchive {
    let mut grid = TileGrid::new(16, 16);
    grid.set(3, 4, Rgba8::new(9, 8, 7, 128));
    let mut content = pixelity_core::ContentMap::new();
    content.set_raster("l-1", Arc::new(grid));
    SessionArchive {
        schema_version: 1,
        document: Some(Document {
            name: name.to_string(),
            width: 16,
            height: 16,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            icc_profile: None,
            dirty: name != "gen-1",
            seed: 1,
        }),
        layers: vec![Layer::new(
            "l-1",
            format!("Calque {name}"),
            LayerKind::Raster,
        )],
        content,
        source_width: 16,
        source_height: 16,
        ..SessionArchive::default()
    }
}

#[test]
fn append_genere_des_trames_valides_et_recover() {
    let dir = temp_dir("append");
    let path = dir.join("nested/logs/autosave.wal");
    let mut journal = WalJournal::new(path.clone());
    assert_eq!(journal.path(), path.as_path());

    let a1 = archive_named("gen-1");
    let a2 = archive_named("gen-2");
    let a3 = archive_named("gen-3");
    journal.append(1, &a1).unwrap();
    journal.append(2, &a2).unwrap();
    journal.append(3, &a3).unwrap();

    // Répertoire parent créé et fichier présent.
    assert!(path.exists());

    // Vérifie l'en-tête binaire de la première trame (magie, génération,
    // longueur, CRC32 LE).
    let payload1 = write_archive(&a1).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[0..8], MAGIC);
    assert_eq!(u64::from_le_bytes(bytes[8..16].try_into().unwrap()), 1);
    assert_eq!(
        u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize,
        payload1.len()
    );
    assert_eq!(
        u32::from_le_bytes(bytes[20..24].try_into().unwrap()),
        crc32fast::hash(&payload1)
    );
    let mut expected_len = 24 + payload1.len();
    expected_len += 24 + write_archive(&a2).unwrap().len();
    expected_len += 24 + write_archive(&a3).unwrap().len();
    assert_eq!(bytes.len(), expected_len);

    let (generation, payload) = journal.recover_last().unwrap().unwrap();
    assert_eq!(generation, 3);
    assert_eq!(payload, write_archive(&a3).unwrap());

    assert_eq!(journal.recover_archive().unwrap(), Some(a3));

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn crash_troncature_et_corruption_recuperent_la_trame_precedente() {
    let dir = temp_dir("crash");
    let path = dir.join("autosave.wal");
    let mut journal = WalJournal::new(path.clone());
    let a1 = archive_named("gen-1");
    let a2 = archive_named("gen-2");
    let a3 = archive_named("gen-3");
    journal.append(1, &a1).unwrap();
    journal.append(2, &a2).unwrap();
    journal.append(3, &a3).unwrap();
    let full = fs::read(&path).unwrap();
    let payload2 = write_archive(&a2).unwrap();

    // Queue tronquée au milieu de la dernière trame (payload partiel).
    fs::write(&path, &full[..full.len() - 17]).unwrap();
    let recovered = journal.recover_last().unwrap().unwrap();
    assert_eq!(recovered, (2, payload2.clone()));
    assert_eq!(journal.recover_archive().unwrap(), Some(a2.clone()));

    // Troncature dans l'en-tête de la dernière trame.
    fs::write(
        &path,
        &full[..full.len() - write_archive(&a3).unwrap().len() - 10],
    )
    .unwrap();
    assert_eq!(journal.recover_last().unwrap().unwrap().0, 2);

    // Corruption d'un octet du payload de la dernière trame (CRC invalide).
    let mut corrupted = full.clone();
    let last = corrupted.last_mut().unwrap();
    *last ^= 0xFF;
    fs::write(&path, &corrupted).unwrap();
    let recovered = journal.recover_last().unwrap().unwrap();
    assert_eq!(recovered, (2, payload2));
    assert_eq!(journal.recover_archive().unwrap(), Some(a2));

    // Octets fortuits après des trames valides : on s'arrête à la queue.
    let mut trailing = full.clone();
    trailing.extend_from_slice(b"\x00\x01garbage");
    fs::write(&path, &trailing).unwrap();
    assert_eq!(journal.recover_last().unwrap().unwrap().0, 3);

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn fichier_absent_aleatoire_ou_apres_reset() {
    let dir = temp_dir("reset");
    let path = dir.join("sub/autosave.wal");
    let mut journal = WalJournal::new(path.clone());

    // Fichier absent.
    assert_eq!(journal.recover_last().unwrap(), None);
    assert_eq!(journal.recover_archive().unwrap(), None);

    // Octets aléatoires / sans magie.
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"\xde\xad\xbe\xef pas un journal").unwrap();
    assert_eq!(journal.recover_last().unwrap(), None);
    assert_eq!(journal.recover_archive().unwrap(), None);

    // Journal valide puis reset (le reset efface aussi des octets invalides).
    let archive = archive_named("gen-1");
    journal.reset().unwrap();
    journal.append(4, &archive).unwrap();
    assert!(journal.recover_last().unwrap().is_some());
    journal.reset().unwrap();
    assert_eq!(fs::metadata(&path).unwrap().len(), 0);
    assert_eq!(journal.recover_last().unwrap(), None);
    assert_eq!(journal.recover_archive().unwrap(), None);

    // Le journal reste utilisable après reset.
    journal.append(5, &archive).unwrap();
    let (generation, _) = journal.recover_last().unwrap().unwrap();
    assert_eq!(generation, 5);
    assert_eq!(journal.recover_archive().unwrap(), Some(archive));

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn record_via_trait_et_repli_sur_trame_precedente() {
    let dir = temp_dir("record");
    let path = dir.join("deep/dir/journal.wal");
    let mut journal = WalJournal::new(path.clone());
    let archive = archive_named("gen-5");

    // record (port DocumentJournal) crée les parents et écrit la trame.
    journal.record(5, &archive).unwrap();
    let (generation, payload) = journal.recover_last().unwrap().unwrap();
    assert_eq!(generation, 5);
    assert_eq!(payload, write_archive(&archive).unwrap());
    assert_eq!(journal.recover_archive().unwrap(), Some(archive.clone()));

    // Une trame au CRC valide mais au payload non-archive : recover_last la voit,
    // recover_archive remonte à l'archive précédente.
    journal.append_bytes(6, b"pas une archive imgn").unwrap();
    let (generation, payload) = journal.recover_last().unwrap().unwrap();
    assert_eq!(generation, 6);
    assert_eq!(payload, b"pas une archive imgn");
    assert_eq!(journal.recover_archive().unwrap(), Some(archive));

    // Les erreurs d'archive remontent en SessionError typée via le trait.
    let error = journal.record(7, &SessionArchive::default()).unwrap_err();
    assert_eq!(error.code, "empty_archive");

    // Journal ne contenant que des trames non décodables : erreur typée.
    let invalid_path = dir.join("invalid.wal");
    let mut invalid = WalJournal::new(invalid_path);
    invalid
        .append_bytes(1, b"toujours pas une archive")
        .unwrap();
    assert!(invalid.recover_last().unwrap().is_some());
    assert_eq!(
        invalid.recover_archive().unwrap_err().code,
        "corrupt_archive"
    );

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn soak_court_commandes_et_reprise_wal() {
    let dir = temp_dir("soak");
    let path = dir.join("soak.wal");
    let mut journal = WalJournal::new(path.clone());
    let mut state = SessionState::seeded();
    let mut expected = Vec::new();

    for index in 0..48u64 {
        let command = match index % 3 {
            0 => SessionCommand::SetNumber {
                owner_id: "adj:adj-1".to_string(),
                control_id: "exposure".to_string(),
                value: index as f64 * 0.25,
            },
            1 => SessionCommand::SetNumber {
                owner_id: "adj:adj-1".to_string(),
                control_id: "temperature".to_string(),
                value: index as f64 * 0.125,
            },
            _ => SessionCommand::SetNumber {
                owner_id: "adj:adj-1".to_string(),
                control_id: "exposure".to_string(),
                value: -(index as f64) * 0.25,
            },
        };
        state.apply(command).expect("commande soak");
        let archive = state.to_archive();
        journal.append(index + 1, &archive).expect("append soak");
        expected.push(archive);

        // Trame au CRC valide mais hors format .pixelity : la reprise l'ignore et
        // retrouve l'archive précédente.
        if index % 12 == 5 {
            journal
                .append_bytes(index + 1000, b"trame de bruit soak")
                .expect("trame bruit");
        }
        if index % 8 == 7 {
            assert_eq!(
                journal.recover_archive().expect("reprise soak"),
                Some(expected.last().expect("archive attendue").clone())
            );
        }
    }

    let recovered = journal.recover_archive().unwrap().unwrap();
    assert_eq!(recovered, *expected.last().unwrap());
    let (generation, _) = journal.recover_last().unwrap().unwrap();
    assert_eq!(generation, 48);

    // Crash simulé : queue tronquée dans la dernière trame valide. La reprise
    // remonte à la trame précédente (l'archive de l'itération 47).
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, &bytes[..bytes.len() - 7]).unwrap();
    let recovered = journal.recover_archive().unwrap().unwrap();
    assert_eq!(recovered, expected[46]);

    // Réparation du journal : on tronque la trame partielle, puis le journal
    // reste réutilisable pour les écritures suivantes.
    let last_frame_len = write_archive(&expected[47]).unwrap().len() + 24;
    fs::write(&path, &bytes[..bytes.len() - last_frame_len]).unwrap();
    assert_eq!(
        journal.recover_archive().unwrap(),
        Some(expected[46].clone())
    );
    let mut state_after = SessionState::from_archive(recovered);
    state_after
        .apply(SessionCommand::SetNumber {
            owner_id: "adj:adj-1".to_string(),
            control_id: "exposure".to_string(),
            value: 0.75,
        })
        .expect("commande après reprise");
    let next = state_after.to_archive();
    journal.append(49, &next).expect("append après reprise");
    assert_eq!(journal.recover_archive().unwrap(), Some(next));

    fs::remove_dir_all(&dir).unwrap();
}
