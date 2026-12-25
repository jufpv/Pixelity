//! Actions automatiques classiques M8 (AIM-01/02/03/05) via la session.

use std::sync::Arc;

use pixelity_app::{SessionArchive, SessionCommand, SessionState};
use pixelity_core::auto_retouch::{super_resolution_grid, SuperResolutionOptions};
use pixelity_core::{compose_document, ContentMap, Document, Layer, LayerKind, Rgba8, TileGrid};

fn apply(state: &mut SessionState, command: SessionCommand) {
    state.apply(command).expect("commande acceptée");
}

fn archive_state(
    name: &str,
    width: u32,
    height: u32,
    grid: TileGrid,
    locked: bool,
) -> SessionState {
    let document = Document {
        name: name.to_string(),
        width,
        height,
        resolution: 72.0,
        color_space: "sRGB".to_string(),
        bit_depth: 8,
        icc_profile: None,
        dirty: false,
        seed: 1,
    };
    let mut layer = Layer::new("l-1", "Sujet", LayerKind::Raster)
        .with_subtitle(format!("{width} × {height} px"));
    layer.locked = locked;
    let mut content = ContentMap::new();
    content.set_raster("l-1", Arc::new(grid));
    SessionState::from_archive(SessionArchive {
        schema_version: 1,
        document: Some(document),
        layers: vec![layer],
        selected_layer: Some("l-1".to_string()),
        content,
        applied_adjustments: Vec::new(),
        controls: Default::default(),
        source_width: width,
        source_height: height,
        crop: None,
        selection: None,
        preview_bypass: false,
    })
}

fn frame_pixels(state: &SessionState) -> Vec<u8> {
    compose_document(&state.document_model()).pixels
}

fn warm_texture(width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        let r = (90 + x * 2 + y) as u8;
        let g = (120 + y * 2) as u8;
        let b = (60 + x / 2) as u8;
        Rgba8::rgb(r, g, b)
    })
}

fn object_on_background(width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        if (18..46).contains(&x) && (14..50).contains(&y) {
            Rgba8::rgb(205, 60, 45)
        } else {
            Rgba8::rgb(185, 215, 238)
        }
    })
}

#[test]
fn amelioration_automatique_ajoute_des_reglages_non_destructifs_et_une_entree() {
    let grid = warm_texture(64, 64);
    let mut state = archive_state("Mire chaude", 64, 64, grid.clone(), false);
    let before = state.to_archive();
    let baseline_pixels = frame_pixels(&state);
    let history_before = state.snapshot().history.len();
    let applied_before = state.snapshot().applied_adjustments.len();

    apply(
        &mut state,
        SessionCommand::AutoEnhance {
            strength: 0.7,
            preserve_tone: true,
        },
    );

    let snapshot = state.snapshot();
    assert_eq!(snapshot.history.len(), history_before + 1);
    let entry = snapshot.history.last().expect("entrée d'historique");
    assert_eq!(entry.label, "Amélioration automatique — Mire chaude");
    assert_eq!(entry.icon, "auto_awesome");
    assert!(snapshot.applied_adjustments.len() > applied_before);
    assert!(snapshot
        .applied_adjustments
        .iter()
        .any(|a| a.info.id == "exposure"));
    // Aucune écriture de pixels dans le calque : contenu identique.
    let after = state.to_archive();
    assert_eq!(after.content, before.content);
    assert_eq!(
        after.layers.len(),
        before.layers.len() + snapshot.applied_adjustments.len() - applied_before
    );

    apply(&mut state, SessionCommand::Undo);
    let undone = state.snapshot();
    assert_eq!(undone.applied_adjustments.len(), applied_before);
    assert_eq!(undone.controls.len(), 0);
    assert_eq!(frame_pixels(&state), baseline_pixels);
    assert_eq!(state.to_archive().content, before.content);

    apply(&mut state, SessionCommand::Redo);
    assert!(state.snapshot().applied_adjustments.len() > applied_before);
}

