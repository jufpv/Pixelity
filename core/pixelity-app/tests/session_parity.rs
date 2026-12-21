//! Parité sémantique avec la session locale de M1 (`ui/lib/data/mock_session.dart`).
//!
//! Chaque variante de [`SessionCommand`] est exercée au moins une fois, puis des
//! scénarios combinés et les cas limites (dernier calque, index invalide,
//! calque inexistant, profondeur d'historique, document fermé).

use pixelity_app::{ControlEntry, EventKind, SessionCommand, SessionSnapshot, SessionState};
use pixelity_core::{
    AdjustmentInfo, ControlValue, ExportSettings, Layer, LayerKind, NewDocumentSpec, RecentDocument,
};

// --- helpers --------------------------------------------------------------

fn seeded() -> SessionState {
    SessionState::seeded()
}

fn apply(state: &mut SessionState, command: SessionCommand) -> EventKind {
    state.apply(command).expect("commande acceptée")
}

fn labels(snapshot: &SessionSnapshot) -> Vec<String> {
    snapshot
        .history
        .iter()
        .map(|entry| entry.label.clone())
        .collect()
}

fn ids(snapshot: &SessionSnapshot) -> Vec<String> {
    snapshot
        .layers
        .iter()
        .map(|layer| layer.id.clone())
        .collect()
}

fn layer<'a>(snapshot: &'a SessionSnapshot, id: &str) -> &'a Layer {
    snapshot
        .layers
        .iter()
        .find(|layer| layer.id == id)
        .expect("calque présent")
}

fn control(snapshot: &SessionSnapshot, owner: &str, control: &str) -> Option<ControlValue> {
    snapshot
        .controls
        .iter()
        .find(|entry: &&ControlEntry| entry.owner_id == owner && entry.control_id == control)
        .map(|entry| entry.value.clone())
}

fn add_layer_command(name: &str) -> SessionCommand {
    SessionCommand::AddLayer {
        kind: LayerKind::Raster,
        name: name.to_string(),
    }
}

fn set_number(owner: &str, control: &str, value: f64) -> SessionCommand {
    SessionCommand::SetNumber {
        owner_id: owner.to_string(),
        control_id: control.to_string(),
        value,
    }
}

fn set_choice(owner: &str, control: &str, value: &str) -> SessionCommand {
    SessionCommand::SetChoice {
        owner_id: owner.to_string(),
        control_id: control.to_string(),
        value: value.to_string(),
    }
}

fn adjustment(name: &str, summary: &str) -> AdjustmentInfo {
    AdjustmentInfo::new(
        name.to_lowercase(),
        name,
        "Lumière et couleur",
        summary.to_string(),
    )
}

// --- document -------------------------------------------------------------

#[test]
fn create_document_suit_la_formule_de_graine_m1() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::CreateDocument(NewDocumentSpec::square("Nouveau", 1024)),
    );
    assert_eq!(kind, EventKind::Document);

    let snapshot = state.snapshot();
    let document = snapshot.document.as_ref().expect("document ouvert");
    assert_eq!(document.name, "Nouveau");
    assert_eq!((document.width, document.height), (1024, 1024));
    assert_eq!(document.resolution, 72.0);
    assert_eq!(document.color_space, "sRGB");
    assert_eq!(document.bit_depth, 8);
    assert!(!document.dirty);
    // M1 : graine = séquence avant incrément + 2, soit 2 sur une session neuve.
    assert_eq!(document.seed, 2);

    assert_eq!(ids(&snapshot), ["l-1"]);
    let first = &snapshot.layers[0];
    assert_eq!(first.name, "Calque 1");
    assert_eq!(first.kind, LayerKind::Raster);
    assert_eq!(first.subtitle.as_deref(), Some("1024 × 1024 px"));
    assert_eq!(first.depth, 0);
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-1"));
    assert_eq!(labels(&snapshot), ["Nouveau document"]);
    assert_eq!(snapshot.history[0].icon, "add_box_outlined");
    assert_eq!(snapshot.history_index, 0);
    assert!(!snapshot.can_undo);
    assert!(!snapshot.can_redo);
    assert!(snapshot.applied_adjustments.is_empty());
    assert!(snapshot.controls.is_empty());
    assert!(snapshot.preview.is_neutral());

    let recent = &snapshot.recents[0];
    assert_eq!(recent.name, "Nouveau");
    assert_eq!(recent.size, "1024 × 1024 px");
    assert_eq!(recent.age, "à l'instant");
    assert_eq!(recent.seed, 4);
    assert_eq!(snapshot.recents.len(), 1);

    // Deuxième création : la séquence a avancé d'un cran (l-2, graine 3).
    apply(
        &mut state,
        SessionCommand::CreateDocument(NewDocumentSpec::square("Second", 64)),
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.document.as_ref().expect("document").seed, 3);
    assert_eq!(ids(&snapshot), ["l-2"]);
}

#[test]
fn create_document_avec_fond_opaque_nomme_le_calque_fond() {
    let mut state = seeded();
    let spec = NewDocumentSpec {
        name: "Affiche".to_string(),
        width: 300,
        height: 400,
        resolution: 300.0,
        color_space: "Adobe RGB".to_string(),
        bit_depth: 16,
        background: "Blanc".to_string(),
    };
    apply(&mut state, SessionCommand::CreateDocument(spec));
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers[0].name, "Fond");
    assert_eq!(snapshot.layers[0].subtitle.as_deref(), Some("300 × 400 px"));
    let document = snapshot.document.expect("document");
    assert_eq!(document.resolution, 300.0);
    assert_eq!(document.color_space, "Adobe RGB");
    assert_eq!(document.bit_depth, 16);
}

#[test]
fn open_recent_parse_la_taille_et_reinitialise_la_pile() {
    let mut state = seeded();
    apply(&mut state, set_number("adj:adj-1", "exposure", 0.5));
    let kind = apply(
        &mut state,
        SessionCommand::OpenRecent(RecentDocument::new(
            "Affiche Festival",
            "2480 × 3508 px",
            "hier",
            7,
        )),
    );
    assert_eq!(kind, EventKind::Document);

    let snapshot = state.snapshot();
    let document = snapshot.document.as_ref().expect("document ouvert");
    assert_eq!(document.name, "Affiche Festival");
    assert_eq!((document.width, document.height), (2480, 3508));
    assert_eq!(document.resolution, 72.0);
    assert_eq!(document.seed, 7);
    assert!(!document.dirty);

    assert_eq!(ids(&snapshot), ["l-1", "l-2"]);
    assert_eq!(snapshot.layers[0].name, "Calque 1");
    assert_eq!(snapshot.layers[1].name, "Arrière-plan");
    assert_eq!(
        snapshot.layers[1].subtitle.as_deref(),
        Some("2480 × 3508 px")
    );
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-1"));
    assert_eq!(labels(&snapshot), ["Ouverture — Affiche Festival"]);
    assert_eq!(snapshot.history[0].icon, "folder_open");
    assert_eq!(snapshot.history_index, 0);
    // M1 ne purge ni la pile de réglages ni les contrôles à l'ouverture.
    assert_eq!(snapshot.applied_adjustments.len(), 1);
    assert_eq!(
        control(&snapshot, "adj:adj-1", "exposure"),
        Some(ControlValue::Number(0.5))
    );
}

