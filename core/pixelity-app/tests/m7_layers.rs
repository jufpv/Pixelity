//! Commandes M7 : calques vectoriels, calques texte, styles de calque,
//! historique, arbre de rendu et archive de session.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use pixelity_app::ports::{GeometryKernel, PortResult};
use pixelity_app::{EventKind, SessionCommand, SessionState};
use pixelity_core::{
    Affine, BooleanOp, DropShadow, Fill, FillRule, LayerKind, LayerStyle, LineCap, LineJoin,
    NewDocumentSpec, PathNode, PathStroke, Rect, Rgba8, ShapeGeometry, ShapeKind, StrokePosition,
    StyleStroke, Subpath, TextAlign, TextData, TileGrid, Vec2, VectorData, VectorPath,
};

/// Noyau de test : renvoie des résultats prédéfinis pour vérifier le contrat de
/// session sans embarquer le vrai moteur géométrique (interdit dans
/// `pixelity-app` par la règle d'architecture).
struct StubGeometryKernel {
    boolean_result: Mutex<VectorPath>,
    merge_result: Mutex<VectorPath>,
    text_result: Mutex<VectorPath>,
}

impl StubGeometryKernel {
    fn new(boolean_result: VectorPath, merge_result: VectorPath, text_result: VectorPath) -> Self {
        Self {
            boolean_result: Mutex::new(boolean_result),
            merge_result: Mutex::new(merge_result),
            text_result: Mutex::new(text_result),
        }
    }
}

impl GeometryKernel for StubGeometryKernel {
    fn boolean_paths(
        &self,
        _base: &VectorPath,
        _base_rule: FillRule,
        _other: &VectorPath,
        _other_rule: FillRule,
        _op: BooleanOp,
    ) -> PortResult<VectorPath> {
        Ok(self.boolean_result.lock().unwrap().clone())
    }

    fn merge_subpaths(
        &self,
        _path: &VectorPath,
        _fill_rule: FillRule,
        _op: BooleanOp,
    ) -> PortResult<VectorPath> {
        Ok(self.merge_result.lock().unwrap().clone())
    }

    fn text_to_path(
        &self,
        _text: &TextData,
        _path_target: Option<&VectorPath>,
    ) -> PortResult<VectorPath> {
        Ok(self.text_result.lock().unwrap().clone())
    }
}

fn state_with_kernel(
    boolean_result: VectorPath,
    merge_result: VectorPath,
    text_result: VectorPath,
) -> SessionState {
    SessionState::seeded().with_geometry_kernel(Arc::new(StubGeometryKernel::new(
        boolean_result,
        merge_result,
        text_result,
    )))
}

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

fn rect_geometry(x: i32, y: i32, width: i32, height: i32) -> ShapeGeometry {
    ShapeGeometry::new(ShapeKind::Rectangle, Rect::new(x, y, width, height))
}

fn vector_data_with_shape() -> VectorData {
    VectorData {
        shape: Some(rect_geometry(4, 8, 64, 32)),
        path: VectorPath::new(),
        fill: Some(Fill::Solid(Rgba8::rgb(255, 0, 0))),
        stroke: None,
        fill_rule: FillRule::NonZero,
        fills: Vec::new(),
        strokes: Vec::new(),
    }
}

fn style_sample() -> LayerStyle {
    LayerStyle {
        stroke: Some(StyleStroke {
            color: Rgba8::rgb(10, 20, 30),
            width: 3.5,
            position: StrokePosition::Outside,
        }),
        shadows: vec![DropShadow {
            color: Rgba8::new(0, 0, 0, 128),
            offset_x: 2.0,
            offset_y: 4.0,
            blur: 8.0,
            spread: 1.0,
        }],
        fill: Some(Fill::LinearGradient {
            start: Vec2::new(0.0, 0.0),
            end: Vec2::new(64.0, 0.0),
            stops: vec![
                pixelity_core::GradientStop {
                    offset: 0.0,
                    color: Rgba8::WHITE,
                },
                pixelity_core::GradientStop {
                    offset: 1.0,
                    color: Rgba8::BLACK,
                },
            ],
        }),

        ..LayerStyle::default()
    }
}

fn text_sample(content: &str) -> TextData {
    TextData {
        content: content.to_string(),
        font_family: "Archivo".to_string(),
        font_size: 52.0,
        font_weight: 700,
        color: Rgba8::rgb(0x12, 0x34, 0x56),
        align: TextAlign::Center,
        tracking: 0.05,
        line_height: 1.4,
        ligatures: false,
        position: Vec2::new(12.0, 24.0),
        box_width: 320.0,
        box_height: 180.0,
        path_layer_id: Some("l-vector".to_string()),
        path_offset: 0.25,
        path_flip: true,
        path_spacing: 0.1,
        ..TextData::default()
    }
}

fn apply(state: &mut SessionState, command: SessionCommand) -> EventKind {
    state.apply(command).expect("commande M7 acceptée")
}

fn layer_id(state: &SessionState, id: &str) -> String {
    assert!(state.snapshot().layers.iter().any(|layer| layer.id == id));
    id.to_string()
}

