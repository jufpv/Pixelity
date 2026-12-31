import 'dart:math' as math;

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

/// Session locale avec les gestes canevas du cœur activés.
class _InteractiveMockSession extends MockSession {
  final List<String> selections = [];
  int transformUpdates = 0;

  @override
  bool get usesRustCore => true;

  @override
  void updateLayerTransform(String id, double dx, double dy) {
    transformUpdates++;
    super.updateLayerTransform(id, dx, dy);
  }

  @override
  void selectRectangle({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) {
    selections.add(
      'rect:${x.round()},${y.round()},${width.round()},${height.round()}:$mode',
    );
    super.selectRectangle(
      x: x,
      y: y,
      width: width,
      height: height,
      feather: feather,
      mode: mode,
      antialias: antialias,
    );
  }
}

/// Simule un cœur lent : les mises à jour de redimensionnement texte ne
/// mettent pas à jour le calque avant la fin du geste.
class _DeferredTextResizeSession extends _InteractiveMockSession {
  int resizeUpdates = 0;

  @override
  void updateTextFrameResize(
    String id, {
    required double x,
    required double y,
    required double width,
    required double height,
  }) {
    resizeUpdates++;
  }
}

void main() {
  Future<_InteractiveMockSession> pump(WidgetTester tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 400);
    addTearDown(tester.view.reset);
    final session = _InteractiveMockSession();
    addTearDown(session.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: CanvasPane(session: session, zoom: CanvasZoom()),
        ),
      ),
    );
    await tester.pump();
    return session;
  }

  testWidgets(
    'avec Disposition, un clic sur un autre calque n\'a aucun effet',
    (tester) async {
      final session = await pump(tester);
      // Par défaut le premier calque (Titre) est sélectionné.
      expect(session.selectedLayer?.id, 'l-title');
      session.selectTool('arrange');
      await tester.pump();

      await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
      await tester.pump(const Duration(milliseconds: 400));

      expect(session.selectedLayer?.id, 'l-title');
      final background = session.layers.firstWhere((l) => l.id == 'l-bg');
      expect(background.transform, LayerTransform.identity);
    },
  );

  testWidgets(
    'l\'outil Disposition déplace l\'Arrière-plan sélectionné au glissement',
    (tester) async {
      final session = await pump(tester);
      session.selectLayer('l-bg');
      session.selectTool('arrange');
      await tester.pump();
      final center = tester.getCenter(find.byType(CanvasPane));

      await tester.dragFrom(center, const Offset(40, 20));
      await tester.pumpAndSettle();

      expect(session.selectedLayer?.id, 'l-bg');
      final background = session.layers.firstWhere((l) => l.id == 'l-bg');
      expect(background.transform.e, greaterThan(0));
      expect(background.transform.f, greaterThan(0));
      expect(session.history.last.label, 'Déplacer — Arrière-plan');
    },
  );

  testWidgets('le calque suit le pointeur pendant le geste', (tester) async {
    final session = await pump(tester);
    session.selectLayer('l-bg');
    session.selectTool('arrange');
    await tester.pump();
    final center = tester.getCenter(find.byType(CanvasPane));

    final gesture = await tester.startGesture(center);
    await gesture.moveBy(const Offset(40, 20));
    await tester.pump();
    // Le cœur reçoit le déplacement dès le mouvement du pointeur.
    expect(session.transformUpdates, greaterThan(0));
    final during = session.layers.firstWhere((l) => l.id == 'l-bg');
    expect(during.transform.e, greaterThan(0));
    expect(during.transform.f, greaterThan(0));

    await gesture.up();
    await tester.pumpAndSettle();
    final background = session.layers.firstWhere((l) => l.id == 'l-bg');
    expect(background.transform.e, greaterThan(0));
    expect(background.transform.f, greaterThan(0));
    expect(session.history.last.label, 'Déplacer — Arrière-plan');
  });

  testWidgets(
    'un calque verrouillé n\'est pas déplacé par l\'outil Disposition',
    (tester) async {
      final session = await pump(tester);
      session.selectLayer('l-bg');
      session.toggleLayerLock('l-bg');
      session.selectTool('arrange');
      await tester.pump();

      await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
      await tester.pump(const Duration(milliseconds: 400));

      expect(session.selectedLayer?.id, 'l-bg');
      final background = session.layers.firstWhere((l) => l.id == 'l-bg');
      expect(background.transform, LayerTransform.identity);
    },
  );
  Future<_InteractiveMockSession> pumpWithRect(WidgetTester tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 400);
    addTearDown(tester.view.reset);
    final session = _InteractiveMockSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Test', width: 100, height: 100),
    );
    session.addVectorLayer(
      const VectorData(
        path: VectorPathData([
          SubpathData(
            nodes: [
              PathNodeData(point: VectorPointData(20, 20)),
              PathNodeData(point: VectorPointData(80, 20)),
              PathNodeData(point: VectorPointData(80, 60)),
              PathNodeData(point: VectorPointData(20, 60)),
            ],
            closed: true,
          ),
        ]),
      ),
      name: 'Rect',
    );
    session.selectTool('arrange');
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: CanvasPane(session: session, zoom: CanvasZoom()),
        ),
      ),
    );
    await tester.pump();
    return session;
  }

  Offset screenOf(WidgetTester tester, Offset doc) {
    final origin = tester.getTopLeft(find.byType(CanvasPane));
    return origin + Offset(28 + doc.dx * 3.44, 28 + doc.dy * 3.44);
  }

  /// Deux rectangles vectoriels dont l'union couvre [10,50] × [10,60].
  Future<(_InteractiveMockSession, String, String)> pumpWithTwoRects(
    WidgetTester tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 400);
    addTearDown(tester.view.reset);
    final session = _InteractiveMockSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Test', width: 100, height: 100),
    );
    session.addVectorLayer(
      const VectorData(
        path: VectorPathData([
          SubpathData(
            nodes: [
              PathNodeData(point: VectorPointData(10, 10)),
              PathNodeData(point: VectorPointData(40, 10)),
              PathNodeData(point: VectorPointData(40, 30)),
              PathNodeData(point: VectorPointData(10, 30)),
            ],
            closed: true,
          ),
        ]),
      ),
      name: 'A',
    );
    final first = session.selectedLayer!.id;
    session.addVectorLayer(
      const VectorData(
        path: VectorPathData([
          SubpathData(
            nodes: [
              PathNodeData(point: VectorPointData(20, 40)),
              PathNodeData(point: VectorPointData(50, 40)),
              PathNodeData(point: VectorPointData(50, 60)),
              PathNodeData(point: VectorPointData(20, 60)),
            ],
            closed: true,
          ),
        ]),
      ),
      name: 'B',
    );
    final second = session.selectedLayer!.id;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: CanvasPane(session: session, zoom: CanvasZoom()),
        ),
      ),
    );
    await tester.pump();
    return (session, first, second);
  }

  testWidgets(
    'Disposition redimensionne ensemble tous les calques sélectionnés',
    (tester) async {
      final (session, first, second) = await pumpWithTwoRects(tester);
      session.selectLayers({first, second}, primary: first);
      session.selectTool('arrange');
      await tester.pump();

      final handle = screenOf(tester, const Offset(50, 35));
      final target = screenOf(tester, const Offset(30, 35));
      final historyBefore = session.history.length;
      await tester.dragFrom(handle, target - handle);
      await tester.pumpAndSettle();

      for (final id in [first, second]) {
        final layer = session.layers.firstWhere((l) => l.id == id);
        expect(layer.transform.a, closeTo(0.5, 0.02), reason: id);
        expect(layer.transform.d, closeTo(1, 0.01), reason: id);
        expect(layer.transform.e, closeTo(5, 0.1), reason: id);
        expect(layer.transform.f, closeTo(0, 0.1), reason: id);
      }
      expect(session.history.length, historyBefore + 1);
      expect(session.history.last.label, 'Transformer — 2 calques');
    },
  );

  testWidgets(
    'Disposition redimensionne une sélection dont un calque est déjà déplacé',
    (tester) async {
      final (session, first, second) = await pumpWithTwoRects(tester);
      session.setLayerTransform(first, const LayerTransform(e: 10));
      session.selectLayers({first, second}, primary: first);
      if (session.snapEnabled) session.toggleSnap();
      session.selectTool('arrange');
      await tester.pump();

      // L'union tient compte de la translation du premier calque : x 20..50.
      final handle = screenOf(tester, const Offset(50, 35));
      final target = screenOf(tester, const Offset(35, 35));
      await tester.dragFrom(handle, target - handle);
      await tester.pumpAndSettle();

      final moved = session.layers.firstWhere((layer) => layer.id == first);
      expect(moved.transform.a, closeTo(0.5, 0.02));
      expect(moved.transform.d, closeTo(1, 0.01));
      expect(moved.transform.e, closeTo(15, 0.1));
      expect(moved.transform.f, closeTo(0, 0.1));
      final other = session.layers.firstWhere((layer) => layer.id == second);
      expect(other.transform.a, closeTo(0.5, 0.02));
      expect(other.transform.d, closeTo(1, 0.01));
      expect(other.transform.e, closeTo(10, 0.1));
      expect(other.transform.f, closeTo(0, 0.1));
      expect(session.history.last.label, 'Transformer — 2 calques');
    },
  );

  testWidgets(
    'Disposition redimensionne tous les calques d\'un groupe sélectionné',
    (tester) async {
      final (session, first, second) = await pumpWithTwoRects(tester);
      session.selectLayers({first, second}, primary: first);
      session.groupLayers({first, second});
      expect(session.selectedLayerIds, containsAll([first, second]));
      session.selectTool('arrange');
      await tester.pump();

      final handle = screenOf(tester, const Offset(50, 35));
      final target = screenOf(tester, const Offset(30, 35));
      final historyBefore = session.history.length;
      await tester.dragFrom(handle, target - handle);
      await tester.pumpAndSettle();

      for (final id in [first, second]) {
        final layer = session.layers.firstWhere((l) => l.id == id);
        expect(layer.transform.a, closeTo(0.5, 0.02), reason: id);
        expect(layer.transform.d, closeTo(1, 0.01), reason: id);
        expect(layer.transform.e, closeTo(5, 0.1), reason: id);
        expect(layer.transform.f, closeTo(0, 0.1), reason: id);
      }
      final group = session.layers.firstWhere(
        (layer) => layer.kind == LayerKind.group,
      );
      expect(group.transform, LayerTransform.identity);
      expect(session.history.length, historyBefore + 1);
      expect(session.history.last.label, 'Transformer — 2 calques');
    },
  );

  testWidgets(
    'Disposition redimensionne un calque de groupe via sa transformation',
    (tester) async {
      final (session, first, second) = await pumpWithTwoRects(tester);
      session.selectLayers({first, second}, primary: first);
      session.groupLayers({first, second});
      final groupId = session.layers
          .firstWhere((layer) => layer.kind == LayerKind.group)
          .id;
      session.selectLayer(groupId);
      session.selectTool('arrange');
      await tester.pump();

      final handle = screenOf(tester, const Offset(50, 35));
      final target = screenOf(tester, const Offset(30, 35));
      await tester.dragFrom(handle, target - handle);
      await tester.pumpAndSettle();

      final group = session.layers.firstWhere((l) => l.id == groupId);
      expect(group.transform.a, closeTo(0.5, 0.02));
      expect(group.transform.d, closeTo(1, 0.01));
      expect(group.transform.e, closeTo(5, 0.1));
      expect(group.transform.f, closeTo(0, 0.1));
      for (final id in [first, second]) {
        final layer = session.layers.firstWhere((l) => l.id == id);
        expect(layer.transform, LayerTransform.identity, reason: id);
      }
    },
  );

  testWidgets(
    'un nouveau document laisse Disposition sélectionner et déplacer son calque',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);
      final session = _InteractiveMockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Vierge', width: 100, height: 100),
      );
      session.selectTool('arrange');
      final layerId = session.layers.first.id;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      );
      await tester.pump();

      final center = tester.getCenter(find.byType(CanvasPane));
      await tester.dragFrom(center, const Offset(40, 20));
      await tester.pumpAndSettle();

      expect(session.selectedLayer?.id, layerId);
      expect(session.selectedLayer?.width, 100);
      expect(session.selectedLayer?.height, 100);
      expect(session.selectedLayer?.transform.e, greaterThan(0));
      expect(session.selectedLayer?.transform.f, greaterThan(0));
      expect(session.history.last.label, 'Déplacer — Calque 1');
    },
  );

  testWidgets('Disposition déplace ensemble tous les calques sélectionnés', (
    tester,
  ) async {
    final session = await pump(tester);
    session.selectLayers({'l-bg', 'l-cutout'}, primary: 'l-bg');
    session.selectTool('arrange');
    await tester.pump();
    final center = tester.getCenter(find.byType(CanvasPane));

    await tester.dragFrom(center, const Offset(40, 20));
    await tester.pumpAndSettle();

    for (final id in const ['l-bg', 'l-cutout']) {
      final layer = session.layers.firstWhere((l) => l.id == id);
      expect(layer.transform.e, greaterThan(0), reason: id);
      expect(layer.transform.f, greaterThan(0), reason: id);
    }
    expect(session.history.last.label, 'Déplacer — 2 calques');
  });

  testWidgets(
    'une poignée diagonale redimensionne en conservant l\'aspect original',
    (tester) async {
      final session = await pumpWithRect(tester);
      final handle = screenOf(tester, const Offset(80, 60));
      final target = screenOf(tester, const Offset(50, 45));
      await tester.dragFrom(handle, target - handle);
      await tester.pumpAndSettle();

      final transform = session.selectedLayer!.transform;
      expect(transform.a, greaterThan(0));
      expect(transform.a, closeTo(transform.d, 0.03));
      expect(transform.b, closeTo(0, 0.01));
      expect(transform.c, closeTo(0, 0.01));
      final width = 60 * transform.a;
      final height = 40 * transform.d;
      expect(width / height, closeTo(60 / 40, 0.05));
    },
  );

  testWidgets('une poignée de bord horizontal déforme uniquement en largeur', (
    tester,
  ) async {
    final session = await pumpWithRect(tester);
    final handle = screenOf(tester, const Offset(80, 40));
    final target = screenOf(tester, const Offset(100, 40));
    await tester.dragFrom(handle, target - handle);
    await tester.pumpAndSettle();

    final transform = session.selectedLayer!.transform;
    expect(transform.a, closeTo(80 / 60, 0.05));
    expect(transform.d, closeTo(1, 0.01));
    expect(transform.b, closeTo(0, 0.01));
    expect(transform.c, closeTo(0, 0.01));
  });

  testWidgets('une poignée de bord vertical déforme uniquement en hauteur', (
    tester,
  ) async {
    final session = await pumpWithRect(tester);
    final handle = screenOf(tester, const Offset(50, 60));
    final target = screenOf(tester, const Offset(50, 80));
    await tester.dragFrom(handle, target - handle);
    await tester.pumpAndSettle();

    final transform = session.selectedLayer!.transform;
    expect(transform.d, closeTo(60 / 40, 0.05));
    expect(transform.a, closeTo(1, 0.01));
    expect(transform.b, closeTo(0, 0.01));
    expect(transform.c, closeTo(0, 0.01));
  });

  testWidgets('la poignée ronde de rotation fait tourner le calque', (
    tester,
  ) async {
    final session = await pumpWithRect(tester);
    final center = screenOf(tester, const Offset(50, 40));
    final topMid = screenOf(tester, const Offset(50, 20));
    final scale = 3.44;
    final rotationHandle = Offset(topMid.dx, topMid.dy - 18);
    final rightPoint = Offset(center.dx + 30 * scale, center.dy);
    await tester.dragFrom(rotationHandle, rightPoint - rotationHandle);
    await tester.pumpAndSettle();

    final transform = session.selectedLayer!.transform;
    expect(transform.a, closeTo(0, 0.05));
    expect(transform.b, closeTo(1, 0.05));
    expect(transform.c, closeTo(-1, 0.05));
    expect(transform.d, closeTo(0, 0.05));
  });
  testWidgets(
    'la rotation après une déformation conserve les angles et les proportions',
    (tester) async {
      final session = await pumpWithRect(tester);

      // Déformation horizontale ×2 par la poignée droite.
      final right = screenOf(tester, const Offset(80, 40));
      final stretched = screenOf(tester, const Offset(140, 40));
      await tester.dragFrom(right, stretched - right);
      await tester.pumpAndSettle();

      final deformed = session.selectedLayer!.transform;
      expect(deformed.a, closeTo(2, 0.05));
      expect(deformed.d, closeTo(1, 0.01));

      final bounds = Rect.fromLTWH(20, 20, 60, 40);
      final center = deformed.applyPoint(bounds.center);
      final topMid = deformed.applyPoint(bounds.topCenter);
      final rotationHandle = screenOf(tester, topMid) + const Offset(0, -18);
      final targetDoc =
          center + Offset(math.cos(-math.pi / 4), math.sin(-math.pi / 4)) * 30;
      final target = screenOf(tester, targetDoc);
      await tester.dragFrom(rotationHandle, target - rotationHandle);
      await tester.pumpAndSettle();

      final rotated = session.selectedLayer!.transform;
      final tl = rotated.applyPoint(bounds.topLeft);
      final tr = rotated.applyPoint(bounds.topRight);
      final bl = rotated.applyPoint(bounds.bottomLeft);
      final br = rotated.applyPoint(bounds.bottomRight);
      final top = tr - tl;
      final left = bl - tl;
      // Angles droits conservés (produit scalaire nul).
      expect(top.dx * left.dx + top.dy * left.dy, closeTo(0, 1));
      // Dimensions de la forme déformée conservées par la rotation.
      expect(top.distance, closeTo(120, 1));
      expect(left.distance, closeTo(40, 1));
      // Le centre reste fixe.
      expect(((tl + br) / 2 - center).distance, closeTo(0, 1));
    },
  );

  testWidgets(
    'un double appui Disposition sur un tracé vectoriel n\'a aucun effet',
    (tester) async {
      final session = await pumpWithRect(tester);
      final vectorId = session.selectedLayer!.id;
      final target = screenOf(tester, const Offset(50, 40));
      await tester.tapAt(target);
      await tester.pump(const Duration(milliseconds: 60));
      await tester.tapAt(target);
      await tester.pumpAndSettle();

      expect(session.activeToolId, 'arrange');
      expect(session.selectedLayer?.id, vectorId);
    },
  );

  testWidgets(
    'un double appui Disposition sur un calque raster ne change rien',
    (tester) async {
      final session = await pump(tester);
      session.selectTool('arrange');
      await tester.pump();
      final target = tester.getCenter(find.byType(CanvasPane));
      await tester.tapAt(target);
      await tester.pump(const Duration(milliseconds: 60));
      await tester.tapAt(target);
      await tester.pumpAndSettle();

      expect(session.activeToolId, 'arrange');
      expect(session.selectedLayer?.id, 'l-title');
    },
  );
  testWidgets('l\'outil Sélection trace un rectangle sans déplacer le calque', (
    tester,
  ) async {
    final session = await pumpWithRect(tester);
    final vectorId = session.selectedLayer!.id;
    session.selectTool('select');
    session.setChoice('tool:select', 'mode', 'Ajouter');
    await tester.pump();

    final start = screenOf(tester, const Offset(10, 20));
    final end = screenOf(tester, const Offset(50, 40));
    await tester.dragFrom(start, end - start);
    await tester.pumpAndSettle();

    expect(session.selections, hasLength(1));
    expect(session.selections.single, startsWith('rect:10,20,'));
    expect(session.selections.single, endsWith(':Ajouter'));
    final layer = session.layers.firstWhere((l) => l.id == vectorId);
    expect(layer.transform.a, closeTo(1, 1e-6));
    expect(layer.transform.d, closeTo(1, 1e-6));
    expect(layer.transform.e, closeTo(0, 1e-6));
    expect(layer.transform.f, closeTo(0, 1e-6));
  });

  testWidgets(
    'redimensionner une boîte texte par une poignée change sa zone sans changer la police',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);
      final session = _InteractiveMockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Texte', width: 100, height: 100),
      );
      session.addTextLayer(
        const TextData(
          content: 'Bonjour',
          fontFamily: 'Inter',
          fontSize: 18,
          x: 10,
          y: 10,
          boxWidth: 40,
          boxHeight: 30,
        ),
      );
      final original = session.selectedLayer!.text!;
      session.selectTool('arrange');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      );
      await tester.pump();

      Offset screenOf(Offset doc) {
        final origin = tester.getTopLeft(find.byType(CanvasPane));
        return origin + Offset(28 + doc.dx * 3.44, 28 + doc.dy * 3.44);
      }

      final rightHandle = screenOf(const Offset(50, 25));
      final target = screenOf(const Offset(80, 25));
      await tester.dragFrom(rightHandle, target - rightHandle);
      await tester.pumpAndSettle();

      final layer = session.selectedLayer!;
      final resized = layer.text!;
      expect(resized.boxWidth, closeTo(70, 1));
      expect(resized.boxHeight, closeTo(30, 1));
      expect(resized.x, closeTo(10, 0.01));
      expect(resized.y, closeTo(10, 0.01));
      expect(resized.fontSize, original.fontSize);
      expect(resized.fontFamily, original.fontFamily);
      expect(layer.transform, LayerTransform.identity);
      expect(
        session.history.last.label,
        startsWith('Redimensionner le texte —'),
      );

      // Un coin redimensionne largeur et hauteur librement, toujours sans
      // mettre à l'échelle la transformation du calque.
      final cornerHandle = screenOf(const Offset(80, 40));
      final cornerTarget = screenOf(const Offset(110, 70));
      await tester.dragFrom(cornerHandle, cornerTarget - cornerHandle);
      await tester.pumpAndSettle();

      final cornerLayer = session.selectedLayer!;
      final cornerResized = cornerLayer.text!;
      expect(cornerResized.boxWidth, closeTo(100, 1));
      expect(cornerResized.boxHeight, closeTo(60, 1));
      expect(cornerResized.x, closeTo(10, 0.01));
      expect(cornerResized.y, closeTo(10, 0.01));
      expect(cornerResized.fontSize, original.fontSize);
      expect(cornerResized.fontFamily, original.fontFamily);
      expect(cornerLayer.transform, LayerTransform.identity);
    },
  );

  testWidgets(
    'le cadre texte suit immédiatement le pointeur même si le cœur est en retard',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);
      final session = _DeferredTextResizeSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Texte', width: 100, height: 100),
      );
      session.addTextLayer(
        const TextData(
          content: 'Bonjour',
          fontFamily: 'Inter',
          fontSize: 18,
          x: 10,
          y: 10,
          boxWidth: 40,
          boxHeight: 30,
        ),
      );
      session.selectTool('arrange');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      );
      await tester.pump();

      Offset screenOf(Offset doc) {
        final origin = tester.getTopLeft(find.byType(CanvasPane));
        return origin + Offset(28 + doc.dx * 3.44, 28 + doc.dy * 3.44);
      }

      final handle = screenOf(const Offset(50, 25));
      final target = screenOf(const Offset(80, 25));
      final gesture = await tester.startGesture(handle);
      await gesture.moveTo(target);
      await tester.pump();

      final overlay = tester.widget<CustomPaint>(
        find.byKey(const ValueKey('canvas-overlay')),
      );
      final previewBounds = (overlay.painter as dynamic).handleBounds as Rect?;
      expect(previewBounds, isNotNull);
      expect(previewBounds!.width, closeTo(70, 1));
      expect(session.resizeUpdates, greaterThan(0));
      // Le cœur n'a pas encore appliqué la mise à jour : l'aperçu local est
      // déjà à jour.
      expect(session.selectedLayer!.text!.boxWidth, 40);

      await gesture.up();
      await tester.pumpAndSettle();
    },
  );

  testWidgets(
    'l’outil Texte affiche le cadre de redimensionnement et permet de modifier la zone',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);
      final session = _InteractiveMockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Texte', width: 100, height: 100),
      );
      session.addTextLayer(
        const TextData(
          content: 'Bonjour',
          fontFamily: 'Inter',
          fontSize: 18,
          x: 10,
          y: 10,
          boxWidth: 40,
          boxHeight: 30,
        ),
      );
      session.selectTool('text');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      );
      await tester.pump();

      Offset screenOf(Offset doc) {
        final origin = tester.getTopLeft(find.byType(CanvasPane));
        return origin + Offset(28 + doc.dx * 3.44, 28 + doc.dy * 3.44);
      }

      final overlay = tester.widget<CustomPaint>(
        find.byKey(const ValueKey('canvas-overlay')),
      );
      final painter = overlay.painter as dynamic;
      expect(painter.handles, isTrue);
      expect(painter.showRotateHandle, isFalse);
      expect(painter.selectedLayerOutlines, isEmpty);
      final bounds = painter.handleBounds as Rect?;
      expect(bounds, isNotNull);
      expect(bounds!.width, 40);

      final handle = screenOf(const Offset(50, 25));
      final target = screenOf(const Offset(80, 25));
      await tester.dragFrom(handle, target - handle);
      await tester.pumpAndSettle();

      final layer = session.selectedLayer!;
      expect(layer.text!.boxWidth, closeTo(70, 1));
      expect(layer.text!.boxHeight, closeTo(30, 1));
      expect(layer.transform, LayerTransform.identity);
      expect(find.byKey(const ValueKey('text-inline-field')), findsNothing);
      expect(
        session.history.last.label,
        startsWith('Redimensionner le texte —'),
      );
    },
  );

  testWidgets(
    'le magnétisme aimante le redimensionnement par une poignée de bord',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);
      final session = _InteractiveMockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(
          name: 'Aimant redimension',
          width: 100,
          height: 100,
        ),
      );
      session.addVectorLayer(
        const VectorData(
          path: VectorPathData([
            SubpathData(
              nodes: [
                PathNodeData(point: VectorPointData(10, 10)),
                PathNodeData(point: VectorPointData(30, 10)),
                PathNodeData(point: VectorPointData(30, 30)),
                PathNodeData(point: VectorPointData(10, 30)),
              ],
              closed: true,
            ),
          ]),
          fill: FillData.solid(0xFFDC281E),
        ),
        name: 'Carre',
      );
      session.selectTool('arrange');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      );
      await tester.pump();

      Offset screenOf(Offset doc) {
        final origin = tester.getTopLeft(find.byType(CanvasPane));
        return origin + Offset(28 + doc.dx * 3.44, 28 + doc.dy * 3.44);
      }

      // Poignée droite tirée près du bord droit du document (100) : le
      // redimensionnement conserve le bord gauche et s'aimante à 100.
      final handle = screenOf(const Offset(30, 20));
      final gesture = await tester.startGesture(handle);
      await gesture.moveTo(screenOf(const Offset(98.5, 20)));
      await tester.pump();
      final overlay = tester.widget<CustomPaint>(
        find.byKey(const ValueKey('canvas-overlay')),
      );
      final painter = overlay.painter as dynamic;
      expect(painter.snapGuideX, closeTo(100, 1e-6));
      await gesture.up();
      await tester.pumpAndSettle();

      final layer = session.selectedLayer!;
      expect(layer.transform.a, closeTo(4.5, 0.02));
      expect(layer.transform.e, closeTo(-35, 0.2));
      final left = 10 * layer.transform.a + layer.transform.e;
      final right = 30 * layer.transform.a + layer.transform.e;
      expect(left, closeTo(10, 0.2));
      expect(right, closeTo(100, 0.2));

      // Magnétisme désactivé : le bord suit la poignée sans aimantation.
      session.toggleSnap();
      await tester.pump();
      final leftHandle = screenOf(const Offset(10, 20));
      final gesture2 = await tester.startGesture(leftHandle);
      await gesture2.moveTo(screenOf(const Offset(1, 20)));
      await tester.pump();
      final overlay2 = tester.widget<CustomPaint>(
        find.byKey(const ValueKey('canvas-overlay')),
      );
      expect((overlay2.painter as dynamic).snapGuideX, isNull);
      await gesture2.up();
      await tester.pumpAndSettle();
      final resized = session.selectedLayer!;
      final newLeft = 10 * resized.transform.a + resized.transform.e;
      expect(newLeft, lessThan(2));
    },
  );

  testWidgets(
    'le magnétisme aimante le déplacement du calque près des bords et du centre',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);
      final session = _InteractiveMockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Aimant', width: 100, height: 100),
      );
      session.addVectorLayer(
        const VectorData(
          path: VectorPathData([
            SubpathData(
              nodes: [
                PathNodeData(point: VectorPointData(10, 10)),
                PathNodeData(point: VectorPointData(30, 10)),
                PathNodeData(point: VectorPointData(30, 30)),
                PathNodeData(point: VectorPointData(10, 30)),
              ],
              closed: true,
            ),
          ]),
          fill: FillData.solid(0xFFDC281E),
        ),
        name: 'Carre',
      );
      session.selectTool('arrange');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      );
      await tester.pump();
      expect(session.snapEnabled, isTrue);

      Offset screenOf(Offset doc) {
        final origin = tester.getTopLeft(find.byType(CanvasPane));
        return origin + Offset(28 + doc.dx * 3.44, 28 + doc.dy * 3.44);
      }

      // Déplacement de -9 px document : le bord gauche à 1 px est aimanté à 0.
      final start = screenOf(const Offset(20, 20));
      final gesture = await tester.startGesture(start);
      await gesture.moveTo(screenOf(const Offset(11, 20)));
      await tester.pump();
      final overlay = tester.widget<CustomPaint>(
        find.byKey(const ValueKey('canvas-overlay')),
      );
      final painter = overlay.painter as dynamic;
      expect(painter.snapGuideX, closeTo(0, 1e-6));
      await gesture.up();
      await tester.pumpAndSettle();
      var layer = session.selectedLayer!;
      expect(layer.transform.e, closeTo(-10, 0.2));
      expect(layer.transform.f, closeTo(0, 0.2));

      // Magnétisme désactivé : le déplacement n'est plus aimanté.
      session.toggleSnap();
      await tester.pump();
      final start2 = screenOf(const Offset(10, 20));
      final gesture2 = await tester.startGesture(start2);
      await gesture2.moveTo(screenOf(const Offset(21, 20)));
      await tester.pump();
      await gesture2.up();
      await tester.pumpAndSettle();
      layer = session.selectedLayer!;
      expect(layer.transform.e, closeTo(1, 0.2));
    },
  );
}