#[test]
fn open_recent_tolere_une_taille_illisible() {
    let mut state = seeded();
    apply(
        &mut state,
        SessionCommand::OpenRecent(RecentDocument::new("Cassé", "illisible", "hier", 1)),
    );
    let document = state.snapshot().document.expect("document");
    assert_eq!((document.width, document.height), (3000, 2000));
}

#[test]
fn close_document_vide_la_session_mais_garde_les_recents() {
    let mut state = seeded();
    apply(&mut state, set_number("adj:adj-1", "exposure", 1.0));
    let kind = apply(&mut state, SessionCommand::CloseDocument);
    assert_eq!(kind, EventKind::Document);

    let snapshot = state.snapshot();
    assert!(snapshot.document.is_none());
    assert!(snapshot.layers.is_empty());
    assert!(snapshot.applied_adjustments.is_empty());
    assert!(snapshot.controls.is_empty());
    assert!(snapshot.selected_layer.is_none());
    assert!(snapshot.history.is_empty());
    assert_eq!(snapshot.history_index, -1);
    assert!(!snapshot.can_undo);
    assert!(!snapshot.can_redo);
    assert!(snapshot.preview.is_neutral());
    assert_eq!(snapshot.recents.len(), 0);
    assert!(snapshot.effective_selected_layer().is_none());

    // L'export est refusé avec le message exact de M1.
    let error = state
        .export(&ExportSettings::default())
        .expect_err("aucun document");
    assert_eq!(error.code, "no_document");
    assert_eq!(error.message, "Aucun document ouvert.");

    // Une annulation sur un historique vide reste sans effet.
    apply(&mut state, SessionCommand::Undo);
    assert_eq!(state.snapshot().history_index, -1);
}

// --- outils et vue --------------------------------------------------------

#[test]
fn select_layer_tool_reinitialise_son_mode_a_l_ouverture() {
    let mut state = seeded();
    apply(
        &mut state,
        SessionCommand::SelectTool("layerSelect".to_string()),
    );
    apply(
        &mut state,
        SessionCommand::SetChoice {
            owner_id: "tool:layerSelect".to_string(),
            control_id: "mode".to_string(),
            value: "Ajouter".to_string(),
        },
    );
    assert_eq!(
        control(&state.snapshot(), "tool:layerSelect", "mode"),
        Some(ControlValue::Choice("Ajouter".to_string()))
    );
    apply(&mut state, SessionCommand::SelectTool("hand".to_string()));
    apply(
        &mut state,
        SessionCommand::SelectTool("layerSelect".to_string()),
    );
    assert_eq!(
        control(&state.snapshot(), "tool:layerSelect", "mode"),
        None,
        "le mode revient au défaut Nouveau (=)"
    );
    // Réouvrir l'outil déjà actif réinitialise aussi le mode.
    apply(
        &mut state,
        SessionCommand::SetChoice {
            owner_id: "tool:layerSelect".to_string(),
            control_id: "mode".to_string(),
            value: "Soustraire".to_string(),
        },
    );
    apply(
        &mut state,
        SessionCommand::SelectTool("layerSelect".to_string()),
    );
    assert_eq!(control(&state.snapshot(), "tool:layerSelect", "mode"), None);
}

#[test]
fn select_tool_change_l_outil_actif() {
    let mut state = seeded();
    let kind = apply(&mut state, SessionCommand::SelectTool("wand".to_string()));
    assert_eq!(kind, EventKind::Tool);
    assert_eq!(state.snapshot().active_tool, "wand");
    // M1 ne valide pas l'identifiant contre le catalogue.
    apply(
        &mut state,
        SessionCommand::SelectTool("inconnu".to_string()),
    );
    assert_eq!(state.snapshot().active_tool, "inconnu");
}

#[test]
fn toggle_rulers_inverse_l_affichage() {
    let mut state = seeded();
    assert!(!state.snapshot().show_rulers);
    assert_eq!(
        apply(&mut state, SessionCommand::ToggleRulers),
        EventKind::View
    );
    assert!(state.snapshot().show_rulers);
    apply(&mut state, SessionCommand::ToggleRulers);
    assert!(!state.snapshot().show_rulers);
}

#[test]
fn toggle_grid_inverse_l_affichage() {
    let mut state = seeded();
    assert!(!state.snapshot().show_grid);
    assert_eq!(
        apply(&mut state, SessionCommand::ToggleGrid),
        EventKind::View
    );
    assert!(state.snapshot().show_grid);
    apply(&mut state, SessionCommand::ToggleGrid);
    assert!(!state.snapshot().show_grid);
}

#[test]
fn toggle_guides_inverse_l_affichage() {
    let mut state = seeded();
    assert!(!state.snapshot().show_guides);
    apply(&mut state, SessionCommand::ToggleGuides);
    assert!(state.snapshot().show_guides);
    apply(&mut state, SessionCommand::ToggleGuides);
    assert!(!state.snapshot().show_guides);
}

#[test]
fn toggle_snap_inverse_le_magnetisme() {
    let mut state = seeded();
    assert!(state.snapshot().snap_enabled);
    apply(&mut state, SessionCommand::ToggleSnap);
    assert!(!state.snapshot().snap_enabled);
    apply(&mut state, SessionCommand::ToggleSnap);
    assert!(state.snapshot().snap_enabled);
}

#[test]
fn set_workspace_change_l_espace_courant() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::SetWorkspace("Peinture".to_string()),
    );
    assert_eq!(kind, EventKind::View);
    assert_eq!(state.snapshot().workspace, "Peinture");
}

// --- calques --------------------------------------------------------------