#[test]
fn style_forme_modifie_tous_les_traces_du_calque_vecteur_actif() {
    let mut state = SessionState::seeded();
    let path = VectorPath {
        subpaths: vec![
            Subpath {
                nodes: vec![
                    PathNode::corner(Vec2::new(10.0, 10.0)),
                    PathNode::corner(Vec2::new(40.0, 10.0)),
                    PathNode::corner(Vec2::new(40.0, 40.0)),
                ],
                closed: true,
            },
            Subpath {
                nodes: vec![
                    PathNode::corner(Vec2::new(60.0, 20.0)),
                    PathNode::corner(Vec2::new(90.0, 20.0)),
                    PathNode::corner(Vec2::new(90.0, 60.0)),
                ],
                closed: true,
            },
        ],
    };
    apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: VectorData {
                shape: None,
                path: path.clone(),
                fill: Some(Fill::Solid(Rgba8::rgb(255, 0, 0))),
                stroke: None,
                fill_rule: FillRule::NonZero,

                fills: Vec::new(),
                strokes: Vec::new(),
            },
            name: Some("Vecteur".to_string()),
        },
    );
    let vector_id = state.snapshot().selected_layer.expect("calque vecteur");
    let set = |state: &mut SessionState, control: &str, value: f64| {
        apply(
            state,
            SessionCommand::SetNumber {
                owner_id: "tool:shape".to_string(),
                control_id: control.to_string(),
                value,
            },
        );
    };

    set(&mut state, "fill", 0xFF00FF00u32 as f64);
    let layer = |state: &SessionState, id: &str| {
        state
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == id)
            .expect("calque")
    };
    let vector = layer(&state, &vector_id).vector.expect("vecteur");
    assert_eq!(vector.fill, Some(Fill::Solid(Rgba8::rgb(0, 255, 0))));
    assert_eq!(vector.path, path);
    assert!(vector.stroke.is_none());

    // Une couleur de contour sans épaisseur ne crée pas de trait visible.
    set(&mut state, "stroke", 0xFF0000FFu32 as f64);
    assert!(layer(&state, &vector_id).vector.unwrap().stroke.is_none());

    // L'épaisseur crée le contour avec la couleur choisie.
    set(&mut state, "strokeWidth", 4.0);
    let vector = layer(&state, &vector_id).vector.unwrap();
    let stroke = vector.stroke.expect("contour");
    assert_eq!(stroke.color, Rgba8::rgb(0, 0, 255));
    assert_eq!(stroke.width, 4.0);
    assert_eq!(stroke.cap, LineCap::Round);
    assert_eq!(stroke.join, LineJoin::Round);

    // Changer la couleur du contour met à jour le trait existant.
    set(&mut state, "stroke", 0xFF112233u32 as f64);
    let vector = layer(&state, &vector_id).vector.unwrap();
    assert_eq!(vector.stroke.unwrap().color, Rgba8::rgb(0x11, 0x22, 0x33));
    assert_eq!(vector.path, path);

    // Épaisseur nulle retire le contour.
    set(&mut state, "strokeWidth", 0.0);
    assert!(layer(&state, &vector_id).vector.unwrap().stroke.is_none());

    // Sur un calque raster, les réglages restent des valeurs d'outil.
    apply(&mut state, SessionCommand::SelectLayer("l-bg".to_string()));
    set(&mut state, "fill", 0xFFABCDEFu32 as f64);
    let vector = layer(&state, &vector_id).vector.unwrap();
    assert_eq!(vector.fill, Some(Fill::Solid(Rgba8::rgb(0, 255, 0))));
}

#[test]
fn style_plume_modifie_le_trace_vecteur_actif() {
    let mut state = SessionState::seeded();
    let path = VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode::corner(Vec2::new(10.0, 10.0)),
                PathNode::corner(Vec2::new(40.0, 10.0)),
                PathNode::corner(Vec2::new(40.0, 40.0)),
            ],
            closed: false,
        }],
    };
    apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: VectorData {
                shape: None,
                path: path.clone(),
                fill: None,
                stroke: None,
                fill_rule: FillRule::NonZero,

                fills: Vec::new(),
                strokes: Vec::new(),
            },
            name: Some("Tracé".to_string()),
        },
    );
    let vector_id = state.snapshot().selected_layer.expect("calque vecteur");
    let set = |state: &mut SessionState, control: &str, value: f64| {
        apply(
            state,
            SessionCommand::SetNumber {
                owner_id: "tool:pen".to_string(),
                control_id: control.to_string(),
                value,
            },
        );
    };
    let vector = |state: &SessionState| {
        state
            .snapshot()
            .layers
            .into_iter()
            .find(|layer| layer.id == vector_id)
            .expect("calque")
            .vector
            .expect("vecteur")
    };

    set(&mut state, "fill", 0xFF00FF00u32 as f64);
    assert_eq!(
        vector(&state).fill,
        Some(Fill::Solid(Rgba8::rgb(0, 255, 0)))
    );

    set(&mut state, "stroke", 0xFF0000FFu32 as f64);
    set(&mut state, "strokeWidth", 4.0);
    let stroke = vector(&state).stroke.expect("contour");
    assert_eq!(stroke.color, Rgba8::rgb(0, 0, 255));
    assert_eq!(stroke.width, 4.0);
    assert_eq!(vector(&state).path, path);
}

#[test]
fn ajout_raster_importe_applique_transformation_et_historique() {
    let mut state = SessionState::seeded();
    let grid = TileGrid::from_fn(4, 2, |_, _| Rgba8::rgb(255, 0, 0));
    let transform = Affine::translation(10.0, 20.0) * Affine::scale(2.0);
    let kind = apply(
        &mut state,
        SessionCommand::AddRasterLayer {
            name: "Logo".to_string(),
            tiles: Arc::new(grid),
            transform,
        },
    );
    assert_eq!(kind, EventKind::Layers);
    let snapshot = state.snapshot();
    let layer = &snapshot.layers[0];
    assert_eq!(layer.name, "Logo");
    assert_eq!(layer.kind, LayerKind::Raster);
    assert_eq!(layer.subtitle.as_deref(), Some("4 × 2 px"));
    assert_eq!(layer.transform, transform);
    assert_eq!(layer.bounds, Rect::new(0, 0, 4, 2));
    assert_eq!(snapshot.selected_layer.as_deref(), Some(layer.id.as_str()));
    assert_eq!(snapshot.history.last().unwrap().label, "Importer — Logo");
    assert_eq!(
        snapshot.history.last().unwrap().icon,
        "file_upload_outlined"
    );
    let model = state.document_model();
    let node = model.find(&layer.id).expect("nœud raster importé");
    assert!(node.content.tiles().is_some());
    // L'annulation retire le calque importé et son contenu.
    apply(&mut state, SessionCommand::Undo);
    let snapshot = state.snapshot();
    assert!(snapshot.layers.iter().all(|layer| layer.name != "Logo"));
}

