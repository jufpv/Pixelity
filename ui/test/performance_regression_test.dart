import 'dart:async';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/ffi_session.dart';
import 'package:pixelity/data/frame_transport.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:pixelity/src/rust/frb_generated.dart';
import 'package:material_ui/material_ui.dart';

/// Retrouve la bibliothèque native construite par `cargo build -p pixelity-ffi`.
String? _libraryPath() {
  final override = Platform.environment['PIXELITY_FFI_LIB'];
  if (override != null && override.isNotEmpty) return override;
  final fileName = Platform.isMacOS
      ? 'libpixelity_ffi.dylib'
      : 'libpixelity_ffi.so';
  for (final profile in ['debug', 'release']) {
    final file = File('../core/target/$profile/$fileName');
    if (file.existsSync()) return file.absolute.path;
  }
  return null;
}

/// Session de test minimale qui enregistre les demandes de viewport.
class _RecordingFrameSession extends MockSession {
  final List<CanvasViewportRequest> requests = [];
  int _revision = 0;

  @override
  bool get usesRustCore => true;

  @override
  int get contentRevision => _revision;

  @override
  Future<void> requestViewport(CanvasViewportRequest request) async {
    requests.add(request);
  }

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

/// Session qui simule le geste Disposition en incrémentant la révision.
class _DragFrameSession extends _RecordingFrameSession {
  int _dragRevision = 0;

  @override
  int get contentRevision => _dragRevision;

  void touchContent() {
    _dragRevision++;
    notifyListeners();
  }
}

/// Session légère sans FFI qui reproduit le routage des gestes de FfiSession :
/// les échantillons de contenu passent par le canal live, seule la fin (ou
/// l'annulation) notifie le notifier UI.
class _LiveStrokeFrameSession extends _RecordingFrameSession {
  final ChangeNotifier _live = ChangeNotifier();
  int _strokeRevision = 0;
  bool _gestureActive = false;

  @override
  Listenable get liveStateListenable => _live;

  @override
  int get contentRevision => _strokeRevision;

  void _emitContent() {
    _strokeRevision++;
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
  }) => _emitContent();

  @override
  void endStroke() {
    _gestureActive = false;
    _strokeRevision++;
    pushHistory('Pinceau', Icons.brush);
  }

  @override
  void cancelStroke() {
    _gestureActive = false;
    _strokeRevision++;
    notifyListeners();
  }

