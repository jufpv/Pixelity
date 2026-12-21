import 'dart:math' as math;

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/data/zero_copy_surface.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

/// Double du canal natif zéro-copie : enregistre les redimensionnements et
/// présentations de la surface directe.
class _FakeZeroCopyHost extends PlatformZeroCopySurface {
  int createdCount = 0;
  final List<(int, int)> createdSizes = [];
  final List<(int, int)> resizeCalls = [];
  int presentCalls = 0;
  int releaseCalls = 0;
  bool failCreate = false;
  int _nextTextureId = 41;

  @override
  Future<bool> isSupported() async => true;

  @override
  Future<ZeroCopySurfaceDescriptor?> createSurface({
    required int width,
    required int height,
  }) async {
    createdCount++;
    createdSizes.add((width, height));
    if (failCreate) return null;
    return ZeroCopySurfaceDescriptor(
      textureId: _nextTextureId++,
      width: width,
      height: height,
      kind: 'test',
      vulkanExternalMemory: false,
    );
  }

  @override
  Future<bool> resize(
    int textureId, {
    required int width,
    required int height,
  }) async {
    resizeCalls.add((width, height));
    return true;
  }

  @override
  Future<void> present(int textureId) async {
    presentCalls++;
  }

  @override
  Future<void> release(int textureId) async {
    releaseCalls++;
  }
}

/// Session de test qui expose le chemin direct et simule les révisions de
/// contenu du cœur (trait et déplacement live).
class _DirectSession extends MockSession {
  int _revision = 0;
  final ChangeNotifier _live = ChangeNotifier();
  bool _gestureActive = false;
  bool attached = false;

  int attachCalls = 0;
  int resizeViewportCalls = 0;
  final List<CanvasViewportRequest> presented = [];
  final List<CanvasViewportRequest> readbacks = [];
  bool strict = false;
  bool failAttach = false;
  bool failPresent = false;

  @override
  bool get usesRustCore => true;

  @override
  bool get requiresDirectViewport => strict;

  @override
  bool get supportsDirectViewport => true;

  @override
  int get contentRevision => _revision;

  @override
  Listenable get liveStateListenable => _live;

  @override
  Future<void> requestViewport(CanvasViewportRequest request) async {
    readbacks.add(request);
  }

  @override
  Future<bool> attachViewportSurface({
    required int surfaceId,
    required int width,
    required int height,
  }) async {
    attachCalls++;
    if (failAttach) return false;
    attached = true;
    return true;
  }

  @override
  Future<bool> resizeViewportSurface({
    required int width,
    required int height,
  }) async {
    resizeViewportCalls++;
    return true;
  }

  @override
  Future<void> detachViewportSurface() async {
    attached = false;
  }

  @override
  Future<bool> presentViewport(CanvasViewportRequest request) async {
    if (!attached || failPresent) return false;
    presented.add(request);
    return true;
  }

  void _emitContent() {
    _revision++;
    if (_gestureActive) {
      _live.notifyListeners();
    } else {
      notifyListeners();
    }
  }

  @override
  void beginStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {
    _gestureActive = true;
    _emitContent();
  }

  @override
  void updateStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {
    _emitContent();
  }

  @override
  void endStroke() {
    _gestureActive = false;
    _revision++;
    pushHistory('Pinceau', Icons.brush);
  }

  @override
  void cancelStroke() {
    _gestureActive = false;
    _revision++;
    notifyListeners();
  }

  @override
  void beginLayerTransform(String id) {
    _revision++;
    super.beginLayerTransform(id);
  }

  @override
  void updateLayerTransform(String id, double dx, double dy) {
    _revision++;
    // super notifie les auditeurs avec la révision déjà à jour.
    super.updateLayerTransform(id, dx, dy);
  }

  @override
  void endLayerTransform() {
    _revision++;
    super.endLayerTransform();
    notifyListeners();
  }

  @override
  void dispose() {
    _live.dispose();
    super.dispose();
  }
}