#[test]
fn ajout_vectoriel_nom_sous_titre_selection_et_arbre() {
    let mut state = SessionState::seeded();
    let revision = state.render_revision();
    let kind = apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: vector_data_with_shape(),
            name: None,
        },
    );
    assert_eq!(kind, EventKind::Layers);
    assert!(state.render_revision() > revision);
    assert!(!state.take_dirty().is_empty());

    let snapshot = state.snapshot();
    let created = snapshot
        .layers
        .iter()
        .find(|layer| layer.kind == LayerKind::Vector)
        .expect("calque vectoriel");
    assert_eq!(created.id, "l-1");
    assert_eq!(created.name, "Rectangle");
    assert_eq!(created.kind, LayerKind::Vector);
    assert_eq!(created.subtitle.as_deref(), Some("Vecteur"));
    assert_eq!(created.depth, 0);
    let vector = created.vector.as_ref().expect("données vectorielles");
    assert_eq!(vector.shape, Some(rect_geometry(4, 8, 64, 32)));
    // `VectorPath::from_shape` est un squelette dans ce worktree : on vérifie
    // que le chemin est exactement celui produit par `ShapeGeometry::to_path`.
    assert_eq!(vector.path, rect_geometry(4, 8, 64, 32).to_path());
    assert_eq!(vector.fill, Some(Fill::Solid(Rgba8::rgb(255, 0, 0))));
    assert_eq!(vector.fill_rule, FillRule::NonZero);
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-1"));
    assert_eq!(snapshot.layers[0].id, "l-1");
    assert_eq!(snapshot.history.last().unwrap().label, "Forme — Rectangle");
    assert_eq!(snapshot.history.last().unwrap().icon, "category_outlined");

    // Le nœud de l'arbre de rendu porte bien les données M7.
    let model = state.document_model();
    let node = model.find("l-1").expect("nœud vectoriel");
    assert_eq!(node.kind, pixelity_core::NodeKind::Vector);
    assert_eq!(node.vector, Some(vector.clone()));
    assert!(node.text.is_none());
    assert!(node.styles.is_none());

    // Même après sélection d'un calque du fond, l'ajout arrive au premier plan.
    apply(
        &mut state,
        SessionCommand::SelectLayer("l-adjust".to_string()),
    );
    apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: VectorData {
                shape: Some(ShapeGeometry::new(ShapeKind::Star, Rect::new(0, 0, 40, 40))),
                path: path_with(&[(0.0, 0.0), (10.0, 10.0)], true),
                fill: None,
                stroke: Some(PathStroke {
                    color: Rgba8::WHITE,
                    width: 2.0,
                    cap: LineCap::Round,
                    join: LineJoin::Bevel,
                    dash: vec![4.0, 2.0],

                    gradient: None,

                    opacity: 1.0,
                }),
                fill_rule: FillRule::EvenOdd,

                fills: Vec::new(),
                strokes: Vec::new(),
            },
            name: None,
        },
    );
    let snapshot = state.snapshot();
    let star = snapshot
        .layers
        .iter()
        .find(|layer| layer.id == "l-2")
        .expect("étoile");
    assert_eq!(star.name, "Étoile");
    assert_eq!(star.depth, 0);
    assert_eq!(snapshot.layers[0].id, "l-2");
    // Un chemin déjà fourni n'est pas écrasé par la forme.
    assert_eq!(
        star.vector.as_ref().unwrap().path,
        path_with(&[(0.0, 0.0), (10.0, 10.0)], true)
    );
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-2"));

    // Sans forme : nom « Tracé ».
    apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: VectorData {
                shape: None,
                path: path_with(&[(1.0, 2.0), (3.0, 4.0)], false),
                fill: None,
                stroke: None,
                fill_rule: FillRule::NonZero,

                fills: Vec::new(),
                strokes: Vec::new(),
            },
            name: None,
        },
    );
    let freehand = state
        .snapshot()
        .layers
        .into_iter()
        .find(|layer| layer.id == "l-3")
        .expect("tracé");
    assert_eq!(freehand.name, "Tracé");

    // Nom explicite prioritaire.
    apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: VectorData::default(),
            name: Some("Logo".to_string()),
        },
    );
    assert_eq!(
        state
            .snapshot()
            .layers
            .iter()
            .find(|layer| layer.id == "l-4")
            .unwrap()
            .name,
        "Logo"
    );

    // Identifiants uniques.
    let ids: Vec<String> = state
        .snapshot()
        .layers
        .iter()
        .map(|layer| layer.id.clone())
        .collect();
    assert_eq!(ids.len(), ids.iter().collect::<HashSet<_>>().len());
}

#[test]
fn mise_a_jour_vectorielle_et_sous_titres() {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: vector_data_with_shape(),
            name: None,
        },
    );
    let id = layer_id(&state, "l-1");
    let history_len = state.snapshot().history.len();

    // Un calque non vectoriel est ignoré sans historique.
    apply(
        &mut state,
        SessionCommand::UpdateVectorLayer {
            id: "l-bg".to_string(),
            data: VectorData::default(),
        },
    );
    assert_eq!(state.snapshot().history.len(), history_len);
    assert!(state
        .snapshot()
        .layers
        .iter()
        .find(|layer| layer.id == "l-bg")
        .unwrap()
        .vector
        .is_none());

    let revision = state.render_revision();
    let with_shape = VectorData {
        shape: Some(rect_geometry(0, 0, 20, 20)),
        path: path_with(&[(0.0, 0.0), (20.0, 0.0), (20.0, 20.0)], true),
        fill: Some(Fill::Solid(Rgba8::WHITE)),
        stroke: None,
        fill_rule: FillRule::EvenOdd,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    let kind = apply(
        &mut state,
        SessionCommand::UpdateVectorLayer {
            id: id.clone(),
            data: with_shape.clone(),
        },
    );
    assert_eq!(kind, EventKind::Layers);
    assert!(state.render_revision() > revision);
    let snapshot = state.snapshot();
    let layer = snapshot.layers.iter().find(|l| l.id == id).unwrap();
    assert_eq!(layer.vector, Some(with_shape));
    assert_eq!(layer.subtitle.as_deref(), Some("Forme · 1 tracé(s)"));
    assert_eq!(layer.name, "Rectangle");
    assert_eq!(
        snapshot.history.last().unwrap().label,
        "Modifier le tracé — Rectangle"
    );
    assert_eq!(snapshot.history.last().unwrap().icon, "timeline");
    assert_eq!(
        state.document_model().find(&id).unwrap().vector,
        layer.vector
    );

    let without_shape = VectorData {
        shape: None,
        path: path_with(&[(0.0, 0.0), (5.0, 5.0)], false),
        fill: None,
        stroke: None,
        fill_rule: FillRule::NonZero,

        fills: Vec::new(),
        strokes: Vec::new(),
    };
    apply(
        &mut state,
        SessionCommand::UpdateVectorLayer {
            id: id.clone(),
            data: without_shape.clone(),
        },
    );
    let snapshot = state.snapshot();
    let layer = snapshot.layers.iter().find(|l| l.id == id).unwrap();
    assert_eq!(layer.subtitle.as_deref(), Some("Tracé · 1 sous-tracé(s)"));
    assert_eq!(layer.vector, Some(without_shape));
}

