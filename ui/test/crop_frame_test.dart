import 'package:flutter_test/flutter_test.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

/// Session de test qui enregistre les recadrages appliqués par le canevas.
class _RecordingSession extends MockSession {
  final List<String> calls = [];

  @override
  bool get usesRustCore => true;

  @override
  void cropLayers({
    required double x,
    required double y,
    required double width,
    required double height,
  }) => calls.add(
    'layers:${x.toStringAsFixed(1)},${y.toStringAsFixed(1)},'
    '${width.toStringAsFixed(1)},${height.toStringAsFixed(1)}',
  );
}

({double x, double y, double width, double height}) _parseCrop(String call) {
  final parts = call.substring(7).split(',').map(double.parse).toList();
  return (x: parts[0], y: parts[1], width: parts[2], height: parts[3]);
}

void main() {
  test('cropLayers coupe le tracé d\'une forme vectorielle sans masque', () {
    final session = MockSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Vecteur', width: 100, height: 100),
    );
    session.addVectorLayer(
      const VectorData(
        path: VectorPathData([
          SubpathData(
            nodes: [
              PathNodeData(point: VectorPointData(10, 10)),
              PathNodeData(point: VectorPointData(90, 10)),
              PathNodeData(point: VectorPointData(90, 80)),
              PathNodeData(point: VectorPointData(10, 80)),
            ],
            closed: true,
          ),
        ]),
        fill: FillData.solid(0xFFFF0000),
      ),
      name: 'Rectangle',
    );
    final id = session.selectedLayer!.id;
    session.cropLayers(x: 0, y: 0, width: 50, height: 100);
    final layer = session.layers.firstWhere((l) => l.id == id);
    expect(layer.hasMask, isFalse);
    expect(layer.vector!.shape, isNull);
    final nodes = layer.vector!.path.subpaths.single.nodes;
    expect(nodes, hasLength(4));
    expect(nodes.every((n) => n.point.x <= 50.0 + 1e-3), isTrue);
    final cuts =
        nodes
            .where((n) => (n.point.x - 50.0).abs() < 1e-3)
            .map((n) => n.point.y)
            .toList()
          ..sort();
    expect(cuts, hasLength(2));
    expect(cuts.first, closeTo(10, 1e-3));
    expect(cuts.last, closeTo(80, 1e-3));
  });

  test('cropLayers cible le calque sélectionné', () {
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-bg');
    session.cropLayers(x: 0, y: 0, width: 10, height: 10);
    expect(
      session.layers.firstWhere((layer) => layer.id == 'l-bg').hasMask,
      isFalse,
    );
    expect(
      session.layers.firstWhere((layer) => layer.id == 'l-title').hasMask,
      isFalse,
    );
    expect(session.history.last.label, 'Rogner — Arrière-plan');
  });

  const size = Size(400, 400);

  Future<({_RecordingSession session, ValueNotifier<int> validate})> pump(
    WidgetTester tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = size;
    addTearDown(tester.view.reset);
    final session = _RecordingSession();
    addTearDown(session.dispose);
    final validate = ValueNotifier<int>(0);
    addTearDown(validate.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Test', width: 100, height: 100),
    );
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: CanvasPane(
            session: session,
            zoom: CanvasZoom(),
            cropValidation: validate,
          ),
        ),
      ),
    );
    await tester.pump();
    return (session: session, validate: validate);
  }

  // Le document 100×100 est affiché à 3,44 px par pixel document, centré
  // (marge de 28 px) dans un canevas de 400×400.
  Offset screenOf(WidgetTester tester, Offset doc) {
    final origin = tester.getTopLeft(find.byType(CanvasPane));
    return origin + Offset(28 + doc.dx * 3.44, 28 + doc.dy * 3.44);
  }

  testWidgets(
    'le recadrage affiche un cadre par défaut redimensionnable par sa poignée',
    (tester) async {
      final ctx = await pump(tester);
      final session = ctx.session;
      session.selectTool('crop');
      await tester.pump();

      // Le cadre par défaut couvre tout le contenu : on redimensionne par le
      // coin inférieur droit.
      await tester.dragFrom(
        screenOf(tester, const Offset(100, 100)),
        const Offset(-100, -100),
      );
      await tester.pump(const Duration(milliseconds: 500));
      // Le cadre reste manipulable tant que le bouton vert n'est pas validé.
      expect(session.calls, isEmpty);

      ctx.validate.value++;
      await tester.pump();
      expect(session.calls, hasLength(1));
      expect(session.activeToolId, 'hand');
      final rect = _parseCrop(session.calls.single);
      expect(rect.x, closeTo(0, 0.5));
      expect(rect.y, closeTo(0, 0.5));
      expect(rect.width, closeTo(71, 2));
      expect(rect.height, closeTo(71, 2));
    },
  );

  testWidgets(
    'le cadre par défaut enveloppe le calque sélectionné et ne peut pas en sortir',
    (tester) async {
      final ctx = await pump(tester);
      final session = ctx.session;
      final layer = session.layers.first;
      layer.boundsX = 20;
      layer.boundsY = 10;
      layer.width = 40;
      layer.height = 30;
      session.selectTool('crop');
      await tester.pump();

      // Tenter d'agrandir depuis le coin inférieur droit au-delà du calque :
      // le cadre reste égal aux bornes du calque.
      final corner = screenOf(tester, const Offset(60, 40));
      await tester.dragFrom(corner, const Offset(120, 120));
      await tester.pump(const Duration(milliseconds: 200));
      expect(session.calls, isEmpty);

      ctx.validate.value++;
      await tester.pump();
      expect(
        session.calls,
        isEmpty,
        reason: 'le cadre n\'a pas dépassé les bornes du calque',
      );
      expect(session.activeToolId, 'hand');
    },
  );

  testWidgets(
    'le cadre de rognage reste contraint dans le calque sélectionné',
    (tester) async {
      final ctx = await pump(tester);
      final session = ctx.session;
      final layer = session.layers.first;
      layer.boundsX = 20;
      layer.boundsY = 10;
      layer.width = 40;
      layer.height = 30;
      session.selectTool('crop');
      await tester.pump();

      // Réduit le cadre à 30×22 depuis le coin inférieur droit.
      final corner = screenOf(tester, const Offset(60, 40));
      final shrunk = screenOf(tester, const Offset(50, 32));
      await tester.dragFrom(corner, shrunk - corner);
      await tester.pump(const Duration(milliseconds: 200));
      expect(session.calls, isEmpty);

      // Tente de déplacer le cadre hors du calque : il bute sur le bord.
      final inside = screenOf(tester, const Offset(35, 21));
      await tester.dragFrom(inside, const Offset(200, 200));
      await tester.pump(const Duration(milliseconds: 200));
      expect(session.calls, isEmpty);

      ctx.validate.value++;
      await tester.pump();
      expect(session.calls, hasLength(1));
      final rect = _parseCrop(session.calls.single);
      expect(rect.x, closeTo(30, 2));
      expect(rect.y, closeTo(18, 2));
      expect(rect.width, closeTo(30, 2));
      expect(rect.height, closeTo(22, 2));
      expect(rect.x, greaterThanOrEqualTo(20 - 0.5));
      expect(rect.y, greaterThanOrEqualTo(10 - 0.5));
      expect(rect.x + rect.width, lessThanOrEqualTo(60 + 0.5));
      expect(rect.y + rect.height, lessThanOrEqualTo(40 + 0.5));
    },
  );

  testWidgets('le ratio ajuste le cadre à l\'intérieur du calque sélectionné', (
    tester,
  ) async {
    final ctx = await pump(tester);
    final session = ctx.session;
    final layer = session.layers.first;
    layer.boundsX = 20;
    layer.boundsY = 10;
    layer.width = 40;
    layer.height = 30;
    session.selectTool('crop');
    session.setChoice('tool:crop', 'ratio', '16:9');
    await tester.pump();

    ctx.validate.value++;
    await tester.pump();
    expect(session.calls, hasLength(1));
    final rect = _parseCrop(session.calls.single);
    expect(rect.x, closeTo(20, 0.5));
    expect(rect.y, closeTo(13.75, 0.5));
    expect(rect.width, closeTo(40, 0.5));
    expect(rect.height, closeTo(22.5, 0.5));
    expect(rect.width / rect.height, closeTo(16 / 9, 0.02));
  });

  testWidgets(
    'le cadre redimensionné peut être déplacé et un glissement extérieur ne crée plus de zone',
    (tester) async {
      final ctx = await pump(tester);
      final session = ctx.session;
      session.selectTool('crop');
      await tester.pump();

      // Réduit le cadre à environ 71×71 depuis le coin inférieur droit.
      await tester.dragFrom(
        screenOf(tester, const Offset(100, 100)),
        const Offset(-100, -100),
      );
      await tester.pump(const Duration(milliseconds: 200));
      expect(session.calls, isEmpty);

      // Déplace le cadre en le saisissant à l'intérieur.
      await tester.dragFrom(
        screenOf(tester, const Offset(30, 30)),
        const Offset(60, 30),
      );
      await tester.pump(const Duration(milliseconds: 200));
      expect(session.calls, isEmpty);

      // Un glissement démarré hors du cadre ne dessine plus de nouveau
      // rectangle de recadrage en un geste.
      await tester.dragFrom(
        screenOf(tester, const Offset(92, 92)),
        const Offset(-30, -30),
      );
      await tester.pump(const Duration(milliseconds: 200));
      expect(session.calls, isEmpty);

      ctx.validate.value++;
      await tester.pump();
      expect(session.calls, hasLength(1));
      final moved = _parseCrop(session.calls.single);
      expect(moved.x, closeTo(17.4, 2));
      expect(moved.y, closeTo(8.7, 2));
      expect(moved.width, closeTo(71, 2));
      expect(moved.height, closeTo(71, 2));
    },
  );

  testWidgets('quitter l\'outil sans valider n\'applique pas la modification', (
    tester,
  ) async {
    final ctx = await pump(tester);
    final session = ctx.session;
    session.selectTool('crop');
    await tester.pump();

    await tester.dragFrom(
      screenOf(tester, const Offset(100, 100)),
      const Offset(-100, -100),
    );
    await tester.pump(const Duration(milliseconds: 200));
    expect(session.calls, isEmpty);

    session.selectTool('hand');
    await tester.pump();
    expect(session.calls, isEmpty);
    expect(session.activeToolId, 'hand');
  });

  testWidgets('le redimensionnement respecte le ratio sélectionné', (
    tester,
  ) async {
    final ctx = await pump(tester);
    final session = ctx.session;
    session.selectTool('crop');
    session.setChoice('tool:crop', 'ratio', '16:9');
    await tester.pump();

    // Le cadre 16:9 occupe déjà toute la largeur (hauteur 56.25) : on
    // redimensionne depuis son coin inférieur droit.
    await tester.dragFrom(
      screenOf(tester, const Offset(100, 78.125)),
      const Offset(-70, -62),
    );
    await tester.pump(const Duration(milliseconds: 500));
    expect(session.calls, isEmpty);

    ctx.validate.value++;
    await tester.pump();
    expect(session.calls, hasLength(1));
    final rect = _parseCrop(session.calls.single);
    expect(rect.width / rect.height, closeTo(16 / 9, 0.03));
    expect(rect.width, closeTo(80, 3));
  });

  testWidgets(
    'à l\'ouverture, le cadre reprend immédiatement le ratio mémorisé',
    (tester) async {
      final ctx = await pump(tester);
      final session = ctx.session;
      session.setChoice('tool:crop', 'ratio', '16:9');
      session.selectTool('crop');
      await tester.pump();
      expect(session.calls, isEmpty);

      ctx.validate.value++;
      await tester.pump();
      expect(session.calls, hasLength(1));
      final rect = _parseCrop(session.calls.single);
      expect(rect.width / rect.height, closeTo(16 / 9, 0.02));
      expect(rect.x, closeTo(0, 0.2));
      expect(rect.y, closeTo(21.9, 0.3));
      expect(rect.width, closeTo(100, 0.2));
      expect(rect.height, closeTo(56.25, 0.3));
    },
  );

  testWidgets(
    'changer de ratio repart des bornes complètes du calque, pas du cadre précédent',
    (tester) async {
      final ctx = await pump(tester);
      final session = ctx.session;
      session.selectTool('crop');
      await tester.pump();

      // 16:9 réduit la hauteur du cadre à 56,25 dans un document 100×100.
      session.setChoice('tool:crop', 'ratio', '16:9');
      await tester.pump();
      expect(session.calls, isEmpty);

      // Passer en 4:3 doit repartir des 100×100 complets (cadre 100×75),
      // et non rester enfermé dans l'ancien cadre 16:9 (75×56,25).
      session.setChoice('tool:crop', 'ratio', '4:3');
      await tester.pump();
      ctx.validate.value++;
      await tester.pump();
      expect(session.calls, hasLength(1));
      final rect = _parseCrop(session.calls.single);
      expect(rect.x, closeTo(0, 0.5));
      expect(rect.y, closeTo(12.5, 0.5));
      expect(rect.width, closeTo(100, 0.5));
      expect(rect.height, closeTo(75, 0.5));
    },
  );

  testWidgets('changer de ratio actualise le cadre sans toucher de poignée', (
    tester,
  ) async {
    final ctx = await pump(tester);
    final session = ctx.session;
    session.selectTool('crop');
    await tester.pump();
    expect(session.calls, isEmpty);

    session.setChoice('tool:crop', 'ratio', '16:9');
    await tester.pump();
    ctx.validate.value++;
    await tester.pump();
    expect(session.calls, hasLength(1));
    final rect = _parseCrop(session.calls.single);
    expect(rect.width / rect.height, closeTo(16 / 9, 0.02));
    expect(rect.x, closeTo(0, 0.2));
    expect(rect.y, closeTo(21.9, 0.3));
    expect(rect.width, closeTo(100, 0.2));
    expect(rect.height, closeTo(56.25, 0.3));
  });
}