#[test]
fn select_layer_pose_le_pointeur_et_replie_sur_le_premier() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::SelectLayer("l-cutout".to_string()),
    );
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-cutout"));
    assert_eq!(
        snapshot
            .effective_selected_layer()
            .map(|layer| layer.id.as_str()),
        Some("l-cutout")
    );

    // M1 mémorise un identifiant inconnu mais l'affichage retombe sur le
    // premier calque.
    apply(&mut state, SessionCommand::SelectLayer("l-404".to_string()));
    let snapshot = state.snapshot();
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-404"));
    assert_eq!(
        snapshot
            .effective_selected_layer()
            .map(|layer| layer.id.as_str()),
        Some("l-title")
    );
}

#[test]
fn toggle_layer_visibility_ecrit_l_historique() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::ToggleLayerVisibility("l-bg".to_string()),
    );
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert!(!layer(&snapshot, "l-bg").visible);
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Masquer — Arrière-plan"
    );
    assert_eq!(snapshot.history.last().expect("entrée").icon, "visibility");
    assert_eq!(snapshot.history_index, 5);
    assert!(snapshot.document.expect("document").dirty);

    apply(
        &mut state,
        SessionCommand::ToggleLayerVisibility("l-bg".to_string()),
    );
    let snapshot = state.snapshot();
    assert!(layer(&snapshot, "l-bg").visible);
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Afficher — Arrière-plan"
    );

    // Calque inexistant : aucune entrée, aucun changement.
    let before = state.snapshot();
    apply(
        &mut state,
        SessionCommand::ToggleLayerVisibility("l-404".to_string()),
    );
    assert_eq!(state.snapshot().history.len(), before.history.len());
}

#[test]
fn toggle_layer_lock_change_le_verrou_sans_historique() {
    let mut state = seeded();
    let before = state.snapshot().history.len();
    let kind = apply(
        &mut state,
        SessionCommand::ToggleLayerLock("l-group".to_string()),
    );
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert!(layer(&snapshot, "l-group").locked);
    assert_eq!(snapshot.history.len(), before);
    assert!(!snapshot.document.expect("document").dirty);

    apply(
        &mut state,
        SessionCommand::ToggleLayerLock("l-404".to_string()),
    );
    assert_eq!(state.snapshot().layers.len(), 5);
}

#[test]
fn toggle_layer_expanded_change_le_depliage_sans_historique() {
    let mut state = seeded();
    let before = state.snapshot().history.len();
    let kind = apply(
        &mut state,
        SessionCommand::ToggleLayerExpanded("l-group".to_string()),
    );
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert!(!layer(&snapshot, "l-group").expanded);
    assert_eq!(snapshot.history.len(), before);

    apply(
        &mut state,
        SessionCommand::ToggleLayerExpanded("l-404".to_string()),
    );
    assert!(!layer(&state.snapshot(), "l-group").expanded);
}

#[test]
fn set_layer_opacity_borne_et_marque_le_document() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::SetLayerOpacity {
            id: "l-cutout".to_string(),
            value: 1.7,
        },
    );
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert_eq!(layer(&snapshot, "l-cutout").opacity, 1.0);
    assert!(snapshot.document.expect("document").dirty);

    apply(
        &mut state,
        SessionCommand::SetLayerOpacity {
            id: "l-cutout".to_string(),
            value: -0.4,
        },
    );
    assert_eq!(layer(&state.snapshot(), "l-cutout").opacity, 0.0);

    apply(
        &mut state,
        SessionCommand::SetLayerOpacity {
            id: "l-cutout".to_string(),
            value: 0.42,
        },
    );
    assert_eq!(layer(&state.snapshot(), "l-cutout").opacity, 0.42);

    // Calque inconnu : ni valeur ni document modifié.
    let mut fresh = seeded();
    apply(
        &mut fresh,
        SessionCommand::SetLayerOpacity {
            id: "l-404".to_string(),
            value: 0.3,
        },
    );
    assert!(!fresh.snapshot().document.expect("document").dirty);
}

#[test]
fn set_layer_blend_ecrit_l_historique_du_calque_existant() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::SetLayerBlend {
            id: "l-cutout".to_string(),
            mode: "Produit".to_string(),
        },
    );
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert_eq!(layer(&snapshot, "l-cutout").blend, "Produit");
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Mode de fusion — Produit"
    );
    assert_eq!(
        snapshot.history.last().expect("entrée").icon,
        "layers_outlined"
    );

    // M1 n'ajoute rien pour un calque inexistant.
    let before = state.snapshot();
    apply(
        &mut state,
        SessionCommand::SetLayerBlend {
            id: "l-404".to_string(),
            mode: "Écran".to_string(),
        },
    );
    assert_eq!(state.snapshot().history.len(), before.history.len());
}

#[test]
fn rename_layer_ecrit_l_historique_du_calque_existant() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::RenameLayer {
            id: "l-title".to_string(),
            name: "Titre principal".to_string(),
        },
    );
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert_eq!(layer(&snapshot, "l-title").name, "Titre principal");
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Renommer — Titre principal"
    );

    // M1 accepte un nom vide et n'écrit rien pour un calque inexistant.
    apply(
        &mut state,
        SessionCommand::RenameLayer {
            id: "l-title".to_string(),
            name: String::new(),
        },
    );
    assert_eq!(layer(&state.snapshot(), "l-title").name, "");

    let before = state.snapshot();
    apply(
        &mut state,
        SessionCommand::RenameLayer {
            id: "l-404".to_string(),
            name: "Fantôme".to_string(),
        },
    );
    assert_eq!(state.snapshot().history.len(), before.history.len());
}

#[test]
fn add_layer_insere_toujours_au_premier_plan() {
    // Un nouveau calque arrive en tête de pile (premier plan, profondeur 0).
    let mut state = seeded();
    let kind = apply(&mut state, add_layer_command("Calque"));
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert_eq!(ids(&snapshot)[0], "l-1");
    assert_eq!(snapshot.layers[0].name, "Calque 6");
    assert_eq!(snapshot.layers[0].depth, 0);
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-1"));
    assert_eq!(labels(&snapshot).last().expect("libellé"), "Nouveau calque");

    // Même après sélection d'un calque profond, l'ajout reste au premier plan.
    apply(
        &mut state,
        SessionCommand::SelectLayer("l-cutout".to_string()),
    );
    apply(&mut state, add_layer_command("Calque"));
    let snapshot = state.snapshot();
    assert_eq!(ids(&snapshot)[0], "l-2");
    assert_eq!(snapshot.layers[0].name, "Calque 7");
    assert_eq!(snapshot.layers[0].depth, 0);
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-2"));

    // Un type non raster est conservé (groupe, texte).
    apply(
        &mut state,
        SessionCommand::AddLayer {
            kind: LayerKind::Text,
            name: "Texte".to_string(),
        },
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers[0].kind, LayerKind::Text);
    assert_eq!(snapshot.layers[0].name, "Texte 8");
}

