//! Archive de session M6 : aller-retour sans perte, restauration cohérente et
//! commande `OpenArchive`.

use std::collections::HashSet;

use imagin_app::{ControlChoice, ControlNumber, EventKind, SessionCommand, SessionState};
use imagin_core::{AdjustmentInfo, LayerKind, NewDocumentSpec, Rect};

fn build_modified_state() -> SessionState {
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::CreateDocument(NewDocumentSpec {
            name: "Archive".to_string(),
            width: 64,
            height: 48,
            resolution: 300.0,
            color_space: "Display P3".to_string(),
            bit_depth: 8,
            background: "Transparent".to_string(),
        }))
        .expect("document");
    state
        .apply(SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Dessin".to_string(),
        })
        .expect("calque");
    for command in [
        SessionCommand::SetNumber {
            owner_id: "tool:brush".to_string(),
            control_id: "color".to_string(),
            value: 0xFFFF0000u32 as f64,
        },
        SessionCommand::SetNumber {
            owner_id: "tool:brush".to_string(),
            control_id: "size".to_string(),
            value: 20.0,
        },
        SessionCommand::SetNumber {
            owner_id: "tool:brush".to_string(),
            control_id: "opacity".to_string(),
            value: 1.0,
        },
        SessionCommand::SetNumber {
            owner_id: "tool:brush".to_string(),
            control_id: "flow".to_string(),
            value: 1.0,
        },
        SessionCommand::SetNumber {
            owner_id: "tool:brush".to_string(),
            control_id: "hardness".to_string(),
            value: 1.0,
        },
        SessionCommand::SetNumber {
            owner_id: "tool:brush".to_string(),
            control_id: "smoothing".to_string(),
            value: 0.0,
        },
        SessionCommand::BeginStroke {
            x: 20.0,
            y: 20.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
        SessionCommand::UpdateStroke {
            x: 34.0,
            y: 22.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        },
        SessionCommand::EndStroke,
        SessionCommand::AddMask("l-2".to_string()),
        SessionCommand::ApplyAdjustmentWithControls {
            info: AdjustmentInfo::new(
                "exposure",
                "Exposition",
                "Lumière et couleur",
                "Luminosité globale",
            ),
            numbers: vec![ControlNumber {
                control_id: "exposure".to_string(),
                value: 0.35,
            }],
            choices: vec![ControlChoice {
                control_id: "mode".to_string(),
                value: "Doux".to_string(),
            }],
        },
        SessionCommand::SelectRectangle {
            x: 4,
            y: 4,
            width: 20,
            height: 16,
            feather: 0.0,
            mode: "Nouveau".to_string(),
            antialias: false,
        },
        SessionCommand::ApplyCrop {
            x: 2.0,
            y: 2.0,
            width: 32,
            height: 24,
            angle_degrees: 0.0,
        },
        SessionCommand::SetNumber {
            owner_id: "tool:brush".to_string(),
            control_id: "color".to_string(),
            value: 0xFF112233u32 as f64,
        },
        SessionCommand::SetDocumentProfile("Adobe RGB".to_string()),
        SessionCommand::SetPreviewBypass(true),
    ] {
        state.apply(command).expect("commande");
    }
    state
}