#[test]
fn operations_booleennes_base_autre_historique_et_undo() {
    for (operation, expected_label) in [
        ("union", "Union"),
        ("subtract", "Soustraction"),
        ("intersect", "Intersection"),
        ("exclude", "Exclusion"),
    ] {
        let result = path_with(&[(0.0, 0.0), (30.0, 30.0)], true);
        let mut state = state_with_kernel(result.clone(), VectorPath::new(), VectorPath::new());
        let base_data = VectorData {
            shape: Some(rect_geometry(0, 0, 40, 40)),
            path: path_with(&[(0.0, 0.0), (40.0, 0.0), (40.0, 40.0), (0.0, 40.0)], true),
            fill: Some(Fill::Solid(Rgba8::rgb(255, 0, 0))),
            stroke: None,
            fill_rule: FillRule::NonZero,

            fills: Vec::new(),
            strokes: Vec::new(),
        };
        let other_data = VectorData {
            shape: Some(rect_geometry(20, 20, 40, 40)),
            path: path_with(
                &[(20.0, 20.0), (60.0, 20.0), (60.0, 60.0), (20.0, 60.0)],
                true,
            ),
            fill: Some(Fill::Solid(Rgba8::rgb(0, 0, 255))),
            stroke: None,
            fill_rule: FillRule::NonZero,

            fills: Vec::new(),
            strokes: Vec::new(),
        };
        apply(
            &mut state,
            SessionCommand::AddVectorLayer {
                data: base_data.clone(),
                name: Some("Base".to_string()),
            },
        );
        apply(
            &mut state,
            SessionCommand::AddVectorLayer {
                data: other_data,
                name: Some("Autre".to_string()),
            },
        );
        let base_id = state
            .snapshot()
            .layers
            .iter()
            .find(|l| l.name == "Base")
            .unwrap()
            .id
            .clone();
        let other_id = state
            .snapshot()
            .layers
            .iter()
            .find(|l| l.name == "Autre")
            .unwrap()
            .id
            .clone();
        let revision = state.render_revision();
        let history_len = state.snapshot().history.len();
        let kind = apply(
            &mut state,
            SessionCommand::BooleanVectorLayers {
                base_id: base_id.clone(),
                other_id: other_id.clone(),
                operation: operation.to_string(),
            },
        );
        assert_eq!(kind, EventKind::Layers);
        assert!(state.render_revision() > revision);
        let snapshot = state.snapshot();
        assert!(snapshot.layers.iter().all(|l| l.id != other_id));
        let base = snapshot
            .layers
            .iter()
            .find(|l| l.id == base_id)
            .expect("base conservée");
        let vector = base.vector.as_ref().expect("vectoriel");
        assert_eq!(vector.path, result);
        assert_eq!(vector.shape, None);
        // Le style du calque de base est conservé.
        assert_eq!(vector.fill, Some(Fill::Solid(Rgba8::rgb(255, 0, 0))));
        assert_eq!(snapshot.selected_layer.as_deref(), Some(base_id.as_str()));
        assert_eq!(snapshot.history.len(), history_len + 1);
        assert_eq!(
            snapshot.history.last().unwrap().label,
            format!("{expected_label} — Base")
        );
        assert_eq!(snapshot.history.last().unwrap().icon, "join_full");

        // Annulation : les deux calques d'origine reviennent.
        apply(&mut state, SessionCommand::Undo);
        let undone = state.snapshot();
        assert!(undone.layers.iter().any(|l| l.id == other_id));
        let restored_base = undone.layers.iter().find(|l| l.id == base_id).unwrap();
        assert_eq!(restored_base.vector, Some(base_data));
        // Rétablissement.
        apply(&mut state, SessionCommand::Redo);
        assert!(state.snapshot().layers.iter().all(|l| l.id != other_id));
        assert_eq!(
            state
                .snapshot()
                .layers
                .iter()
                .find(|l| l.id == base_id)
                .unwrap()
                .vector
                .as_ref()
                .unwrap()
                .path,
            result
        );
    }

    // Même calque : aucun effet, aucune entrée d'historique.
    let mut state = state_with_kernel(
        path_with(&[(0.0, 0.0), (30.0, 30.0)], true),
        VectorPath::new(),
        VectorPath::new(),
    );
    apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: vector_data_with_shape(),
            name: None,
        },
    );
    let revision = state.render_revision();
    let history_len = state.snapshot().history.len();
    apply(
        &mut state,
        SessionCommand::BooleanVectorLayers {
            base_id: "l-1".to_string(),
            other_id: "l-1".to_string(),
            operation: "union".to_string(),
        },
    );
    let missing = state
        .apply(SessionCommand::BooleanVectorLayers {
            base_id: "l-1".to_string(),
            other_id: "l-404".to_string(),
            operation: "union".to_string(),
        })
        .expect_err("calque absent");
    assert_eq!(missing.code, "layer_not_found");
    let not_vector = state
        .apply(SessionCommand::BooleanVectorLayers {
            base_id: "l-title".to_string(),
            other_id: "l-1".to_string(),
            operation: "union".to_string(),
        })
        .expect_err("calque non vectoriel ni pixel");
    assert_eq!(not_vector.code, "not_boolean_layer");
    assert_eq!(state.render_revision(), revision);
    assert_eq!(state.snapshot().history.len(), history_len);
    assert_eq!(state.snapshot().layers.len(), 6);
}

#[test]
fn ajout_texte_nom_extrait_sous_titre_et_selection() {
    let mut state = SessionState::seeded();
    let revision = state.render_revision();
    let data = text_sample("Bonjour le monde entier et au-delà");
    let kind = apply(&mut state, SessionCommand::AddTextLayer(data.clone()));
    assert_eq!(kind, EventKind::Layers);
    assert!(state.render_revision() > revision);
    let snapshot = state.snapshot();
    let created = snapshot
        .layers
        .iter()
        .find(|l| l.kind == LayerKind::Text && l.id == "l-1")
        .expect("texte ajouté");
    // 22 premiers caractères + ellipse.
    assert_eq!(created.name, "Texte — Bonjour le monde entie…");
    assert_eq!(created.subtitle.as_deref(), Some("Archivo · 52 px"));
    assert_eq!(created.text, Some(data));
    assert_eq!(created.depth, 0);
    assert_eq!(snapshot.selected_layer.as_deref(), Some("l-1"));
    assert_eq!(snapshot.history.last().unwrap().label, "Texte — Archivo");
    assert_eq!(snapshot.history.last().unwrap().icon, "title");
    let model = state.document_model();
    let node = model.find("l-1").expect("nœud texte");
    assert_eq!(node.kind, pixelity_core::NodeKind::Text);
    assert_eq!(node.text, created.text);
    assert!(node.vector.is_none());

    // Contenu vide : nom « Texte ».
    apply(
        &mut state,
        SessionCommand::AddTextLayer(TextData {
            content: "   \n  ".to_string(),
            ..TextData::default()
        }),
    );
    let empty = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == "l-2")
        .unwrap();
    assert_eq!(empty.name, "Texte");
    assert_eq!(empty.subtitle.as_deref(), Some("Inter · 48 px"));

    // Texte court sans ellipse et insertion au premier plan.
    apply(&mut state, SessionCommand::SelectLayer("l-bg".to_string()));
    apply(
        &mut state,
        SessionCommand::AddTextLayer(TextData {
            content: "Court\nligne".to_string(),
            ..TextData::default()
        }),
    );
    let snapshot = state.snapshot();
    let short = snapshot.layers.iter().find(|l| l.id == "l-3").unwrap();
    assert_eq!(short.name, "Texte — Court ligne");
    assert_eq!(snapshot.layers[0].id, "l-3");
    assert_eq!(short.depth, 0);
}

