import 'dart:math' as math;

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/bottom_nodes_controls.dart';
import 'package:pixelity/features/editor/bottom_shape_controls.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:pixelity/features/editor/vector_tools.dart';
import 'package:material_ui/material_ui.dart';

/// Session de test qui enregistre les commandes vectorielles et texte tout en
/// conservant le comportement de `MockSession` (calques mis à jour).
class _RecordingSession extends MockSession {
  _RecordingSession({this.rust = true});

  final bool rust;
  final List<String> calls = [];
  final List<VectorData> addedVectors = [];
  final List<TextData> addedTexts = [];
  final List<String> updatedVectorIds = [];

  @override
  bool get usesRustCore => rust;

  @override
  void addVectorLayer(VectorData data, {String? name}) {
    calls.add('addVector:${data.shape?.kind ?? 'path'}');
    addedVectors.add(data);
    super.addVectorLayer(data, name: name);
  }

  @override
  void appendShapeToVectorLayer(
    String layerId,
    ShapeGeometryData shape, {
    FillData? fill,
    PathStrokeData? stroke,
  }) {
    calls.add('appendShape:$layerId:${shape.kind}');
    updatedVectorIds.add(layerId);
    super.appendShapeToVectorLayer(layerId, shape, fill: fill, stroke: stroke);
  }

  @override
  void updateNodeDrag(
    String layerId,
    int subpath,
    int node,
    String part,
    double x,
    double y,
  ) {
    calls.add('nodeDrag:$layerId:$subpath:$node:$part');
    updatedVectorIds.add(layerId);
    super.updateNodeDrag(layerId, subpath, node, part, x, y);
  }

  @override
  void deleteNode(String layerId, int subpath, int node) {
    calls.add('deleteNode:$layerId:$subpath:$node');
    updatedVectorIds.add(layerId);
    super.deleteNode(layerId, subpath, node);
  }

  @override
  void insertNode(String layerId, int subpath, int node) {
    calls.add('insertNode:$layerId:$subpath:$node');
    updatedVectorIds.add(layerId);
    super.insertNode(layerId, subpath, node);
  }

  @override
  void setNodeSmooth(String layerId, int subpath, int node) {
    calls.add('setNodeSmooth:$layerId:$subpath:$node');
    updatedVectorIds.add(layerId);
    super.setNodeSmooth(layerId, subpath, node);
  }

  @override
  void booleanVectorLayers(String baseId, String otherId, String operation) {
    calls.add('boolean:$baseId,$otherId,$operation');
    super.booleanVectorLayers(baseId, otherId, operation);
  }

  @override
  void addTextLayer(TextData data) {
    calls.add('addText:${data.content}');
    addedTexts.add(data);
    super.addTextLayer(data);
  }
}

const Size _canvasSize = Size(400, 600);
const double _docSide = 100;

double _fit() => math.min(
  (_canvasSize.width - 56) / _docSide,
  (_canvasSize.height - 56) / _docSide,
);

Future<_RecordingSession> _pumpCanvas(
  WidgetTester tester, {
  bool rust = true,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = _canvasSize;
  addTearDown(tester.view.reset);
  final session = _RecordingSession(rust: rust);
  addTearDown(session.dispose);
  session.createDocument(
    const NewDocumentSpec(name: 'Test', width: 100, height: 100),
  );
  await _pumpCanvasWith(tester, session);
  return session;
}

Future<void> _pumpCanvasWith(
  WidgetTester tester,
  _RecordingSession session,
) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = _canvasSize;
  addTearDown(() async {
    await tester.pump(const Duration(milliseconds: 500));
  });
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: CanvasPane(session: session, zoom: CanvasZoom()),
      ),
    ),
  );
  await tester.pump();
}

Offset _screenOf(WidgetTester tester, Offset doc) {
  final origin = tester.getTopLeft(find.byType(CanvasPane));
  final fit = _fit();
  final canvas = _docSide * fit;
  final offset = Offset(
    (_canvasSize.width - canvas) / 2,
    (_canvasSize.height - canvas) / 2,
  );
  return origin + offset + Offset(doc.dx * fit, doc.dy * fit);
}