#[test]
fn duplicate_layer_insere_avant_et_copie_les_proprietes_m1() {
    let mut state = seeded();
    apply(
        &mut state,
        SessionCommand::ToggleLayerLock("l-cutout".to_string()),
    );
    let kind = apply(
        &mut state,
        SessionCommand::DuplicateLayer("l-cutout".to_string()),
    );
    assert_eq!(kind, EventKind::Layers);

    let snapshot = state.snapshot();
    assert_eq!(
        ids(&snapshot),
        ["l-title", "l-bg", "l-group", "l-adjust", "l-1", "l-cutout"]
    );
    let copy = layer(&snapshot, "l-1");
    assert_eq!(copy.name, "Détourage copie");
    assert_eq!(copy.kind, LayerKind::Raster);
    assert!(copy.has_mask);
    assert_eq!(copy.depth, 1);
    assert_eq!(copy.subtitle.as_deref(), Some("5472 × 2736 px"));
    // M1 ne recopie ni le verrou ni l'état déplié.
    assert!(!copy.locked);
    assert!(copy.expanded);
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-1"));
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Dupliquer — Détourage"
    );
    assert_eq!(snapshot.history.last().expect("entrée").icon, "copy");

    // L'opacité et le mode de fusion sont recopiés.
    apply(
        &mut state,
        SessionCommand::SetLayerOpacity {
            id: "l-adjust".to_string(),
            value: 0.5,
        },
    );
    apply(
        &mut state,
        SessionCommand::DuplicateLayer("l-adjust".to_string()),
    );
    let snapshot = state.snapshot();
    let copy = layer(&snapshot, "l-2");
    assert_eq!(copy.opacity, 0.5);
    assert_eq!(copy.name, "Réglage — Étalonnage copie");

    // Calque inexistant : aucun effet.
    let before = state.snapshot();
    apply(
        &mut state,
        SessionCommand::DuplicateLayer("l-404".to_string()),
    );
    assert_eq!(state.snapshot().layers.len(), before.layers.len());
}

#[test]
fn delete_layer_selectionne_le_premier_et_refuse_le_dernier() {
    let mut state = seeded();
    let kind = apply(&mut state, SessionCommand::DeleteLayer("l-bg".to_string()));
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers.len(), 4);
    assert!(snapshot.selected_layer.is_none());
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Supprimer — Arrière-plan"
    );

    apply(
        &mut state,
        SessionCommand::SelectLayer("l-cutout".to_string()),
    );
    apply(
        &mut state,
        SessionCommand::DeleteLayer("l-cutout".to_string()),
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-title"));

    // On vide la pile jusqu'au dernier calque : la suppression est refusée
    // silencieusement et n'écrit pas d'historique.
    for id in ids(&state.snapshot()) {
        apply(&mut state, SessionCommand::DeleteLayer(id));
    }
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers.len(), 1);
    let count = snapshot.history.len();
    apply(
        &mut state,
        SessionCommand::DeleteLayer(snapshot.layers[0].id.clone()),
    );
    assert_eq!(state.snapshot().layers.len(), 1);
    assert_eq!(state.snapshot().history.len(), count);

    // Suppression d'un identifiant inconnu : aucun effet.
    apply(&mut state, SessionCommand::DeleteLayer("l-404".to_string()));
    assert_eq!(state.snapshot().layers.len(), 1);
}

#[test]
fn add_group_insere_en_tete_et_selectionne() {
    let mut state = seeded();
    let kind = apply(&mut state, SessionCommand::AddGroup("Groupe".to_string()));
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert_eq!(ids(&snapshot).first().map(String::as_str), Some("l-1"));
    assert_eq!(snapshot.layers[0].name, "Groupe");
    assert_eq!(snapshot.layers[0].kind, LayerKind::Group);
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-1"));
    assert_eq!(labels(&snapshot).last().expect("libellé"), "Nouveau groupe");
    assert_eq!(
        snapshot.history.last().expect("entrée").icon,
        "create_new_folder_outlined"
    );
}

#[test]
fn group_layer_cree_un_groupe_et_indente_le_calque() {
    let mut state = seeded();
    let kind = apply(&mut state, SessionCommand::GroupLayer("l-bg".to_string()));
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers.len(), 6);
    // Le nouveau groupe prend la position du calque ciblé.
    assert_eq!(snapshot.layers[1].name, "Groupe");
    assert_eq!(snapshot.layers[1].kind, LayerKind::Group);
    assert_eq!(snapshot.layers[1].depth, 0);
    // Le calque ciblé devient son enfant.
    assert_eq!(snapshot.layers[2].id, "l-bg");
    assert_eq!(snapshot.layers[2].depth, 1);
    // Les voisins ne sont pas décalés.
    assert_eq!(snapshot.layers[0].id, "l-title");
    assert_eq!(snapshot.layers[0].depth, 0);
    assert_eq!(snapshot.layers[3].id, "l-group");
    assert_eq!(snapshot.layers[3].depth, 0);
    assert_eq!(snapshot.layers[4].depth, 1);
    assert_eq!(snapshot.layers[5].depth, 1);
    // Le groupe n'est pas la cible : c'est son calque enfant qui reste
    // sélectionné.
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-bg"));
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Grouper — Arrière-plan"
    );

    // Calque inexistant : aucun effet.
    let before = state.snapshot();
    apply(&mut state, SessionCommand::GroupLayer("l-404".to_string()));
    assert_eq!(state.snapshot().layers.len(), before.layers.len());
    assert_eq!(state.snapshot().history.len(), before.history.len());
}