#[test]
fn mise_a_jour_texte_et_champs_ignores() {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::AddTextLayer(text_sample("Initial")),
    );
    let history_len = state.snapshot().history.len();
    apply(
        &mut state,
        SessionCommand::UpdateTextLayer {
            id: "l-bg".to_string(),
            data: text_sample("Interdit"),
        },
    );
    assert_eq!(state.snapshot().history.len(), history_len);
    assert!(state
        .snapshot()
        .layers
        .iter()
        .find(|l| l.id == "l-bg")
        .unwrap()
        .text
        .is_none());

    let updated = TextData {
        content: "Nouveau titre".to_string(),
        font_family: "Inter".to_string(),
        font_size: 24.4,
        ..text_sample("x")
    };
    let revision = state.render_revision();
    let kind = apply(
        &mut state,
        SessionCommand::UpdateTextLayer {
            id: "l-1".to_string(),
            data: updated.clone(),
        },
    );
    assert_eq!(kind, EventKind::Layers);
    assert!(state.render_revision() > revision);
    let snapshot = state.snapshot();
    let layer = snapshot.layers.iter().find(|l| l.id == "l-1").unwrap();
    assert_eq!(layer.text, Some(updated.clone()));
    assert_eq!(layer.name, "Texte — Nouveau titre");
    assert_eq!(layer.subtitle.as_deref(), Some("Inter · 24 px"));
    assert_eq!(
        snapshot.history.last().unwrap().label,
        "Modifier le texte — Texte — Nouveau titre"
    );
    assert_eq!(snapshot.history.last().unwrap().icon, "edit_outlined");

    // Contenu vide : le nom précédent est conservé.
    apply(
        &mut state,
        SessionCommand::UpdateTextLayer {
            id: "l-1".to_string(),
            data: TextData {
                content: "".to_string(),
                ..updated
            },
        },
    );
    let layer = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == "l-1")
        .unwrap();
    assert_eq!(layer.name, "Texte — Nouveau titre");
}

#[test]
fn conversion_texte_en_contour_conserve_proprietes_et_style() {
    let path = path_with(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], true);
    let mut state = state_with_kernel(VectorPath::new(), VectorPath::new(), path.clone());
    apply(
        &mut state,
        SessionCommand::AddTextLayer(text_sample("Logo")),
    );
    let id = layer_id(&state, "l-1");
    let style = style_sample();
    apply(
        &mut state,
        SessionCommand::SetLayerStyle {
            id: id.clone(),
            style: Some(style.clone()),
        },
    );
    apply(
        &mut state,
        SessionCommand::SetLayerOpacity {
            id: id.clone(),
            value: 0.65,
        },
    );
    apply(
        &mut state,
        SessionCommand::SetLayerBlend {
            id: id.clone(),
            mode: "Produit".to_string(),
        },
    );
    apply(
        &mut state,
        SessionCommand::ToggleLayerVisibility(id.clone()),
    );
    apply(&mut state, SessionCommand::ToggleLayerLock(id.clone()));
    apply(&mut state, SessionCommand::AddMask(id.clone()));
    let transform = Affine::around(10.0, 20.0, Affine::rotation(0.5));
    apply(
        &mut state,
        SessionCommand::SetLayerTransform {
            id: id.clone(),
            transform,
        },
    );
    apply(&mut state, SessionCommand::ToggleLayerExpanded(id.clone()));
    let before = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap();
    let text = before.text.clone().unwrap();

    let revision = state.render_revision();
    let kind = apply(
        &mut state,
        SessionCommand::ConvertTextToVector { id: id.clone() },
    );
    assert_eq!(kind, EventKind::Layers);
    assert!(state.render_revision() > revision);
    let snapshot = state.snapshot();
    let converted = snapshot.layers.iter().find(|l| l.id == id).unwrap();
    assert_eq!(converted.id, id);
    assert_eq!(converted.kind, LayerKind::Vector);
    assert_eq!(converted.name, "Contour — Texte — Logo");
    assert_eq!(converted.subtitle.as_deref(), Some("Contour vectoriel"));
    assert_eq!(converted.text, None);
    assert_eq!(
        converted.vector,
        Some(VectorData {
            shape: None,
            path: path.clone(),
            fill: Some(Fill::Solid(text.color)),
            stroke: None,
            fill_rule: FillRule::NonZero,

            fills: Vec::new(),
            strokes: Vec::new(),
        })
    );
    assert_eq!(converted.opacity, 0.65);
    assert_eq!(converted.blend, "Produit");
    assert!(!converted.visible);
    assert!(converted.locked);
    assert!(converted.has_mask);
    assert!(!converted.expanded);
    assert_eq!(converted.depth, before.depth);
    assert_eq!(converted.transform, transform);
    assert_eq!(converted.styles, Some(style));
    assert_eq!(snapshot.selected_layer.as_deref(), Some(id.as_str()));
    assert_eq!(
        snapshot.history.last().unwrap().label,
        "Convertir en contour — Texte — Logo"
    );
    assert_eq!(snapshot.history.last().unwrap().icon, "gesture");
    let model = state.document_model();
    let node = model.find(&id).unwrap();
    assert_eq!(node.kind, pixelity_core::NodeKind::Vector);
    assert_eq!(node.vector, converted.vector);
    assert!(node.text.is_none());

    // Un calque non texte ou absent est refusé.
    let history_len = state.snapshot().history.len();
    let error = state
        .apply(SessionCommand::ConvertTextToVector { id: id.clone() })
        .expect_err("déjà converti");
    assert_eq!(error.code, "not_text_layer");
    let error = state
        .apply(SessionCommand::ConvertTextToVector {
            id: "l-bg".to_string(),
        })
        .expect_err("calque image");
    assert_eq!(error.code, "not_text_layer");
    assert_eq!(state.snapshot().history.len(), history_len);

    // Pas de double préfixe si le nom commence déjà par « Contour — ».
    apply(
        &mut state,
        SessionCommand::AddTextLayer(text_sample("Autre")),
    );
    let second_id = state.snapshot().selected_layer.unwrap();
    let original_name = state
        .snapshot()
        .layers
        .iter()
        .find(|l| l.id == second_id)
        .unwrap()
        .name
        .clone();
    apply(
        &mut state,
        SessionCommand::RenameLayer {
            id: second_id.clone(),
            name: "Contour — Déjà".to_string(),
        },
    );
    apply(
        &mut state,
        SessionCommand::ConvertTextToVector {
            id: second_id.clone(),
        },
    );
    let converted_again = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == second_id)
        .unwrap();
    assert_eq!(converted_again.name, "Contour — Déjà");
    assert_ne!(original_name, converted_again.name);
    assert_eq!(
        state.snapshot().history.last().unwrap().label,
        "Convertir en contour — Contour — Déjà"
    );
}

