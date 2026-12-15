import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/models.dart';
import 'package:imagin/domain/session.dart';
import 'package:imagin/features/editor/canvas_view.dart';
import 'package:imagin/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

/// Session factice adossée au cœur : expose une frame fixe et enregistre les
/// demandes de viewport.
class _FrameSession extends MockSession {
  _FrameSession(this._frame);

  CanvasFrame? _frame;
  final List<CanvasViewportRequest> requests = [];

  @override
  CanvasFrame? get canvasFrame => _frame;

  @override
  Future<void> requestViewport(CanvasViewportRequest request) async {
    requests.add(request);
  }
}

/// Session adossée au cœur (gestes M4 et aperçu de tracé).
class _RustFrameSession extends _FrameSession {
  _RustFrameSession(super.frame);

  int _revision = 0;

  @override
  bool get usesRustCore => true;

  @override
  int get contentRevision => _revision;

  @override
  void beginStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) => _revision++;

  @override
  void updateStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) => _revision++;

  @override
  void endStroke() => _revision++;
}

/// Session simulée qui répond aux demandes de viewport par une frame
/// transparente portant la révision courante.
class _RespondingFrameSession extends _RustFrameSession {
  _RespondingFrameSession() : super(null);

  @override
  Future<void> requestViewport(CanvasViewportRequest request) async {
    requests.add(request);
    _frame = CanvasFrame(
      width: request.outWidth,
      height: request.outHeight,
      pixels: Uint8List(request.outWidth * request.outHeight * 4),
      revision: contentRevision,
      viewport: request,
    );
  }
}

CanvasFrame _solidFrame(int r, int g, int b, {int revision = 1}) {
  final pixels = Uint8List(2 * 2 * 4);
  for (var i = 0; i < 4; i++) {
    pixels[i * 4] = r;
    pixels[i * 4 + 1] = g;
    pixels[i * 4 + 2] = b;
    pixels[i * 4 + 3] = 255;
  }
  return CanvasFrame(width: 2, height: 2, pixels: pixels, revision: revision);
}

Future<void> _pumpCanvas(
  WidgetTester tester,
  ImaginSession session, {
  CanvasZoom? zoom,
}) async {
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: CanvasPane(session: session, zoom: zoom ?? CanvasZoom()),
      ),
    ),
  );
}