#[test]
fn amelioration_automatique_sur_image_neutre_reste_bornée() {
    let grid = TileGrid::from_fn(32, 32, |_, _| Rgba8::rgb(128, 128, 128));
    let mut state = archive_state("Neutre", 32, 32, grid, false);
    apply(
        &mut state,
        SessionCommand::AutoEnhance {
            strength: 0.7,
            preserve_tone: true,
        },
    );
    let snapshot = state.snapshot();
    assert_eq!(
        snapshot.history.last().map(|entry| entry.label.as_str()),
        Some("Amélioration automatique — Neutre")
    );
    assert!(!snapshot.applied_adjustments.is_empty());
    for applied in &snapshot.applied_adjustments {
        let owner = applied.owner_id();
        for entry in &snapshot.controls {
            if entry.owner_id == owner {
                if let pixelity_core::ControlValue::Number(number) = &entry.value {
                    assert!(number.is_finite());
                }
            }
        }
    }
}

#[test]
fn suppression_de_fond_produit_un_masque_doux_editable_et_annulable() {
    let grid = object_on_background(64, 64);
    let mut state = archive_state("Portrait", 64, 64, grid.clone(), false);
    let before = state.to_archive();
    let history_before = state.snapshot().history.len();
    let baseline_pixels = frame_pixels(&state);

    apply(
        &mut state,
        SessionCommand::RemoveBackground {
            layer_id: "l-1".to_string(),
            tolerance: 0.1,
            edge_refine: true,
            feather: 1.0,
            sample_all: false,
        },
    );

    let snapshot = state.snapshot();
    assert_eq!(snapshot.history.len(), history_before + 1);
    assert_eq!(
        snapshot.history.last().map(|entry| entry.label.as_str()),
        Some("Suppression de fond — Sujet")
    );
    assert!(
        snapshot
            .layers
            .iter()
            .find(|l| l.id == "l-1")
            .unwrap()
            .has_mask
    );
    let archive = state.to_archive();
    // Pixels sources intacts.
    assert_eq!(archive.content.tiles("l-1"), before.content.tiles("l-1"));
    let mask = archive.content.mask("l-1").expect("masque présent");
    assert_eq!((mask.width(), mask.height()), (64, 64));
    assert!(mask.get(32, 32).r > 200, "sujet conservé");
    assert!(mask.get(0, 0).r < 50, "fond retiré");
    let mut has_soft = false;
    for y in 0..64 {
        for x in 0..64 {
            let value = mask.get(x, y).r;
            if value > 0 && value < 255 {
                has_soft = true;
            }
        }
    }
    assert!(has_soft, "le masque doit être doux");
    assert_ne!(frame_pixels(&state), baseline_pixels);

    apply(&mut state, SessionCommand::Undo);
    let undone = state.to_archive();
    assert!(undone.content.mask("l-1").is_none());
    assert!(
        !state
            .snapshot()
            .layers
            .iter()
            .find(|l| l.id == "l-1")
            .unwrap()
            .has_mask
    );
    assert_eq!(undone.content.tiles("l-1"), before.content.tiles("l-1"));
    assert_eq!(frame_pixels(&state), baseline_pixels);

    apply(&mut state, SessionCommand::Redo);
    assert!(state.to_archive().content.mask("l-1").is_some());
}

#[test]
fn suppression_de_fond_refuse_sans_mutation_calque_verrouille_ou_non_raster() {
    let grid = object_on_background(32, 32);
    let mut locked = archive_state("Verrou", 32, 32, grid.clone(), true);
    let before = locked.to_archive();
    let history_before = locked.snapshot().history.len();
    let error = locked
        .apply(SessionCommand::RemoveBackground {
            layer_id: "l-1".to_string(),
            tolerance: 0.1,
            edge_refine: true,
            feather: 1.0,
            sample_all: false,
        })
        .expect_err("calque verrouillé refusé");
    assert_eq!(error.code, "layer_locked");
    assert_eq!(locked.snapshot().history.len(), history_before);
    assert_eq!(locked.to_archive().content, before.content);

    let mut text_state = archive_state("Texte", 32, 32, grid, false);
    let mut archive = text_state.to_archive();
    archive.layers[0].kind = LayerKind::Text;
    archive.content.clear_layer("l-1");
    text_state = SessionState::from_archive(archive);
    let before = text_state.to_archive();
    let history_before = text_state.snapshot().history.len();
    let error = text_state
        .apply(SessionCommand::RemoveBackground {
            layer_id: "l-1".to_string(),
            tolerance: 0.1,
            edge_refine: true,
            feather: 1.0,
            sample_all: false,
        })
        .expect_err("calque non raster refusé");
    assert_eq!(error.code, "not_raster_layer");
    assert_eq!(text_state.snapshot().history.len(), history_before);
    assert_eq!(text_state.to_archive().content, before.content);
}