#[test]
fn style_de_calque_normalisation_et_historique() {
    let mut state = SessionState::seeded();
    let history_len = state.snapshot().history.len();
    apply(
        &mut state,
        SessionCommand::SetLayerStyle {
            id: "l-404".to_string(),
            style: Some(style_sample()),
        },
    );
    assert_eq!(state.snapshot().history.len(), history_len);

    let style = style_sample();
    let revision = state.render_revision();
    let kind = apply(
        &mut state,
        SessionCommand::SetLayerStyle {
            id: "l-bg".to_string(),
            style: Some(style.clone()),
        },
    );
    assert_eq!(kind, EventKind::Layers);
    assert!(state.render_revision() > revision);
    let snapshot = state.snapshot();
    let layer = snapshot.layers.iter().find(|l| l.id == "l-bg").unwrap();
    assert_eq!(layer.styles, Some(style.clone()));
    assert_eq!(
        snapshot.history.last().unwrap().label,
        "Style de calque — Arrière-plan"
    );
    assert_eq!(snapshot.history.last().unwrap().icon, "auto_awesome");
    let model = state.document_model();
    assert_eq!(model.find("l-bg").unwrap().styles, Some(style));
    assert_eq!(
        model
            .find("l-bg")
            .unwrap()
            .styles
            .as_ref()
            .unwrap()
            .shadows
            .len(),
        1
    );

    // Style vide → normalisé à None.
    apply(
        &mut state,
        SessionCommand::SetLayerStyle {
            id: "l-bg".to_string(),
            style: Some(LayerStyle::default()),
        },
    );
    assert_eq!(
        state
            .snapshot()
            .layers
            .iter()
            .find(|l| l.id == "l-bg")
            .unwrap()
            .styles,
        None
    );
    assert_eq!(state.document_model().find("l-bg").unwrap().styles, None);

    // Effacement explicite et undo/redo.
    apply(
        &mut state,
        SessionCommand::SetLayerStyle {
            id: "l-bg".to_string(),
            style: Some(style_sample()),
        },
    );
    apply(
        &mut state,
        SessionCommand::SetLayerStyle {
            id: "l-bg".to_string(),
            style: None,
        },
    );
    assert_eq!(
        state
            .snapshot()
            .layers
            .iter()
            .find(|l| l.id == "l-bg")
            .unwrap()
            .styles,
        None
    );
    apply(&mut state, SessionCommand::Undo);
    assert_eq!(
        state
            .snapshot()
            .layers
            .iter()
            .find(|l| l.id == "l-bg")
            .unwrap()
            .styles,
        Some(style_sample())
    );
    apply(&mut state, SessionCommand::Redo);
    assert_eq!(
        state
            .snapshot()
            .layers
            .iter()
            .find(|l| l.id == "l-bg")
            .unwrap()
            .styles,
        None
    );
}

#[test]
fn historique_annule_retablit_les_commandes_m7() {
    let mut state = SessionState::seeded();
    // Repart d'un document neuf pour des libellés d'historique prévisibles.
    apply(
        &mut state,
        SessionCommand::CreateDocument(NewDocumentSpec::square("M7", 256)),
    );
    let baseline = state.snapshot();
    let history_before = baseline.history.len();

    apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: vector_data_with_shape(),
            name: Some("Carré".to_string()),
        },
    );
    let vector_id = state.snapshot().selected_layer.unwrap();
    apply(
        &mut state,
        SessionCommand::UpdateVectorLayer {
            id: vector_id.clone(),
            data: VectorData {
                shape: None,
                path: path_with(&[(0.0, 0.0), (12.0, 12.0)], false),
                fill: Some(Fill::Solid(Rgba8::WHITE)),
                stroke: None,
                fill_rule: FillRule::NonZero,

                fills: Vec::new(),
                strokes: Vec::new(),
            },
        },
    );
    apply(
        &mut state,
        SessionCommand::AddTextLayer(text_sample("Titre")),
    );
    let text_id = state.snapshot().selected_layer.unwrap();
    apply(
        &mut state,
        SessionCommand::SetLayerStyle {
            id: text_id.clone(),
            style: Some(style_sample()),
        },
    );
    let final_snapshot = state.snapshot();
    assert_eq!(final_snapshot.history.len(), history_before + 4);
    assert_eq!(final_snapshot.layers.len(), 3);

    // Annule pas à pas jusqu'à l'état de base.
    for _ in 0..4 {
        apply(&mut state, SessionCommand::Undo);
    }
    let undone = state.snapshot();
    assert_eq!(undone.history_index, baseline.history_index);
    assert_eq!(undone.layers.len(), baseline.layers.len());
    assert_eq!(undone.layers[0].id, baseline.layers[0].id);
    assert!(undone.can_redo);

    // Rétablit tout.
    for _ in 0..4 {
        apply(&mut state, SessionCommand::Redo);
    }
    let redone = state.snapshot();
    assert_eq!(redone.layers.len(), final_snapshot.layers.len());
    assert_eq!(redone.history.len(), final_snapshot.history.len());
    assert_eq!(
        redone
            .layers
            .iter()
            .find(|l| l.id == text_id)
            .unwrap()
            .styles,
        Some(style_sample())
    );
    assert_eq!(
        redone
            .layers
            .iter()
            .find(|l| l.id == vector_id)
            .unwrap()
            .subtitle
            .as_deref(),
        Some("Tracé · 1 sous-tracé(s)")
    );
}