#[test]
fn commandes_multi_selection_visibilite_groupement_duplication_suppression() {
    // Masquer/Afficher plusieurs calques en une seule entrée d'historique.
    let mut state = seeded();
    apply(&mut state, SessionCommand::SelectLayer("l-bg".to_string()));
    let history_before = state.snapshot().history.len();
    apply(
        &mut state,
        SessionCommand::SetLayersVisibility {
            ids: vec!["l-bg".to_string(), "l-cutout".to_string()],
            visible: false,
        },
    );
    let snapshot = state.snapshot();
    assert!(!layer(&snapshot, "l-bg").visible);
    assert!(!layer(&snapshot, "l-cutout").visible);
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-bg"));
    assert_eq!(snapshot.history.len(), history_before + 1);
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Masquer — 2 calques"
    );
    assert_eq!(snapshot.history.last().expect("entrée").icon, "visibility");
    apply(
        &mut state,
        SessionCommand::SetLayersVisibility {
            ids: vec!["l-bg".to_string(), "l-cutout".to_string()],
            visible: true,
        },
    );
    let snapshot = state.snapshot();
    assert!(layer(&snapshot, "l-bg").visible);
    assert!(layer(&snapshot, "l-cutout").visible);
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Afficher — 2 calques"
    );

    // Grouper deux calques séparés dans un même groupe, puis annuler.
    let mut state = seeded();
    let history_before = state.snapshot().history.len();
    apply(
        &mut state,
        SessionCommand::GroupLayers(vec!["l-bg".to_string(), "l-cutout".to_string()]),
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers.len(), 6);
    assert_eq!(snapshot.history.len(), history_before + 1);
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Grouper — 2 calques"
    );
    assert_eq!(
        snapshot.layers.iter().map(|l| l.depth).collect::<Vec<_>>(),
        vec![0, 0, 1, 1, 0, 1]
    );
    assert_eq!(snapshot.layers[1].name, "Groupe");
    assert_eq!(snapshot.layers[1].kind, LayerKind::Group);
    assert_eq!(snapshot.layers[2].id, "l-bg");
    assert_eq!(snapshot.layers[3].id, "l-cutout");
    assert_eq!(snapshot.layers[4].id, "l-group");
    assert_eq!(snapshot.layers[5].id, "l-adjust");
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-bg"));
    apply(&mut state, SessionCommand::Undo);
    assert_eq!(
        ids(&state.snapshot()),
        ["l-title", "l-bg", "l-group", "l-adjust", "l-cutout"]
    );

    // Dupliquer les deux calques en une seule intention.
    let mut state = seeded();
    let history_before = state.snapshot().history.len();
    apply(
        &mut state,
        SessionCommand::DuplicateLayers(vec!["l-bg".to_string(), "l-cutout".to_string()]),
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers.len(), 7);
    assert_eq!(snapshot.history.len(), history_before + 1);
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Dupliquer — 2 calques"
    );
    assert_eq!(
        snapshot
            .layers
            .iter()
            .filter(|layer| layer.name == "Arrière-plan copie")
            .count(),
        1
    );
    assert_eq!(
        snapshot
            .layers
            .iter()
            .filter(|layer| layer.name == "Détourage copie")
            .count(),
        1
    );
    assert!(snapshot.layers[1].name.ends_with("copie"));
    assert_eq!(snapshot.layers[2].id, "l-bg");
    assert!(snapshot.layers[5].name.ends_with("copie"));
    assert_eq!(snapshot.layers[6].id, "l-cutout");

    // Supprimer plusieurs calques, dont un groupe avec sa descendance.
    let mut state = seeded();
    apply(
        &mut state,
        SessionCommand::DeleteLayers(vec!["l-bg".to_string(), "l-cutout".to_string()]),
    );
    let snapshot = state.snapshot();
    assert_eq!(ids(&snapshot), ["l-title", "l-group", "l-adjust"]);
    assert_eq!(snapshot.selected_layer.as_deref(), Some(""));
    assert!(snapshot.effective_selected_layer().is_none());
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Supprimer — 2 calques"
    );
    let mut state = seeded();
    apply(
        &mut state,
        SessionCommand::DeleteLayers(vec!["l-group".to_string(), "l-cutout".to_string()]),
    );
    let snapshot = state.snapshot();
    assert_eq!(ids(&snapshot), ["l-title", "l-bg"]);
    assert!(snapshot.effective_selected_layer().is_none());
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Supprimer — Sujet"
    );

    // Refus de supprimer tous les calques d'un coup.
    let mut state = seeded();
    let all = ids(&state.snapshot());
    let count = state.snapshot().history.len();
    apply(&mut state, SessionCommand::DeleteLayers(all));
    assert_eq!(
        ids(&state.snapshot()),
        ["l-title", "l-bg", "l-group", "l-adjust", "l-cutout"]
    );
    assert_eq!(state.snapshot().history.len(), count);
}

#[test]
fn add_mask_ajoute_le_masque_et_l_historique() {
    let mut state = seeded();
    let kind = apply(&mut state, SessionCommand::AddMask("l-bg".to_string()));
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert!(layer(&snapshot, "l-bg").has_mask);
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Ajouter un masque — Arrière-plan"
    );
    assert_eq!(
        snapshot.history.last().expect("entrée").icon,
        "masks_outlined"
    );

    let before = state.snapshot();
    apply(&mut state, SessionCommand::AddMask("l-404".to_string()));
    assert_eq!(state.snapshot().history.len(), before.history.len());
}

#[test]
fn move_layer_borne_les_deplacements() {
    let mut state = seeded();
    // Vers le haut.
    let kind = apply(
        &mut state,
        SessionCommand::MoveLayer {
            id: "l-bg".to_string(),
            delta: -5,
        },
    );
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    assert_eq!(ids(&snapshot)[0], "l-bg");
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Réorganiser — Arrière-plan"
    );
    assert_eq!(snapshot.history.last().expect("entrée").icon, "swap_vert");

    // Vers le bas, borné au dernier index.
    apply(
        &mut state,
        SessionCommand::MoveLayer {
            id: "l-bg".to_string(),
            delta: 99,
        },
    );
    assert_eq!(
        ids(&state.snapshot()).last().map(String::as_str),
        Some("l-bg")
    );

    // Déjà en bout de pile : aucun déplacement, aucune entrée.
    let before = state.snapshot();
    apply(
        &mut state,
        SessionCommand::MoveLayer {
            id: "l-bg".to_string(),
            delta: 1,
        },
    );
    assert_eq!(state.snapshot().history.len(), before.history.len());

    // Calque inexistant : aucun effet.
    apply(
        &mut state,
        SessionCommand::MoveLayer {
            id: "l-404".to_string(),
            delta: 1,
        },
    );
    assert_eq!(state.snapshot().layers.len(), 5);
}

// --- contrôles ------------------------------------------------------------

#[test]
fn set_number_stocke_la_derogation_et_alimente_l_apercu() {
    let mut state = seeded();
    let kind = apply(&mut state, set_number("adj:adj-1", "exposure", 0.6));
    assert_eq!(kind, EventKind::Controls);
    let snapshot = state.snapshot();
    assert_eq!(
        control(&snapshot, "adj:adj-1", "exposure"),
        Some(ControlValue::Number(0.6))
    );
    assert!((snapshot.preview.exposure - 0.6).abs() < 1e-9);
    assert!(snapshot.document.expect("document").dirty);

    // Une seconde écriture remplace la précédente (une seule dérogation).
    apply(&mut state, set_number("adj:adj-1", "exposure", 0.25));
    let snapshot = state.snapshot();
    assert_eq!(snapshot.controls.len(), 1);
    assert_eq!(
        control(&snapshot, "adj:adj-1", "exposure"),
        Some(ControlValue::Number(0.25))
    );
    assert!((snapshot.preview.exposure - 0.25).abs() < 1e-9);
}