#[test]
fn recadrage_automatique_non_destructif_et_annulable() {
    let grid = object_on_background(64, 48);
    let mut state = archive_state("Horizon", 64, 48, grid.clone(), false);
    let baseline = state.to_archive();
    let history_before = state.snapshot().history.len();

    apply(
        &mut state,
        SessionCommand::AutoCrop {
            angle_degrees: Some(5.0),
            auto_crop: true,
            ratio: "1:1".to_string(),
        },
    );

    let snapshot = state.snapshot();
    assert_eq!(snapshot.history.len(), history_before + 1);
    let entry = snapshot.history.last().expect("entrée d'historique");
    assert_eq!(entry.label, "Recadrage automatique — Horizon");
    assert_eq!(entry.icon, "crop");
    let crop = snapshot.crop.expect("crop non destructif actif");
    assert!((crop.angle_degrees - 5.0).abs() < 1e-3);
    assert!((crop.width as i32 - crop.height as i32).abs() <= 1);
    assert_eq!(snapshot.document.as_ref().unwrap().width, crop.width);
    assert_eq!(snapshot.document.as_ref().unwrap().height, crop.height);
    // Pixels sources inchangés.
    assert_eq!(state.to_archive().content, baseline.content);

    apply(&mut state, SessionCommand::Undo);
    let undone = state.snapshot();
    assert!(undone.crop.is_none());
    assert_eq!(undone.document.as_ref().unwrap().width, 64);
    assert_eq!(undone.document.as_ref().unwrap().height, 48);
    assert_eq!(state.to_archive().content, baseline.content);

    apply(&mut state, SessionCommand::Redo);
    assert!(state.snapshot().crop.is_some());
}

#[test]
fn recadrage_automatique_sans_horizon_reste_prudent() {
    let grid = TileGrid::from_fn(40, 30, |_, _| Rgba8::rgb(180, 180, 180));
    let mut state = archive_state("Uniforme", 40, 30, grid, false);
    apply(
        &mut state,
        SessionCommand::AutoCrop {
            angle_degrees: None,
            auto_crop: true,
            ratio: "Libre".to_string(),
        },
    );
    let crop = state.snapshot().crop.expect("crop appliqué");
    assert_eq!(crop.angle_degrees, 0.0);
    assert_eq!((crop.width, crop.height), (40, 30));
}

#[test]
fn super_resolution_agrandit_annule_et_retablit_exactement() {
    let grid = TileGrid::from_fn(8, 6, |x, y| {
        Rgba8::new((x * 30) as u8, (y * 40) as u8, 100, 255)
    });
    let mut state = archive_state("Petit", 8, 6, grid.clone(), false);
    let baseline_content = state.to_archive().content;
    let baseline_pixels = frame_pixels(&state);
    let history_before = state.snapshot().history.len();

    apply(
        &mut state,
        SessionCommand::SuperResolution {
            factor: 2.0,
            denoise: false,
            face: true,
            engine: "Local (recommandé)".to_string(),
        },
    );

    let snapshot = state.snapshot();
    assert_eq!(snapshot.history.len(), history_before + 1);
    let entry = snapshot.history.last().expect("entrée d'historique");
    assert_eq!(entry.label, "Super résolution ×2 — Petit");
    assert_eq!(entry.icon, "zoom_in");
    let document = snapshot.document.expect("document");
    assert_eq!((document.width, document.height), (16, 12));
    let upscaled = state.to_archive();
    let expected = super_resolution_grid(
        &grid,
        8,
        6,
        SuperResolutionOptions {
            factor: 2.0,
            denoise: false,
            face: true,
            engine: Default::default(),
        },
    )
    .expect("super-résolution de référence");
    assert_eq!(
        upscaled.content.tiles("l-1").expect("tuiles"),
        &Arc::new(expected)
    );
    assert_ne!(frame_pixels(&state), baseline_pixels);

    apply(&mut state, SessionCommand::Undo);
    let undone = state.snapshot();
    assert_eq!(undone.document.as_ref().unwrap().width, 8);
    assert_eq!(undone.document.as_ref().unwrap().height, 6);
    assert_eq!(state.to_archive().content, baseline_content);
    assert_eq!(frame_pixels(&state), baseline_pixels);

    apply(&mut state, SessionCommand::Redo);
    assert_eq!(state.snapshot().document.unwrap().width, 16);
    assert_eq!(
        state.to_archive().content.tiles("l-1"),
        upscaled.content.tiles("l-1")
    );
}