#[test]
fn archive_session_conserve_vector_text_et_styles() {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::CreateDocument(NewDocumentSpec::square("Archive M7", 200)),
    );
    apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: VectorData {
                shape: Some(rect_geometry(10, 20, 80, 60)),
                path: path_with(
                    &[(10.0, 20.0), (90.0, 20.0), (90.0, 80.0), (10.0, 80.0)],
                    true,
                ),
                fill: Some(Fill::LinearGradient {
                    start: Vec2::new(10.0, 20.0),
                    end: Vec2::new(90.0, 80.0),
                    stops: vec![
                        pixelity_core::GradientStop {
                            offset: 0.0,
                            color: Rgba8::rgb(255, 0, 0),
                        },
                        pixelity_core::GradientStop {
                            offset: 1.0,
                            color: Rgba8::new(0, 0, 255, 128),
                        },
                    ],
                }),
                stroke: Some(PathStroke {
                    color: Rgba8::rgb(10, 20, 30),
                    width: 2.5,
                    cap: LineCap::Round,
                    join: LineJoin::Round,
                    dash: vec![6.0, 3.0],

                    gradient: None,

                    opacity: 1.0,
                }),
                fill_rule: FillRule::EvenOdd,

                fills: Vec::new(),
                strokes: Vec::new(),
            },
            name: Some("Forme".to_string()),
        },
    );
    let vector_id = state.snapshot().selected_layer.unwrap();
    apply(
        &mut state,
        SessionCommand::AddTextLayer(text_sample("Texte sur tracé")),
    );
    let text_id = state.snapshot().selected_layer.unwrap();
    let text = state
        .snapshot()
        .layers
        .iter()
        .find(|l| l.id == text_id)
        .unwrap()
        .text
        .clone()
        .unwrap();
    apply(
        &mut state,
        SessionCommand::SetLayerStyle {
            id: vector_id.clone(),
            style: Some(style_sample()),
        },
    );
    apply(
        &mut state,
        SessionCommand::SetLayerStyle {
            id: "l-1".to_string(),
            style: Some(LayerStyle {
                stroke: None,
                shadows: Vec::new(),
                fill: Some(Fill::Solid(Rgba8::new(0xAA, 0xBB, 0xCC, 0x80))),

                ..LayerStyle::default()
            }),
        },
    );

    let archive = state.to_archive();
    let imported = SessionState::from_archive(archive.clone());
    assert_eq!(imported.to_archive(), archive);
    let snapshot = imported.snapshot();
    let vector_layer = snapshot.layers.iter().find(|l| l.id == vector_id).unwrap();
    assert_eq!(vector_layer.kind, LayerKind::Vector);
    let vector = vector_layer.vector.as_ref().expect("vector conservé");
    assert_eq!(vector.shape, Some(rect_geometry(10, 20, 80, 60)));
    assert_eq!(vector.path.subpaths.len(), 1);
    assert_eq!(vector.path.subpaths[0].nodes.len(), 4);
    assert_eq!(vector.fill_rule, FillRule::EvenOdd);
    let Fill::LinearGradient { stops, .. } = vector.fill.as_ref().unwrap() else {
        panic!("dégradé attendu");
    };
    assert_eq!(stops.len(), 2);
    assert_eq!(vector_layer.styles.as_ref().unwrap(), &style_sample());
    let text_layer = snapshot.layers.iter().find(|l| l.id == text_id).unwrap();
    assert_eq!(text_layer.kind, LayerKind::Text);
    assert_eq!(text_layer.text, Some(text));
    assert_eq!(
        text_layer.text.as_ref().unwrap().path_layer_id.as_deref(),
        Some("l-vector")
    );
    let styled_raster = snapshot.layers.iter().find(|l| l.id == "l-1").unwrap();
    assert_eq!(
        styled_raster.styles.as_ref().unwrap().fill,
        Some(Fill::Solid(Rgba8::new(0xAA, 0xBB, 0xCC, 0x80)))
    );
    // Arbre de rendu issu de l'archive : champs M7 présents.
    let model = imported.document_model();
    assert_eq!(model.find(&vector_id).unwrap().vector, vector_layer.vector);
    assert_eq!(model.find(&text_id).unwrap().text, text_layer.text);
    assert_eq!(model.find(&vector_id).unwrap().styles, vector_layer.styles);

    // Les nouveaux identifiants restent uniques après import.
    let existing: HashSet<String> = snapshot.layers.iter().map(|l| l.id.clone()).collect();
    let mut imported = imported;
    apply(
        &mut imported,
        SessionCommand::AddVectorLayer {
            data: VectorData::default(),
            name: None,
        },
    );
    apply(
        &mut imported,
        SessionCommand::AddTextLayer(TextData::default()),
    );
    let snapshot = imported.snapshot();
    let mut ids: Vec<String> = snapshot.layers.iter().map(|l| l.id.clone()).collect();
    assert_eq!(
        ids.iter().filter(|id| existing.contains(*id)).count(),
        existing.len()
    );
    let new_ids: Vec<&String> = ids.iter().filter(|id| !existing.contains(*id)).collect();
    assert_eq!(new_ids.len(), 2);
    assert_ne!(new_ids[0], new_ids[1]);
    let count = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), count);
}

#[test]
fn fusion_des_traces_d_un_calque_vectoriel_met_a_jour_le_trace_et_l_historique() {
    let merged = path_with(&[(0.0, 0.0), (20.0, 0.0), (20.0, 20.0)], true);
    let mut state = state_with_kernel(VectorPath::new(), merged.clone(), VectorPath::new());
    apply(
        &mut state,
        SessionCommand::AddVectorLayer {
            data: vector_data_with_shape(),
            name: Some("Formes".to_string()),
        },
    );
    let id = state.snapshot().layers[0].id.clone();
    let revision = state.render_revision();
    let kind = apply(
        &mut state,
        SessionCommand::MergeVectorPaths { id: id.clone() },
    );
    assert_eq!(kind, EventKind::Layers);
    assert!(state.render_revision() > revision);
    let snapshot = state.snapshot();
    let layer = snapshot.layers.iter().find(|l| l.id == id).unwrap();
    let vector = layer.vector.as_ref().unwrap();
    assert_eq!(vector.path, merged);
    assert_eq!(vector.shape, None);
    assert!(!layer.has_mask);
    assert_eq!(
        snapshot.history.last().unwrap().label,
        "Fusionner les tracés — Formes"
    );
    assert_eq!(snapshot.history.last().unwrap().icon, "merge_type");
    apply(&mut state, SessionCommand::Undo);
    let undone = state
        .snapshot()
        .layers
        .into_iter()
        .find(|l| l.id == id)
        .unwrap();
    assert!(undone.vector.unwrap().shape.is_some());
}