  @override
  void dispose() {
    _live.dispose();
    super.dispose();
  }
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

VectorData _rectangleVector(double x, double y, double width, double height) =>
    VectorData(
      path: VectorPathData([
        SubpathData(
          nodes: [
            PathNodeData(point: VectorPointData(x, y)),
            PathNodeData(point: VectorPointData(x + width, y)),
            PathNodeData(point: VectorPointData(x + width, y + height)),
            PathNodeData(point: VectorPointData(x, y + height)),
          ],
          closed: true,
        ),
      ]),
      fill: const FillData.solid(0xFFDC281E),
    );

void main() {
  group('garde-fous perf — canevas', () {
    testWidgets(
      'déplacement Disposition : frame de travail <= 512 px / 262144 px puis pleine résolution',
      (tester) async {
        tester.view.devicePixelRatio = 1;
        tester.view.physicalSize = const Size(800, 600);
        addTearDown(tester.view.reset);

        final session = _DragFrameSession();
        addTearDown(session.dispose);
        final zoom = CanvasZoom()..setFactor(4);
        await _pumpCanvas(tester, session, zoom: zoom);
        await tester.pump();
        expect(session.requests, isNotEmpty);
        final initial = session.requests.last;
        expect(
          math.max(initial.outWidth, initial.outHeight),
          greaterThan(1024),
        );

        session.selectLayer('l-bg');
        session.selectTool('arrange');
        await tester.pump();

        final gesture = await tester.startGesture(const Offset(400, 300));
        await tester.pump();
        await gesture.moveBy(const Offset(24, 12));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 120));
        final working = session.requests.last;
        final workingPixels = working.outWidth * working.outHeight;
        expect(working.outWidth, lessThanOrEqualTo(512));
        expect(working.outHeight, lessThanOrEqualTo(512));
        expect(workingPixels, lessThanOrEqualTo(262144));
        expect(
          workingPixels * 4,
          lessThanOrEqualTo(262144 * 4),
          reason: 'frame de drag RGBA8 <= 1 Mio',
        );
        // Pas d'overscan pendant le drag : la géométrie reste bornée à la
        // zone visible plafonnée.
        expect(working.width, lessThanOrEqualTo(4000));
        expect(working.height, lessThanOrEqualTo(3000));

        await gesture.up();
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 120));
        final restored = session.requests.last;
        expect(
          math.max(restored.outWidth, restored.outHeight),
          greaterThan(1024),
        );
        expect(
          restored.outWidth * restored.outHeight,
          greaterThan(workingPixels),
          reason: 'la pleine résolution est restaurée au relâchement',
        );
        debugPrint(
          'PERF drag_frame working=${working.outWidth}x${working.outHeight} '
          'bytes=${workingPixels * 4} restored=${restored.outWidth}x${restored.outHeight}',
        );
      },
    );
  });

  group('garde-fous perf — geste interactif (hors FFI)', () {
    testWidgets(
      'trait : canal live seul pendant begin/update, rebuild UI à endStroke',
      (tester) async {
        tester.view.devicePixelRatio = 1;
        tester.view.physicalSize = const Size(400, 300);
        addTearDown(tester.view.reset);

        final session = _LiveStrokeFrameSession();
        addTearDown(session.dispose);
        session.selectTool('draw');

        var screenBuilds = 0;
        var liveNotifications = 0;
        var uiNotifications = 0;
        session.liveStateListenable.addListener(() => liveNotifications++);
        session.addListener(() => uiNotifications++);

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: ListenableBuilder(
                listenable: session,
                builder: (context, _) {
                  screenBuilds++;
                  return CanvasPane(session: session, zoom: CanvasZoom());
                },
              ),
            ),
          ),
        );
        await tester.pump(const Duration(milliseconds: 120));
        final buildsBefore = screenBuilds;
        final requestsBefore = session.requests.length;
        final uiBefore = uiNotifications;

        session.beginStroke(x: 20, y: 20);
        await tester.pump();
        for (var i = 1; i <= 5; i++) {
          session.updateStroke(x: 20.0 + i * 4, y: 20);
          await tester.pump();
        }
        await tester.pump(const Duration(milliseconds: 30));

        expect(liveNotifications, greaterThan(0));
        expect(
          uiNotifications,
          uiBefore,
          reason: 'aucune notification UI pendant le trait',
        );
        expect(
          screenBuilds,
          buildsBefore,
          reason: 'l\'écran ne se reconstruit pas pendant le trait',
        );
        expect(
          session.requests.length,
          greaterThan(requestsBefore),
          reason:
              'le canevas continue de demander des frames via le canal live',
        );
        expect(session.contentRevision, greaterThan(0));

        session.endStroke();
        await tester.pump();
        expect(uiNotifications, greaterThan(uiBefore));
        expect(screenBuilds, greaterThan(buildsBefore));
        expect(session.history.last.label, 'Pinceau');
      },
    );
  });

  group('garde-fous perf — transport FFI', () {
    final libraryPath = _libraryPath();
    final skipReason = libraryPath == null
        ? 'libpixelity_ffi absente — lancez `cd core && cargo build -p pixelity-ffi`'
        : null;

    setUpAll(() async {
      if (libraryPath == null) return;
      await RustLib.init(externalLibrary: ExternalLibrary.open(libraryPath));
    });

    test('dirty-rect + patch : une frame complète de référence puis seulement la zone sale', () async {
      if (libraryPath == null) {
        markTestSkipped(skipReason!);
        return;
      }
      final session = await FfiSession.create();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(
          name: 'Perf patch',
          width: 256,
          height: 256,
          background: 'Transparent',
        ),
      );
      await session.flush();
      const viewport = CanvasViewportRequest(
        x: 0,
        y: 0,
        width: 256,
        height: 256,
        outWidth: 256,
        outHeight: 256,
      );
      await session.requestViewport(viewport);
      final base = session.canvasFrame!;
      expect(base.isValid, isTrue);
      expect(base.updatedRegion, isNull);
      final fullBytes = base.pixels.length;
      expect(fullBytes, 256 * 256 * 4);

      // Petit trait de pinceau : la dirty-rect ne couvre qu'une fraction de
      // la frame, le patch transféré doit être proportionnel à cette zone.
      session.setNumber('tool:draw', 'color', 0xFFFF0000);
      session.selectTool('draw');
      for (final entry in {
        'size': 6.0,
        'opacity': 1.0,
        'flow': 1.0,
        'hardness': 1.0,
        'smoothing': 0.0,
      }.entries) {
        session.setNumber('tool:draw', entry.key, entry.value);
      }
      session.beginStroke(x: 40, y: 60);
      session.updateStroke(x: 56, y: 60);
      session.endStroke();
      await session.flush();
      await session.requestViewport(viewport);
      final patch = session.canvasFrame!;
      expect(patch.isValid, isTrue);
      final region = patch.updatedRegion;
      expect(region, isNotNull);
      final regionW = region!.width.round();
      final regionH = region.height.round();
      final patchBytes = patch.pixels.length;
      expect(patchBytes, regionW * regionH * 4);
      expect(
        patchBytes * 2,
        lessThan(fullBytes),
        reason: 'le transport partiel exige moins de la moitié de la frame',
      );
      expect(
        patchBytes,
        lessThan(fullBytes ~/ 4),
        reason: 'un petit trait doit transférer une petite zone',
      );
      expect(region.left, lessThanOrEqualTo(40));
      expect(region.right, greaterThanOrEqualTo(56));
      expect(region.top, lessThanOrEqualTo(60));
      expect(region.bottom, greaterThanOrEqualTo(60));

      final premultiplied = isFramePremultiplied(patch);
      debugPrint(
        'PERF patch_brush full=$fullBytes bytes=$patchBytes '
        'ratio=${(patchBytes / fullBytes).toStringAsFixed(4)} '
        'region=${regionW}x$regionH premultiplied=$premultiplied',
      );
    });

    test(
      'déplacement de calque : dirty-rect locale et patch < 50 % de la frame',
      () async {
        if (libraryPath == null) {
          markTestSkipped(skipReason!);
          return;
        }
        final session = await FfiSession.create();
        addTearDown(session.dispose);
        session.createDocument(
          const NewDocumentSpec(
            name: 'Perf drag dirty',
            width: 256,
            height: 256,
            background: 'Transparent',
          ),
        );
        session.addVectorLayer(_rectangleVector(20, 30, 40, 40), name: 'Carre');
        await session.flush();
        final layer = session.layers.firstWhere((item) => item.name == 'Carre');
        expect(session.selectedLayer?.id, layer.id);
        const viewport = CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 256,
          height: 256,
          outWidth: 256,
          outHeight: 256,
        );
        await session.requestViewport(viewport);
        final base = session.canvasFrame!;
        expect(base.updatedRegion, isNull);
        final fullBytes = base.pixels.length;

        session.beginLayerTransform(layer.id);
        await session.flush();
        session.updateLayerTransform(layer.id, 12, 8);
        await session.flush();
        await session.requestViewport(viewport);
        final moved = session.canvasFrame!;
        expect(moved.isValid, isTrue);
        final region = moved.updatedRegion;
        expect(region, isNotNull);
        final regionW = region!.width.round();
        final regionH = region.height.round();
        final patchBytes = moved.pixels.length;
        expect(patchBytes, regionW * regionH * 4);
        expect(
          patchBytes * 2,
          lessThan(fullBytes),
          reason: 'la zone déplacée doit rester locale (< 50 % de la frame)',
        );
        expect(region.left, lessThanOrEqualTo(20));
        expect(region.right, greaterThanOrEqualTo(72));
        expect(region.top, lessThanOrEqualTo(30));
        expect(region.bottom, greaterThanOrEqualTo(78));
        expect(
          moved.pixels.length,
          lessThan(fullBytes),
          reason: 'pas de reconstruction plein tampon côté Dart',
        );
        session.endLayerTransform();
        await session.flush();
        final finished = session.layers.firstWhere(
          (item) => item.id == layer.id,
        );
        expect(finished.transform.e, closeTo(12, 0.01));
        expect(finished.transform.f, closeTo(8, 0.01));
        debugPrint(
          'PERF patch_drag full=$fullBytes bytes=$patchBytes '
          'ratio=${(patchBytes / fullBytes).toStringAsFixed(4)} '
          'region=${regionW}x$regionH',
        );
      },
    );

    test(
      'frame pacing : notifications frame/live/UI séparées pendant le drag',
      () async {
        if (libraryPath == null) {
          markTestSkipped(skipReason!);
          return;
        }
        final session = await FfiSession.create();
        addTearDown(session.dispose);
        session.createDocument(
          const NewDocumentSpec(
            name: 'Perf pacing',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        await session.flush();
        await Future<void>.delayed(const Duration(milliseconds: 50));

        var uiNotifications = 0;
        var frameNotifications = 0;
        var liveNotifications = 0;
        final frameSignal = Completer<void>();
        final liveSignal = Completer<void>();
        final uiAfterEnd = Completer<void>();

        void onUi() {
          uiNotifications++;
          if (liveSignal.isCompleted && !uiAfterEnd.isCompleted) {
            uiAfterEnd.complete();
          }
        }

        void onFrame() {
          frameNotifications++;
          if (!frameSignal.isCompleted) frameSignal.complete();
        }

        void onLive() {
          liveNotifications++;
          if (!liveSignal.isCompleted) liveSignal.complete();
        }

        session.addListener(onUi);
        session.canvasFrameListenable.addListener(onFrame);
        session.liveStateListenable.addListener(onLive);
        addTearDown(() {
          session.removeListener(onUi);
          session.canvasFrameListenable.removeListener(onFrame);
          session.liveStateListenable.removeListener(onLive);
        });

        await session.requestViewport(
          const CanvasViewportRequest(
            x: 0,
            y: 0,
            width: 64,
            height: 64,
            outWidth: 32,
            outHeight: 32,
          ),
        );
        await frameSignal.future.timeout(const Duration(seconds: 5));
        expect(frameNotifications, greaterThan(0));
        expect(uiNotifications, 0, reason: 'une frame ne rebuild pas l\'écran');

        final layer = session.selectedLayer!;
        session.beginLayerTransform(layer.id);
        session.updateLayerTransform(layer.id, 12, 6);
        await liveSignal.future.timeout(const Duration(seconds: 5));
        // Laisse le temps aux événements de contenu suivants d'arriver.
        await Future<void>.delayed(const Duration(milliseconds: 80));
        expect(liveNotifications, greaterThan(0));
        expect(
          uiNotifications,
          0,
          reason: 'aucun rebuild UI pendant le drag (canal live seul)',
        );

        // Plusieurs mises à jour pendant le drag restent sans notification UI.
        for (var i = 1; i <= 6; i++) {
          session.updateLayerTransform(layer.id, 12.0 + i, 6.0 + i * 0.5);
        }
        await Future<void>.delayed(const Duration(milliseconds: 120));
        expect(uiNotifications, 0);

        session.endLayerTransform();
        await uiAfterEnd.future.timeout(const Duration(seconds: 5));
        expect(uiNotifications, greaterThan(0));
        final moved = session.layers.firstWhere((item) => item.id == layer.id);
        expect(moved.transform.e, closeTo(18, 1e-3));
        expect(moved.transform.f, closeTo(9, 1e-3));
        debugPrint(
          'PERF frame_pacing ui_before_end=0 frame=$frameNotifications '
          'live=$liveNotifications ui_after_end=$uiNotifications',
        );
      },
    );

    test('frame pacing : trait pinceau — live seul pendant le geste, UI à endStroke', () async {
      if (libraryPath == null) {
        markTestSkipped(skipReason!);
        return;
      }
      final session = await FfiSession.create();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(
          name: 'Perf stroke pacing',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      session.selectTool('draw');
      session.setNumber('tool:draw', 'color', 0xFFFF0000);
      for (final entry in {
        'size': 8.0,
        'opacity': 1.0,
        'flow': 1.0,
        'hardness': 1.0,
        'smoothing': 0.0,
      }.entries) {
        session.setNumber('tool:draw', entry.key, entry.value);
      }
      await session.flush();
      await Future<void>.delayed(const Duration(milliseconds: 50));

      var uiNotifications = 0;
      var frameNotifications = 0;
      var liveNotifications = 0;
      final frameSignal = Completer<void>();
      final liveSignal = Completer<void>();
      final uiAfterEnd = Completer<void>();

      void onUi() {
        uiNotifications++;
        if (liveSignal.isCompleted && !uiAfterEnd.isCompleted) {
          uiAfterEnd.complete();
        }
      }

      void onFrame() {
        frameNotifications++;
        if (!frameSignal.isCompleted) frameSignal.complete();
      }

      void onLive() {
        liveNotifications++;
        if (!liveSignal.isCompleted) liveSignal.complete();
      }

      session.addListener(onUi);
      session.canvasFrameListenable.addListener(onFrame);
      session.liveStateListenable.addListener(onLive);
      addTearDown(() {
        session.removeListener(onUi);
        session.canvasFrameListenable.removeListener(onFrame);
        session.liveStateListenable.removeListener(onLive);
      });

      const viewport = CanvasViewportRequest(
        x: 0,
        y: 0,
        width: 64,
        height: 64,
        outWidth: 64,
        outHeight: 64,
      );
      await session.requestViewport(viewport);
      await frameSignal.future.timeout(const Duration(seconds: 5));
      expect(uiNotifications, 0, reason: 'une frame ne rebuild pas l\'écran');
      final framesBefore = frameNotifications;
      final revisionBefore = session.contentRevision;
      final historyBefore = session.history.length;

      session.beginStroke(x: 16, y: 32);
      for (var i = 1; i <= 8; i++) {
        session.updateStroke(x: 16.0 + i * 4, y: 32);
      }
      await liveSignal.future.timeout(const Duration(seconds: 5));
      await Future<void>.delayed(const Duration(milliseconds: 80));

      expect(liveNotifications, greaterThan(0));
      expect(
        uiNotifications,
        0,
        reason: 'aucun rebuild UI pendant le trait (canal live seul)',
      );
      expect(session.contentRevision, greaterThan(revisionBefore));

      // Les frames continuent d'être demandées et composées pendant le trait.
      await session.requestViewport(viewport);
      await Future<void>.delayed(const Duration(milliseconds: 30));
      expect(
        frameNotifications,
        greaterThan(framesBefore),
        reason: 'les frames live continuent pendant le geste',
      );
      expect(session.canvasFrame?.isValid, isTrue);
      expect(uiNotifications, 0);

      session.endStroke();
      await uiAfterEnd.future.timeout(const Duration(seconds: 5));
      expect(uiNotifications, greaterThan(0));
      expect(session.history.last.label, 'Pinceau');
      expect(session.history.length, historyBefore + 1);
      debugPrint(
        'PERF stroke_pacing ui_before_end=0 frame=$frameNotifications '
        'live=$liveNotifications ui_after_end=$uiNotifications',
      );
    });

    test(
      'frame pacing : trait annulé — UI notifiée et canal geste réinitialisé',
      () async {
        if (libraryPath == null) {
          markTestSkipped(skipReason!);
          return;
        }
        final session = await FfiSession.create();
        addTearDown(session.dispose);
        session.createDocument(
          const NewDocumentSpec(
            name: 'Perf stroke cancel',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        session.selectTool('draw');
        session.setNumber('tool:draw', 'color', 0xFFFF0000);
        for (final entry in {
          'size': 8.0,
          'opacity': 1.0,
          'flow': 1.0,
          'hardness': 1.0,
          'smoothing': 0.0,
        }.entries) {
          session.setNumber('tool:draw', entry.key, entry.value);
        }
        await session.flush();
        await Future<void>.delayed(const Duration(milliseconds: 50));

        var uiNotifications = 0;
        var liveNotifications = 0;
        Completer<void>? pendingUi;
        final liveSignal = Completer<void>();

        void onUi() {
          uiNotifications++;
          final pending = pendingUi;
          if (pending != null && !pending.isCompleted) pending.complete();
        }

        void onLive() {
          liveNotifications++;
          if (!liveSignal.isCompleted) liveSignal.complete();
        }

        Future<void> waitUiAfter(void Function() action) {
          final completer = Completer<void>();
          pendingUi = completer;
          action();
          return completer.future.timeout(const Duration(seconds: 5));
        }

        session.addListener(onUi);
        session.liveStateListenable.addListener(onLive);
        addTearDown(() {
          session.removeListener(onUi);
          session.liveStateListenable.removeListener(onLive);
        });

        session.beginStroke(x: 16, y: 32);
        for (var i = 1; i <= 4; i++) {
          session.updateStroke(x: 16.0 + i * 4, y: 32);
        }
        await liveSignal.future.timeout(const Duration(seconds: 5));
        await Future<void>.delayed(const Duration(milliseconds: 80));
        expect(liveNotifications, greaterThan(0));
        expect(uiNotifications, 0);

        await waitUiAfter(session.cancelStroke);
        final afterCancel = uiNotifications;
        expect(afterCancel, greaterThan(0));

        // Après annulation, un contenu hors geste redevient une notification UI
        // (le drapeau de geste ne reste pas bloqué).
        await waitUiAfter(
          () => session.translateLayer(session.selectedLayer!.id, 1, 0),
        );
        expect(uiNotifications, greaterThan(afterCancel));
        debugPrint(
          'PERF stroke_cancel ui_before_cancel=0 '
          'ui_after_cancel=$afterCancel ui_after_translate=$uiNotifications',
        );
      },
    );
  });
}
