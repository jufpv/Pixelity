//! Persistance disque des projets récents (20 maximum) : index JSON et
//! archives `.pixelity` réelles dans `<stockage>/recents/`. Les anciennes
//! archives `recent-N.imgn` restent lisibles via l'index existant.

use std::collections::BTreeSet;
use std::path::Path;

use pixelity_app::SessionArchive;
use pixelity_core::RecentDocument;
use serde::{Deserialize, Serialize};

use crate::pixelity::{read_pixelity, write_pixelity_file, PIXELITY_EXTENSION};
use crate::{IoError, IoResult};

/// Taille maximale de la liste des projets récents.
pub const MAX_RECENT_PROJECTS: usize = 20;

#[derive(Serialize, Deserialize)]
struct RecentIndexEntry {
    name: String,
    size: String,
    age: String,
    seed: u32,
    file: String,
}

/// Charge les projets récents persistés : métadonnées et archives réelles.
pub fn load_recent_projects(storage_dir: &Path) -> Vec<(RecentDocument, SessionArchive)> {
    let recents_dir = storage_dir.join("recents");
    let Ok(index_bytes) = std::fs::read(recents_dir.join("index.json")) else {
        return Vec::new();
    };
    let Ok(entries) = serde_json::from_slice::<Vec<RecentIndexEntry>>(&index_bytes) else {
        return Vec::new();
    };
    let mut loaded = Vec::new();
    for entry in entries.into_iter().take(MAX_RECENT_PROJECTS) {
        let Ok(bytes) = std::fs::read(recents_dir.join(&entry.file)) else {
            continue;
        };
        let Ok(archive) = read_pixelity(&bytes) else {
            continue;
        };
        let Some(document) = archive.document.as_ref() else {
            continue;
        };
        if document.name != entry.name {
            continue;
        }
        loaded.push((
            RecentDocument::new(entry.name, entry.size, entry.age, entry.seed),
            archive,
        ));
    }
    loaded
}

/// Écrit l'index et les archives des projets récents (20 entrées au plus).
pub fn save_recent_projects(
    storage_dir: &Path,
    entries: &[(RecentDocument, SessionArchive)],
) -> IoResult<()> {
    let recents_dir = storage_dir.join("recents");
    std::fs::create_dir_all(&recents_dir).map_err(|error| {
        IoError::new(
            "storage_error",
            format!("Impossible de créer le dossier des récents : {error}"),
        )
    })?;
    let mut index = Vec::new();
    let mut written = BTreeSet::new();
    for (recent, archive) in entries.iter().take(MAX_RECENT_PROJECTS) {
        let file = format!("recent-{}.{PIXELITY_EXTENSION}", index.len());
        write_pixelity_file(&recents_dir.join(&file), archive)?;
        written.insert(file.clone());
        index.push(RecentIndexEntry {
            name: recent.name.clone(),
            size: recent.size.clone(),
            age: recent.age.clone(),
            seed: recent.seed,
            file,
        });
    }
    if let Ok(read_dir) = std::fs::read_dir(&recents_dir) {
        for entry in read_dir.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let is_recent = name.starts_with("recent-")
                && (name.ends_with(&format!(".{PIXELITY_EXTENSION}")) || name.ends_with(".imgn"));
            if is_recent && !written.contains(&name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let json = serde_json::to_vec_pretty(&index).map_err(|error| {
        IoError::new(
            "storage_error",
            format!("Index des récents non sérialisable : {error}"),
        )
    })?;
    let temp_path = recents_dir.join("index.json.tmp");
    std::fs::write(&temp_path, json).map_err(|error| {
        IoError::new(
            "storage_error",
            format!("Écriture de l'index des récents impossible : {error}"),
        )
    })?;
    std::fs::rename(&temp_path, recents_dir.join("index.json")).map_err(|error| {
        IoError::new(
            "storage_error",
            format!("Publication de l'index des récents impossible : {error}"),
        )
    })?;
    Ok(())
}