#[test]
fn redimensionnement_boite_texte_une_entree_et_annulation() {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::AddTextLayer(text_sample("Bonjour")),
    );
    let id = "l-1".to_string();
    let initial = state.snapshot();
    let initial_layer = initial
        .layers
        .iter()
        .find(|layer| layer.id == id)
        .expect("calque texte");
    let initial_text = initial_layer.text.clone().expect("texte");
    let initial_transform = initial_layer.transform;
    let initial_history = initial.history.len();

    // Plusieurs mises à jour pendant le geste : une seule entrée d'historique.
    apply(
        &mut state,
        SessionCommand::BeginTextFrameResize { id: id.clone() },
    );
    apply(
        &mut state,
        SessionCommand::UpdateTextFrameResize {
            id: id.clone(),
            x: 10.0,
            y: 20.0,
            width: 200.0,
            height: 90.0,
        },
    );
    apply(
        &mut state,
        SessionCommand::UpdateTextFrameResize {
            id: id.clone(),
            x: 8.0,
            y: 16.0,
            width: 240.0,
            height: 110.0,
        },
    );
    apply(&mut state, SessionCommand::EndTextFrameResize);

    let resized = state.snapshot();
    assert_eq!(resized.history.len(), initial_history + 1);
    assert_eq!(
        resized.history.last().unwrap().label,
        "Redimensionner le texte — Texte — Bonjour"
    );
    let layer = resized
        .layers
        .iter()
        .find(|layer| layer.id == id)
        .expect("calque texte");
    let resized_text = layer.text.clone().expect("texte");
    assert_eq!(resized_text.position, Vec2::new(8.0, 16.0));
    assert_eq!(resized_text.box_width, 240.0);
    assert_eq!(resized_text.box_height, 110.0);
    // Redimensionner la boîte ne touche ni au corps ni à la transformation.
    assert_eq!(resized_text.font_size, initial_text.font_size);
    assert_eq!(resized_text.font_family, initial_text.font_family);
    assert_eq!(layer.transform, initial_transform);

    // Annuler le geste restaure la boîte d'origine sans entrée résiduelle.
    let history_before_cancel = resized.history.len();
    apply(
        &mut state,
        SessionCommand::BeginTextFrameResize { id: id.clone() },
    );
    apply(
        &mut state,
        SessionCommand::UpdateTextFrameResize {
            id: id.clone(),
            x: 40.0,
            y: 50.0,
            width: 80.0,
            height: 60.0,
        },
    );
    apply(&mut state, SessionCommand::CancelTextFrameResize);

    let cancelled = state.snapshot();
    assert_eq!(cancelled.history.len(), history_before_cancel);
    let restored = cancelled
        .layers
        .iter()
        .find(|layer| layer.id == id)
        .expect("calque texte");
    assert_eq!(restored.text, Some(resized_text));
    assert_eq!(restored.transform, initial_transform);
}

#[test]
fn rognage_ignore_les_calques_texte_et_leur_masque() {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::AddTextLayer(text_sample("Texte")),
    );
    let id = state.snapshot().selected_layer.expect("calque texte");
    let before = state.snapshot();
    let before_text = before
        .layers
        .iter()
        .find(|layer| layer.id == id)
        .and_then(|layer| layer.text.clone());
    let before_history = before.history.len();

    apply(
        &mut state,
        SessionCommand::CropLayers {
            x: 0.0,
            y: 0.0,
            width: 32,
            height: 32,
        },
    );
    let after = state.snapshot();
    assert_eq!(after.history.len(), before_history);
    let layer = after.layers.iter().find(|layer| layer.id == id).unwrap();
    assert_eq!(layer.text, before_text);
    assert!(!layer.has_mask);
    assert!(state.document_model().find(&id).unwrap().mask.is_none());
    assert_eq!(layer.bounds, Rect::new(12, 24, 320, 180));
}

#[test]
fn redimensionnement_texte_ignore_et_preserve_un_masque_existant() {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::AddTextLayer(text_sample("Masque")),
    );
    let id = "l-1".to_string();
    apply(&mut state, SessionCommand::AddMask(id.clone()));
    let mask_before = state
        .document_model()
        .find(&id)
        .unwrap()
        .mask
        .clone()
        .expect("masque");
    let mask_snapshot = Arc::clone(&mask_before);

    apply(
        &mut state,
        SessionCommand::BeginTextFrameResize { id: id.clone() },
    );
    apply(
        &mut state,
        SessionCommand::UpdateTextFrameResize {
            id: id.clone(),
            x: 20.0,
            y: 30.0,
            width: 500.0,
            height: 260.0,
        },
    );
    apply(&mut state, SessionCommand::EndTextFrameResize);

    let snapshot = state.snapshot();
    let layer = snapshot.layers.iter().find(|layer| layer.id == id).unwrap();
    let text = layer.text.as_ref().expect("texte");
    assert_eq!(text.position, Vec2::new(20.0, 30.0));
    assert_eq!(text.box_width, 500.0);
    assert_eq!(text.box_height, 260.0);
    // La boîte et ses poignées ne dépendent pas du masque.
    assert_eq!(layer.bounds, Rect::new(20, 30, 500, 260));
    // Le masque existant n'est ni modifié ni supprimé par le geste.
    assert!(layer.has_mask);
    let mask_after = state
        .document_model()
        .find(&id)
        .unwrap()
        .mask
        .clone()
        .expect("masque conservé");
    assert!(Arc::ptr_eq(&mask_before, &mask_after));
    assert!(Arc::ptr_eq(&mask_snapshot, &mask_after));
}

#[test]
fn redimensionnement_canvas_conserve_les_calques_et_s_annule() {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::CreateDocument(NewDocumentSpec {
            name: "Canvas".to_string(),
            width: 200,
            height: 160,
            resolution: 72.0,
            color_space: "sRGB".to_string(),
            bit_depth: 8,
            background: "Transparent".to_string(),
        }),
    );
    apply(
        &mut state,
        SessionCommand::AddTextLayer(text_sample("Texte")),
    );
    let id = state.snapshot().selected_layer.expect("calque texte");
    let before = state.snapshot();
    let before_text = before
        .layers
        .iter()
        .find(|layer| layer.id == id)
        .and_then(|layer| layer.text.clone());

    apply(
        &mut state,
        SessionCommand::ResizeCanvas {
            width: 640,
            height: 480,
        },
    );
    let resized = state.snapshot();
    let document = resized.document.expect("document");
    assert_eq!((document.width, document.height), (640, 480));
    assert_eq!(
        resized.history.last().unwrap().label,
        "Redimensionner le canvas — 640 × 480"
    );
    let layer = resized.layers.iter().find(|layer| layer.id == id).unwrap();
    assert_eq!(layer.text, before_text);
    assert_eq!(layer.bounds, Rect::new(12, 24, 320, 180));

    apply(&mut state, SessionCommand::Undo);
    let undone = state.snapshot();
    let document = undone.document.expect("document restauré");
    assert_eq!((document.width, document.height), (200, 160));
    let layer = undone.layers.iter().find(|layer| layer.id == id).unwrap();
    assert_eq!(layer.text, before_text);

    // Dimensions invalides refusées avec une erreur typée.
    let error = state
        .apply(SessionCommand::ResizeCanvas {
            width: 0,
            height: 10,
        })
        .expect_err("largeur nulle refusée");
    assert_eq!(error.code, "invalid_canvas_size");
}