Future<void> _pumpFrames(WidgetTester tester, {int count = 6}) async {
  for (var i = 0; i < count; i++) {
    await tester.pump(const Duration(milliseconds: 20));
  }
}

Future<(_DirectSession, _FakeZeroCopyHost)> _pumpDirectCanvas(
  WidgetTester tester, {
  double factor = 4,
  bool strict = false,
  bool failCreate = false,
  bool failAttach = false,
  bool failPresent = false,
  CanvasZoom? zoom,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(800, 600);
  addTearDown(tester.view.reset);

  final original = PlatformZeroCopySurface.instance;
  final host = _FakeZeroCopyHost()..failCreate = failCreate;
  PlatformZeroCopySurface.instance = host;
  addTearDown(() => PlatformZeroCopySurface.instance = original);

  final session = _DirectSession()
    ..strict = strict
    ..failAttach = failAttach
    ..failPresent = failPresent;
  addTearDown(session.dispose);
  final canvasZoom = zoom ?? (CanvasZoom()..setFactor(factor));

  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: CanvasPane(session: session, zoom: canvasZoom),
      ),
    ),
  );
  await _pumpFrames(tester);

  if (failCreate || failAttach || failPresent) {
    return (session, host);
  }

  expect(session.attachCalls, 1, reason: 'surface directe attachée une fois');
  expect(find.byKey(const ValueKey('canvas-native-texture')), findsOneWidget);
  expect(session.presented, isNotEmpty);
  expect(host.resizeCalls, isEmpty, reason: 'pas de resize à l\'attachement');
  expect(session.resizeViewportCalls, 0);
  return (session, host);
}