#[test]
fn super_resolution_refuse_serveur_et_garde_fou_100_mp_sans_mutation() {
    let grid = TileGrid::from_fn(4, 4, |_, _| Rgba8::rgb(40, 80, 120));
    let mut state = archive_state("Refus", 4, 4, grid, false);
    let before = state.to_archive();
    let history_before = state.snapshot().history.len();

    let error = state
        .apply(SessionCommand::SuperResolution {
            factor: 2.0,
            denoise: true,
            face: true,
            engine: "Serveur".to_string(),
        })
        .expect_err("moteur serveur refusé");
    assert_eq!(error.code, "super_resolution_server_unavailable");
    assert_eq!(state.snapshot().history.len(), history_before);
    assert_eq!(state.to_archive(), before);

    let huge_doc = Document {
        name: "Énorme".to_string(),
        width: 6000,
        height: 5000,
        resolution: 72.0,
        color_space: "sRGB".to_string(),
        bit_depth: 8,
        icc_profile: None,
        dirty: false,
        seed: 1,
    };
    let huge_layer = Layer::new("l-1", "Vide", LayerKind::Raster);
    let mut huge = SessionState::from_archive(SessionArchive {
        schema_version: 1,
        document: Some(huge_doc),
        layers: vec![huge_layer],
        selected_layer: Some("l-1".to_string()),
        content: ContentMap::new(),
        applied_adjustments: Vec::new(),
        controls: Default::default(),
        source_width: 6000,
        source_height: 5000,
        crop: None,
        selection: None,
        preview_bypass: false,
    });
    let before = huge.to_archive();
    let history_before = huge.snapshot().history.len();
    let error = huge
        .apply(SessionCommand::SuperResolution {
            factor: 2.0,
            denoise: true,
            face: true,
            engine: "Local".to_string(),
        })
        .expect_err("garde-fou 100 MP");
    assert_eq!(error.code, "super_resolution_too_large");
    assert_eq!(huge.snapshot().history.len(), history_before);
    assert_eq!(huge.to_archive(), before);
}

#[test]
fn super_resolution_facteur_invalide_revient_a_deux_et_1_5_est_accepte() {
    let grid = TileGrid::from_fn(5, 3, |_, _| Rgba8::rgb(10, 20, 30));
    let mut state = archive_state("Facteur", 5, 3, grid.clone(), false);
    apply(
        &mut state,
        SessionCommand::SuperResolution {
            factor: f32::NAN,
            denoise: false,
            face: false,
            engine: "Local".to_string(),
        },
    );
    assert_eq!(state.snapshot().document.unwrap().width, 10);
    assert_eq!(state.snapshot().document.unwrap().height, 6);

    let mut half = archive_state("Demi", 5, 3, grid, false);
    apply(
        &mut half,
        SessionCommand::SuperResolution {
            factor: 1.5,
            denoise: true,
            face: false,
            engine: "Local".to_string(),
        },
    );
    let doc = half.snapshot().document.unwrap();
    assert_eq!((doc.width, doc.height), (8, 5));
    assert_eq!(
        half.snapshot()
            .history
            .last()
            .map(|entry| entry.label.as_str()),
        Some("Super résolution ×1,5 — Demi")
    );
}