#[test]
fn set_choice_stocke_un_libelle() {
    let mut state = seeded();
    let kind = apply(&mut state, set_choice("adj:adj-1", "range", "Ombres"));
    assert_eq!(kind, EventKind::Controls);
    assert_eq!(
        control(&state.snapshot(), "adj:adj-1", "range"),
        Some(ControlValue::Choice("Ombres".to_string()))
    );
    assert!(state.snapshot().document.expect("document").dirty);
}

#[test]
fn reset_owner_supprime_les_derogations_du_proprietaire() {
    let mut state = seeded();
    apply(&mut state, set_number("adj:adj-1", "exposure", 0.5));
    apply(&mut state, set_choice("adj:adj-1", "range", "Ombres"));
    apply(&mut state, set_number("adj:adj-10", "exposure", 0.2));
    apply(&mut state, set_number("tool:draw", "size", 40.0));

    let kind = apply(
        &mut state,
        SessionCommand::ResetOwner("adj:adj-1".to_string()),
    );
    assert_eq!(kind, EventKind::Controls);
    let snapshot = state.snapshot();
    assert_eq!(control(&snapshot, "adj:adj-1", "exposure"), None);
    assert_eq!(control(&snapshot, "adj:adj-1", "range"), None);
    // Le préfixe ne mange pas les propriétaires voisins.
    assert_eq!(
        control(&snapshot, "adj:adj-10", "exposure"),
        Some(ControlValue::Number(0.2))
    );
    assert_eq!(
        control(&snapshot, "tool:draw", "size"),
        Some(ControlValue::Number(40.0))
    );
    // M1 ne remet pas le drapeau « modifié » à zéro (les écritures l'ont posé).
    assert!(snapshot.document.expect("document").dirty);

    // Propriétaire inconnu : sans effet.
    apply(
        &mut state,
        SessionCommand::ResetOwner("adj:absent".to_string()),
    );
    assert_eq!(state.snapshot().controls.len(), 2);
}

// --- réglages -------------------------------------------------------------

#[test]
fn apply_adjustment_cree_instance_et_calque_en_tete() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::ApplyAdjustment(adjustment("Exposition", "Luminosité globale")),
    );
    assert_eq!(kind, EventKind::Adjustments);
    let snapshot = state.snapshot();

    assert_eq!(snapshot.applied_adjustments.len(), 2);
    let applied = &snapshot.applied_adjustments[0];
    assert_eq!(applied.instance_id, "adj-1");
    assert_eq!(applied.info.name, "Exposition");
    assert!(applied.enabled);

    let first = &snapshot.layers[0];
    assert_eq!(first.id, "l-2");
    assert_eq!(first.name, "Réglage — Exposition");
    assert_eq!(first.kind, LayerKind::Adjustment);
    assert_eq!(first.subtitle.as_deref(), Some("Luminosité globale"));
    assert_eq!(first.depth, 0);
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-2"));
    assert_eq!(
        labels(&snapshot).last().expect("libellé"),
        "Réglage — Exposition"
    );
    assert_eq!(snapshot.history.last().expect("entrée").icon, "tune");

    // Deuxième réglage : la séquence saute de deux (adj-3 puis l-4).
    apply(
        &mut state,
        SessionCommand::ApplyAdjustment(adjustment("Netteté", "Rayon 1,0 px")),
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.applied_adjustments[0].instance_id, "adj-3");
    assert_eq!(snapshot.layers[0].id, "l-4");
}

#[test]
fn remove_adjustment_purge_controles_et_calque_homonyme() {
    let mut state = seeded();
    apply(&mut state, set_number("adj:adj-1", "exposure", 0.4));
    apply(
        &mut state,
        SessionCommand::ApplyAdjustment(adjustment("Exposition", "Luminosité globale")),
    );
    // M1 réutilise l'instance `adj-1` : le retrait enlève *toutes* les
    // instances qui portent cet identifiant, mais seulement le calque dont le
    // nom correspond au réglage trouvé en dernier (la boucle Dart écrase le
    // nom à chaque correspondance).
    apply(
        &mut state,
        SessionCommand::RemoveAdjustment("adj-1".to_string()),
    );
    let snapshot = state.snapshot();
    assert!(snapshot.applied_adjustments.is_empty());
    assert!(snapshot
        .layers
        .iter()
        .all(|layer| layer.name != "Réglage — Étalonnage"));
    assert!(snapshot
        .layers
        .iter()
        .any(|layer| layer.name == "Réglage — Exposition"));
    assert!(snapshot.controls.is_empty());
    assert!(snapshot.preview.is_neutral());
    // M1 n'écrit pas d'entrée d'historique pour un retrait.
    let count = snapshot.history.len();

    // Deuxième retrait : plus aucune instance, donc plus aucun calque nommé.
    apply(
        &mut state,
        SessionCommand::RemoveAdjustment("adj-1".to_string()),
    );
    let snapshot = state.snapshot();
    assert!(snapshot.applied_adjustments.is_empty());
    assert_eq!(snapshot.layers.len(), 5);
    assert_eq!(snapshot.history.len(), count);

    // Instance inconnue : aucun effet.
    apply(
        &mut state,
        SessionCommand::RemoveAdjustment("adj-404".to_string()),
    );
    assert!(state.snapshot().applied_adjustments.is_empty());
}

#[test]
fn toggle_adjustment_desactive_l_apercu() {
    let mut state = seeded();
    apply(&mut state, set_number("adj:adj-1", "exposure", 0.8));
    let kind = apply(
        &mut state,
        SessionCommand::ToggleAdjustment("adj-1".to_string()),
    );
    assert_eq!(kind, EventKind::Adjustments);
    let snapshot = state.snapshot();
    assert!(!snapshot.applied_adjustments[0].enabled);
    assert!(snapshot.preview.is_neutral());

    apply(
        &mut state,
        SessionCommand::ToggleAdjustment("adj-1".to_string()),
    );
    let snapshot = state.snapshot();
    assert!(snapshot.applied_adjustments[0].enabled);
    assert!((snapshot.preview.exposure - 0.8).abs() < 1e-9);

    // Instance inconnue : aucun effet.
    apply(
        &mut state,
        SessionCommand::ToggleAdjustment("adj-404".to_string()),
    );
    assert!(state.snapshot().applied_adjustments[0].enabled);
}