#[test]
fn aller_retour_archive_document_modifie() {
    let state = build_modified_state();
    let archive = state.to_archive();
    assert_eq!(archive.schema_version, 1);
    assert_eq!(archive.document.as_ref().expect("document").name, "Archive");
    assert_eq!(archive.layers.len(), 3);
    assert_eq!(archive.applied_adjustments.len(), 1);
    assert!(!archive.controls.is_empty());
    assert_eq!(archive.source_width, 64);
    assert_eq!(archive.source_height, 48);
    assert!(archive.crop.is_some());
    assert!(archive.selection.is_some());
    assert!(archive.preview_bypass);
    assert!(archive.content.raster_count() >= 1);
    assert!(archive.content.masks().count() >= 1);

    let mut imported = SessionState::from_archive(archive.clone());
    assert_eq!(imported.to_archive(), archive);

    let snapshot = imported.snapshot();
    let document = snapshot.document.expect("document restauré");
    assert_eq!(document.name, "Archive");
    assert_eq!(document.resolution, 300.0);
    assert_eq!(document.color_space, "Adobe RGB");
    assert_eq!(snapshot.layers.len(), 3);
    assert_eq!(snapshot.applied_adjustments.len(), 1);
    assert!(snapshot.controls.len() >= 2);
    assert!(snapshot.preview_bypass);
    assert_eq!(snapshot.crop.expect("crop").width, 32);
    let selection = snapshot.selection.expect("sélection restaurée");
    assert!(selection.coverage > 0.0);
    assert!(selection.bounds.width > 0);
    assert_eq!(snapshot.history.len(), 1);
    assert_eq!(snapshot.history[0].label, "Ouverture — Archive");
    assert_eq!(snapshot.history[0].icon, "folder_open");
    assert_eq!(snapshot.history_index, 0);
    assert!(!snapshot.can_undo);
    assert_eq!(snapshot.recents[0].name, "Archive");
    assert_eq!(snapshot.recents[0].size, "32 × 24 px");
    assert_eq!(imported.take_dirty(), vec![Rect::from_size(32, 24)]);
    assert!(
        imported.render_revision() > SessionState::seeded().render_revision(),
        "la révision de rendu doit être invalidée à l'import"
    );
    // La démo est désactivée sur un document restauré.
    assert_eq!(imported.ensure_demo_region(Rect::from_size(32, 24)), 0);
    assert_eq!(imported.to_archive(), archive);
}

#[test]
fn aller_retour_archive_seed_et_parite_m1() {
    let seeded = SessionState::seeded();
    let archive = seeded.to_archive();
    assert_eq!(archive.schema_version, 1);
    assert_eq!(
        archive.document.as_ref().expect("document").name,
        "Painted Hills"
    );
    assert_eq!(archive.layers.len(), 5);
    assert_eq!(archive.applied_adjustments.len(), 1);
    assert_eq!((archive.source_width, archive.source_height), (5472, 2736));

    let mut imported = SessionState::from_archive(archive.clone());
    assert_eq!(imported.to_archive(), archive);
    let snapshot = imported.snapshot();
    assert_eq!(
        snapshot.document.as_ref().expect("document").name,
        "Painted Hills"
    );
    assert_eq!(
        (
            snapshot.document.as_ref().expect("document").width,
            snapshot.document.as_ref().expect("document").height
        ),
        (5472, 2736)
    );
    assert_eq!(snapshot.layers.len(), 5);
    assert_eq!(snapshot.history.len(), 1);
    assert_eq!(snapshot.history[0].label, "Ouverture — Painted Hills");
    assert_eq!(imported.take_dirty(), vec![Rect::from_size(5472, 2736)]);

    // La graine M1 elle-même reste inchangée par l'ajout de l'archive.
    let original = SessionState::seeded().snapshot();
    assert_eq!(original.history.len(), 5);
    assert_eq!(original.history_index, 4);
    assert_eq!(original.layers.len(), 5);
    assert_eq!(original.document.expect("document").seed, 3);
}

#[test]
fn nouvel_identifiant_unique_apres_import() {
    let archive = build_modified_state().to_archive();
    let mut imported = SessionState::from_archive(archive);
    let existing: HashSet<String> = imported
        .snapshot()
        .layers
        .iter()
        .map(|layer| layer.id.clone())
        .collect();

    imported
        .apply(SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Nouveau".to_string(),
        })
        .expect("calque");
    let new_layer_id = imported
        .snapshot()
        .selected_layer
        .expect("calque sélectionné");
    assert!(
        !existing.contains(&new_layer_id),
        "collision d'identifiant de calque"
    );

    imported
        .apply(SessionCommand::ApplyAdjustment(AdjustmentInfo::new(
            "contrast",
            "Contraste",
            "Lumière et couleur",
            "Contraste global",
        )))
        .expect("réglage");
    let snapshot = imported.snapshot();
    let mut ids: Vec<String> = snapshot
        .layers
        .iter()
        .map(|layer| layer.id.clone())
        .collect();
    ids.extend(
        snapshot
            .applied_adjustments
            .iter()
            .map(|applied| applied.instance_id.clone()),
    );
    let unique: HashSet<String> = ids.iter().cloned().collect();
    assert_eq!(ids.len(), unique.len(), "identifiants dupliqués : {ids:?}");
}