void main() {
  testWidgets('surface directe : la géométrie reste stable pendant un trait', (
    tester,
  ) async {
    final (session, host) = await _pumpDirectCanvas(tester);
    final initial = session.presented.last;
    expect(
      initial.outWidth > 1024 || initial.outHeight > 1024,
      isTrue,
      reason: 'la géométrie pleine résolution dépasse le plafond de travail',
    );
    final presentedBefore = session.presented.length;
    final createdBefore = host.createdCount;

    session.selectTool('draw');
    await tester.pump();
    final gesture = await tester.startGesture(const Offset(400, 300));
    await tester.pump();
    await gesture.moveBy(const Offset(20, 10));
    await _pumpFrames(tester);

    expect(
      session.presented.length,
      greaterThan(presentedBefore),
      reason: 'les frames directes continuent pendant le trait',
    );
    for (final request in session.presented.skip(presentedBefore)) {
      expect(request.outWidth, initial.outWidth);
      expect(request.outHeight, initial.outHeight);
      expect(request.x, closeTo(initial.x, 1e-6));
      expect(request.y, closeTo(initial.y, 1e-6));
      expect(request.width, closeTo(initial.width, 1e-6));
      expect(request.height, closeTo(initial.height, 1e-6));
    }
    expect(host.resizeCalls, isEmpty);
    expect(session.resizeViewportCalls, 0);

    await gesture.up();
    await _pumpFrames(tester, count: 8);
    expect(
      host.resizeCalls,
      isEmpty,
      reason: 'aucun resize de surface au relâchement du trait',
    );
    expect(session.resizeViewportCalls, 0);
    expect(host.createdCount, createdBefore, reason: 'surface réutilisée');
    final afterStroke = session.presented.last;
    expect(afterStroke.outWidth, initial.outWidth);
    expect(afterStroke.outHeight, initial.outHeight);
  });

  testWidgets(
    'surface directe : la géométrie reste stable pendant un drag Disposition',
    (tester) async {
      final (session, host) = await _pumpDirectCanvas(tester);
      final initial = session.presented.last;
      final presentedBefore = session.presented.length;

      session.selectLayer('l-bg');
      session.selectTool('arrange');
      await tester.pump();
      final gesture = await tester.startGesture(const Offset(400, 300));
      await tester.pump();
      await gesture.moveBy(const Offset(24, 12));
      await _pumpFrames(tester);

      expect(
        session.presented.length,
        greaterThan(presentedBefore),
        reason: 'les frames directes continuent pendant le déplacement',
      );
      for (final request in session.presented.skip(presentedBefore)) {
        expect(request.outWidth, initial.outWidth);
        expect(request.outHeight, initial.outHeight);
        expect(request.x, closeTo(initial.x, 1e-6));
        expect(request.y, closeTo(initial.y, 1e-6));
        expect(request.width, closeTo(initial.width, 1e-6));
        expect(request.height, closeTo(initial.height, 1e-6));
      }
      expect(host.resizeCalls, isEmpty);
      expect(session.resizeViewportCalls, 0);

      await gesture.up();
      await _pumpFrames(tester, count: 8);
      expect(host.resizeCalls, isEmpty);
      expect(session.resizeViewportCalls, 0);
      final afterDrag = session.presented.last;
      expect(afterDrag.outWidth, initial.outWidth);
      expect(afterDrag.outHeight, initial.outHeight);
    },
  );

  testWidgets(
    'surface directe : un vrai changement de viewport redimensionne la surface',
    (tester) async {
      final (session, host) = await _pumpDirectCanvas(tester);
      final initial = session.presented.last;
      final initialSize = (initial.outWidth, initial.outHeight);

      // Rotation / redimensionnement du viewport : la surface directe doit
      // suivre la nouvelle géométrie.
      tester.view.physicalSize = const Size(600, 800);
      await tester.pump();
      await _pumpFrames(tester);

      expect(session.presented.length, greaterThan(0));
      final resized = session.presented.last;
      expect(
        (resized.outWidth, resized.outHeight),
        isNot(initialSize),
        reason: 'la nouvelle géométrie change les dimensions de sortie',
      );
      expect(host.resizeCalls, isNotEmpty);
      expect(session.resizeViewportCalls, greaterThan(0));
      expect(host.createdCount, 1, reason: 'la même surface est réutilisée');
    },
  );

  testWidgets(
    'surface directe : le pan garde la texture ancrée au dernier viewport présenté',
    (tester) async {
      final (session, host) = await _pumpDirectCanvas(tester);
      final texture = find.byKey(const ValueKey('canvas-native-texture'));
      expect(texture, findsOneWidget);
      expect(
        find.byKey(const ValueKey('canvas-checkerboard')),
        findsNothing,
        reason: 'le shader GPU compose déjà le damier en mode direct',
      );

      session.selectTool('hand');
      await tester.pump();
      final beforePan = tester.getRect(texture);
      final presentedBefore = session.presented.length;

      final gesture = await tester.startGesture(const Offset(400, 300));
      await tester.pump();
      await gesture.moveBy(const Offset(120, 80));
      await tester.pump();

      // Avant la frame directe suivante, la texture reste en coordonnées
      // document : elle suit le pan sans être étirée dans la nouvelle zone.
      final duringPan = tester.getRect(texture);
      expect(duringPan.left, closeTo(beforePan.left + 120, 0.01));
      expect(duringPan.top, closeTo(beforePan.top + 80, 0.01));
      expect(duringPan.width, closeTo(beforePan.width, 0.01));
      expect(duringPan.height, closeTo(beforePan.height, 0.01));
      expect(
        session.presented.length,
        presentedBefore,
        reason: 'anti-rebond : pas de nouvelle présentation pendant le geste',
      );

      await gesture.up();
      await _pumpFrames(tester, count: 12);
      expect(session.presented.length, greaterThan(presentedBefore));
      final next = session.presented.last;

      // Après la présentation suivante, la destination correspond au viewport
      // réellement présenté (document * display) dans la nouvelle vue.
      final doc = session.document!;
      const viewport = Size(800, 600);
      final fit = math.min(
        (viewport.width - 56) / doc.width,
        (viewport.height - 56) / doc.height,
      );
      final display = fit * 4;
      final origin = Offset(
        (viewport.width - doc.width * display) / 2 + 120,
        (viewport.height - doc.height * display) / 2 + 80,
      );
      final expected = Rect.fromLTWH(
        origin.dx + next.x * display,
        origin.dy + next.y * display,
        next.width * display,
        next.height * display,
      );
      final afterNextPresent = tester.getRect(texture);
      expect(afterNextPresent.left, closeTo(expected.left, 0.5));
      expect(afterNextPresent.top, closeTo(expected.top, 0.5));
      expect(afterNextPresent.width, closeTo(expected.width, 0.5));
      expect(afterNextPresent.height, closeTo(expected.height, 0.5));
      expect(host.resizeCalls, isEmpty);
    },
  );

  testWidgets(
    'surface directe : le pincement zoome sans redimensionner la surface',
    (tester) async {
      final (session, host) = await _pumpDirectCanvas(tester, factor: 6);
      expect(
        find.byKey(const ValueKey('canvas-native-texture')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('canvas-checkerboard')), findsNothing);

      session.selectTool('hand');
      await tester.pump();
      final initial = session.presented.last;
      final resizeBefore = host.resizeCalls.length;
      final sessionResizeBefore = session.resizeViewportCalls;
      final createdBefore = host.createdCount;
      final presentedBefore = session.presented.length;

      final first = await tester.startGesture(
        const Offset(300, 300),
        pointer: 1,
      );
      final second = await tester.startGesture(
        const Offset(500, 300),
        pointer: 2,
      );
      await tester.pump();
      for (var i = 0; i < 6; i++) {
        await first.moveBy(const Offset(-8, 0));
        await second.moveBy(const Offset(8, 0));
        await tester.pump(const Duration(milliseconds: 16));
      }

      expect(
        host.resizeCalls.length,
        resizeBefore,
        reason: 'aucun resize natif pendant le pincement',
      );
      expect(session.resizeViewportCalls, sessionResizeBefore);
      expect(host.createdCount, createdBefore);
      expect(
        session.presented.length,
        presentedBefore,
        reason: 'l\'anti-rebond de 90 ms absorbe les mouvements du pincement',
      );

      await first.up();
      await second.up();
      await _pumpFrames(tester, count: 10);

      expect(session.presented.length, greaterThan(presentedBefore));
      final after = session.presented.last;
      expect(
        (after.outWidth, after.outHeight),
        (initial.outWidth, initial.outHeight),
        reason: 'les dimensions de sortie restent stables à ce zoom',
      );
      expect(host.resizeCalls.length, resizeBefore);
      expect(session.resizeViewportCalls, sessionResizeBefore);
      expect(host.createdCount, createdBefore);
    },
  );

  testWidgets(
    'surface directe : pincement ancré au document, foyer conservé, sans resize ni readback',
    (tester) async {
      final zoom = CanvasZoom()..setFactor(6);
      final (session, host) = await _pumpDirectCanvas(
        tester,
        strict: true,
        zoom: zoom,
      );
      final texture = find.byKey(const ValueKey('canvas-native-texture'));
      expect(texture, findsOneWidget);
      expect(find.byKey(const ValueKey('canvas-checkerboard')), findsNothing);

      session.selectTool('hand');
      await tester.pump();

      final initial = session.presented.last;
      final initialFactor = zoom.factor;
      final initialCount = session.presented.length;
      final initialResizeCalls = session.resizeViewportCalls;
      final initialHostResizeCalls = host.resizeCalls.length;
      final initialCreated = host.createdCount;
      final initialAttach = session.attachCalls;
      final canvasState = tester.state(find.byType(CanvasPane));
      final textureElement = tester.element(texture);

      final doc = session.document!;
      const viewport = Size(800, 600);
      final fit = math.min(
        (viewport.width - 56) / doc.width,
        (viewport.height - 56) / doc.height,
      );
      double displayFor(double factor) => fit * factor;
      Offset originOf(
        Rect rect,
        CanvasViewportRequest request,
        double display,
      ) => Offset(
        rect.left - request.x * display,
        rect.top - request.y * display,
      );

      final initialRect = tester.getRect(texture);
      final initialDisplay = displayFor(initialFactor);
      final initialOrigin = originOf(initialRect, initial, initialDisplay);
      var firstPos = const Offset(300, 300);
      var secondPos = const Offset(500, 300);
      final initialFocal = (firstPos + secondPos) / 2;
      final focalDocPoint = (initialFocal - initialOrigin) / initialDisplay;

      final first = await tester.startGesture(firstPos, pointer: 1);
      final second = await tester.startGesture(secondPos, pointer: 2);
      await tester.pump();

      for (var i = 0; i < 6; i++) {
        const firstDelta = Offset(-10, -3);
        const secondDelta = Offset(12, 5);
        firstPos += firstDelta;
        secondPos += secondDelta;
        await first.moveBy(firstDelta);
        await second.moveBy(secondDelta);
        await tester.pump(const Duration(milliseconds: 16));

        final factor = zoom.factor;
        final display = displayFor(factor);
        final rect = tester.getRect(texture);
        // La texture reste ancrée à la géométrie document de la dernière frame
        // présentée et subit une mise à l'échelle uniforme : pas d'étirement.
        expect(rect.width, closeTo(initial.width * display, 0.01));
        expect(rect.height, closeTo(initial.height * display, 0.01));
        expect(
          rect.width / rect.height,
          closeTo(initialRect.width / initialRect.height, 0.001),
        );
        final origin = originOf(rect, initial, display);
        final focal = (firstPos + secondPos) / 2;
        final focalScreen = origin + focalDocPoint * display;
        expect(focalScreen.dx, closeTo(focal.dx, 0.01));
        expect(focalScreen.dy, closeTo(focal.dy, 0.01));

        expect(session.presented.length, initialCount);
        expect(session.resizeViewportCalls, initialResizeCalls);
        expect(host.resizeCalls.length, initialHostResizeCalls);
        expect(host.createdCount, initialCreated);
        expect(session.readbacks, isEmpty);
        expect(tester.state(find.byType(CanvasPane)), same(canvasState));
        expect(tester.element(texture), same(textureElement));
        expect(tester.takeException(), isNull);
      }
      expect(zoom.factor, greaterThan(initialFactor));

      // Même après une pause plus longue que l'anti-rebond, doigts posés :
      // aucune requête de viewport ni resize natif pendant le pincement.
      await tester.pump(const Duration(milliseconds: 120));
      expect(session.presented.length, initialCount);
      expect(session.resizeViewportCalls, initialResizeCalls);
      expect(host.resizeCalls.length, initialHostResizeCalls);

      const firstDelta = Offset(-6, 4);
      const secondDelta = Offset(8, -2);
      firstPos += firstDelta;
      secondPos += secondDelta;
      await first.moveBy(firstDelta);
      await second.moveBy(secondDelta);
      await tester.pump(const Duration(milliseconds: 16));
      final finalFocal = (firstPos + secondPos) / 2;

      await first.up();
      await second.up();
      await tester.pump(const Duration(milliseconds: 40));
      expect(
        session.presented.length,
        initialCount,
        reason: 'anti-rebond de 90 ms après le relèvement des doigts',
      );

      await _pumpFrames(tester, count: 12);
      expect(
        session.presented.length,
        initialCount + 1,
        reason: 'une seule demande différée après le pincement',
      );
      final next = session.presented.last;
      expect(
        (next.outWidth, next.outHeight),
        (initial.outWidth, initial.outHeight),
        reason: 'la géométrie de sortie reste stable pendant le pincement',
      );
      expect(next.width, lessThan(initial.width));
      expect(session.resizeViewportCalls, initialResizeCalls);
      expect(host.resizeCalls.length, initialHostResizeCalls);
      expect(host.createdCount, initialCreated);
      expect(session.attachCalls, initialAttach);
      expect(session.readbacks, isEmpty);

      final finalFactor = zoom.factor;
      expect(finalFactor, greaterThan(initialFactor));
      final finalDisplay = displayFor(finalFactor);
      final afterRect = tester.getRect(texture);
      expect(afterRect.width, closeTo(next.width * finalDisplay, 0.5));
      expect(afterRect.height, closeTo(next.height * finalDisplay, 0.5));
      final afterOrigin = originOf(afterRect, next, finalDisplay);
      final focalAfter = afterOrigin + focalDocPoint * finalDisplay;
      expect(focalAfter.dx, closeTo(finalFocal.dx, 0.5));
      expect(focalAfter.dy, closeTo(finalFocal.dy, 0.5));
      expect(tester.state(find.byType(CanvasPane)), same(canvasState));
      expect(tester.element(texture), same(textureElement));
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'surface directe : un changement de dimensions au pincement ne redimensionne qu\'une fois après le geste',
    (tester) async {
      final (session, host) = await _pumpDirectCanvas(tester, factor: 4);
      final texture = find.byKey(const ValueKey('canvas-native-texture'));
      session.selectTool('hand');
      await tester.pump();

      final initial = session.presented.last;
      final initialCount = session.presented.length;
      final first = await tester.startGesture(
        const Offset(300, 300),
        pointer: 1,
      );
      final second = await tester.startGesture(
        const Offset(500, 300),
        pointer: 2,
      );
      await tester.pump();
      for (var i = 0; i < 4; i++) {
        await first.moveBy(const Offset(-10, -3));
        await second.moveBy(const Offset(12, 5));
        await tester.pump(const Duration(milliseconds: 16));
      }
      expect(session.presented.length, initialCount);
      expect(host.resizeCalls, isEmpty);
      expect(session.resizeViewportCalls, 0);

      await first.up();
      await second.up();
      await _pumpFrames(tester, count: 12);
      expect(session.presented.length, initialCount + 1);
      final next = session.presented.last;
      expect((
        next.outWidth,
        next.outHeight,
      ), isNot((initial.outWidth, initial.outHeight)));
      expect(host.resizeCalls, hasLength(1));
      expect(session.resizeViewportCalls, 1);
      expect(
        find.byKey(const ValueKey('canvas-native-texture')),
        findsOneWidget,
      );
      expect(texture, findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'mode strict : une présentation directe refusée affiche l\'erreur sans readback',
    (tester) async {
      final (session, host) = await _pumpDirectCanvas(
        tester,
        strict: true,
        failPresent: true,
      );
      await _pumpFrames(tester, count: 10);

      expect(find.byKey(const ValueKey('canvas-direct-error')), findsOneWidget);
      expect(find.text('Rendu GPU zéro-copie indisponible'), findsOneWidget);
      expect(find.byKey(const ValueKey('canvas-native-texture')), findsNothing);
      expect(session.readbacks, isEmpty, reason: 'aucun repli readback');
      expect(
        session.attachCalls,
        2,
        reason: 'une seule tentative de recréation',
      );
      expect(host.createdCount, 2);
    },
  );

  testWidgets(
    'mode strict : une création de surface impossible affiche l\'erreur sans readback',
    (tester) async {
      final (session, host) = await _pumpDirectCanvas(
        tester,
        strict: true,
        failCreate: true,
      );
      await _pumpFrames(tester, count: 10);

      expect(find.byKey(const ValueKey('canvas-direct-error')), findsOneWidget);
      expect(find.text('Rendu GPU zéro-copie indisponible'), findsOneWidget);
      expect(session.readbacks, isEmpty, reason: 'aucun repli readback');
      expect(session.attachCalls, 0);
      expect(host.createdCount, 2, reason: 'une seule tentative de recréation');
    },
  );
}