#[test]
fn toggle_adjustment_bascule_toutes_les_instances_homonymes() {
    // La graine porte `adj-1` ; le premier réglage appliqué réutilise cet
    // identifiant (M1). Une bascule doit toucher les deux instances, comme la
    // boucle de `MockSession`.
    let mut state = seeded();
    apply(
        &mut state,
        SessionCommand::ApplyAdjustment(adjustment("Exposition", "Luminosité globale")),
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.applied_adjustments.len(), 2);
    assert!(snapshot
        .applied_adjustments
        .iter()
        .all(|item| item.instance_id == "adj-1" && item.enabled));

    apply(
        &mut state,
        SessionCommand::ToggleAdjustment("adj-1".to_string()),
    );
    assert!(state
        .snapshot()
        .applied_adjustments
        .iter()
        .all(|item| !item.enabled));

    apply(
        &mut state,
        SessionCommand::ToggleAdjustment("adj-1".to_string()),
    );
    assert!(state
        .snapshot()
        .applied_adjustments
        .iter()
        .all(|item| item.enabled));
}

// --- historique -----------------------------------------------------------

#[test]
fn undo_et_redo_respectent_les_bornes() {
    let mut state = seeded();
    assert!(state.snapshot().can_undo);
    assert!(!state.snapshot().can_redo);

    let kind = apply(&mut state, SessionCommand::Undo);
    assert_eq!(kind, EventKind::History);
    assert_eq!(state.snapshot().history_index, 3);
    assert!(state.snapshot().can_redo);

    apply(&mut state, SessionCommand::Redo);
    assert_eq!(state.snapshot().history_index, 4);

    // On recule jusqu'au premier état : l'annulation s'arrête (index > 0).
    for _ in 0..10 {
        apply(&mut state, SessionCommand::Undo);
    }
    let snapshot = state.snapshot();
    assert_eq!(snapshot.history_index, 0);
    assert!(!snapshot.can_undo);
    assert!(snapshot.can_redo);

    // Et le rétablissement s'arrête au dernier.
    for _ in 0..10 {
        apply(&mut state, SessionCommand::Redo);
    }
    let snapshot = state.snapshot();
    assert_eq!(snapshot.history_index, 4);
    assert!(!snapshot.can_redo);
}

#[test]
fn jump_history_valide_et_typise_les_index_invalides() {
    let mut state = seeded();
    let kind = apply(&mut state, SessionCommand::JumpHistory(2));
    assert_eq!(kind, EventKind::History);
    let snapshot = state.snapshot();
    assert_eq!(snapshot.history_index, 2);
    assert!(snapshot.can_undo);
    assert!(snapshot.can_redo);

    let generation = state.generation();
    for invalid in [-1, 5, 99] {
        let error = state
            .apply(SessionCommand::JumpHistory(invalid))
            .expect_err("index invalide");
        assert_eq!(error.code, "invalid_history_index");
        assert_eq!(state.snapshot().history_index, 2);
    }
    // Un refus ne fait pas avancer la génération.
    assert_eq!(state.generation(), generation);
}

#[test]
fn push_history_tronque_le_futur_et_borne_la_profondeur() {
    let mut state = seeded();
    apply(&mut state, SessionCommand::Undo);
    apply(&mut state, SessionCommand::Undo);
    let kind = apply(
        &mut state,
        SessionCommand::PushHistory {
            label: "Retouche locale".to_string(),
            icon: "brush".to_string(),
        },
    );
    assert_eq!(kind, EventKind::History);
    let snapshot = state.snapshot();
    assert_eq!(
        labels(&snapshot),
        [
            "Ouverture du document",
            "Recadrage 16:9",
            "Balance des blancs",
            "Retouche locale"
        ]
    );
    assert_eq!(snapshot.history_index, 3);
    assert!(snapshot.document.expect("document").dirty);

    // Profondeur réduite : les entrées les plus anciennes tombent.
    apply(&mut state, SessionCommand::SetUndoDepth(1));
    apply(
        &mut state,
        SessionCommand::PushHistory {
            label: "Dernier".to_string(),
            icon: "circle".to_string(),
        },
    );
    let snapshot = state.snapshot();
    assert_eq!(labels(&snapshot), ["Dernier"]);
    assert_eq!(snapshot.history_index, 0);
    assert_eq!(snapshot.undo_depth, 1);
    assert!(!snapshot.can_undo);
    assert!(!snapshot.can_redo);
}

#[test]
fn undo_sans_historique_reste_sans_effet() {
    let mut state = seeded();
    apply(&mut state, SessionCommand::CloseDocument);
    apply(&mut state, SessionCommand::Undo);
    apply(&mut state, SessionCommand::Redo);
    let snapshot = state.snapshot();
    assert_eq!(snapshot.history_index, -1);
    assert!(snapshot.history.is_empty());
}

// --- préférences ----------------------------------------------------------

#[test]
fn set_autosave_change_la_preference() {
    let mut state = seeded();
    let kind = apply(&mut state, SessionCommand::SetAutosave(false));
    assert_eq!(kind, EventKind::Preferences);
    assert!(!state.snapshot().preferences.autosave);
    apply(&mut state, SessionCommand::SetAutosave(true));
    assert!(state.snapshot().preferences.autosave);
}

#[test]
fn set_autosave_seconds_change_la_periode() {
    let mut state = seeded();
    let kind = apply(&mut state, SessionCommand::SetAutosaveSeconds(15));
    assert_eq!(kind, EventKind::Preferences);
    assert_eq!(state.snapshot().preferences.autosave_seconds, 15);
}

#[test]
fn set_undo_depth_change_la_profondeur_sans_tronquer() {
    let mut state = seeded();
    let kind = apply(&mut state, SessionCommand::SetUndoDepth(50));
    assert_eq!(kind, EventKind::Preferences);
    let snapshot = state.snapshot();
    assert_eq!(snapshot.undo_depth, 50);
    assert_eq!(snapshot.history.len(), 5);

    // Une profondeur nulle est ramenée à 1 (au moins un état conservé).
    apply(&mut state, SessionCommand::SetUndoDepth(0));
    assert_eq!(state.snapshot().undo_depth, 1);
}

#[test]
fn set_language_change_la_langue() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::SetLanguage("English".to_string()),
    );
    assert_eq!(kind, EventKind::Preferences);
    assert_eq!(state.snapshot().preferences.language, "English");
}

#[test]
fn set_theme_name_change_le_theme() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::SetThemeName("Clair".to_string()),
    );
    assert_eq!(kind, EventKind::Preferences);
    assert_eq!(state.snapshot().preferences.theme_name, "Clair");
}