#[test]
fn ouvrir_un_recent_reel_restaure_l_archive_et_non_la_demo() {
    let archive = build_modified_state().to_archive();
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::OpenArchive(archive.clone()))
        .expect("ouverture archive");
    let demo = state
        .snapshot()
        .recents
        .iter()
        .find(|recent| recent.name == "Affiche Festival")
        .cloned()
        .expect("récent de démonstration");
    state
        .apply(SessionCommand::OpenRecent(demo.clone()))
        .expect("ouverture démo");
    assert_eq!(
        state
            .snapshot()
            .document
            .as_ref()
            .map(|doc| doc.name.as_str()),
        Some("Affiche Festival")
    );

    let real = state
        .snapshot()
        .recents
        .iter()
        .find(|recent| recent.name == "Archive")
        .cloned()
        .expect("récent du projet ouvert");
    state
        .apply(SessionCommand::OpenRecent(real))
        .expect("réouverture projet");
    assert_eq!(state.to_archive(), archive);
    let snapshot = state.snapshot();
    assert_eq!(
        snapshot.document.as_ref().map(|doc| doc.name.as_str()),
        Some("Archive")
    );
    assert_eq!(snapshot.history[0].label, "Ouverture — Archive");
    assert_eq!(
        state.ensure_demo_region(Rect::from_size(32, 24)),
        0,
        "un projet réel ne doit pas être remplacé par l'illustration de démo"
    );
}

#[test]
fn ouvrir_un_recent_reel_conserve_les_modifications_et_la_fermeture() {
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::CreateDocument(NewDocumentSpec {
            name: "Mon Projet".to_string(),
            width: 80,
            height: 60,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            background: "Transparent".to_string(),
        }))
        .expect("création");
    let demo = state
        .snapshot()
        .recents
        .iter()
        .find(|recent| recent.name == "Affiche Festival")
        .cloned()
        .expect("démo");
    state
        .apply(SessionCommand::OpenRecent(demo.clone()))
        .expect("démo");
    let project = state
        .snapshot()
        .recents
        .iter()
        .find(|recent| recent.name == "Mon Projet")
        .cloned()
        .expect("récent créé");
    state
        .apply(SessionCommand::OpenRecent(project))
        .expect("réouverture projet");
    state
        .apply(SessionCommand::AddLayer {
            kind: LayerKind::Raster,
            name: "Retouche".to_string(),
        })
        .expect("modification");
    let expected = state.to_archive();
    state
        .apply(SessionCommand::OpenRecent(demo))
        .expect("retour démo");

    // La fermeture mémorise aussi l'état courant avant de vider la session.
    assert_eq!(state.snapshot().recents[0].name, "Mon Projet");
    let project = state
        .snapshot()
        .recents
        .iter()
        .find(|recent| recent.name == "Mon Projet")
        .cloned()
        .expect("récent modifié");
    state
        .apply(SessionCommand::OpenRecent(project))
        .expect("réouverture modifiée");
    assert_eq!(state.to_archive(), expected);
    assert!(state
        .snapshot()
        .layers
        .iter()
        .any(|layer| layer.name.starts_with("Retouche")));
    state
        .apply(SessionCommand::CloseDocument)
        .expect("fermeture");
    let project = state
        .snapshot()
        .recents
        .iter()
        .find(|recent| recent.name == "Mon Projet")
        .cloned()
        .expect("récent après fermeture");
    state
        .apply(SessionCommand::OpenRecent(project))
        .expect("réouverture après fermeture");
    assert_eq!(state.to_archive(), expected);
}

#[test]
fn commande_open_archive_restaure_et_incremente() {
    let archive = build_modified_state().to_archive();
    let mut target = SessionState::seeded();
    let generation = target.generation();
    let revision = target.render_revision();

    let kind = target
        .apply(SessionCommand::OpenArchive(archive.clone()))
        .expect("ouverture archive");
    assert_eq!(kind, EventKind::Document);
    assert_eq!(target.generation(), generation + 1);
    assert!(target.render_revision() > revision);
    assert_eq!(target.to_archive(), archive);
    let snapshot = target.snapshot();
    assert_eq!(
        snapshot.document.as_ref().expect("document").name,
        "Archive"
    );
    assert_eq!(snapshot.history.len(), 1);
    assert_eq!(snapshot.history[0].label, "Ouverture — Archive");
    assert_eq!(snapshot.history_index, 0);
    assert_eq!(snapshot.recents[0].name, "Archive");
    assert_eq!(target.take_dirty(), vec![Rect::from_size(32, 24)]);
    assert_eq!(target.ensure_demo_region(Rect::from_size(32, 24)), 0);
}
