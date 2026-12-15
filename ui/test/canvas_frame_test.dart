import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/session.dart';
import 'package:imagin/features/editor/canvas_view.dart';
import 'package:imagin/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

/// Session factice adossée au cœur : expose une frame fixe et enregistre les
/// demandes de viewport.
class _FrameSession extends MockSession {
  _FrameSession(this._frame);

  final CanvasFrame? _frame;
  final List<CanvasViewportRequest> requests = [];

  @override
  CanvasFrame? get canvasFrame => _frame;

  @override
  Future<void> requestViewport(CanvasViewportRequest request) async {
    requests.add(request);
  }
}

/// Session adossée au cœur (gestes M4, pan à la Main).
class _LiveFrameSession extends _FrameSession {
  _LiveFrameSession(super.frame);

  @override
  bool get usesRustCore => true;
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

Future<void> _pumpCanvas(WidgetTester tester, ImaginSession session) async {
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: CanvasPane(session: session, zoom: CanvasZoom()),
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

  testWidgets('demande des frames en direct pendant un pan', (tester) async {
    final session = _LiveFrameSession(null);
    addTearDown(session.dispose);

    await _pumpCanvas(tester, session);
    await tester.pump();
    expect(session.requests, hasLength(1));

    session.selectTool('hand');
    await tester.pump();

    final gesture = await tester.startGesture(const Offset(200, 200));
    await gesture.moveBy(const Offset(40, 0));
    await tester.pump();
    expect(session.requests, hasLength(1), reason: 'throttle en cours');
    await tester.pump(const Duration(milliseconds: 16));
    expect(
      session.requests,
      hasLength(2),
      reason: 'une frame est demandée pendant le déplacement',
    );

    await gesture.moveBy(const Offset(40, 0));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 16));
    expect(session.requests, hasLength(3));

    await gesture.up();
    await tester.pump(const Duration(milliseconds: 16));
  });

  testWidgets('regroupe les demandes après un pan (anti-rebond)', (
    tester,
  ) async {
    final session = _FrameSession(null);
    addTearDown(session.dispose);

    await _pumpCanvas(tester, session);
    await tester.pump();
    expect(session.requests, hasLength(1));

    await tester.drag(find.byType(CanvasPane), const Offset(80, 0));
    await tester.pump(const Duration(milliseconds: 40));
    expect(session.requests, hasLength(1), reason: 'anti-rebond en cours');

    await tester.pump(const Duration(milliseconds: 120));
    expect(session.requests, hasLength(2));

    // La frame reçue ne relance pas de demande si la géométrie n'a pas changé.
    await tester.pump(const Duration(milliseconds: 300));
    expect(session.requests, hasLength(2));
  });
}
