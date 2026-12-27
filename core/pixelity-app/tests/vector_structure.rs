//! Consolidation structurelle vectorielle : résolveur unique, noyau
//! géométrique injecté, invariants de session, gestes de nœuds coalescés,
//! dirty-rect des styles et acteur sans publication intermédiaire.

use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use pixelity_app::ports::{GeometryKernel, PortResult};
use pixelity_app::{
    EventKind, NodePart, SessionActor, SessionArchive, SessionCommand, SessionState,
};
use pixelity_core::{
    layer_frame_in, Affine, BooleanOp, ContentMap, ControlStore, Document, Fill, FillRule, Layer,
    LayerKind, LineCap, LineJoin, NewDocumentSpec, PathNode, PathStroke, Rect, Rgba8,
    ShapeGeometry, ShapeKind, Subpath, Vec2, VectorData, VectorPath,
};

fn path_with(points: &[(f32, f32)], closed: bool) -> VectorPath {
    VectorPath {
        subpaths: vec![Subpath {
            nodes: points
                .iter()
                .map(|(x, y)| PathNode::corner(Vec2::new(*x, *y)))
                .collect(),
            closed,
        }],
    }
}

fn rect_path(x: f32, y: f32, w: f32, h: f32) -> VectorPath {
    path_with(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)
}

#[derive(Clone, Debug, Default)]
struct CapturedBoolean {
    base: VectorPath,
    base_rule: FillRule,
    other: VectorPath,
    other_rule: FillRule,
    op: Option<BooleanOp>,
}

#[derive(Clone)]
struct CapturingKernel {
    boolean_result: VectorPath,
    merge_result: VectorPath,
    captured: Arc<Mutex<Vec<CapturedBoolean>>>,
    merge_rules: Arc<Mutex<Vec<FillRule>>>,
}

