import 'dart:math' as math;
import 'dart:typed_data';

import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/frame_transport.dart';
import 'support/mock_session.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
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

/// Session qui simule un déplacement de calque : chaque mise à jour change la
/// révision de contenu et notifie le canevas.
class _TransformFrameSession extends _RespondingFrameSession {
  int _contentRevision = 0;

  @override
  int get contentRevision => _contentRevision;

  void touchContent() {
    _contentRevision++;
    notifyListeners();
  }
}

/// Session Disposition dont le contenu change à chaque échantillon du geste
/// (comme le cœur réel), pour vérifier le dispatch à délai nul.
class _ArrangeContentSession extends _RespondingFrameSession {
  int _contentRevision = 0;

  @override
  int get contentRevision => _contentRevision;

  @override
  void beginLayerTransform(String id) {
    _contentRevision++;
    super.beginLayerTransform(id);
  }

  @override
  void updateLayerTransform(String id, double dx, double dy) {
    _contentRevision++;
    super.updateLayerTransform(id, dx, dy);
  }

  @override
  void endLayerTransform() {
    _contentRevision++;
    super.endLayerTransform();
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
  PixelitySession session, {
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

  testWidgets('le pinceau streame sans mise en tampon locale dans la vue', (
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
    session.selectTool('draw');
    await _pumpCanvas(tester, session);
    await tester.pump();
    final initialRevision = session.contentRevision;

    final gesture = await tester.startGesture(const Offset(150, 150));
    await gesture.moveBy(const Offset(30, 20));
    await tester.pump();
    expect(
      session.contentRevision,
      greaterThan(initialRevision),
      reason: 'les échantillons sont envoyés directement au cœur',
    );

    await gesture.up();
    await tester.pump(const Duration(milliseconds: 100));
  });

  testWidgets('pinceau et gomme streament sans tampon sur un calque déplacé', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 400);
    addTearDown(tester.view.reset);

    for (final mode in const ['Peinture', 'Gomme']) {
      final session = _RustFrameSession(null);
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Test', width: 100, height: 100),
      );
      final layerId = session.layers.first.id;
      session.beginLayerTransform(layerId);
      session.updateLayerTransform(layerId, 20, 10);
      session.endLayerTransform();
      session.selectTool('draw');
      session.setChoice('tool:draw', 'mode', mode);
      await _pumpCanvas(tester, session);
      await tester.pump();
      final before = session.contentRevision;

      final gesture = await tester.startGesture(const Offset(150, 150));
      await gesture.moveBy(const Offset(30, 20));
      await tester.pump();
      expect(session.contentRevision, greaterThan(before));
      await gesture.up();
      await tester.pump(const Duration(milliseconds: 100));
    }
  });

  testWidgets('la gomme streame sans mise en tampon locale dans la vue', (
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
    session.selectTool('draw');
    session.setChoice('tool:draw', 'mode', 'Gomme');
    await _pumpCanvas(tester, session);
    await tester.pump();
    final initialRevision = session.contentRevision;

    final gesture = await tester.startGesture(const Offset(150, 150));
    await gesture.moveBy(const Offset(30, 20));
    await tester.pump();
    expect(session.contentRevision, greaterThan(initialRevision));

    await gesture.up();
    await tester.pump(const Duration(milliseconds: 100));
  });

  testWidgets('le pinceau ne laisse aucun tampon après le geste', (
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
    session.selectTool('draw');
    await _pumpCanvas(tester, session);
    await tester.pump();
    await tester.runAsync(() async {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    });
    await tester.pump();

    final gesture = await tester.startGesture(const Offset(150, 150));
    await gesture.moveBy(const Offset(30, 20));
    await tester.pump();
    await gesture.up();
    await tester.pump(const Duration(milliseconds: 100));
    await tester.runAsync(() async {
      await Future<void>.delayed(const Duration(milliseconds: 100));
    });
    await tester.pump();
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

  testWidgets(
    'ne demande que la portion visible du document (pas les marges)',
    (tester) async {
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
    },
  );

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
    expect(
      request.y + request.height,
      greaterThanOrEqualTo(visibleBottom - 1e-6),
    );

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
    expect(
      request.outWidth,
      closeTo((expectedRight - expectedLeft) * display, 1.5),
    );
    expect(
      request.outHeight,
      closeTo((expectedBottom - expectedTop) * display, 1.5),
    );
  });

  testWidgets(
    'la zone visible inclut toute la hauteur, barre de navigation comprise',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = _FrameSession(null);
      addTearDown(session.dispose);
      final zoom = CanvasZoom()..setFactor(8);
      await tester.pumpWidget(
        MaterialApp(
          home: MediaQuery(
            data: const MediaQueryData(
              size: Size(800, 600),
              viewPadding: EdgeInsets.only(bottom: 72),
              padding: EdgeInsets.only(bottom: 72),
            ),
            child: Scaffold(
              body: CanvasPane(session: session, zoom: zoom),
            ),
          ),
        ),
      );
      await tester.pump();

      final request = session.requests.last;
      const docW = 5472.0;
      const docH = 2736.0;
      final fit = math.min((800 - 56) / docW, (600 - 56) / docH);
      final display = fit * 8;
      final canvasH = docH * display;
      final originY = (600 - canvasH) / 2;
      final visibleTop = -originY / display;
      final visibleBottom = (600 - originY) / display;
      final marginY = visibleBottom - visibleTop;
      final expectedTop = math.max(0.0, visibleTop - marginY);
      final expectedBottom = math.min(docH, visibleBottom + marginY);
      expect(request.y, closeTo(expectedTop, 0.01));
      expect(request.y + request.height, closeTo(expectedBottom, 0.01));
    },
  );

  testWidgets('un patch transparent laisse voir le damier et non le fond', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 400);
    addTearDown(tester.view.reset);

    final session = _RustFrameSession(null);
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Damier', width: 100, height: 100),
    );
    final boundaryKey = GlobalKey();
    await tester.pumpWidget(
      RepaintBoundary(
        key: boundaryKey,
        child: MaterialApp(
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      ),
    );
    await tester.pump();

    final base = Uint8List(100 * 100 * 4);
    for (var i = 0; i < 100 * 100; i++) {
      base[i * 4] = 10;
      base[i * 4 + 1] = 80;
      base[i * 4 + 2] = 200;
      base[i * 4 + 3] = 255;
    }
    const viewport = CanvasViewportRequest(
      x: 0,
      y: 0,
      width: 100,
      height: 100,
      outWidth: 100,
      outHeight: 100,
    );
    session._frame = CanvasFrame(
      width: 100,
      height: 100,
      pixels: base,
      revision: 1,
      viewport: viewport,
    );
    session.notifyListeners();
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 100)),
    );
    await tester.pump();

    // Patch cumulé depuis la base : 30×30 pixels seulement, trou transparent
    // au centre (le damier sous la frame doit rester visible).
    final patch = Uint8List(30 * 30 * 4);
    for (var y = 0; y < 30; y++) {
      for (var x = 0; x < 30; x++) {
        final offset = (y * 30 + x) * 4;
        if ((x - 15) * (x - 15) + (y - 15) * (y - 15) < 100) {
          patch[offset] = 0;
          patch[offset + 1] = 0;
          patch[offset + 2] = 0;
          patch[offset + 3] = 0;
        } else {
          patch[offset] = 10;
          patch[offset + 1] = 80;
          patch[offset + 2] = 200;
          patch[offset + 3] = 255;
        }
      }
    }
    session._frame = CanvasFrame(
      width: 100,
      height: 100,
      pixels: patch,
      revision: 2,
      viewport: viewport,
      updatedRegion: const Rect.fromLTWH(20, 20, 30, 30),
    );
    session.notifyListeners();
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 100)),
    );
    await tester.pump();

    await tester.runAsync(() async {
      final boundary =
          boundaryKey.currentContext!.findRenderObject()
              as RenderRepaintBoundary;
      final image = await boundary.toImage(pixelRatio: 1);
      final data = await image.toByteData(
        format: ui.ImageByteFormat.rawStraightRgba,
      );
      final bytes = data!.buffer.asUint8List();
      final offset = (148 * 400 + 148) * 4;
      final pixel = (
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
      );
      // Le trou transparent du patch doit laisser apparaître une case claire
      // ou sombre du damier, jamais le fond (alpha 0 ou noir).
      expect(
        pixel == (0xE2, 0xE6, 0xEC, 0xFF) || pixel == (0xC8, 0xCF, 0xDA, 0xFF),
        isTrue,
        reason: 'pixel au centre du patch : $pixel',
      );
      final skyOffset = (110 * 400 + 110) * 4;
      expect(
        (
          bytes[skyOffset],
          bytes[skyOffset + 1],
          bytes[skyOffset + 2],
          bytes[skyOffset + 3],
        ),
        (10, 80, 200, 255),
      );
      image.dispose();
    });
  });

  testWidgets('le damier est borné à la zone visible à fort zoom', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(800, 600);
    addTearDown(tester.view.reset);

    final session = _FrameSession(null);
    addTearDown(session.dispose);
    final zoom = CanvasZoom()..setFactor(16);
    await _pumpCanvas(tester, session, zoom: zoom);
    await tester.pump();

    final paint = tester.widget<CustomPaint>(
      find.byKey(const ValueKey('canvas-checkerboard')),
    );
    final dynamic painter = paint.painter;
    final Rect clip = painter.clip;
    expect(clip.width, greaterThan(0));
    expect(clip.height, greaterThan(0));
    expect(clip.width, lessThanOrEqualTo(800));
    expect(clip.height, lessThanOrEqualTo(600));
  });

  testWidgets(
    'un geste de dessin plafonne la frame de travail puis restaure la pleine résolution',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = _RustFrameSession(null);
      addTearDown(session.dispose);
      final zoom = CanvasZoom()..setFactor(4);
      await _pumpCanvas(tester, session, zoom: zoom);
      await tester.pump();
      expect(session.requests, isNotEmpty);
      final initial = session.requests.last;
      expect(math.max(initial.outWidth, initial.outHeight), greaterThan(1024));
      session.selectTool('draw');
      await tester.pump();

      final gesture = await tester.startGesture(const Offset(400, 300));
      await tester.pump();
      await gesture.moveBy(const Offset(20, 10));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 120));
      final working = session.requests.last;
      expect(
        math.max(working.outWidth, working.outHeight),
        lessThanOrEqualTo(1024),
      );

      await gesture.up();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 120));
      final restored = session.requests.last;
      expect(
        math.max(restored.outWidth, restored.outHeight),
        greaterThan(1024),
      );
    },
  );

  testWidgets(
    'un déplacement Disposition plafonne la frame de travail puis restaure la pleine résolution',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = _RustFrameSession(null);
      addTearDown(session.dispose);
      final zoom = CanvasZoom()..setFactor(4);
      await _pumpCanvas(tester, session, zoom: zoom);
      await tester.pump();
      expect(session.requests, isNotEmpty);
      final initial = session.requests.last;
      expect(math.max(initial.outWidth, initial.outHeight), greaterThan(1024));
      session.selectLayer('l-bg');
      session.selectTool('arrange');
      await tester.pump();

      final gesture = await tester.startGesture(const Offset(400, 300));
      await tester.pump();
      await gesture.moveBy(const Offset(20, 10));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 120));
      final working = session.requests.last;
      expect(
        math.max(working.outWidth, working.outHeight),
        lessThanOrEqualTo(512),
      );
      expect(working.outWidth * working.outHeight, lessThanOrEqualTo(262144));

      await gesture.up();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 120));
      final restored = session.requests.last;
      expect(
        math.max(restored.outWidth, restored.outHeight),
        greaterThan(1024),
      );
    },
  );

  testWidgets('une frame partielle est décodée en patch superposé à la base', (
    tester,
  ) async {
    final session = _FrameSession(null);
    addTearDown(session.dispose);
    await _pumpCanvas(tester, session);
    await tester.pump();

    final fullPixels = Uint8List(64 * 64 * 4);
    for (var i = 0; i < 64 * 64; i++) {
      fullPixels[i * 4] = 20;
      fullPixels[i * 4 + 3] = 255;
    }
    session._frame = CanvasFrame(
      width: 64,
      height: 64,
      pixels: fullPixels,
      revision: 1,
    );
    session.notifyListeners();
    await tester.runAsync(() async {
      await Future<void>.delayed(const Duration(milliseconds: 100));
    });
    await tester.pump();
    expect(find.byKey(const ValueKey('canvas-frame-image')), findsOneWidget);

    final patch = Uint8List(4 * 4 * 4);
    for (var y = 0; y < 4; y++) {
      for (var x = 0; x < 4; x++) {
        final offset = (y * 4 + x) * 4;
        patch[offset] = 240;
      }
    }
    session._frame = CanvasFrame(
      width: 64,
      height: 64,
      pixels: patch,
      revision: 2,
      updatedRegion: const Rect.fromLTWH(10, 10, 4, 4),
    );
    session.notifyListeners();
    await tester.runAsync(() async {
      await Future<void>.delayed(const Duration(milliseconds: 100));
    });
    await tester.pump();

    final paint = tester.widget<CustomPaint>(
      find.byKey(const ValueKey('canvas-frame-image')),
    );
    final dynamic painter = paint.painter;
    expect(painter.patchImage, isNotNull);
    expect(painter.patchRect, const Rect.fromLTWH(10, 10, 4, 4));
  });

  testWidgets(
    'une frame prémultipliée est décodée sans double prémultiplication',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);

      Future<List<int>> renderFrame(CanvasFrame frame) async {
        final session = _FrameSession(frame);
        addTearDown(session.dispose);
        final boundaryKey = GlobalKey();
        await tester.pumpWidget(
          RepaintBoundary(
            key: boundaryKey,
            child: MaterialApp(
              home: Scaffold(
                body: CanvasPane(session: session, zoom: CanvasZoom()),
              ),
            ),
          ),
        );
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 100)),
        );
        await tester.pump();
        late List<int> pixel;
        await tester.runAsync(() async {
          final boundary =
              boundaryKey.currentContext!.findRenderObject()
                  as RenderRepaintBoundary;
          final image = await boundary.toImage(pixelRatio: 1);
          final data = await image.toByteData(
            format: ui.ImageByteFormat.rawStraightRgba,
          );
          final bytes = data!.buffer.asUint8List();
          const offset = (200 * 400 + 200) * 4;
          pixel = [
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
          ];
          image.dispose();
        });
        return pixel;
      }

      // Frame droite historique [200,100,50,128] vs frame GPU équivalente déjà
      // prémultipliée [100,50,25,128] : le rendu doit être identique.
      final straight = CanvasFrame(
        width: 2,
        height: 2,
        pixels: Uint8List.fromList([
          200,
          100,
          50,
          128,
          200,
          100,
          50,
          128,
          200,
          100,
          50,
          128,
          200,
          100,
          50,
          128,
        ]),
        revision: 1,
      );
      final premultiplied = CanvasFrame(
        width: 2,
        height: 2,
        pixels: Uint8List.fromList([
          100,
          50,
          25,
          128,
          100,
          50,
          25,
          128,
          100,
          50,
          25,
          128,
          100,
          50,
          25,
          128,
        ]),
        revision: 1,
      );
      markFramePremultiplied(premultiplied, true);
      final straightPixel = await renderFrame(straight);
      final premulPixel = await renderFrame(premultiplied);
      expect(premulPixel, straightPixel);
    },
  );

  testWidgets(
    'un déplacement de calque demande une frame avec l\'anti-rebond court',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);

      final session = _TransformFrameSession();
      addTearDown(session.dispose);
      await _pumpCanvas(tester, session);
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 100)),
      );
      await tester.pump();
      final before = session.requests.length;

      session.touchContent();
      await tester.pump(const Duration(milliseconds: 20));
      expect(
        session.requests.length,
        greaterThan(before),
        reason: 'le contenu doit rafraîchir en ~16 ms, pas attendre 90 ms',
      );
    },
  );

  testWidgets('regroupe les demandes après un pan (anti-rebond)', (
    tester,
  ) async {
    final session = _FrameSession(null);
    addTearDown(session.dispose);
    session.selectTool('hand');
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

  testWidgets(
    'notifications rapides coalescées : une seule demande par frame',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);

      final session = _TransformFrameSession();
      addTearDown(session.dispose);
      await _pumpCanvas(tester, session);
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 100)),
      );
      await tester.pump();
      final before = session.requests.length;

      for (var i = 0; i < 8; i++) {
        session.touchContent();
      }
      await tester.pump(const Duration(milliseconds: 20));
      expect(
        session.requests.length,
        before + 1,
        reason: 'la dernière notification gagne, sans rafale de requêtes',
      );
      // Aucun timer résiduel ne redéclenche de demande.
      await tester.pump(const Duration(milliseconds: 200));
      expect(session.requests.length, before + 1);
    },
  );

  testWidgets(
    'un drag Disposition à délai nul part au plus une fois par frame',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = _ArrangeContentSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      final zoom = CanvasZoom()..setFactor(4);
      await _pumpCanvas(tester, session, zoom: zoom);
      await tester.pump();
      session.selectTool('arrange');
      await tester.pump();

      final gesture = await tester.startGesture(const Offset(400, 300));
      await tester.pump();
      final before = session.requests.length;
      await gesture.moveBy(const Offset(-24, 12));
      await tester.pump(const Duration(milliseconds: 1));
      expect(
        session.requests.length,
        before + 1,
        reason: 'le drag à délai nul doit être envoyé sans attendre de timer',
      );
      final workingOutSize =
          session.requests.last.outWidth * session.requests.last.outHeight;
      expect(workingOutSize, lessThanOrEqualTo(262144));

      // Deux mouvements supplémentaires coalescent sur un seul envoi.
      await gesture.moveBy(const Offset(-12, 6));
      await gesture.moveBy(const Offset(-10, 4));
      await tester.pump();
      expect(session.requests.length, before + 2);
      await gesture.up();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 120));
    },
  );

  testWidgets('un pan rapide garde uniquement la dernière géométrie', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(800, 600);
    addTearDown(tester.view.reset);

    final session = _FrameSession(null);
    addTearDown(session.dispose);
    final zoom = CanvasZoom()..setFactor(4);
    await _pumpCanvas(tester, session, zoom: zoom);
    await tester.pump();
    session.selectTool('hand');
    await tester.pump();
    final before = session.requests.length;

    final gesture = await tester.startGesture(const Offset(400, 300));
    await gesture.moveBy(const Offset(-120, 0));
    await tester.pump(const Duration(milliseconds: 20));
    await gesture.moveBy(const Offset(-120, 0));
    await tester.pump(const Duration(milliseconds: 20));
    expect(session.requests.length, before, reason: 'anti-rebond en cours');
    await tester.pump(const Duration(milliseconds: 120));
    expect(
      session.requests.length,
      before + 1,
      reason: 'un seul envoi, avec la dernière géométrie',
    );
    final request = session.requests.last;
    expect(
      request.x,
      greaterThan(session.requests[before - 1].x),
      reason: 'la géométrie envoyée reflète le pan cumulé final',
    );
    await gesture.up();
    await tester.pump();
  });

  testWidgets('une frame inchangée n\'est ni redécodée ni réappliquée', (
    tester,
  ) async {
    final session = _FrameSession(null);
    addTearDown(session.dispose);
    await _pumpCanvas(tester, session);
    await tester.pump();

    final pixels = Uint8List.fromList([
      10,
      20,
      30,
      255,
      10,
      20,
      30,
      255,
      10,
      20,
      30,
      255,
      10,
      20,
      30,
      255,
    ]);
    session._frame = CanvasFrame(
      width: 2,
      height: 2,
      pixels: pixels,
      revision: 1,
    );
    session.notifyListeners();
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 100)),
    );
    await tester.pump();
    dynamic painter = tester
        .widget<CustomPaint>(find.byKey(const ValueKey('canvas-frame-image')))
        .painter;
    final firstImage = painter.image;
    expect(firstImage, isNotNull);

    // Même objet réémis : aucun décodage.
    session.notifyListeners();
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 50)),
    );
    await tester.pump();
    painter = tester
        .widget<CustomPaint>(find.byKey(const ValueKey('canvas-frame-image')))
        .painter;
    expect(identical(painter.image, firstImage), isTrue);

    // Nouvel objet, même révision et mêmes pixels : aucun décodage non plus.
    session._frame = CanvasFrame(
      width: 2,
      height: 2,
      pixels: Uint8List.fromList(pixels),
      revision: 1,
    );
    session.notifyListeners();
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 50)),
    );
    await tester.pump();
    painter = tester
        .widget<CustomPaint>(find.byKey(const ValueKey('canvas-frame-image')))
        .painter;
    expect(identical(painter.image, firstImage), isTrue);
  });
}