void main() {
  testWidgets('décode et affiche la frame RGBA du cœur', (tester) async {
    final session = _FrameSession(_solidFrame(0x33, 0x99, 0xE6));
    addTearDown(session.dispose);

    await _pumpCanvas(tester, session);

    // Le décodage d'image est asynchrone côté moteur : laisse-le aboutir hors
    // du temps simulé, puis reconstruit le canevas.
    await tester.runAsync(() async {
      await Future<void>.delayed(const Duration(milliseconds: 100));
    });
    await tester.pump();

    expect(find.byKey(const ValueKey('canvas-frame-image')), findsOneWidget);
  });

  testWidgets('un document transparent affiche un damier derrière la frame', (
    tester,
  ) async {
    final pixels = Uint8List(2 * 2 * 4); // RGBA entièrement transparent.
    final session = _FrameSession(
      CanvasFrame(width: 2, height: 2, pixels: pixels, revision: 1),
    );
    addTearDown(session.dispose);

    await _pumpCanvas(tester, session);
    await tester.runAsync(() async {
      await Future<void>.delayed(const Duration(milliseconds: 100));
    });
    await tester.pump();

    expect(find.byKey(const ValueKey('canvas-checkerboard')), findsOneWidget);
    expect(find.byKey(const ValueKey('canvas-frame-image')), findsOneWidget);
  });

  testWidgets('le pinceau affiche un aperçu local sans frame pendant le tracé', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 400);
    addTearDown(tester.view.reset);

    final session = _RustFrameSession(null);
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Test', width: 100, height: 100),
    );
    session.selectTool('brush');
    await _pumpCanvas(tester, session);
    await tester.pump();
    final initialRequests = session.requests.length;
    expect(initialRequests, 1);

    final gesture = await tester.startGesture(const Offset(150, 150));
    await gesture.moveBy(const Offset(30, 20));
    await tester.pump();
    expect(
      find.byKey(const ValueKey('canvas-stroke-preview')),
      findsOneWidget,
    );
    await tester.pump(const Duration(milliseconds: 50));
    expect(
      session.requests.length,
      initialRequests,
      reason: 'aucune frame plein écran pendant le tracé',
    );

    await gesture.up();
    await tester.pump();
    expect(session.requests.length, greaterThan(initialRequests));
  });

  testWidgets('pinceau et gomme gardent l\'aperçu local sur un calque déplacé', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 400);
    addTearDown(tester.view.reset);

    for (final tool in const ['brush', 'erase']) {
      final session = _RustFrameSession(null);
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Test', width: 100, height: 100),
      );
      final layerId = session.layers.first.id;
      session.beginLayerTransform(layerId);
      session.updateLayerTransform(layerId, 20, 10);
      session.endLayerTransform();
      session.selectTool(tool);
      await _pumpCanvas(tester, session);
      await tester.pump();
      final initialRequests = session.requests.length;

      final gesture = await tester.startGesture(const Offset(150, 150));
      await gesture.moveBy(const Offset(30, 20));
      await tester.pump();
      expect(
        find.byKey(const ValueKey('canvas-stroke-preview')),
        findsOneWidget,
        reason: '$tool doit garder son aperçu local après déplacement',
      );
      await tester.pump(const Duration(milliseconds: 50));
      expect(session.requests.length, initialRequests);
      await gesture.up();
      await tester.pump();
      expect(session.requests.length, greaterThan(initialRequests));
    }
  });

  testWidgets('la gomme affiche un aperçu local sans frame pendant le tracé', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 400);
    addTearDown(tester.view.reset);

    final session = _RustFrameSession(null);
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Test', width: 100, height: 100),
    );
    session.selectTool('erase');
    await _pumpCanvas(tester, session);
    await tester.pump();
    final initialRequests = session.requests.length;
    final initialRevision = session.contentRevision;
    expect(initialRequests, 1);

    final gesture = await tester.startGesture(const Offset(150, 150));
    await gesture.moveBy(const Offset(30, 20));
    await tester.pump();
    expect(
      find.byKey(const ValueKey('canvas-stroke-preview')),
      findsOneWidget,
    );
    expect(
      session.contentRevision,
      initialRevision,
      reason: 'le cœur ne reçoit rien pendant le geste de gomme',
    );
    await tester.pump(const Duration(milliseconds: 50));
    expect(
      session.requests.length,
      initialRequests,
      reason: 'aucune frame plein écran pendant le tracé de gomme',
    );

    await gesture.up();
    await tester.pump();
    expect(session.requests.length, greaterThan(initialRequests));
  });

  testWidgets('la frame de consolidation remplace l\'aperçu du pinceau', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 400);
    addTearDown(tester.view.reset);

    final session = _RespondingFrameSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Test', width: 100, height: 100),
    );
    session.selectTool('brush');
    await _pumpCanvas(tester, session);
    await tester.pump();
    await tester.runAsync(() async {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    });
    await tester.pump();

    final gesture = await tester.startGesture(const Offset(150, 150));
    await gesture.moveBy(const Offset(30, 20));
    await tester.pump();
    expect(find.byKey(const ValueKey('canvas-stroke-preview')), findsOneWidget);
    await gesture.up();
    await tester.pump();

    await tester.runAsync(() async {
      await Future<void>.delayed(const Duration(milliseconds: 100));
    });
    await tester.pump();
    expect(find.byKey(const ValueKey('canvas-stroke-preview')), findsNothing);
    await tester.pump(const Duration(milliseconds: 500));
  });

  testWidgets('demande une frame bornée à 2048 px sur le plus grand côté', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 2;
    tester.view.physicalSize = const Size(4000, 3000);
    addTearDown(tester.view.reset);

    final session = _FrameSession(null);
    addTearDown(session.dispose);

    await _pumpCanvas(tester, session);
    await tester.pump();

    expect(session.requests, isNotEmpty);
    final request = session.requests.last;
    expect(math.max(request.outWidth, request.outHeight), 2048);
    expect(request.outWidth, lessThanOrEqualTo(2048));
    expect(request.outHeight, lessThanOrEqualTo(2048));
    expect(request.width, greaterThan(0));
    expect(request.height, greaterThan(0));
  });


  testWidgets('ne demande que la portion visible du document (pas les marges)', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 2;
    tester.view.physicalSize = const Size(800, 1600);
    addTearDown(tester.view.reset);

    final session = _FrameSession(null);
    addTearDown(session.dispose);

    await _pumpCanvas(tester, session);
    await tester.pump();

    final request = session.requests.last;
    // Document 5472×2736 (2:1) ajusté dans un écran téléphone : la zone
    // demandée est le document entier (pas les marges verticales), et la
    // résolution de sortie suit la taille affichée du canevas.
    expect(request.x, closeTo(0, 1e-3));
    expect(request.y, closeTo(0, 1e-3));
    expect(request.width, closeTo(5472, 1e-2));
    expect(request.height, closeTo(2736, 1e-2));
    expect(request.outHeight, lessThan(600));
    expect(request.outWidth, lessThanOrEqualTo(900));
    expect(request.outWidth * request.outHeight, lessThan(800 * 1600));
  });

  testWidgets('précharge une marge hors écran autour de la zone visible', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(800, 600);
    addTearDown(tester.view.reset);

    final session = _FrameSession(null);
    addTearDown(session.dispose);
    final zoom = CanvasZoom()..setFactor(2);

    await _pumpCanvas(tester, session, zoom: zoom);
    await tester.pump();

    final request = session.requests.last;
    // Zone visible en coordonnées document (document 5472×2736 à 2× le fit).
    const docW = 5472.0;
    const docH = 2736.0;
    final fit = math.min((800 - 56) / docW, (600 - 56) / docH);
    final display = fit * 2;
    final canvasW = docW * display;
    final canvasH = docH * display;
    final originX = (800 - canvasW) / 2;
    final originY = (600 - canvasH) / 2;
    final visibleLeft = -originX / display;
    final visibleRight = (800 - originX) / display;
    final visibleTop = -originY / display;
    final visibleBottom = (600 - originY) / display;

    // La requête déborde de la zone visible dans le document...
    expect(request.x, lessThan(visibleLeft));
    expect(request.x + request.width, greaterThan(visibleRight));
    expect(request.x, greaterThanOrEqualTo(0));
    expect(request.y, lessThanOrEqualTo(visibleTop + 1e-6));
    expect(request.y + request.height, greaterThanOrEqualTo(visibleBottom - 1e-6));

    // ... avec 100 % de marge de chaque côté (bornée au document), et la
    // sortie couvre cette marge (donc plus large que l'écran).
    final marginX = visibleRight - visibleLeft;
    final marginY = visibleBottom - visibleTop;
    final expectedLeft = math.max(0.0, visibleLeft - marginX);
    final expectedRight = math.min(docW, visibleRight + marginX);
    final expectedTop = math.max(0.0, visibleTop - marginY);
    final expectedBottom = math.min(docH, visibleBottom + marginY);
    expect(request.x, closeTo(expectedLeft, 0.01));
    expect(request.x + request.width, closeTo(expectedRight, 0.01));
    expect(request.y, closeTo(expectedTop, 0.01));
    expect(request.y + request.height, closeTo(expectedBottom, 0.01));
    expect(request.outWidth, greaterThan(800));
    expect(request.outHeight, greaterThan(600));
    expect(request.outWidth, closeTo((expectedRight - expectedLeft) * display, 1.5));
    expect(request.outHeight, closeTo((expectedBottom - expectedTop) * display, 1.5));

  });

  testWidgets('regroupe les demandes après un pan (anti-rebond)', (
    tester,
  ) async {
    final session = _FrameSession(null);
    addTearDown(session.dispose);
    final zoom = CanvasZoom()..setFactor(4);

    await _pumpCanvas(tester, session, zoom: zoom);
    await tester.pump();
    expect(session.requests, hasLength(1));

    // Un pan au-delà de la marge pré-rendue change la requête attendue.
    await tester.drag(find.byType(CanvasPane), const Offset(240, 0));
    await tester.pump(const Duration(milliseconds: 40));
    expect(session.requests, hasLength(1), reason: 'anti-rebond en cours');

    await tester.pump(const Duration(milliseconds: 120));
    expect(session.requests, hasLength(2));

    // La frame reçue ne relance pas de demande si la géométrie n'a pas changé.
    await tester.pump(const Duration(milliseconds: 300));
    expect(session.requests, hasLength(2));
  });
}