#[test]
fn set_interpolation_change_l_interpolation() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::SetInterpolation("Bilinéaire".to_string()),
    );
    assert_eq!(kind, EventKind::Preferences);
    assert_eq!(state.snapshot().preferences.interpolation, "Bilinéaire");
}

#[test]
fn set_brush_cursor_change_le_curseur() {
    let mut state = seeded();
    let kind = apply(&mut state, SessionCommand::SetBrushCursor(false));
    assert_eq!(kind, EventKind::Preferences);
    assert!(!state.snapshot().preferences.brush_cursor);
}

#[test]
fn set_tool_rail_side_change_le_cote() {
    let mut state = seeded();
    let kind = apply(
        &mut state,
        SessionCommand::SetToolRailSide("Droite".to_string()),
    );
    assert_eq!(kind, EventKind::Preferences);
    assert_eq!(state.snapshot().preferences.tool_rail_side, "Droite");
}

#[test]
fn set_compact_panels_change_les_panneaux() {
    let mut state = seeded();
    let kind = apply(&mut state, SessionCommand::SetCompactPanels(true));
    assert_eq!(kind, EventKind::Preferences);
    assert!(state.snapshot().preferences.compact_panels);
}

// --- scénarios combinés ---------------------------------------------------

#[test]
fn scenario_creation_calques_reglages_historique() {
    let mut state = seeded();
    apply(
        &mut state,
        SessionCommand::CreateDocument(NewDocumentSpec::square("Maquette", 2048)),
    );
    apply(&mut state, add_layer_command("Calque"));
    apply(&mut state, SessionCommand::AddGroup("Groupe".to_string()));
    apply(
        &mut state,
        SessionCommand::ApplyAdjustment(adjustment("Contraste", "Courbe douce")),
    );

    // L'identifiant d'instance dépend de la séquence : on le lit dans
    // l'instantané plutôt que de le coder en dur.
    let instance = state.snapshot().applied_adjustments[0].instance_id.clone();
    apply(
        &mut state,
        set_number(&format!("adj:{instance}"), "contrast", 0.3),
    );
    apply(
        &mut state,
        set_choice(&format!("adj:{instance}"), "range", "Tons moyens"),
    );

    let snapshot = state.snapshot();
    assert_eq!(snapshot.layers.len(), 4);
    assert_eq!(snapshot.history.len(), 4);
    assert!((snapshot.preview.contrast - 0.3).abs() < 1e-9);
    assert_eq!(snapshot.controls.len(), 2);

    // Annulation de l'entrée du réglage puis nouvelle branche d'historique.
    apply(&mut state, SessionCommand::Undo);
    assert_eq!(state.snapshot().history_index, 2);
    apply(
        &mut state,
        SessionCommand::PushHistory {
            label: "Pinceau — 3 traits".to_string(),
            icon: "brush".to_string(),
        },
    );
    let snapshot = state.snapshot();
    assert_eq!(
        snapshot.history.last().expect("entrée").label,
        "Pinceau — 3 traits"
    );
    assert_eq!(snapshot.history.len(), 4);
    assert_eq!(snapshot.history_index, 3);
    assert!(!snapshot.can_redo);

    // Export du document courant.
    let result = state
        .export(&ExportSettings::default())
        .expect("export simulé");
    assert_eq!(
        result.message,
        "Export simulé — Maquette.png (2048 px de large, PNG · qualité 90 % · taille d'origine · sRGB)"
    );
    assert_eq!((result.width, result.height), (2048, 2048));
}

#[test]
fn scenario_fermeture_puis_reouverture_conserve_la_sequence() {
    let mut state = seeded();
    apply(&mut state, SessionCommand::CloseDocument);
    apply(
        &mut state,
        SessionCommand::OpenRecent(RecentDocument::new(
            "Portrait studio",
            "4032 × 3024 px",
            "la semaine dernière",
            5,
        )),
    );
    let snapshot = state.snapshot();
    assert_eq!(ids(&snapshot), ["l-1", "l-2"]);
    assert_eq!(snapshot.document.expect("document").seed, 5);
    assert!(state.export(&ExportSettings::default()).is_ok());

    apply(&mut state, SessionCommand::CloseDocument);
    apply(
        &mut state,
        SessionCommand::CreateDocument(NewDocumentSpec::square("Reprise", 512)),
    );
    let snapshot = state.snapshot();
    assert_eq!(ids(&snapshot), ["l-3"]);
    assert_eq!(snapshot.document.expect("document").seed, 4);
}

#[test]
fn export_hors_document_puis_apres_creation() {
    let mut state = seeded();
    apply(&mut state, SessionCommand::CloseDocument);
    let error = state
        .export(&ExportSettings::default())
        .expect_err("aucun document");
    assert_eq!(error.code, "no_document");
    assert_eq!(error.detail.as_deref(), Some("aucun document ouvert"));

    apply(
        &mut state,
        SessionCommand::CreateDocument(NewDocumentSpec::square("Après", 128)),
    );
    let result = state
        .export(&ExportSettings::default())
        .expect("export simulé");
    assert_eq!(result.width, 128);
    assert!(result.message.starts_with("Export simulé — Après.png"));
}

#[test]
fn snapshot_effectif_suit_les_regles_de_selection_m1() {
    let mut state = seeded();
    // Pointeur absent : le premier calque fait foi.
    assert_eq!(
        state
            .snapshot()
            .effective_selected_layer()
            .map(|layer| layer.id.clone()),
        Some("l-title".to_string())
    );
    // Pointeur valide.
    apply(
        &mut state,
        SessionCommand::SelectLayer("l-adjust".to_string()),
    );
    assert_eq!(
        state
            .snapshot()
            .effective_selected_layer()
            .map(|layer| layer.id.clone()),
        Some("l-adjust".to_string())
    );
    // Calque sélectionné supprimé : M1 sélectionne le premier calque.
    apply(
        &mut state,
        SessionCommand::DeleteLayer("l-adjust".to_string()),
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-title"));
    assert_eq!(
        snapshot
            .effective_selected_layer()
            .map(|layer| layer.id.as_str()),
        Some("l-title")
    );

    // Pointeur obsolète : l'affichage retombe encore sur le premier calque.
    apply(&mut state, SessionCommand::SelectLayer("l-404".to_string()));
    let snapshot = state.snapshot();
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-404"));
    assert_eq!(
        snapshot
            .effective_selected_layer()
            .map(|layer| layer.id.as_str()),
        Some("l-title")
    );
}
