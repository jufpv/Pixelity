//! Persistance disque des projets récents (20 maximum).
//!
//! Les projets enregistrés ne stockent que leur emplacement système (URI SAF
//! ou chemin) dans `index.json`. Les projets temporaires non enregistrés
//! conservent une archive de secours `.pixelity` dans `<stockage>/recents/`
//! afin d'éviter toute perte et sont signalés comme temporaires.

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
    /// Emplacement système pour un projet enregistré.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    location: Option<String>,
    /// Projet non encore enregistré dans le système de fichiers.
    #[serde(default)]
    temporary: bool,
    /// Archive interne de secours pour un projet temporaire (ou ancien récent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<String>,
}

/// Charge les projets récents persistés.
///
/// Les entrées enregistrées ne portent que leur emplacement système (`None`
/// côté archive) ; les entrées temporaires relisent leur archive de secours
/// interne quand elle est valide.
pub fn load_recent_projects(storage_dir: &Path) -> Vec<(RecentDocument, Option<SessionArchive>)> {
    let recents_dir = storage_dir.join("recents");
    let Ok(index_bytes) = std::fs::read(recents_dir.join("index.json")) else {
        return Vec::new();
    };
    let Ok(entries) = serde_json::from_slice::<Vec<RecentIndexEntry>>(&index_bytes) else {
        return Vec::new();
    };
    let mut loaded = Vec::new();
    for entry in entries.into_iter().take(MAX_RECENT_PROJECTS) {
        let saved = entry.location.is_some() && !entry.temporary;
        let recent = RecentDocument::new(entry.name, entry.size, entry.age, entry.seed)
            .with_location(entry.location.clone());
        if saved {
            // Les récents enregistrés ouvrent directement le fichier système :
            // aucune copie locale n'est conservée dans l'index.
            loaded.push((recent, None));
            continue;
        }
        let Some(file) = entry.file.as_deref() else {
            continue;
        };
        let Ok(bytes) = std::fs::read(recents_dir.join(file)) else {
            continue;
        };
        let Ok(archive) = read_pixelity(&bytes) else {
            continue;
        };
        let Some(document) = archive.document.as_ref() else {
            continue;
        };
        if document.name != recent.name {
            continue;
        }
        loaded.push((recent, Some(archive)));
    }
    loaded
}

/// Écrit l'index et les archives de secours des projets temporaires
/// (20 entrées au plus). Les projets enregistrés ne sont référencés que par
/// leur emplacement système.
pub fn save_recent_projects(
    storage_dir: &Path,
    entries: &[(RecentDocument, Option<SessionArchive>)],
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
        let saved = recent.location.is_some() && !recent.temporary;
        let file = if saved {
            None
        } else {
            let Some(archive) = archive.as_ref() else {
                continue;
            };
            let file = format!("recent-{}.{PIXELITY_EXTENSION}", index.len());
            write_pixelity_file(&recents_dir.join(&file), archive)?;
            written.insert(file.clone());
            Some(file)
        };
        index.push(RecentIndexEntry {
            name: recent.name.clone(),
            size: recent.size.clone(),
            age: recent.age.clone(),
            seed: recent.seed,
            location: recent.location.clone(),
            temporary: recent.temporary,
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