impl CapturingKernel {
    fn new(boolean_result: VectorPath, merge_result: VectorPath) -> Self {
        Self {
            boolean_result,
            merge_result,
            captured: Arc::new(Mutex::new(Vec::new())),
            merge_rules: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl GeometryKernel for CapturingKernel {
    fn boolean_paths(
        &self,
        base: &VectorPath,
        base_rule: FillRule,
        other: &VectorPath,
        other_rule: FillRule,
        op: BooleanOp,
    ) -> PortResult<VectorPath> {
        self.captured.lock().unwrap().push(CapturedBoolean {
            base: base.clone(),
            base_rule,
            other: other.clone(),
            other_rule,
            op: Some(op),
        });
        Ok(self.boolean_result.clone())
    }

    fn merge_subpaths(
        &self,
        _path: &VectorPath,
        fill_rule: FillRule,
        _op: BooleanOp,
    ) -> PortResult<VectorPath> {
        self.merge_rules.lock().unwrap().push(fill_rule);
        Ok(self.merge_result.clone())
    }

    fn text_to_path(
        &self,
        _text: &pixelity_core::TextData,
        _path_target: Option<&VectorPath>,
    ) -> PortResult<VectorPath> {
        Ok(VectorPath::new())
    }
}

fn archive_with_grouped_vectors() -> SessionArchive {
    let group_transform = Affine::translation(10.0, 20.0) * Affine::scale(2.0);
    let base_local = Affine::translation(5.0, 6.0);
    let other_local = Affine::rotation(0.5);
    let base_shape = ShapeGeometry::new(ShapeKind::Rectangle, Rect::new(0, 0, 10, 10));
    let other_shape = ShapeGeometry::new(ShapeKind::Rectangle, Rect::new(5, 5, 10, 10));
    let base_vector = VectorData {
        shape: Some(base_shape),
        path: VectorPath::new(),
        fill: Some(Fill::Solid(Rgba8::rgb(255, 0, 0))),
        stroke: Some(PathStroke {
            color: Rgba8::WHITE,
            width: 2.0,
            cap: LineCap::Round,
            join: LineJoin::Round,
            dash: vec![3.0, 1.0],
            gradient: None,

            opacity: 1.0,
        }),
        fill_rule: FillRule::EvenOdd,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let other_vector = VectorData {
        shape: Some(other_shape),
        path: VectorPath::new(),
        fill: Some(Fill::Solid(Rgba8::rgb(0, 0, 255))),
        stroke: None,
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    SessionArchive {
        schema_version: 1,
        document: Some(Document {
            name: "Booléen".to_string(),
            width: 200,
            height: 200,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            icc_profile: None,
            dirty: false,
            seed: 1,
        }),
        layers: vec![
            Layer::new("l-g", "Groupe", LayerKind::Group).with_transform(group_transform),
            Layer::new("l-base", "Base", LayerKind::Vector)
                .with_depth(1)
                .with_transform(base_local)
                .with_vector(base_vector),
            Layer::new("l-other", "Autre", LayerKind::Vector)
                .with_depth(1)
                .with_transform(other_local)
                .with_vector(other_vector),
        ],
        selected_layer: Some("l-other".to_string()),
        content: ContentMap::new(),
        applied_adjustments: Vec::new(),
        controls: ControlStore::new(),
        source_width: 200,
        source_height: 200,
        crop: None,
        selection: None,
        preview_bypass: false,
    }
}

#[test]
fn booleen_resout_les_reperes_document_locaux_et_conserve_la_base() {
    let result_doc = rect_path(9.0, 12.0, 7.0, 5.0);
    let kernel = CapturingKernel::new(result_doc.clone(), VectorPath::new());
    let captured = Arc::clone(&kernel.captured);
    let mut state = SessionState::seeded().with_geometry_kernel(Arc::new(kernel));
    state
        .apply(SessionCommand::OpenArchive(archive_with_grouped_vectors()))
        .expect("archive ouverte");
    // Invariant d'ingestion : les formes sans tracé sont matérialisées.
    let snapshot = state.snapshot();
    let base = snapshot.layers.iter().find(|l| l.id == "l-base").unwrap();
    let other = snapshot.layers.iter().find(|l| l.id == "l-other").unwrap();
    let base_shape = base.vector.as_ref().unwrap().shape.unwrap();
    let other_shape = other.vector.as_ref().unwrap().shape.unwrap();
    assert_eq!(base.vector.as_ref().unwrap().path, base_shape.to_path());
    assert_eq!(other.vector.as_ref().unwrap().path, other_shape.to_path());
    let frame_base = layer_frame_in(&snapshot.layers, "l-base").unwrap();
    let frame_other = layer_frame_in(&snapshot.layers, "l-other").unwrap();
    let expected_base_doc = frame_base.path_to_document(&base_shape.to_path());
    let expected_other_doc = frame_other.path_to_document(&other_shape.to_path());

    state
        .apply(SessionCommand::BooleanVectorLayers {
            base_id: "l-base".to_string(),
            other_id: "l-other".to_string(),
            operation: "subtract".to_string(),
        })
        .expect("soustraction");

    let captured = captured.lock().unwrap();
    assert_eq!(captured.len(), 1);
    let call = &captured[0];
    assert_eq!(call.base, expected_base_doc);
    assert_eq!(call.base_rule, FillRule::EvenOdd);
    assert_eq!(call.other, expected_other_doc);
    assert_eq!(call.other_rule, FillRule::NonZero);
    assert_eq!(call.op, Some(BooleanOp::Subtract));
    drop(captured);

    let updated = state.snapshot();
    assert!(updated.layers.iter().all(|l| l.id != "l-other"));
    let base = updated.layers.iter().find(|l| l.id == "l-base").unwrap();
    assert_eq!(base.name, "Base");
    assert_eq!(base.transform, Affine::translation(5.0, 6.0));
    assert_eq!(base.subtitle.as_deref(), Some("Tracé · 1 sous-tracé(s)"));
    assert!(!base.has_mask);
    let vector = base.vector.as_ref().unwrap();
    assert_eq!(vector.shape, None);
    assert_eq!(vector.fill, Some(Fill::Solid(Rgba8::rgb(255, 0, 0))));
    assert!(vector.stroke.is_some());
    assert_eq!(vector.fill_rule, FillRule::NonZero);
    let inverse = frame_base.from_document().unwrap();
    assert_eq!(vector.path, result_doc.transformed(inverse));
    assert_eq!(updated.selected_layer.as_deref(), Some("l-base"));
    assert_eq!(updated.history.last().unwrap().label, "Soustraction — Base");

    state.apply(SessionCommand::Undo).expect("undo");
    let undone = state.snapshot();
    assert!(undone.layers.iter().any(|l| l.id == "l-other"));
    let restored = undone.layers.iter().find(|l| l.id == "l-base").unwrap();
    assert_eq!(restored.vector.as_ref().unwrap().shape, Some(base_shape));
    let restored_path = restored.vector.as_ref().unwrap().path.clone();
    assert_eq!(restored_path, base_shape.to_path());
    state.apply(SessionCommand::Redo).expect("redo");
    let redone = state.snapshot();
    let redone_vector = redone
        .layers
        .iter()
        .find(|l| l.id == "l-base")
        .unwrap()
        .vector
        .as_ref()
        .unwrap();
    assert_eq!(redone_vector.path, result_doc.transformed(inverse));
}

#[test]
fn fusion_transmet_la_regle_de_remplissage_du_calque_au_noyau() {
    let merged = rect_path(0.0, 0.0, 12.0, 12.0);
    let kernel = CapturingKernel::new(VectorPath::new(), merged.clone());
    let rules = Arc::clone(&kernel.merge_rules);
    let mut state = SessionState::seeded().with_geometry_kernel(Arc::new(kernel));
    state
        .apply(SessionCommand::AddVectorLayer {
            data: VectorData {
                shape: Some(ShapeGeometry::new(
                    ShapeKind::Rectangle,
                    Rect::new(0, 0, 12, 12),
                )),
                path: VectorPath::new(),
                fill: None,
                stroke: None,
                fill_rule: FillRule::EvenOdd,

                fills: Vec::new(),
                strokes: Vec::new(),
            },
            name: Some("Formes".to_string()),
        })
        .expect("ajout");
    let id = state.snapshot().layers[0].id.clone();
    state
        .apply(SessionCommand::MergeVectorPaths { id: id.clone() })
        .expect("fusion");
    assert_eq!(*rules.lock().unwrap(), vec![FillRule::EvenOdd]);
    let layer = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap();
    let vector = layer.vector.unwrap();
    assert_eq!(vector.path, merged);
    assert_eq!(vector.shape, None);
    assert_eq!(vector.fill_rule, FillRule::NonZero);
}

fn document_state() -> SessionState {
    let mut state = SessionState::seeded();
    state
        .apply(SessionCommand::CreateDocument(NewDocumentSpec {
            name: "Nœuds".to_string(),
            width: 100,
            height: 100,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            background: "Transparent".to_string(),
        }))
        .expect("document");
    state
}

fn add_three_node_vector(state: &mut SessionState) -> String {
    state
        .apply(SessionCommand::AddVectorLayer {
            data: VectorData {
                shape: None,
                path: path_with(&[(10.0, 10.0), (30.0, 10.0), (30.0, 30.0)], false),
                fill: Some(Fill::Solid(Rgba8::WHITE)),
                stroke: None,
                fill_rule: FillRule::NonZero,

                fills: Vec::new(),
                strokes: Vec::new(),
            },
            name: Some("Tracé".to_string()),
        })
        .expect("ajout");
    state.snapshot().selected_layer.unwrap()
}

#[test]
fn edition_de_noeuds_un_geste_une_entree_historique_et_annulation() {
    let mut state = document_state();
    let id = add_three_node_vector(&mut state);
    let initial = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .unwrap();
    let history_len = state.snapshot().history.len();

    state
        .apply(SessionCommand::BeginNodeEdit {
            layer_id: id.clone(),
        })
        .expect("début");
    for x in [12.0, 14.0, 16.0] {
        state
            .apply(SessionCommand::UpdateNodeDrag {
                layer_id: id.clone(),
                subpath: 0,
                node: 0,
                part: NodePart::Anchor,
                x,
                y: 13.0,
            })
            .expect("glissement");
        assert_eq!(
            state.snapshot().history.len(),
            history_len + 1,
            "une seule entrée de geste, jamais une par pointeur"
        );
        let current = state
            .snapshot()
            .layers
            .into_iter()
            .find(|l| l.id == id)
            .unwrap()
            .vector
            .unwrap();
        assert_eq!(current.path.subpaths[0].nodes[0].point, Vec2::new(x, 13.0));
    }
    state.apply(SessionCommand::EndNodeEdit).expect("fin");
    let finished = state.snapshot();
    assert_eq!(finished.history.len(), history_len + 1);
    assert_eq!(
        finished.history.last().unwrap().label,
        "Modifier le tracé — Tracé"
    );
    let moved = finished
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .unwrap();
    assert_eq!(moved.path.subpaths[0].nodes[0].point, Vec2::new(16.0, 13.0));

    state.apply(SessionCommand::Undo).expect("undo");
    let undone = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .unwrap();
    assert_eq!(undone, initial);
    state.apply(SessionCommand::Redo).expect("redo");
    let redone = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .unwrap();
    assert_eq!(redone, moved);

    // Annulation d'un second geste : retour exact à l'état avant le geste et
    // aucune entrée d'historique supplémentaire.
    let history_before_cancel = state.snapshot().history.len();
    state
        .apply(SessionCommand::BeginNodeEdit {
            layer_id: id.clone(),
        })
        .expect("début");
    state
        .apply(SessionCommand::UpdateNodeDrag {
            layer_id: id.clone(),
            subpath: 0,
            node: 1,
            part: NodePart::Anchor,
            x: 45.0,
            y: 25.0,
        })
        .expect("glissement");
    state
        .apply(SessionCommand::CancelNodeEdit)
        .expect("annulation");
    let cancelled = state.snapshot();
    assert_eq!(cancelled.history.len(), history_before_cancel);
    let restored = cancelled
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .unwrap();
    assert_eq!(restored, moved);
}

#[test]
fn noeuds_et_commandes_vectorielles_rejettent_les_donnees_invalides() {
    let mut state = document_state();
    let id = add_three_node_vector(&mut state);
    let mut bad = VectorData {
        shape: None,
        path: path_with(&[(0.0, 0.0), (10.0, 0.0)], false),
        fill: None,
        stroke: None,
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    bad.path.subpaths[0].nodes[0].point.x = f32::NAN;
    let error = state
        .apply(SessionCommand::AddVectorLayer {
            data: bad.clone(),
            name: None,
        })
        .expect_err("données non finies refusées");
    assert_eq!(error.code, "invalid_vector_data");
    let error = state
        .apply(SessionCommand::UpdateVectorLayer {
            id: id.clone(),
            data: bad,
        })
        .expect_err("mise à jour non finie refusée");
    assert_eq!(error.code, "invalid_vector_data");
    let error = state
        .apply(SessionCommand::UpdateNodeDrag {
            layer_id: id.clone(),
            subpath: 0,
            node: 0,
            part: NodePart::Anchor,
            x: f32::NAN,
            y: 0.0,
        })
        .expect_err("glissement non fini refusé");
    assert_eq!(error.code, "invalid_node_position");
    let error = state
        .apply(SessionCommand::SetVectorFill {
            layer_id: id,
            fill: Some(Fill::RadialGradient {
                center: Vec2::new(0.0, 0.0),
                radius: 0.0,
                stops: Vec::new(),
            }),
        })
        .expect_err("remplissage invalide refusé");
    assert_eq!(error.code, "invalid_vector_data");
}

#[test]
fn edition_de_noeuds_met_a_jour_anneaux_insertion_suppression_et_lissage() {
    let mut state = document_state();
    let id = add_three_node_vector(&mut state);
    state
        .apply(SessionCommand::InsertNode {
            layer_id: id.clone(),
            subpath: 0,
            node: 0,
        })
        .expect("insertion");
    let nodes = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .unwrap()
        .path
        .subpaths[0]
        .nodes
        .clone();
    assert_eq!(nodes.len(), 4);
    assert_eq!(nodes[1].point, Vec2::new(20.0, 10.0));
    state
        .apply(SessionCommand::SetNodeSmooth {
            layer_id: id.clone(),
            subpath: 0,
            node: 0,
        })
        .expect("lissage");
    let node = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .unwrap()
        .path
        .subpaths[0]
        .nodes[0]
        .clone();
    assert!(node.smooth);
    assert!(node.in_handle.is_some());
    assert!(node.out_handle.is_some());
    state
        .apply(SessionCommand::DeleteNode {
            layer_id: id.clone(),
            subpath: 0,
            node: 1,
        })
        .expect("suppression");
    let nodes = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .unwrap()
        .path
        .subpaths[0]
        .nodes
        .clone();
    assert_eq!(nodes.len(), 3);
}

#[test]
fn arrondir_un_coin_droit_remplace_un_noeud_par_deux_noeuds_tangents() {
    let mut state = document_state();
    let id = add_three_node_vector(&mut state);
    state
        .apply(SessionCommand::RoundNodeCorner {
            layer_id: id.clone(),
            subpath: 0,
            node: 1,
            radius: 5.0,
        })
        .expect("coin arrondi");
    let layer = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap();
    let nodes = layer.vector.unwrap().path.subpaths[0].nodes.clone();
    assert_eq!(nodes.len(), 4);
    assert_eq!(nodes[1].point, Vec2::new(25.0, 10.0));
    assert_eq!(nodes[2].point, Vec2::new(30.0, 15.0));
    assert!(nodes[1].in_handle.is_none());
    assert!(nodes[1].out_handle.is_some());
    assert!(nodes[2].in_handle.is_some());
    assert!(nodes[2].out_handle.is_none());
    assert_eq!(
        state.snapshot().history.last().unwrap().label,
        "Arrondir le coin — Tracé"
    );

    // Ajustement du même congé depuis l'un des nœuds tangents.
    state
        .apply(SessionCommand::RoundNodeCorner {
            layer_id: id.clone(),
            subpath: 0,
            node: 1,
            radius: 8.0,
        })
        .expect("rayon ajusté");
    let adjusted = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .unwrap()
        .path
        .subpaths[0]
        .nodes
        .clone();
    assert_eq!(adjusted.len(), 4);
    assert_eq!(adjusted[1].point, Vec2::new(22.0, 10.0));
    assert_eq!(adjusted[2].point, Vec2::new(30.0, 18.0));
    // Rayon nul : retour au coin angulaire, même nombre de nœuds qu'avant.
    state
        .apply(SessionCommand::RoundNodeCorner {
            layer_id: id.clone(),
            subpath: 0,
            node: 2,
            radius: 0.0,
        })
        .expect("retour au coin");
    let restored = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .unwrap()
        .path
        .subpaths[0]
        .nodes
        .clone();
    assert_eq!(restored.len(), 3);
    assert_eq!(restored[1].point, Vec2::new(30.0, 10.0));

    let error = state
        .apply(SessionCommand::RoundNodeCorner {
            layer_id: id,
            subpath: 0,
            node: 0,
            radius: 5.0,
        })
        .expect_err("extrémité ouverte refusée");
    assert_eq!(error.code, "invalid_corner");
}

#[test]
fn position_precise_d_un_noeud_met_a_jour_historique_et_refuse_les_donnees_invalides() {
    let mut state = document_state();
    let id = add_three_node_vector(&mut state);
    state
        .apply(SessionCommand::SetNodePosition {
            layer_id: id.clone(),
            subpath: 0,
            node: 1,
            x: 42.5,
            y: 17.25,
        })
        .expect("position précise");
    let snapshot = state.snapshot();
    let layer = snapshot.layers.into_iter().find(|l| l.id == id).unwrap();
    let nodes = layer.vector.unwrap().path.subpaths[0].nodes.clone();
    assert_eq!(nodes[1].point, Vec2::new(42.5, 17.25));
    let entry = snapshot.history.last().unwrap();
    assert_eq!(entry.label, "Déplacer le nœud — Tracé");
    assert_eq!(entry.icon, "open_with");

    // Position inchangée : aucune nouvelle entrée d'historique.
    let history_len = state.snapshot().history.len();
    state
        .apply(SessionCommand::SetNodePosition {
            layer_id: id.clone(),
            subpath: 0,
            node: 1,
            x: 42.5,
            y: 17.25,
        })
        .expect("no-op");
    assert_eq!(state.snapshot().history.len(), history_len);

    let error = state
        .apply(SessionCommand::SetNodePosition {
            layer_id: id.clone(),
            subpath: 0,
            node: 1,
            x: f32::NAN,
            y: 0.0,
        })
        .expect_err("position non finie refusée");
    assert_eq!(error.code, "invalid_node_position");
    let error = state
        .apply(SessionCommand::SetNodePosition {
            layer_id: id,
            subpath: 0,
            node: 99,
            x: 1.0,
            y: 1.0,
        })
        .expect_err("nœud introuvable refusé");
    assert_eq!(error.code, "invalid_node_index");
}

#[test]
fn ajout_de_forme_convertit_repere_et_degrade_document_en_local() {
    let mut state = SessionState::seeded().with_geometry_kernel(Arc::new(CapturingKernel::new(
        VectorPath::new(),
        VectorPath::new(),
    )));
    state
        .apply(SessionCommand::OpenArchive(archive_with_grouped_vectors()))
        .expect("archive ouverte");
    state
        .apply(SessionCommand::SelectLayer("l-base".to_string()))
        .expect("sélection");
    let frame = layer_frame_in(&state.snapshot().layers, "l-base").unwrap();
    let inverse = frame.from_document().unwrap();
    let added = ShapeGeometry::new(ShapeKind::Ellipse, Rect::new(100, 120, 20, 10));
    let gradient = Fill::LinearGradient {
        start: Vec2::new(100.0, 125.0),
        end: Vec2::new(120.0, 125.0),
        stops: vec![
            pixelity_core::GradientStop {
                offset: 0.0,
                color: Rgba8::BLACK,
            },
            pixelity_core::GradientStop {
                offset: 1.0,
                color: Rgba8::WHITE,
            },
        ],
    };
    state
        .apply(SessionCommand::AppendShapeToVectorLayer {
            layer_id: "l-base".to_string(),
            shape: added,
            fill: Some(gradient.clone()),
            stroke: None,
        })
        .expect("ajout de forme");
    let layer = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == "l-base")
        .unwrap();
    let vector = layer.vector.unwrap();
    assert_eq!(vector.shape, None);
    assert_eq!(vector.path.subpaths.len(), 2);
    let added_local = added.to_path().transformed(inverse);
    assert_eq!(vector.path.subpaths[1], added_local.subpaths[0]);
    let Fill::LinearGradient { start, end, .. } = vector.fill.unwrap() else {
        panic!("dégradé attendu");
    };
    let (sx, sy) = inverse.apply(100.0, 125.0);
    let (ex, ey) = inverse.apply(120.0, 125.0);
    assert!((start.x - sx).abs() < 1e-4 && (start.y - sy).abs() < 1e-4);
    assert!((end.x - ex).abs() < 1e-4 && (end.y - ey).abs() < 1e-4);
}

#[test]
fn ajout_de_forme_sur_un_calque_vectoriel_vide_l_initialise() {
    let mut state = document_state();
    state
        .apply(SessionCommand::AddLayer {
            kind: LayerKind::Vector,
            name: "Vecteur".to_string(),
        })
        .expect("calque vide");
    let id = state.snapshot().selected_layer.unwrap();
    let old_name = state
        .snapshot()
        .layers
        .iter()
        .find(|l| l.id == id)
        .unwrap()
        .name
        .clone();
    assert!(state
        .snapshot()
        .layers
        .iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .is_none());

    state
        .apply(SessionCommand::AppendShapeToVectorLayer {
            layer_id: id.clone(),
            shape: ShapeGeometry::new(ShapeKind::Rectangle, Rect::new(10, 20, 30, 40)),
            fill: Some(Fill::Solid(Rgba8::rgb(20, 40, 60))),
            stroke: None,
        })
        .expect("forme ajoutée au calque vide");

    let layer = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap();
    assert_eq!(layer.name, old_name);
    assert_eq!(layer.kind, LayerKind::Vector);
    let vector = layer.vector.expect("données vectorielles initialisées");
    assert_eq!(vector.shape, None);
    assert_eq!(vector.path.subpaths.len(), 1);
    assert_eq!(vector.path.subpaths[0].nodes.len(), 4);
    assert_eq!(vector.fill, Some(Fill::Solid(Rgba8::rgb(20, 40, 60))));
    assert_eq!(vector.fill_rule, FillRule::NonZero);
    assert_eq!(layer.subtitle.as_deref(), Some("Tracé · 1 sous-tracé(s)"));
    assert_eq!(
        state.snapshot().history.last().unwrap().label,
        format!("Modifier le tracé — {old_name}")
    );
}

#[test]
fn dirty_rect_d_un_contour_couvre_le_debordement_du_stroke() {
    let mut state = document_state();
    state
        .apply(SessionCommand::AddVectorLayer {
            data: VectorData {
                shape: None,
                path: rect_path(50.0, 50.0, 10.0, 10.0),
                fill: None,
                stroke: Some(PathStroke {
                    color: Rgba8::WHITE,
                    width: 20.0,
                    cap: LineCap::Round,
                    join: LineJoin::Round,
                    dash: Vec::new(),
                    gradient: None,

                    opacity: 1.0,
                }),
                fill_rule: FillRule::NonZero,

                fills: Vec::new(),
                strokes: Vec::new(),
            },
            name: Some("Trait".to_string()),
        })
        .expect("ajout");
    let id = state.snapshot().layers[0].id.clone();
    let _ = state.take_dirty();
    state
        .apply(SessionCommand::SetVectorStroke {
            layer_id: id,
            stroke: Some(PathStroke {
                color: Rgba8::WHITE,
                width: 40.0,
                cap: LineCap::Round,
                join: LineJoin::Round,
                dash: Vec::new(),
                gradient: None,

                opacity: 1.0,
            }),
        })
        .expect("contour");
    let dirty = state.take_dirty();
    assert_eq!(dirty.len(), 1);
    let rect = dirty[0];
    assert!(
        rect.x <= 40,
        "la dirty-rect doit inclure le débordement du contour : {rect:?}"
    );
    assert!(
        rect.right() >= 70,
        "la dirty-rect doit inclure le débordement du contour : {rect:?}"
    );
    assert_eq!(
        state.snapshot().layers[0]
            .vector
            .as_ref()
            .unwrap()
            .fill_rule,
        FillRule::NonZero
    );
}

#[test]
fn acteur_ne_publie_ni_snapshot_ni_evenement_pendant_le_glissement_de_noeud() {
    let mut state = document_state();
    let id = add_three_node_vector(&mut state);
    let (tx, rx) = mpsc::channel();
    let actor = SessionActor::spawn_with_state(state, move |event| {
        let _ = tx.send(event);
    })
    .expect("acteur");
    let base_snapshot = actor.snapshot();
    let history_before = base_snapshot.history.len();

    actor
        .dispatch(SessionCommand::BeginNodeEdit {
            layer_id: id.clone(),
        })
        .expect("début");
    for x in [12.0, 14.0, 16.0] {
        actor
            .dispatch(SessionCommand::UpdateNodeDrag {
                layer_id: id.clone(),
                subpath: 0,
                node: 0,
                part: NodePart::Anchor,
                x,
                y: 14.0,
            })
            .expect("glissement");
    }
    assert!(
        rx.recv_timeout(Duration::from_millis(60)).is_err(),
        "aucun événement intermédiaire pendant le geste"
    );
    let during = actor.snapshot();
    assert_eq!(
        during.layers, base_snapshot.layers,
        "le cache d'instantané reste l'état publié tant que le geste n'est pas clos"
    );

    actor
        .dispatch(SessionCommand::EndNodeEdit)
        .expect("fin du geste");
    let event = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("un seul événement publié à la fin du geste");
    assert!(
        rx.recv_timeout(Duration::from_millis(40)).is_err(),
        "aucun événement supplémentaire après la fin du geste"
    );
    assert_eq!(event.kind, EventKind::Content);
    assert_eq!(event.snapshot.history.len(), history_before + 1);
    let final_node = event
        .snapshot
        .layers
        .iter()
        .find(|l| l.id == id)
        .unwrap()
        .vector
        .as_ref()
        .unwrap()
        .path
        .subpaths[0]
        .nodes[0]
        .point;
    assert_eq!(final_node, Vec2::new(16.0, 14.0));
    assert_eq!(
        event.snapshot.history.last().unwrap().label,
        "Modifier le tracé — Tracé"
    );
}