Future<void> _dragDoc(
  WidgetTester tester,
  Offset startDoc,
  Offset endDoc,
) async {
  final start = _screenOf(tester, startDoc);
  final end = _screenOf(tester, endDoc);
  final gesture = await tester.startGesture(start);
  await gesture.moveBy(end - start);
  await tester.pump();
  await gesture.up();
  await tester.pump();
}

Future<void> _pumpShapesPill(WidgetTester tester) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(420, 1000);
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    const MaterialApp(
      home: Scaffold(
        body: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: BottomShapeShapesControls(),
        ),
      ),
    ),
  );
  await tester.pump();
}

Future<void> _pumpNodesPill(
  WidgetTester tester,
  _RecordingSession session,
) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1000, 600);
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: Scaffold(
        body: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: BottomNodesControls(session: session),
        ),
      ),
    ),
  );
  await tester.pump();
}

VectorData _pathVector(List<VectorPointData> points) => VectorData(
  path: VectorPathData([
    SubpathData(
      nodes: [for (final p in points) PathNodeData(point: p)],
      closed: false,
    ),
  ]),
  fill: const FillData.solid(0xFFFFFFFF),
);

void main() {
  setUp(() {
    selectedShapeKind.value = 'rectangle';
    selectedNodeRef.value = null;
    penShapeMode.value = false;
  });

  tearDown(() {
    penShapeMode.value = false;
  });

  testWidgets('outil Forme : un glissement crée un rectangle vectoriel stylé', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    penShapeMode.value = true;
    session.selectTool('pen');
    await tester.pump();
    session.setNumber('tool:shape', 'fill', 0xFF112233.toDouble());
    session.setNumber('tool:shape', 'stroke', 0xFF445566.toDouble());
    session.setNumber('tool:shape', 'strokeWidth', 4);
    await tester.pump();

    await _dragDoc(tester, const Offset(50, 60), const Offset(20, 30));

    expect(session.addedVectors, hasLength(1));
    final data = session.addedVectors.single;
    // La forme est matérialisée directement en tracé vectoriel.
    expect(data.shape, isNull);
    final bounds = vectorPathBounds(data.path)!;
    expect(bounds.left, closeTo(20, 2));
    expect(bounds.top, closeTo(30, 2));
    expect(bounds.width, closeTo(30, 2));
    expect(bounds.height, closeTo(30, 2));
    expect(data.fill, isNotNull);
    expect(data.fill!.colorArgb, 0xFF112233);
    expect(data.stroke, isNotNull);
    expect(data.stroke!.colorArgb, 0xFF445566);
    expect(data.stroke!.width, closeTo(4, 0.01));
    final layer = session.selectedLayer!;
    expect(layer.kind, LayerKind.vector);
    expect(layer.name, 'Carré');
    expect(layer.vector!.shape, isNull);
    expect(layer.vector!.path.subpaths, hasLength(1));
  });

  testWidgets(
    'outil Forme : une nouvelle forme utilise le remplissage dégradé actif',
    (tester) async {
      final session = await _pumpCanvas(tester);
      penShapeMode.value = true;
      session.selectTool('pen');
      await tester.pump();
      session.setNumber('tool:shape', 'strokeWidth', 6);
      session.setShapeFillGradient(
        const ShapeFillGradientData(
          kind: 'linear',
          stops: [
            GradientStopData(0, 0xFFFF0000),
            GradientStopData(1, 0xFF0000FF),
          ],
        ),
      );
      session.setShapeStrokeGradient(
        const ShapeFillGradientData(
          kind: 'linear',
          stops: [
            GradientStopData(0, 0xFF00FF00),
            GradientStopData(1, 0xFF000000),
          ],
        ),
      );
      await tester.pump();
      await _dragDoc(tester, const Offset(20, 30), const Offset(80, 70));

      expect(session.addedVectors, hasLength(1));
      final data = session.addedVectors.single;
      expect(data.fill, isNotNull);
      expect(data.fill!.kind, 'linear');
      expect(data.fill!.stops.map((s) => s.colorArgb), [
        0xFFFF0000,
        0xFF0000FF,
      ]);
      expect(data.fill!.start!.x, closeTo(20, 1));
      expect(data.fill!.end!.x, closeTo(80, 1));
      expect(data.fill!.start!.y, closeTo(50, 1));
      expect(data.stroke, isNotNull);
      expect(data.stroke!.width, 6);
      expect(data.stroke!.gradient, isNotNull);
      expect(data.stroke!.gradient!.kind, 'linear');
      expect(data.stroke!.gradient!.stops.first.colorArgb, 0xFF00FF00);
    },
  );

  testWidgets('bibliothèque de formes : sélection d\'une étoile puis tracé', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    penShapeMode.value = true;
    session.selectTool('pen');
    await tester.pump();
    await _pumpShapesPill(tester);

    // Les formes secondaires sont dans la fenêtre flottante « … ».
    expect(find.byKey(const ValueKey('shape-chip-star')), findsNothing);
    await tester.tap(find.byKey(const ValueKey('shape-more-button')));
    await tester.pumpAndSettle();
    final chip = find.byKey(const ValueKey('shape-chip-star'));
    expect(chip, findsOneWidget);
    expect(tester.getSize(chip).height, 40);
    await tester.tap(chip);
    await tester.pumpAndSettle();
    expect(selectedShapeKind.value, 'star');
    expect(find.byKey(const ValueKey('shape-more-window')), findsNothing);

    await _pumpCanvasWith(tester, session);
    await _dragDoc(tester, const Offset(20, 20), const Offset(70, 70));

    expect(session.addedVectors, hasLength(1));
    final data = session.addedVectors.single;
    expect(data.shape, isNull);
    final bounds = vectorPathBounds(data.path)!;
    expect(bounds.width, closeTo(50, 2));
    expect(bounds.height, closeTo(50, 2));
    expect(data.fill, isNotNull);
    // Remplissage par défaut visible même sans réglage explicite.
    expect((data.fill!.colorArgb >> 24) & 0xFF, greaterThan(0));
  });

  testWidgets('outil Forme : fonctionne avec MockSession sans cœur Rust', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester, rust: false);
    penShapeMode.value = true;
    session.selectTool('pen');
    await tester.pump();
    await _dragDoc(tester, const Offset(10, 10), const Offset(60, 60));
    expect(session.addedVectors, hasLength(1));
    expect(session.addedVectors.single.shape, isNull);
    expect(session.addedVectors.single.path.subpaths, hasLength(1));
  });

  testWidgets(
    'outil Forme sur un calque vectoriel sélectionné crée un nouveau calque',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(10, 10),
          VectorPointData(30, 10),
          VectorPointData(30, 30),
          VectorPointData(10, 30),
        ]),
      );
      final layerId = session.selectedLayer!.id;
      final countBefore = session.layers.length;
      final addedBefore = session.addedVectors.length;
      penShapeMode.value = true;
      session.selectTool('pen');
      await tester.pump();

      await _dragDoc(tester, const Offset(40, 40), const Offset(80, 80));
      await tester.pump();

      expect(session.layers.length, countBefore + 1);
      expect(session.addedVectors.length, addedBefore + 1);
      expect(session.updatedVectorIds, isNot(contains(layerId)));
      final previous = session.layers.firstWhere((l) => l.id == layerId);
      expect(previous.vector!.shape, isNull);
      expect(previous.vector!.path.subpaths, hasLength(1));
      final created = session.selectedLayer!;
      expect(created.id, isNot(layerId));
      expect(created.kind, LayerKind.vector);
      expect(created.vector!.shape, isNull);
      expect(created.vector!.path.subpaths, hasLength(1));
    },
  );

  testWidgets(
    'outil Forme : un calque vectoriel vide sélectionné reçoit un nouveau calque',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      final layerId = session.selectedLayer!.id;
      expect(session.selectedLayer!.vector, isNull);
      penShapeMode.value = true;
      session.selectTool('pen');
      await tester.pump();

      await _dragDoc(tester, const Offset(20, 20), const Offset(60, 50));
      await tester.pump();

      final previous = session.layers.firstWhere((l) => l.id == layerId);
      expect(previous.vector, isNull);
      final created = session.selectedLayer!;
      expect(created.id, isNot(layerId));
      expect(created.kind, LayerKind.vector);
      expect(created.vector!.shape, isNull);
      expect(created.vector!.path.subpaths, hasLength(1));
      expect(session.addedVectors, hasLength(1));
      expect(session.calls, contains('addVector:path'));
      expect(session.calls, isNot(contains('appendShape:$layerId:rectangle')));
    },
  );

  testWidgets('outil Plume : trois taps puis Terminer crée un tracé ouvert', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    session.selectTool('pen');
    await tester.pump();

    final points = [
      const Offset(20, 20),
      const Offset(50, 20),
      const Offset(50, 50),
    ];
    for (final p in points) {
      await tester.tapAt(_screenOf(tester, p));
      await tester.pump(const Duration(milliseconds: 400));
    }
    expect(find.byKey(const ValueKey('pen-validate-path')), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('pen-validate-path')));
    await tester.pump();

    expect(session.addedVectors, hasLength(1));
    final data = session.addedVectors.single;
    expect(data.shape, isNull);
    expect(data.path.subpaths, hasLength(1));
    final subpath = data.path.subpaths.single;
    expect(subpath.closed, isFalse);
    expect(subpath.nodes, hasLength(3));
    for (var i = 0; i < points.length; i++) {
      expect(subpath.nodes[i].point.x, closeTo(points[i].dx, 2));
      expect(subpath.nodes[i].point.y, closeTo(points[i].dy, 2));
      expect(subpath.nodes[i].smooth, isFalse);
    }
    expect(data.fill, isNull);
    expect(data.stroke, isNotNull);
    expect(data.stroke!.width, closeTo(2, 0.01));
    expect((data.stroke!.colorArgb >> 24) & 0xFF, greaterThan(0));
  });

  testWidgets('outil Plume : taper près du premier nœud ferme le tracé', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    session.selectTool('pen');
    await tester.pump();
    await tester.tapAt(_screenOf(tester, const Offset(20, 20)));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.tapAt(_screenOf(tester, const Offset(55, 20)));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.tapAt(_screenOf(tester, const Offset(55, 55)));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.tapAt(_screenOf(tester, const Offset(20, 20)));
    await tester.pump();

    expect(session.addedVectors, hasLength(1));
    final subpath = session.addedVectors.single.path.subpaths.single;
    expect(subpath.closed, isTrue);
    expect(subpath.nodes, hasLength(3));
  });

  testWidgets(
    'outil Plume : un unique bouton Valider termine l’ébauche ouverte',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.selectTool('pen');
      await tester.pump();
      final validate = find.byKey(const ValueKey('pen-validate-path'));
      expect(validate, findsOneWidget);
      expect(tester.widget<PillButton>(validate).onTap, isNull);

      await tester.tapAt(_screenOf(tester, const Offset(25, 25)));
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tapAt(_screenOf(tester, const Offset(60, 25)));
      await tester.pump(const Duration(milliseconds: 400));

      expect(find.byKey(const ValueKey('pen-close-path')), findsNothing);
      final pill = find.byKey(const ValueKey('pen-validate-pill'));
      expect(pill, findsOneWidget);
      expect(
        find.descendant(of: pill, matching: find.byType(PillButton)),
        findsOneWidget,
      );
      expect(tester.widget<PillButton>(validate).onTap, isNotNull);
      await tester.tap(validate);
      await tester.pump();

      expect(session.addedVectors, hasLength(1));
      final subpath = session.addedVectors.single.path.subpaths.single;
      expect(subpath.closed, isFalse);
      expect(subpath.nodes, hasLength(2));
    },
  );

  testWidgets('outil Plume : glisser un nœud crée des poignées symétriques', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    session.selectTool('pen');
    await tester.pump();

    final gesture = await tester.startGesture(
      _screenOf(tester, const Offset(25, 25)),
    );
    await gesture.moveBy(const Offset(40, 0));
    await tester.pump();
    await gesture.up();
    await tester.pump(const Duration(milliseconds: 400));
    await tester.tapAt(_screenOf(tester, const Offset(60, 30)));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.tapAt(_screenOf(tester, const Offset(70, 60)));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.tap(find.byKey(const ValueKey('pen-validate-path')));
    await tester.pump();

    expect(session.addedVectors, hasLength(1));
    final nodes = session.addedVectors.single.path.subpaths.single.nodes;
    expect(nodes, hasLength(3));
    final first = nodes.first;
    expect(first.smooth, isTrue);
    expect(first.outHandle, isNotNull);
    expect(first.inHandle, isNotNull);
    expect(first.outHandle!.x, closeTo(40 / _fit(), 0.8));
    expect(first.outHandle!.y, closeTo(0, 0.8));
    expect(first.inHandle!.x, closeTo(-first.outHandle!.x, 0.001));
    expect(first.inHandle!.y, closeTo(-first.outHandle!.y, 0.001));
    expect(nodes[1].smooth, isFalse);
  });

  testWidgets('outil Plume : le mode Forme ajoute un remplissage visible', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    session.selectTool('pen');
    session.setChoice('tool:pen', 'mode', 'Forme');
    await tester.pump();
    await tester.tapAt(_screenOf(tester, const Offset(20, 20)));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.tapAt(_screenOf(tester, const Offset(60, 20)));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.tapAt(_screenOf(tester, const Offset(40, 55)));
    await tester.pump(const Duration(milliseconds: 400));
    // Fermeture de la forme directement sur le canevas, au premier nœud.
    await tester.tapAt(_screenOf(tester, const Offset(20, 20)));
    await tester.pump();

    final data = session.addedVectors.single;
    expect(data.fill, isNotNull);
    expect((data.fill!.colorArgb >> 24) & 0xFF, greaterThan(0));
    expect(data.path.subpaths.single.closed, isTrue);
  });

  testWidgets(
    'outil Plume : dessine un nouveau tracé même avec un tracé existant sélectionné',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
      );
      final existingId = session.selectedLayer!.id;
      final addedBefore = session.addedVectors.length;
      session.selectTool('pen');
      await tester.pump();

      await tester.tapAt(_screenOf(tester, const Offset(60, 60)));
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tapAt(_screenOf(tester, const Offset(80, 60)));
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tap(find.byKey(const ValueKey('pen-validate-path')));
      await tester.pump();

      expect(session.addedVectors.length, addedBefore + 1);
      expect(session.selectedLayer!.id, isNot(existingId));
      expect(session.selectedLayer!.vector!.path.subpaths, hasLength(1));
      final existing = session.layers.firstWhere((l) => l.id == existingId);
      expect(existing.vector!.path.subpaths, hasLength(1));
    },
  );

  testWidgets(
    'outil Plume (édition de nœuds) : glisser une ancre déplace le point et met à jour',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
      );
      final layerId = session.selectedLayer!.id;
      session.selectTool('pen');
      await tester.pump();

      final gesture = await tester.startGesture(
        _screenOf(tester, const Offset(20, 20)),
      );
      await gesture.moveBy(Offset(10 * _fit(), 5 * _fit()));
      await tester.pump();
      await gesture.up();
      await tester.pump();

      expect(session.updatedVectorIds, contains(layerId));
      final layer = session.layers.firstWhere((l) => l.id == layerId);
      final moved = layer.vector!.path.subpaths.single.nodes.first.point;
      expect(moved.x, closeTo(30, 1));
      expect(moved.y, closeTo(25, 1));
    },
  );

  testWidgets(
    'outil Plume (édition de nœuds) : le magnétisme aimante l\'ancre sur les repères',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
      );
      final layerId = session.selectedLayer!.id;
      session.selectTool('pen');
      await tester.pump();

      final start = _screenOf(tester, const Offset(20, 20));
      final end = _screenOf(tester, const Offset(34, 33));
      final gesture = await tester.startGesture(start);
      await gesture.moveBy(end - start);
      await tester.pump();
      await gesture.up();
      await tester.pump();

      final layer = session.layers.firstWhere((l) => l.id == layerId);
      final moved = layer.vector!.path.subpaths.single.nodes.first.point;
      expect(moved.x, closeTo(100 / 3, 0.05));
      expect(moved.y, closeTo(100 / 3, 0.05));
    },
  );

  testWidgets(
    'outil Plume (édition de nœuds) : le magnétisme aimante un nœud sur l\'ancre d\'un autre tracé',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(10, 10),
          VectorPointData(90, 10),
          VectorPointData(60, 42),
          VectorPointData(90, 90),
          VectorPointData(10, 90),
        ]),
        name: 'A',
      );
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
        name: 'B',
      );
      final layerId = session.selectedLayer!.id;
      session.selectTool('pen');
      await tester.pump();

      final start = _screenOf(tester, const Offset(20, 20));
      final end = _screenOf(tester, const Offset(61, 41));
      final gesture = await tester.startGesture(start);
      await gesture.moveBy(end - start);
      await tester.pump();
      await gesture.up();
      await tester.pump();

      final layer = session.layers.firstWhere((l) => l.id == layerId);
      final moved = layer.vector!.path.subpaths.single.nodes.first.point;
      expect(moved.x, closeTo(60, 0.05));
      expect(moved.y, closeTo(42, 0.05));
    },
  );

  testWidgets(
    'outil Plume (édition de nœuds) : sans magnétisme l\'ancre reste au pointeur',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.toggleSnap();
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
      );
      final layerId = session.selectedLayer!.id;
      session.selectTool('pen');
      await tester.pump();

      final start = _screenOf(tester, const Offset(20, 20));
      final end = _screenOf(tester, const Offset(34, 33));
      final gesture = await tester.startGesture(start);
      await gesture.moveBy(end - start);
      await tester.pump();
      await gesture.up();
      await tester.pump();

      final layer = session.layers.firstWhere((l) => l.id == layerId);
      final moved = layer.vector!.path.subpaths.single.nodes.first.point;
      expect(moved.x, closeTo(34, 0.5));
      expect(moved.y, closeTo(33, 0.5));
    },
  );

  testWidgets(
    'outil Plume (édition de nœuds) après déplacement : points et glissement suivent la transformation',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
      );
      final layerId = session.selectedLayer!.id;
      // Déplace la forme avec l'outil Disposition (translation +30, +10).
      session.beginLayerTransform(layerId);
      session.updateLayerTransform(layerId, 30, 10);
      session.endLayerTransform();
      // Ce test vérifie la conversion de repère, pas l'aimantation.
      session.toggleSnap();
      session.selectTool('pen');
      await tester.pump();

      // Le premier point est désormais affiché à (50, 30) : le toucher à cette
      // position doit sélectionner le bon nœud.
      await tester.tapAt(_screenOf(tester, const Offset(50, 30)));
      await tester.pump();
      expect(selectedNodeRef.value, const NodeRef(0, 0));

      // Le glisser est converti en coordonnées locales du calque.
      final gesture = await tester.startGesture(
        _screenOf(tester, const Offset(50, 30)),
      );
      await gesture.moveBy(Offset(10 * _fit(), 5 * _fit()));
      await tester.pump();
      await gesture.up();
      await tester.pump();

      final layer = session.layers.firstWhere((l) => l.id == layerId);
      final moved = layer.vector!.path.subpaths.single.nodes.first.point;
      expect(moved.x, closeTo(30, 1));
      expect(moved.y, closeTo(25, 1));
    },
  );

  testWidgets(
    'outil Plume (édition de nœuds) : éditer une forme paramétrique la convertit en tracé libre',
    (tester) async {
      final session = await _pumpCanvas(tester);
      penShapeMode.value = true;
      session.selectTool('pen');
      await tester.pump();
      await _dragDoc(tester, const Offset(20, 20), const Offset(60, 60));
      final layerId = session.selectedLayer!.id;
      expect(session.selectedLayer!.vector!.shape, isNull);
      expect(session.selectedLayer!.vector!.path.subpaths, isNotEmpty);

      penShapeMode.value = false;
      await tester.pump();
      await _dragDoc(tester, const Offset(20, 20), const Offset(30, 30));

      final layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.shape, isNull);
      final moved = layer.vector!.path.subpaths.single.nodes.first.point;
      expect(moved.x, closeTo(30, 1));
      expect(moved.y, closeTo(30, 1));
    },
  );

  test('layerWorldTransform compose la transformation des groupes parents', () {
    final group = PixelityLayer(
      id: 'g',
      name: 'Groupe',
      kind: LayerKind.group,
      transform: const LayerTransform(a: 2, d: 2, e: 10),
    );
    final child = PixelityLayer(
      id: 'c',
      name: 'Enfant',
      kind: LayerKind.vector,
      depth: 1,
      transform: const LayerTransform(e: 5, f: 5),
    );
    final world = layerWorldTransform([group, child], 'c');
    final origin = world.applyPoint(Offset.zero);
    expect(origin.dx, closeTo(20, 1e-6));
    expect(origin.dy, closeTo(10, 1e-6));
  });

  testWidgets(
    'outil Plume (édition de nœuds) : un clic avec micro-mouvement sélectionne sans déplacer',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
      );
      final layerId = session.selectedLayer!.id;
      session.selectTool('pen');
      await tester.pump();

      final gesture = await tester.startGesture(
        _screenOf(tester, const Offset(50, 20)),
      );
      // Sous le seuil de 4 dp : doit rester un clic de sélection.
      await gesture.moveBy(const Offset(1, 1));
      await tester.pump();
      await gesture.up();
      await tester.pump();

      expect(selectedNodeRef.value, const NodeRef(0, 1));
      final layer = session.layers.firstWhere((l) => l.id == layerId);
      final node = layer.vector!.path.subpaths.single.nodes[1];
      expect(node.point.x, closeTo(50, 0.01));
      expect(node.point.y, closeTo(20, 0.01));
      expect(session.updatedVectorIds, isEmpty);
    },
  );

  testWidgets(
    'outil Plume : le remplissage vient de tool:pen/fill, pas de tool:shape/fill',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.setNumber('tool:shape', 'fill', 0xFFFF0000);
      session.setNumber('tool:pen', 'fill', 0xFF0000FF);
      session.selectTool('pen');
      await tester.pump();
      await tester.tapAt(_screenOf(tester, const Offset(20, 20)));
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tapAt(_screenOf(tester, const Offset(60, 20)));
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tapAt(_screenOf(tester, const Offset(40, 55)));
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tapAt(_screenOf(tester, const Offset(20, 20)));
      await tester.pump();

      expect(session.addedVectors, hasLength(1));
      final fill = session.addedVectors.single.fill;
      expect(fill, isNotNull);
      expect(fill!.colorArgb, 0xFF0000FF);
    },
  );

  testWidgets(
    'outil Plume : le tracé utilise le remplissage dégradé de tool:pen',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.setNumber('tool:shape', 'fill', 0xFFFF0000);
      session.setNumber('tool:pen', 'fill', 0xFF0000FF);
      session.setPenFillGradient(
        const ShapeFillGradientData(
          kind: 'linear',
          stops: [
            GradientStopData(0, 0xFF00FF00),
            GradientStopData(1, 0xFF0000FF),
          ],
        ),
      );
      session.selectTool('pen');
      await tester.pump();

      await tester.tapAt(_screenOf(tester, const Offset(20, 20)));
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tapAt(_screenOf(tester, const Offset(60, 20)));
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tapAt(_screenOf(tester, const Offset(40, 55)));
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tapAt(_screenOf(tester, const Offset(20, 20)));
      await tester.pump();

      expect(session.addedVectors, hasLength(1));
      final fill = session.addedVectors.single.fill;
      expect(fill, isNotNull);
      expect(fill!.kind, 'linear');
      expect(fill.stops.first.colorArgb, 0xFF00FF00);
      expect(fill.stops.last.colorArgb, 0xFF0000FF);
      expect(session.shapeFillGradient, isNull);
    },
  );

  testWidgets(
    'outil Plume (édition de nœuds) : double-tap sur une ancre bascule lissage',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
      );
      final layerId = session.selectedLayer!.id;
      session.selectTool('pen');
      await tester.pump();

      final pos = _screenOf(tester, const Offset(50, 20));
      await tester.tapAt(pos);
      await tester.pump(const Duration(milliseconds: 80));
      await tester.tapAt(pos);
      await tester.pump();

      final layer = session.layers.firstWhere((l) => l.id == layerId);
      final node = layer.vector!.path.subpaths.single.nodes[1];
      expect(node.smooth, isTrue);
      expect(node.inHandle, isNotNull);
      expect(node.outHandle, isNotNull);
      expect(node.inHandle!.x, closeTo(-node.outHandle!.x, 0.001));
      expect(node.inHandle!.y, closeTo(-node.outHandle!.y, 0.001));
      expect(session.updatedVectorIds, contains(layerId));
    },
  );

  testWidgets(
    'outil Plume (édition de nœuds) : supprimer le nœud sélectionné depuis le panneau',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
      );
      final layerId = session.selectedLayer!.id;
      session.selectTool('pen');
      await tester.pump();

      // Sélectionne le nœud du milieu.
      await tester.tapAt(_screenOf(tester, const Offset(50, 20)));
      await tester.pump();
      expect(selectedNodeRef.value, const NodeRef(0, 1));

      await _pumpNodesPill(tester, session);
      final deleteButton = find.byKey(const ValueKey('vector-node-delete'));
      expect(deleteButton, findsOneWidget);
      await tester.ensureVisible(deleteButton);
      await tester.tap(deleteButton);
      await tester.pump();

      final layer = session.layers.firstWhere((l) => l.id == layerId);
      final nodes = layer.vector!.path.subpaths.single.nodes;
      expect(nodes, hasLength(2));
      expect(nodes.first.point.x, closeTo(20, 0.01));
      expect(nodes.last.point.x, closeTo(50, 0.01));
      expect(session.updatedVectorIds, contains(layerId));
    },
  );

  testWidgets(
    'outil Plume (édition de nœuds) : ajouter un nœud au milieu du segment sélectionné',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
      );
      final layerId = session.selectedLayer!.id;
      session.selectTool('pen');
      await tester.pump();
      await tester.tapAt(_screenOf(tester, const Offset(20, 20)));
      await tester.pump();
      expect(selectedNodeRef.value, const NodeRef(0, 0));

      await _pumpNodesPill(tester, session);
      final addButton = find.byKey(const ValueKey('vector-node-add'));
      expect(addButton, findsOneWidget);
      await tester.ensureVisible(addButton);
      await tester.tap(addButton);
      await tester.pump();

      final layer = session.layers.firstWhere((l) => l.id == layerId);
      final nodes = layer.vector!.path.subpaths.single.nodes;
      expect(nodes, hasLength(4));
      expect(nodes[1].point.x, closeTo(35, 0.1));
      expect(nodes[1].point.y, closeTo(20, 0.1));
    },
  );

  testWidgets(
    'opérations booléennes : Union entre calques vectoriels empilés',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(10, 10),
          VectorPointData(40, 10),
          VectorPointData(40, 40),
        ]),
      );
      final belowId = session.selectedLayer!.id;
      final rasterId = session.layers
          .firstWhere((l) => l.kind == LayerKind.raster)
          .id;
      session.selectLayer(rasterId);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(30, 30),
          VectorPointData(70, 30),
          VectorPointData(70, 70),
        ]),
      );
      final baseId = session.selectedLayer!.id;
      expect(session.layers.indexWhere((l) => l.id == baseId), 0);
      expect(session.layers.indexWhere((l) => l.id == belowId), 1);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: BottomShapeBooleanControls(session: session),
            ),
          ),
        ),
      );
      await tester.pump();
      final unionButton = find.byKey(const ValueKey('vector-boolean-union'));
      expect(unionButton, findsOneWidget);
      await tester.ensureVisible(unionButton);
      await tester.tap(unionButton);
      await tester.pump();

      // Le calque du dessous reçoit le résultat ; celui du dessus est retiré.
      expect(session.calls, contains('boolean:$belowId,$baseId,union'));
      expect(session.layers.any((l) => l.id == baseId), isFalse);
      final resultLayer = session.layers.firstWhere((l) => l.id == belowId);
      expect(resultLayer.vector!.path.subpaths.length, 2);
    },
  );

  testWidgets('outil Texte : un tap crée un calque texte positionné et stylé', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    session.selectTool('text');
    session.setChoice('tool:text', 'font', 'JetBrains Mono');
    session.setNumber('tool:text', 'size', 72);
    session.setChoice('tool:text', 'weight', 'Bold');
    session.setChoice('tool:text', 'align', 'Centré');
    session.setNumber('tool:text', 'color', 0xFFABCDEF);
    await tester.pump();

    await tester.tapAt(_screenOf(tester, const Offset(25, 40)));
    await tester.pump();

    expect(session.addedTexts, hasLength(1));
    final layer = session.selectedLayer!;
    expect(layer.kind, LayerKind.text);
    final text = layer.text!;
    expect(text.content, 'Texte');
    expect(text.x, closeTo(25, 1.5));
    expect(text.y, closeTo(40, 1.5));
    expect(text.fontFamily, 'JetBrains Mono');
    expect(text.fontSize, closeTo(72, 0.01));
    expect(text.fontWeight, 700);
    expect(text.align, 'center');
    expect(text.colorArgb, 0xFFABCDEF);
  });
}
