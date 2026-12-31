import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/ffi_session.dart';
import 'package:pixelity/data/frame_transport.dart';
import 'package:pixelity/data/platform_io.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/adjustment_clipboard.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/src/rust/api/dto.dart' as ffi;
import 'package:pixelity/src/rust/api/engine.dart' show createSession;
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

VectorPathData _rectPath(double x, double y, double width, double height) =>
    VectorPathData([
      SubpathData(
        nodes: [
          PathNodeData(point: VectorPointData(x, y)),
          PathNodeData(point: VectorPointData(x + width, y)),
          PathNodeData(point: VectorPointData(x + width, y + height)),
          PathNodeData(point: VectorPointData(x, y + height)),
        ],
        closed: true,
      ),
    ]);

VectorData _sampleVector() => const VectorData(
  shape: ShapeGeometryData(
    kind: 'roundedRectangle',
    x: 10,
    y: 20,
    width: 60,
    height: 40,
    cornerRadius: 6,
    sides: 7,
    innerRatio: 0.4,
  ),
  path: VectorPathData([
    SubpathData(
      nodes: [
        PathNodeData(
          point: VectorPointData(10, 20),
          inHandle: VectorPointData(-2, 1),
          outHandle: VectorPointData(2, -1),
          smooth: true,
        ),
        PathNodeData(point: VectorPointData(70, 20)),
      ],
      closed: true,
    ),
  ]),
  fill: FillData.linear(
    start: VectorPointData(10, 20),
    end: VectorPointData(70, 60),
    stops: [GradientStopData(0, 0xFFFF0000), GradientStopData(1, 0x800000FF)],
  ),
  stroke: PathStrokeData(
    colorArgb: 0xFF102030,
    width: 2.5,
    cap: 'round',
    join: 'bevel',
    dash: [4, 2],
    opacity: 0.75,
  ),
  fillRule: 'evenodd',
);

TextData _sampleText() => const TextData(
  content: 'Bonjour le monde entier et au-delà',
  fontFamily: 'Archivo',
  fontSize: 52,
  fontWeight: 700,
  colorArgb: 0xFF123456,
  align: 'center',
  tracking: 0.05,
  lineHeight: 1.3,
  ligatures: false,
  x: 12,
  y: 24,
  boxWidth: 300,
  boxHeight: 160,
  overflow: 'clip',
  italic: true,
  kerning: 0.01,
  baselineShift: 2,
  horizontalScale: 1.1,
  verticalScale: 0.9,
  underline: true,
  strikethrough: false,
  spaceBefore: 4,
  spaceAfter: 6,
  firstLineIndent: 8,
  startIndent: 2,
  endIndent: 3,
  hyphenation: true,
  direction: 'ltr',
  origin: 'point',
  pointOrigin: TextPointData(14, 26),
  characterRuns: [
    TextCharacterRunData(
      range: TextRangeData(start: 0, length: 4),
      style: TextCharacterStyleData(
        fontFamily: 'Inter',
        fontSize: 32,
        fontWeight: 600,
        colorArgb: 0xFFFF0000,
        tracking: 0.02,
        strikethrough: true,
      ),
    ),
  ],
  paragraphRuns: [
    TextParagraphRunData(
      range: TextRangeData(start: 0, length: 4),
      style: TextParagraphStyleData(
        align: 'right',
        lineHeight: 1.5,
        spaceBefore: 1,
        spaceAfter: 2,
        direction: 'rtl',
      ),
    ),
  ],
  pathLayerId: 'l-path',
  pathOffset: 0.25,
  pathFlip: true,
  pathSpacing: 0.1,
);

LayerStyleData _sampleStyle() => const LayerStyleData(
  stroke: StyleStrokeData(colorArgb: 0xFF804020, width: 3, position: 'outside'),
  shadows: [
    DropShadowData(
      colorArgb: 0x80000000,
      offsetX: 2,
      offsetY: 4,
      blur: 8,
      spread: 1,
    ),
  ],
  fill: FillData.solid(0x80AABBCC),
);

class _MemoryPlatformIo extends PlatformIo {
  final Map<String, Uint8List> files = {};
  final List<String> reads = [];

  @override
  Future<Uint8List?> readLocation(String location) async {
    reads.add(location);
    return files[location];
  }

  @override
  Future<bool> writeLocation({
    required String location,
    required Uint8List bytes,
  }) async {
    files[location] = bytes;
    return true;
  }

  @override
  Future<String?> fileNameForLocation(String location) async {
    final last = location.split('/').last;
    return last.isEmpty ? null : last;
  }
}

void main() {
  final libraryPath = _libraryPath();
  final skipReason = libraryPath == null
      ? 'libpixelity_ffi absente — lancez `cd core && cargo build -p pixelity-ffi`'
      : null;

  group('FfiSession', () {
    late FfiSession session;

    setUpAll(() async {
      if (libraryPath == null) return;
      await RustLib.init(externalLibrary: ExternalLibrary.open(libraryPath));
    });

    setUp(() async {
      if (libraryPath == null) return;
      session = await FfiSession.create();
    });

    tearDown(() {
      if (libraryPath == null) return;
      session.dispose();
    });

    test('état initial identique à MockSession', () async {
      final mock = MockSession();
      addTearDown(mock.dispose);

      expect(session.document?.name, mock.document?.name);
      expect(session.document?.width, mock.document?.width);
      expect(session.document?.height, mock.document?.height);
      expect(session.document?.resolution, mock.document?.resolution);
      expect(session.document?.seed, mock.document?.seed);

      expect(session.layers.length, mock.layers.length);
      for (var i = 0; i < mock.layers.length; i++) {
        final actual = session.layers[i];
        final expected = mock.layers[i];
        expect(actual.id, expected.id);
        expect(actual.name, expected.name);
        expect(actual.kind, expected.kind);
        expect(actual.opacity, closeTo(expected.opacity, 1e-6));
        expect(actual.subtitle, expected.subtitle);
        expect(actual.depth, expected.depth);
        expect(actual.hasMask, expected.hasMask);
      }

      expect(session.selectedLayer?.id, mock.selectedLayer?.id);
      expect(session.activeToolId, mock.activeToolId);
      expect(session.workspace, mock.workspace);
      expect(session.showRulers, mock.showRulers);
      expect(session.showGrid, mock.showGrid);
      expect(session.showGuides, mock.showGuides);
      expect(session.snapEnabled, mock.snapEnabled);

      expect(session.history.length, mock.history.length);
      for (var i = 0; i < mock.history.length; i++) {
        expect(session.history[i].label, mock.history[i].label);
        expect(session.history[i].icon, mock.history[i].icon);
      }
      expect(session.historyIndex, mock.historyIndex);
      expect(session.canUndo, mock.canUndo);
      expect(session.canRedo, mock.canRedo);

      expect(session.appliedAdjustments.length, mock.appliedAdjustments.length);
      expect(
        session.appliedAdjustments.first.spec.id,
        mock.appliedAdjustments.first.spec.id,
      );
      expect(
        session.appliedAdjustments.first.instanceId,
        mock.appliedAdjustments.first.instanceId,
      );

      expect(session.recents.length, mock.recents.length);
      for (var i = 0; i < mock.recents.length; i++) {
        expect(session.recents[i].name, mock.recents[i].name);
        expect(session.recents[i].size, mock.recents[i].size);
        expect(session.recents[i].age, mock.recents[i].age);
        expect(session.recents[i].seed, mock.recents[i].seed);
      }

      expect(session.autosave, mock.autosave);
      expect(session.autosaveSeconds, mock.autosaveSeconds);
      expect(session.undoDepth, mock.undoDepth);
      expect(session.language, mock.language);
      expect(session.themeName, mock.themeName);
      expect(session.interpolation, mock.interpolation);
      expect(session.brushCursor, mock.brushCursor);
      expect(session.toolRailSide, mock.toolRailSide);
      expect(session.compactPanels, mock.compactPanels);
      expect(session.preview.isNeutral, mock.preview.isNeutral);
    });

    test('M9 : diagnostic renderer exposé et repli CPU fonctionnel', () async {
      final diagnostics = session.rendererDiagnostics;
      expect(diagnostics.activeBackend, anyOf('cpu', 'gpu'));
      expect(diagnostics.gpuAvailable, diagnostics.isGpu);
      expect(session.usesGpuRenderer, diagnostics.isGpu);
      expect(
        session.snapshot.renderer.activeBackend,
        diagnostics.activeBackend,
      );
      expect(session.snapshot.renderer.preference, diagnostics.preference);

      session.createDocument(
        NewDocumentSpec(
          name: 'Rendu M9',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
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
      expect(session.canvasFrame?.isValid, isTrue);
      final after = session.rendererDiagnostics;
      expect(after.activeBackend, anyOf('cpu', 'gpu'));
      if (!after.isGpu) {
        expect(after.gpuAvailable, isFalse);
      }
    });

    test('nouveau document : fond visible et calque déplaçable', () async {
      session.createDocument(
        const NewDocumentSpec(
          name: 'Fond blanc',
          width: 64,
          height: 64,
          background: 'Blanc',
        ),
      );
      await session.flush();
      final whiteLayer = session.layers.first;
      expect((whiteLayer.width, whiteLayer.height), (64, 64));
      await session.requestViewport(
        const CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 64,
          height: 64,
          outWidth: 64,
          outHeight: 64,
        ),
      );
      final frame = session.canvasFrame!;
      final center = (32 * 64 + 32) * 4;
      expect(frame.pixels.sublist(center, center + 4), [255, 255, 255, 255]);

      session.beginLayerTransform(whiteLayer.id);
      session.updateLayerTransform(whiteLayer.id, 8, 4);
      session.endLayerTransform();
      await session.flush();
      final moved = session.layers.firstWhere((l) => l.id == whiteLayer.id);
      expect(moved.transform.e, closeTo(8, 0.001));
      expect(moved.transform.f, closeTo(4, 0.001));
      expect(session.history.last.label, 'Déplacer — Fond');

      session.createDocument(
        const NewDocumentSpec(
          name: 'Vierge',
          width: 48,
          height: 32,
          background: 'Transparent',
        ),
      );
      await session.flush();
      final emptyLayer = session.layers.first;
      expect(emptyLayer.name, 'Calque 1');
      expect((emptyLayer.width, emptyLayer.height), (0, 0));
    });

    test(
      'M9 : transport frame prémultiplié côté GPU et patches cohérents',
      () async {
        session.createDocument(
          NewDocumentSpec(
            name: 'Transport M9',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        await session.flush();
        const viewport = CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 64,
          height: 64,
          outWidth: 64,
          outHeight: 64,
        );
        await session.requestViewport(viewport);
        final first = session.canvasFrame!;
        final gpuActive = session.rendererDiagnostics.isGpu;
        expect(first.isValid, isTrue);
        expect(isFramePremultiplied(first), gpuActive);

        // Deuxième frame après un petit trait : la frame reste cohérente et
        // conserve le même format de pixels, y compris si le cœur renvoie un
        // patch partiel.
        session.selectTool('draw');
        session.setNumber('tool:draw', 'color', 0xFFFF0000);
        session.setNumber('tool:draw', 'size', 8);
        session.setNumber('tool:draw', 'opacity', 1);
        session.setNumber('tool:draw', 'flow', 1);
        session.setNumber('tool:draw', 'hardness', 1);
        session.setNumber('tool:draw', 'smoothing', 0);
        session.beginStroke(x: 20, y: 20);
        session.updateStroke(x: 28, y: 20);
        session.endStroke();
        await session.flush();
        await session.requestViewport(viewport);
        final second = session.canvasFrame!;
        expect(second.isValid, isTrue);
        expect(isFramePremultiplied(second), session.rendererDiagnostics.isGpu);
        final region = second.updatedRegion;
        expect(region, isNotNull);
        final left = region!.left.round();
        final top = region.top.round();
        final width = region.width.round();
        final offset = ((20 - top) * width + (24 - left)) * 4;
        expect(second.pixels[offset], 255);
        expect(second.pixels[offset + 3], 255);
      },
    );

    test(
      'frame pacing : frames et transformations live séparées du notifier UI',
      () async {
        final frameReceived = Completer<void>();
        final liveReceived = Completer<void>();
        final uiAfterEnd = Completer<void>();
        var uiNotifications = 0;
        void onUi() {
          uiNotifications++;
          if (liveReceived.isCompleted && !uiAfterEnd.isCompleted) {
            uiAfterEnd.complete();
          }
        }

        void onFrame() {
          if (!frameReceived.isCompleted) frameReceived.complete();
        }

        void onLive() {
          if (!liveReceived.isCompleted) liveReceived.complete();
        }

        session.createDocument(
          const NewDocumentSpec(
            name: 'Frame pacing',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        await session.flush();
        await Future<void>.delayed(const Duration(milliseconds: 50));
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
        await frameReceived.future.timeout(const Duration(seconds: 5));
        expect(uiNotifications, 0);

        final layer = session.selectedLayer!;
        session.beginLayerTransform(layer.id);
        session.updateLayerTransform(layer.id, 12, 6);
        await liveReceived.future.timeout(const Duration(seconds: 5));
        expect(uiNotifications, 0, reason: 'pas de rebuild UI pendant le drag');
        session.endLayerTransform();
        await uiAfterEnd.future.timeout(const Duration(seconds: 5));
        expect(uiNotifications, greaterThan(0));
        final moved = session.layers.firstWhere((item) => item.id == layer.id);
        expect(moved.transform.e, closeTo(12, 1e-3));
        expect(moved.transform.f, closeTo(6, 1e-3));
      },
    );

    test('frame pacing : frame inchangée non réémise', () async {
      session.createDocument(
        const NewDocumentSpec(
          name: 'Frame stable',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
      const viewport = CanvasViewportRequest(
        x: 0,
        y: 0,
        width: 64,
        height: 64,
        outWidth: 64,
        outHeight: 64,
      );
      var notifications = 0;
      void onFrame() => notifications++;
      session.canvasFrameListenable.addListener(onFrame);
      addTearDown(() => session.canvasFrameListenable.removeListener(onFrame));

      await session.requestViewport(viewport);
      expect(notifications, 1);
      final first = session.canvasFrame!;

      await session.requestViewport(viewport);
      expect(
        notifications,
        1,
        reason: 'même révision et mêmes pixels : pas de nouvelle notification',
      );
      expect(identical(session.canvasFrame, first), isTrue);
    });

    test('frame pacing : requêtes rapides coalescées latest-wins', () async {
      session.createDocument(
        const NewDocumentSpec(
          name: 'Coalescing',
          width: 128,
          height: 128,
          background: 'Transparent',
        ),
      );
      await session.flush();
      final dispatchedBefore = session.viewportRequestsDispatched;
      final coalescedBefore = session.viewportRequestsCoalesced;
      const first = CanvasViewportRequest(
        x: 0,
        y: 0,
        width: 128,
        height: 128,
        outWidth: 64,
        outHeight: 64,
      );
      const second = CanvasViewportRequest(
        x: 0,
        y: 0,
        width: 128,
        height: 128,
        outWidth: 32,
        outHeight: 32,
      );
      const latest = CanvasViewportRequest(
        x: 0,
        y: 0,
        width: 128,
        height: 128,
        outWidth: 48,
        outHeight: 48,
      );
      final futures = [
        session.requestViewport(first),
        session.requestViewport(second),
        session.requestViewport(latest),
      ];
      await Future.wait(futures);
      expect(
        session.viewportRequestsDispatched - dispatchedBefore,
        2,
        reason:
            'la requête en vol + la dernière en attente, la seconde écrasée',
      );
      expect(session.viewportRequestsCoalesced - coalescedBefore, 2);
      final frame = session.canvasFrame!;
      expect(frame.viewport, latest);
      expect((frame.width, frame.height), (48, 48));
    });

    test(
      'M9 : les mises à jour de déplacement sont coalescées sans perte',
      () async {
        session.createDocument(
          NewDocumentSpec(
            name: 'Déplacement M9',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        await session.flush();
        final layer = session.selectedLayer!;
        session.beginLayerTransform(layer.id);
        for (var i = 1; i <= 40; i++) {
          session.updateLayerTransform(layer.id, i * 1.0, i * 0.5);
        }
        session.endLayerTransform();
        await session.flush();
        final moved = session.layers.firstWhere((item) => item.id == layer.id);
        expect(moved.transform.e, closeTo(40.0, 1e-3));
        expect(moved.transform.f, closeTo(20.0, 1e-3));
        expect(session.history.last.label, 'Déplacer — ${moved.name}');

        // Annulation d'un geste : la dernière position en attente est ignorée.
        session.beginLayerTransform(layer.id);
        session.updateLayerTransform(layer.id, 10, 10);
        session.updateLayerTransform(layer.id, 30, 15);
        session.cancelLayerTransform();
        await session.flush();
        final cancelled = session.layers.firstWhere(
          (item) => item.id == layer.id,
        );
        expect(cancelled.transform.e, closeTo(40.0, 1e-3));
        expect(cancelled.transform.f, closeTo(20.0, 1e-3));
      },
    );

    test('masquer le fond sélectionné laisse un calque peignable', () async {
      session.openRecent(
        const RecentDocument('Deux Calques', '3000 × 3000 px', 'hier', 4),
      );
      await session.flush();
      final background = session.layers[1].id;
      session.selectLayer(background);
      await session.flush();
      session.toggleLayerVisibility(background);
      await session.flush();
      expect(session.selectedLayer?.id, session.layers[0].id);
      expect(session.selectedLayer?.visible, isTrue);

      session.setNumber('tool:draw', 'color', 0xFFFFFF00);
      for (final entry in {
        'size': 40.0,
        'opacity': 1.0,
        'flow': 1.0,
        'hardness': 1.0,
        'smoothing': 0.0,
      }.entries) {
        session.setNumber('tool:draw', entry.key, entry.value);
      }
      session.beginStroke(x: 100, y: 100);
      session.updateStroke(x: 200, y: 200);
      session.endStroke();
      await session.flush();
      await session.requestViewport(
        const CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 3000,
          height: 3000,
          outWidth: 64,
          outHeight: 64,
        ),
      );
      final frame = session.canvasFrame!;
      expect(frame.pixels[(3 * 64 + 3) * 4 + 3], greaterThan(0));
    });

    test('une frame partielle ne transfère que le patch cumulé', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Partiel',
          width: 128,
          height: 128,
          background: 'Transparent',
        ),
      );
      await session.flush();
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
      const viewport = CanvasViewportRequest(
        x: 0,
        y: 0,
        width: 128,
        height: 128,
        outWidth: 128,
        outHeight: 128,
      );
      session.beginStroke(x: 20, y: 40);
      session.updateStroke(x: 30, y: 40);
      session.endStroke();
      await session.flush();
      await session.requestViewport(viewport);
      final first = session.canvasFrame!;
      expect(first.pixels[((40 * 128) + 25) * 4], 255);

      session.beginStroke(x: 90, y: 90);
      session.updateStroke(x: 100, y: 90);
      session.endStroke();
      await session.flush();
      await session.requestViewport(viewport);
      final second = session.canvasFrame!;
      expect(identical(first, second), isFalse);
      expect(second.isValid, isTrue);
      final region = second.updatedRegion;
      expect(region, isNotNull);
      // Le patch ne contient que la région cumulée depuis la base, sans
      // reconstruction plein tampon.
      expect(
        second.pixels.length,
        region!.width.round() * region.height.round() * 4,
      );
      final left = region.left.round();
      final top = region.top.round();
      final width = region.width.round();
      final offset = ((90 - top) * width + (95 - left)) * 4;
      expect(second.pixels[offset], 255);
      expect(second.pixels[offset + 3], 255);
      // La base complète reste la référence pour l'ancien trait.
      expect(first.pixels[((40 * 128) + 25) * 4], 255);
      expect(first.pixels[((40 * 128) + 25) * 4 + 3], 255);
    });

    test('openRecent restaure un projet réel et sa frame', () async {
      session.createDocument(
        const NewDocumentSpec(
          name: 'Projet réel',
          width: 64,
          height: 48,
          background: 'Blanc',
        ),
      );
      await session.flush();
      final recent = session.recents.first;
      session.createDocument(
        const NewDocumentSpec(
          name: 'Autre projet',
          width: 32,
          height: 32,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.openRecent(recent);
      await session.flush();
      expect(session.document?.name, 'Projet réel');
      expect(session.activeToolId, 'hand');

      await session.requestViewport(
        const CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 64,
          height: 48,
          outWidth: 32,
          outHeight: 24,
        ),
      );
      await session.flush();
      final frame = session.canvasFrame;
      expect(frame, isNotNull);
      var opaque = false;
      for (var i = 3; i < frame!.pixels.length; i += 4) {
        if (frame.pixels[i] > 0) {
          opaque = true;
          break;
        }
      }
      expect(
        opaque,
        isTrue,
        reason: 'la frame du récent ne doit pas être vide',
      );
    });

    test('une commande produit un événement et met à jour le cache', () async {
      final received = Completer<void>();
      void listener() {
        if (!received.isCompleted) received.complete();
      }

      session.addListener(listener);
      session.toggleRulers();
      await received.future.timeout(const Duration(seconds: 5));
      session.removeListener(listener);

      expect(session.showRulers, isTrue);
      await session.flush();
      expect(session.showRulers, isTrue);
    });

    test('setLayerOpacity met à jour le calque', () async {
      session.setLayerOpacity('l-bg', 0.42);
      await session.flush();
      final layer = session.layers.firstWhere((layer) => layer.id == 'l-bg');
      expect(layer.opacity, closeTo(0.42, 1e-6));
      expect(session.document?.dirty, isTrue);
    });

    test(
      'addLayer insère toujours au premier plan comme MockSession',
      () async {
        final mock = MockSession();
        addTearDown(mock.dispose);
        session.selectLayer('l-bg');
        mock.selectLayer('l-bg');
        await session.flush();

        session.addLayer(name: 'Calque');
        mock.addLayer(name: 'Calque');
        await session.flush();

        expect(session.layers.length, mock.layers.length);
        expect(
          session.layers.map((layer) => layer.id).toList(),
          mock.layers.map((layer) => layer.id).toList(),
        );
        expect(session.layers.first.name, 'Calque 6');
        expect(session.selectedLayer?.id, mock.selectedLayer?.id);
        expect(session.history.last.label, 'Nouveau calque');
        expect(session.history.last.icon, Icons.add);
      },
    );

    test('actions multi-calques via FfiSession', () async {
      // Masquer/afficher une sélection multiple.
      session.selectLayers({'l-bg', 'l-cutout'});
      await session.flush();
      session.setLayersVisibility({'l-bg', 'l-cutout'}, false);
      await session.flush();
      expect(
        session.layers
            .where((layer) => const {'l-bg', 'l-cutout'}.contains(layer.id))
            .every((layer) => !layer.visible),
        isTrue,
      );
      expect(session.selectedLayerIds, {'l-bg', 'l-cutout'});
      session.setLayersVisibility({'l-bg', 'l-cutout'}, true);
      await session.flush();
      expect(
        session.layers
            .where((layer) => const {'l-bg', 'l-cutout'}.contains(layer.id))
            .every((layer) => layer.visible),
        isTrue,
      );
      expect(session.selectedLayerIds, {'l-bg', 'l-cutout'});

      // Dupliquer les deux calques en une seule intention.
      final beforeDuplicate = session.layers.length;
      session.duplicateLayers({'l-bg', 'l-cutout'});
      await session.flush();
      expect(session.layers.length, beforeDuplicate + 2);
      expect(
        session.layers.where((layer) => layer.name == 'Arrière-plan copie'),
        hasLength(1),
      );
      expect(
        session.layers.where((layer) => layer.name == 'Détourage copie'),
        hasLength(1),
      );

      // Grouper les originaux, puis supprimer la sélection multiple.
      session.groupLayers({'l-bg', 'l-cutout'});
      await session.flush();
      final group = session.layers.firstWhere(
        (layer) => layer.kind == LayerKind.group && layer.name == 'Groupe',
      );
      expect(
        session.layers.where(
          (layer) =>
              layer.depth == group.depth + 1 &&
              const {'l-bg', 'l-cutout'}.contains(layer.id),
        ),
        hasLength(2),
      );
      session.deleteLayers({'l-bg', 'l-cutout'});
      await session.flush();
      expect(session.layers.any((layer) => layer.id == 'l-bg'), isFalse);
      expect(session.layers.any((layer) => layer.id == 'l-cutout'), isFalse);
      expect(session.selectedLayerIds, isEmpty);
      expect(session.selectedLayer, isNull);
    });

    test(
      'setLayersTransform applique une sélection multiple en une transaction',
      () async {
        session.selectLayers({'l-bg', 'l-cutout'});
        await session.flush();
        final before = session.history.length;
        session.setLayersTransform({
          'l-bg': const LayerTransform(a: 0.5, d: 0.5, e: 10, f: 5),
          'l-cutout': const LayerTransform(a: 1, d: 2, e: 3, f: 4),
        });
        await session.flush();
        expect(session.history.length, before + 1);
        expect(session.history.last.label, 'Transformer — 2 calques');
        final bg = session.layers.firstWhere((layer) => layer.id == 'l-bg');
        expect(bg.transform.a, closeTo(0.5, 1e-5));
        expect(bg.transform.d, closeTo(0.5, 1e-5));
        expect(bg.transform.e, closeTo(10, 1e-5));
        expect(bg.transform.f, closeTo(5, 1e-5));
        final cutout = session.layers.firstWhere(
          (layer) => layer.id == 'l-cutout',
        );
        expect(cutout.transform.d, closeTo(2, 1e-5));
        expect(cutout.transform.e, closeTo(3, 1e-5));
        expect(cutout.transform.f, closeTo(4, 1e-5));
      },
    );

    test('FfiSession réinitialise le mode de Sélection de calque', () async {
      final mode = catalog
          .toolById('layerSelect')!
          .options
          .firstWhere((option) => option.id == 'mode');
      session.selectTool('layerSelect');
      await session.flush();
      expect(session.choiceValue('tool:layerSelect', mode), 'Nouveau');
      session.setChoice('tool:layerSelect', 'mode', 'Ajouter');
      await session.flush();
      expect(session.choiceValue('tool:layerSelect', mode), 'Ajouter');
      session.selectTool('hand');
      await session.flush();
      session.selectTool('layerSelect');
      await session.flush();
      expect(session.choiceValue('tool:layerSelect', mode), 'Nouveau');
    });

    test('applyAdjustment ajoute un réglage et un calque', () async {
      final spec = catalog.adjustments.firstWhere((a) => a.id == 'exposure');
      session.applyAdjustment(spec);
      await session.flush();
      expect(session.appliedAdjustments.length, 2);
      expect(session.appliedAdjustments.first.spec.id, 'exposure');
      expect(session.layers.first.name, 'Réglage — Exposition');
      expect(session.selectedLayer?.id, session.layers.first.id);
    });

    test('undo / redo déplacent l\'index d\'historique', () async {
      expect(session.historyIndex, 4);
      session.undo();
      await session.flush();
      expect(session.historyIndex, 3);
      expect(session.canRedo, isTrue);
      session.redo();
      await session.flush();
      expect(session.historyIndex, 4);
      expect(session.canRedo, isFalse);
    });

    test('setNumber alimente numberValue et l\'aperçu', () async {
      final control = catalog.adjustments
          .firstWhere((a) => a.id == 'exposure')
          .controls
          .firstWhere((c) => c.id == 'exposure');
      session.setNumber('adj:adj-1', control.id, 0.75);
      await session.flush();
      expect(session.numberValue('adj:adj-1', control), closeTo(0.75, 1e-9));
      expect(session.preview.exposure, closeTo(0.75, 1e-9));
    });

    test(
      'setControls et removeControl mettent à jour les contrôles PSD',
      () async {
        const amount = ControlSpec(
          id: 'amount',
          label: 'Intensité',
          kind: ControlKind.slider,
          defaultValue: 0,
        );
        ControlSpec psd(String id) => ControlSpec(
          id: id,
          label: id,
          kind: ControlKind.slider,
          defaultValue: double.nan,
        );

        session.setNumber('adj:adj-1', 'amount', 0.5);
        session.setControls(
          'adj:adj-1',
          numbers: {
            'psd.curves.rgb.0.x': 0.0,
            'psd.curves.rgb.0.y': 0.0,
            'psd.curves.rgb.1.x': 1.0,
            'psd.curves.rgb.1.y': 1.0,
          },
        );
        await session.flush();
        expect(session.numberValue('adj:adj-1', amount), closeTo(0.5, 1e-9));
        expect(
          session.numberValue('adj:adj-1', psd('psd.curves.rgb.1.x')),
          closeTo(1.0, 1e-9),
        );

        session.setControls(
          'adj:adj-1',
          numbers: {'psd.curves.rgb.1.y': 0.4},
          remove: ['psd.curves.rgb.1.x'],
        );
        await session.flush();
        expect(
          session.numberValue('adj:adj-1', psd('psd.curves.rgb.1.x')).isNaN,
          isTrue,
        );
        expect(
          session.numberValue('adj:adj-1', psd('psd.curves.rgb.1.y')),
          closeTo(0.4, 1e-9),
        );

        session.removeControl('adj:adj-1', 'psd.curves.rgb.0.x');
        await session.flush();
        expect(
          session.numberValue('adj:adj-1', psd('psd.curves.rgb.0.x')).isNaN,
          isTrue,
        );
        expect(session.numberValue('adj:adj-1', amount), closeTo(0.5, 1e-9));
      },
    );

    test('presse-papiers : transporte et remplace les contrôles PSD', () async {
      addTearDown(AdjustmentClipboard.clear);
      AdjustmentClipboard.clear();
      final curves = catalog.adjustments.firstWhere((a) => a.id == 'curves');
      ControlSpec psd(String id) => ControlSpec(
        id: id,
        label: id,
        kind: ControlKind.slider,
        defaultValue: double.nan,
      );

      session.setControls(
        'adj:clip-source',
        numbers: {
          'strength': 0.4,
          'psd.curves.rgb.0.x': 0.0,
          'psd.curves.rgb.0.y': 0.0,
          'psd.curves.rgb.1.x': 0.5,
          'psd.curves.rgb.1.y': 0.72,
          'psd.curves.rgb.2.x': 1.0,
          'psd.curves.rgb.2.y': 1.0,
        },
        choices: {'interpolation': 'Linéaire'},
      );
      session.setControls(
        'adj:clip-target',
        numbers: {
          'strength': -0.3,
          'psd.curves.rgb.0.x': 0.0,
          'psd.curves.rgb.0.y': 0.2,
          'psd.curves.rgb.1.x': 1.0,
          'psd.curves.rgb.1.y': 0.8,
          'psd.curves.rgb.2.x': 0.7,
          'psd.curves.rgb.2.y': 0.7,
          'psd.curves.rgb.3.x': 0.9,
          'psd.curves.rgb.3.y': 0.9,
        },
      );
      await session.flush();

      AdjustmentClipboard.copy(session, 'adj:clip-source', curves);
      expect(AdjustmentClipboard.hasData, isTrue);
      AdjustmentClipboard.paste(session, 'adj:clip-target', curves);
      await session.flush();

      expect(
        session.numberValue('adj:clip-target', psd('psd.curves.rgb.1.y')),
        closeTo(0.72, 1e-6),
      );
      expect(
        session.numberValue('adj:clip-target', psd('psd.curves.rgb.2.x')),
        closeTo(1.0, 1e-6),
      );
      expect(
        session.numberValue('adj:clip-target', psd('psd.curves.rgb.3.x')).isNaN,
        isTrue,
      );
      expect(
        session.numberValue('adj:clip-target', psd('psd.curves.rgb.3.y')).isNaN,
        isTrue,
      );
      expect(
        session.numberValue(
          'adj:clip-target',
          curves.controls.firstWhere((c) => c.id == 'strength'),
        ),
        closeTo(0.4, 1e-6),
      );
      expect(
        session.choiceValue(
          'adj:clip-target',
          curves.controls.firstWhere((c) => c.id == 'interpolation'),
        ),
        'Linéaire',
      );
    });

    test('choiceValue retombe sur le défaut du descripteur', () async {
      const control = ControlSpec(
        id: 'range',
        label: 'Plage',
        kind: ControlKind.choice,
        options: ['Ombres', 'Tons moyens'],
        defaultChoice: 'Tons moyens',
      );
      expect(session.choiceValue('adj:adj-1', control), 'Tons moyens');
      session.setChoice('adj:adj-1', 'range', 'Ombres');
      await session.flush();
      expect(session.choiceValue('adj:adj-1', control), 'Ombres');
    });

    test('jumpHistory invalide remonte une PixelityError typée', () async {
      session.jumpHistory(99);
      await session.flush();
      final error = session.lastError;
      expect(error, isA<ffi.PixelityError>());
      expect((error! as ffi.PixelityError).code, 'invalid_history_index');
      expect(session.historyIndex, 4);
    });

    test('latence de 50 commandes sous le budget', () async {
      final samples = <int>[];
      for (var i = 0; i < 50; i++) {
        final stopwatch = Stopwatch()..start();
        session.toggleSnap();
        await session.flush();
        stopwatch.stop();
        samples.add(stopwatch.elapsedMicroseconds);
      }
      samples.sort();
      final p50 = samples[samples.length ~/ 2];
      final p95 = samples[(samples.length * 95) ~/ 100];
      final max = samples.last;
      // ignore: avoid_print
      print(
        'Latence FFI (n=${samples.length}) : '
        'p50=${p50 / 1000} ms, p95=${p95 / 1000} ms, max=${max / 1000} ms',
      );
      expect(p95, lessThan(16000));
    });

    test('latence aller-retour complète commande → événement', () async {
      final handle = await createSession();
      final events = handle.listen().asBroadcastStream();
      handle.snapshot();

      final commands = <Future<void> Function()>[
        handle.toggleSnap,
        handle.toggleGrid,
        handle.toggleRulers,
      ];

      var lastGeneration = 0;
      Future<int> roundTrip(int index) async {
        final next = events.firstWhere(
          (event) => event.generation.toInt() > lastGeneration,
        );
        await commands[index % commands.length]();
        final event = await next.timeout(const Duration(seconds: 2));
        return event.generation.toInt();
      }

      // Échauffement non mesuré (thread FFI, cache, allocation du flux).
      for (var i = 0; i < 20; i++) {
        lastGeneration = await roundTrip(i);
      }

      final samples = <int>[];
      for (var i = 0; i < 100; i++) {
        final next = events.firstWhere(
          (event) => event.generation.toInt() > lastGeneration,
        );
        final stopwatch = Stopwatch()..start();
        await commands[i % commands.length]();
        final event = await next.timeout(const Duration(seconds: 2));
        stopwatch.stop();
        lastGeneration = event.generation.toInt();
        samples.add(stopwatch.elapsedMicroseconds);
      }
      handle.shutdown();

      samples.sort();
      final p50 = samples[samples.length ~/ 2];
      final p95 = samples[(samples.length * 95) ~/ 100];
      final p99 = samples[(samples.length * 99) ~/ 100];
      // ignore: avoid_print
      print(
        'Latence aller-retour (n=${samples.length}) : '
        'p50=${p50 / 1000} ms, p95=${p95 / 1000} ms, '
        'p99=${p99 / 1000} ms, max=${samples.last / 1000} ms',
      );
      expect(p95, lessThan(16000));
    });

    test('M6 : exportDocumentFile PNG réel', () async {
      // Dépend des codecs réels de pixelity-io (stubs dans ce worktree).
      session.createDocument(
        NewDocumentSpec(
          name: 'Export',
          width: 32,
          height: 32,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.setNumber('tool:draw', 'color', 0xFFFF0000);
      session.beginStroke(x: 8, y: 8);
      session.endStroke();
      await session.flush();

      final artifact = await session.exportDocumentFile(
        ExportSettings(format: 'png'),
      );
      expect(session.lastError, isNull);
      expect(artifact, isNotNull);
      expect(artifact!.fileName, 'Export.png');
      expect(artifact.mimeType, 'image/png');
      expect(artifact.width, 32);
      expect(artifact.height, 32);
      expect(artifact.bytes.sublist(0, 8), [
        0x89,
        0x50,
        0x4E,
        0x47,
        0x0D,
        0x0A,
        0x1A,
        0x0A,
      ]);
      expect(
        artifact.message,
        startsWith('Export — Export.png (32 px de large, PNG'),
      );
      expect(artifact.message.contains('simulé'), isFalse);
    });

    test('M6 : formats expérimentaux rejetés de façon typée', () async {
      // Ne dépend pas des codecs : refus avant rendu/encodage.
      session.createDocument(
        NewDocumentSpec(
          name: 'Export',
          width: 16,
          height: 16,
          background: 'Transparent',
        ),
      );
      await session.flush();
      for (final format in ['pdf', 'heic']) {
        final artifact = await session.exportDocumentFile(
          ExportSettings(format: format),
        );
        expect(artifact, isNull, reason: format);
        final error = session.lastError;
        expect(error, isA<ffi.PixelityError>(), reason: format);
        expect((error! as ffi.PixelityError).code, 'unsupported_format');
      }
      // SVG est exporté comme format vectoriel natif.
      final svg = await session.exportDocumentFile(
        ExportSettings(format: 'svg'),
      );
      expect(svg, isNotNull);
      expect(svg!.mimeType, 'image/svg+xml');
      expect(utf8.decode(svg.bytes), contains('<svg '));
    });

    test('M6 : export PSD puis réouverture du PSD importé', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Affiche PSD',
          width: 16,
          height: 16,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.addLayer(name: 'Calque PSD');
      await session.flush();
      final artifact = await session.exportDocumentFile(
        ExportSettings(format: 'psd'),
      );
      expect(session.lastError, isNull);
      expect(artifact, isNotNull);
      expect(artifact!.fileName, 'Affiche PSD.psd');
      expect(artifact.mimeType, 'image/vnd.adobe.photoshop');
      expect(artifact.bytes.sublist(0, 4), [0x38, 0x42, 0x50, 0x53]);

      final other = await FfiSession.create();
      addTearDown(other.dispose);
      final opened = await other.openDocumentBytes(
        artifact.bytes,
        name: 'Affiche PSD.psd',
      );
      expect(opened, isTrue);
      expect(other.lastError, isNull);
      expect(other.document?.name, 'Affiche PSD');
      expect(other.document?.width, 16);
      expect(other.document?.height, 16);
      expect(other.layers, isNotEmpty);
    });

    test('P3.2 : inspection et import PSD avec rapport structuré', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Rapport PSD',
          width: 16,
          height: 16,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.addLayer(name: 'Calque PSD');
      await session.flush();
      final artifact = await session.exportDocumentFile(
        ExportSettings(format: 'psd'),
      );
      expect(artifact, isNotNull);

      final other = await FfiSession.create();
      addTearDown(other.dispose);
      final beforeName = other.document?.name;
      final report = await other.inspectPsdImport(
        artifact!.bytes,
        name: 'Rapport PSD.psd',
        policy: 'strict',
      );
      expect(other.lastError, isNull);
      expect(report, isNotNull);
      expect(report!.fileName, 'Rapport PSD.psd');
      expect(report.width, 16);
      expect(report.height, 16);
      expect(report.policy, 'strict');
      expect(report.sourceIntact, isTrue);
      expect(report.layersRead, greaterThanOrEqualTo(1));
      expect(report.issues, isEmpty);
      expect(other.document?.name, beforeName);

      final imported = await other.importPsdDocumentBytes(
        artifact.bytes,
        name: 'Rapport PSD.psd',
        policy: 'strict',
        allowDestructive: false,
      );
      expect(other.lastError, isNull);
      expect(imported, isNotNull);
      expect(imported!.issues, isEmpty);
      expect(other.document?.name, 'Rapport PSD');
      expect(other.lastImportReport?.fileName, 'Rapport PSD.psd');
    });

    test('M6 : sauvegarde native .pixelity puis réouverture', () async {
      // Dépend du conteneur .pixelity réel (stub dans ce worktree).
      session.createDocument(
        NewDocumentSpec(
          name: 'Sauvegarde',
          width: 16,
          height: 16,
          background: 'Transparent',
        ),
      );
      await session.flush();
      expect(session.activeToolId, 'hand');
      session.addLayer(name: 'Calque');
      await session.flush();
      final bytes = await session.saveNativeDocument();
      expect(session.lastError, isNull);
      expect(bytes, isNotNull);
      expect(bytes!.sublist(0, 4), [0x50, 0x4B, 0x03, 0x04]);

      final other = await FfiSession.create();
      addTearDown(other.dispose);
      final opened = await other.openDocumentBytes(
        bytes,
        name: 'sauvegarde.pixelity',
      );
      expect(opened, isTrue);
      expect(other.lastError, isNull);
      expect(other.document?.name, 'Sauvegarde');
      expect(other.layers.length, 2);
      expect(other.activeToolId, 'hand');

      // Compatibilité legacy : un fichier `.imgn` est converti en `.pixelity`
      // par le composant factice sans perte de document.
      final legacy = await FfiSession.create();
      addTearDown(legacy.dispose);
      final legacyOpened = await legacy.openDocumentBytes(
        bytes,
        name: 'sauvegarde.imgn',
      );
      expect(legacyOpened, isTrue);
      expect(legacy.lastError, isNull);
      expect(legacy.document?.name, 'Sauvegarde');
      expect(legacy.layers.length, 2);
    });

    test('récents enregistrés relus depuis leur emplacement système', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Projet système',
          width: 16,
          height: 16,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.addLayer(name: 'Calque');
      await session.flush();
      final bytes = await session.saveNativeDocument();
      expect(bytes, isNotNull);
      const location = 'content://documents/Projet système.pixelity';
      final fake = _MemoryPlatformIo();
      fake.files[location] = bytes!;
      final previous = PlatformIo.instance;
      PlatformIo.instance = fake;
      try {
        expect(session.document?.temporary, isTrue);
        await session.setDocumentLocation(location);
        expect(session.document?.temporary, isFalse);
        expect(session.document?.fileLocation, location);
        expect(session.recents.first.location, location);
        expect(session.recents.first.temporary, isFalse);

        final other = await FfiSession.create();
        addTearDown(other.dispose);
        await other.openRecentAsync(
          RecentDocument(
            'Projet système',
            '16 × 16 px',
            'à l\'instant',
            session.recents.first.seed,
            location: location,
            temporary: false,
          ),
        );
        expect(other.lastError, isNull);
        expect(other.document?.name, 'Projet système');
        expect(other.document?.fileLocation, location);
        expect(other.document?.temporary, isFalse);
        expect(
          other.layers.length,
          2,
          reason: 'le contenu doit être relu depuis le fichier système',
        );
        expect(fake.reads, [location]);
        final thumbnail = await other.recentThumbnail(
          'Projet système',
          size: 64,
        );
        expect(thumbnail, isNotNull);
        expect(thumbnail!.sublist(0, 8), [137, 80, 78, 71, 13, 10, 26, 10]);
      } finally {
        PlatformIo.instance = previous;
      }
    });

    test('M6 : import PNG construit le document et son calque', () async {
      // Dépend du décodeur réel (stub dans ce worktree).
      final png = base64Decode(
        'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==',
      );
      final opened = await session.openDocumentBytes(
        Uint8List.fromList(png),
        name: 'pixel.png',
      );
      expect(opened, isTrue);
      expect(session.lastError, isNull);
      expect(session.document?.name, 'pixel');
      expect(session.document?.width, 1);
      expect(session.document?.height, 1);
      expect(session.layers.length, 1);
      expect(session.layers.first.name, 'Image');
      expect(session.activeToolId, 'hand');
      expect(session.layers.first.subtitle, '1 × 1 px');
    });

    test('M6 : octets invalides renvoient une erreur typée', () async {
      final opened = await session.openDocumentBytes(
        Uint8List.fromList([0, 1, 2, 3]),
        name: 'mystere.bin',
      );
      expect(opened, isFalse);
      final error = session.lastError;
      expect(error, isA<ffi.PixelityError>());
      final code = (error! as ffi.PixelityError).code;
      expect(
        code == 'unsupported_format' || code == 'invalid_image',
        isTrue,
        reason: 'code inattendu : $code',
      );
    });

    test('M6 : reprise WAL après configuration du stockage', () async {
      // Dépend du WAL et de l'archive .pixelity réels (stubs dans ce worktree).
      final directory = await Directory.systemTemp.createTemp('pixelity_m6_');
      addTearDown(() async {
        if (await directory.exists()) {
          await directory.delete(recursive: true);
        }
      });
      await session.configureStorage(directory.path);
      session.createDocument(
        NewDocumentSpec(
          name: 'WAL',
          width: 12,
          height: 12,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.addLayer(name: 'Calque');
      await session.flush();
      await session.flushAutosave();

      final recoveredSession = await FfiSession.create();
      addTearDown(recoveredSession.dispose);
      await recoveredSession.configureStorage(directory.path);
      final recovered = await recoveredSession.recoverAutosave();
      expect(recoveredSession.lastError, isNull);
      expect(recovered, isTrue);
      expect(recoveredSession.document?.name, 'WAL');
      expect(recoveredSession.layers.length, 2);
    });

    test('M9 : langue et préférences conservées au redémarrage', () async {
      final directory = await Directory.systemTemp.createTemp(
        'pixelity_prefs_',
      );
      addTearDown(() async {
        if (await directory.exists()) {
          await directory.delete(recursive: true);
        }
      });
      await session.configureStorage(directory.path);
      session.setLanguage('Español');
      session.setThemeName('Clair');
      await session.flush();
      expect(session.language, 'Español');

      final restarted = await FfiSession.create();
      addTearDown(restarted.dispose);
      await restarted.configureStorage(directory.path);
      expect(restarted.language, 'Español');
      expect(restarted.themeName, 'Clair');
    });

    test(
      'M6 : projet enregistré puis relancé reste enregistré sans reprise WAL',
      () async {
        final directory = await Directory.systemTemp.createTemp(
          'pixelity_saved_',
        );
        addTearDown(() async {
          if (await directory.exists()) {
            await directory.delete(recursive: true);
          }
        });
        await session.configureStorage(directory.path);
        session.createDocument(
          NewDocumentSpec(
            name: 'Projet Enregistre',
            width: 12,
            height: 12,
            background: 'Transparent',
          ),
        );
        await session.flush();
        session.addLayer(name: 'Calque');
        await session.flush();
        await session.flushAutosave();

        final bytes = await session.saveNativeDocument();
        expect(bytes, isNotNull);
        const location = 'content://documents/Projet Enregistre.pixelity';
        await session.setDocumentLocation(location);
        await session.flushAutosave();

        final restarted = await FfiSession.create();
        addTearDown(restarted.dispose);
        await restarted.configureStorage(directory.path);
        final recovered = await restarted.recoverAutosave();
        expect(recovered, isFalse);
        final recent = restarted.recents.firstWhere(
          (item) => item.name == 'Projet Enregistre',
        );
        expect(recent.location, location);
        expect(recent.temporary, isFalse);

        // Une modification après ouverture du projet enregistré produit un
        // WAL ; sa reprise doit conserver l'emplacement système.
        session.addLayer(name: 'Modifie');
        await session.flush();
        await session.flushAutosave();

        final afterEdit = await FfiSession.create();
        addTearDown(afterEdit.dispose);
        await afterEdit.configureStorage(directory.path);
        expect(await afterEdit.recoverAutosave(), isTrue);
        expect(afterEdit.document?.name, 'Projet Enregistre');
        expect(afterEdit.document?.fileLocation, location);
        expect(afterEdit.document?.temporary, isFalse);
        final savedRecent = afterEdit.recents.firstWhere(
          (item) => item.name == 'Projet Enregistre',
        );
        expect(savedRecent.location, location);
        expect(savedRecent.temporary, isFalse);
      },
    );

    test('pushHistory convertit l\'icône en nom stable', () async {
      session.pushHistory('Export du document', Icons.file_download_outlined);
      await session.flush();
      expect(session.history.last.label, 'Export du document');
      expect(session.history.last.icon, Icons.file_download_outlined);
    });

    test(
      'outils M4 : sélection, pinceau, recadrage et transformations',
      () async {
        session.createDocument(
          NewDocumentSpec(
            name: 'M4',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        await session.flush();
        expect(session.document?.width, 64);

        session.selectTool('select');
        session.setChoice('tool:select', 'mode', 'Ajouter');
        await session.flush();
        expect(session.activeToolId, 'select');
        expect(session.activeTool.name, 'Sélection');
        final modeOption = session.activeTool.options.firstWhere(
          (option) => option.id == 'mode',
        );
        expect(session.choiceValue('tool:select', modeOption), 'Ajouter');

        session.setNumber('tool:draw', 'color', 0xFFFF0000);
        session.selectRectangle(
          x: 0,
          y: 0,
          width: 32,
          height: 64,
          antialias: false,
        );
        await session.flush();
        expect(session.hasSelection, isTrue);
        expect(session.selection?.width, 32);
        expect(session.selection?.coverage, closeTo(0.5, 0.01));

        session.selectTool('draw');
        session.setNumber('tool:draw', 'size', 10);
        session.setNumber('tool:draw', 'opacity', 1);
        session.setNumber('tool:draw', 'flow', 1);
        session.setNumber('tool:draw', 'hardness', 1);
        session.setNumber('tool:draw', 'smoothing', 0);
        session.beginStroke(x: 5, y: 30);
        session.updateStroke(x: 15, y: 30);
        session.updateStroke(x: 25, y: 30);
        session.endStroke();
        await session.flush();
        expect(session.history.last.label, 'Pinceau');
        expect(session.contentRevision, greaterThan(0));
        final brushColor = catalog
            .toolById('draw')!
            .options
            .firstWhere((option) => option.id == 'color');
        expect(
          session.numberValue('tool:draw', brushColor).toInt(),
          0xFFFF0000,
        );

        await session.requestViewport(
          const CanvasViewportRequest(
            x: 0,
            y: 0,
            width: 64,
            height: 64,
            outWidth: 64,
            outHeight: 64,
          ),
        );
        final frame = session.canvasFrame;
        expect(frame, isNotNull);
        int pixel(int x, int y, int channel) =>
            frame!.pixels[(y * 64 + x) * 4 + channel];
        expect(pixel(10, 30, 0), 255);
        expect(pixel(10, 30, 3), 255);
        expect(pixel(50, 30, 3), 0);

        session.undo();
        await session.flush();
        expect(session.historyIndex, 1);
        expect(session.canRedo, isTrue);

        session.applyCrop(x: 0, y: 0, width: 32, height: 64, angleDegrees: 0);
        await session.flush();
        expect(session.document?.width, 32);
        expect(session.crop, isNotNull);
        session.clearCrop();
        await session.flush();
        expect(session.document?.width, 64);
        expect(session.crop, isNull);

        final layerId = session.selectedLayer!.id;
        session.translateLayer(layerId, 4, 6);
        await session.flush();
        expect(
          session.layers.firstWhere((l) => l.id == layerId).transform.e,
          closeTo(4, 1e-5),
        );
        session.flipLayer(layerId, horizontal: true);
        await session.flush();
        expect(
          session.layers.firstWhere((l) => l.id == layerId).transform.a,
          closeTo(-1, 1e-5),
        );
        session.resetLayerTransform(layerId);
        await session.flush();
        expect(
          session.layers.firstWhere((l) => l.id == layerId).transform.a,
          closeTo(1, 1e-5),
        );

        session.selectRectangle(
          x: 0,
          y: 0,
          width: 16,
          height: 64,
          antialias: false,
        );
        await session.flush();
        session.maskFromSelection(layerId);
        await session.flush();
        expect(
          session.layers.firstWhere((l) => l.id == layerId).hasMask,
          isTrue,
        );
      },
    );

    test('un trait de pinceau streame et s\'applique au cœur', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Trait',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.setNumber('tool:draw', 'color', 0xFFFF0000);
      for (final entry in {
        'size': 10.0,
        'opacity': 1.0,
        'flow': 1.0,
        'hardness': 1.0,
        'smoothing': 0.0,
      }.entries) {
        session.setNumber('tool:draw', entry.key, entry.value);
      }
      await session.flush();
      session.beginStroke(x: 5, y: 30);
      session.updateStroke(x: 15, y: 30);
      session.updateStroke(x: 25, y: 30);
      session.endStroke();
      await session.flush();
      expect(session.history.last.label, 'Pinceau');
      await session.requestViewport(
        const CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 64,
          height: 64,
          outWidth: 64,
          outHeight: 64,
        ),
      );
      final frame = session.canvasFrame!;
      expect(frame.pixels[(30 * 64 + 10) * 4], 255);
      expect(frame.pixels[(30 * 64 + 10) * 4 + 3], 255);
    });

    test('un trait de gomme streame et efface au cœur', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Gomme',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.setNumber('tool:draw', 'color', 0xFFFF0000);
      session.selectTool('draw');
      for (final entry in {
        'size': 20.0,
        'opacity': 1.0,
        'flow': 1.0,
        'hardness': 1.0,
        'smoothing': 0.0,
      }.entries) {
        session.setNumber('tool:draw', entry.key, entry.value);
      }
      await session.flush();
      session.beginStroke(x: 8, y: 32);
      session.updateStroke(x: 32, y: 32);
      session.updateStroke(x: 56, y: 32);
      session.endStroke();
      await session.flush();

      session.selectTool('draw');
      session.setChoice('tool:draw', 'mode', 'Gomme');
      for (final entry in {
        'size': 10.0,
        'opacity': 1.0,
        'flow': 1.0,
        'hardness': 1.0,
        'smoothing': 0.0,
      }.entries) {
        session.setNumber('tool:draw', entry.key, entry.value);
      }
      await session.flush();
      session.beginStroke(x: 20, y: 32);
      session.updateStroke(x: 32, y: 32);
      session.updateStroke(x: 44, y: 32);
      session.endStroke();
      await session.flush();
      expect(session.history.last.label, 'Gomme');
      await session.requestViewport(
        const CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 64,
          height: 64,
          outWidth: 64,
          outHeight: 64,
        ),
      );
      final frame = session.canvasFrame!;
      expect(frame.pixels[(32 * 64 + 32) * 4 + 3], 0);
      expect(frame.pixels[(32 * 64 + 8) * 4 + 3], 255);
    });

    test(
      'remplissage live : aperçu en direct, validation unique et annulation',
      () async {
        session.createDocument(
          const NewDocumentSpec(
            name: 'Remplissage live',
            width: 16,
            height: 16,
            background: 'Blanc',
          ),
        );
        await session.flush();
        session.setNumber('tool:fill', 'color', 0xFFFF0000);
        session.selectTool('fill');
        await session.flush();
        const viewport = CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 16,
          height: 16,
          outWidth: 16,
          outHeight: 16,
        );
        final historyBefore = session.history.length;

        session.beginFloodFill(
          x: 3,
          y: 3,
          tolerance: 0,
          contiguous: true,
          sampleAll: false,
        );
        await session.flush();
        expect(session.history.length, historyBefore);
        await session.requestViewport(viewport);
        final preview = session.canvasFrame!;
        expect(preview.pixels[0], 255);
        expect(preview.pixels[1], 0);
        expect(preview.pixels[2], 0);

        session.updateFloodFill(100);
        await session.flush();
        expect(session.history.length, historyBefore);

        session.cancelFloodFill();
        await session.flush();
        expect(session.history.length, historyBefore);
        await session.requestViewport(viewport);
        final cancelled = session.canvasFrame!;
        expect(cancelled.pixels[0], 255);
        expect(cancelled.pixels[1], 255);
        expect(cancelled.pixels[2], 255);

        session.beginFloodFill(
          x: 3,
          y: 3,
          tolerance: 0,
          contiguous: true,
          sampleAll: false,
        );
        session.updateFloodFill(50);
        session.endFloodFill(100);
        await session.flush();
        expect(session.history.length, historyBefore + 1);
        expect(session.history.last.label, 'Remplissage — Fond');
        await session.requestViewport(viewport);
        final committed = session.canvasFrame!;
        expect(committed.pixels[0], 255);
        expect(committed.pixels[1], 0);
        expect(committed.pixels[2], 0);
      },
    );

    test('outils photo fusionnés : la variante active pilote le cœur et l historique', () async {
      session.createDocument(
        const NewDocumentSpec(
          name: 'Fusion M8',
          width: 32,
          height: 32,
          background: '#808080',
        ),
      );
      await session.flush();
      session.selectTool('draw');
      session.setChoice('tool:draw', 'mode', 'Exposition');
      session.setNumber('tool:draw', 'size', 20);
      session.setNumber('tool:draw', 'hardness', 1);
      session.setNumber('tool:draw', 'opacity', 1);
      session.setNumber('tool:draw', 'flow', 1);
      session.setNumber('tool:draw', 'smoothing', 0);
      session.beginStroke(x: 16, y: 16);
      session.updateStroke(x: 16, y: 16);
      session.endStroke();
      await session.flush();
      expect(session.history.last.label, 'Exposition — Fond');
      await session.requestViewport(
        const CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 32,
          height: 32,
          outWidth: 32,
          outHeight: 32,
        ),
      );
      final frame = session.canvasFrame!;
      final offset = (16 * 32 + 16) * 4;
      expect(frame.pixels[offset], greaterThan(128));
      expect(frame.pixels[offset + 3], 255);
    });

    test('remplissage par diffusion : tolérance 100 puis annulation', () async {
      session.createDocument(
        const NewDocumentSpec(
          name: 'Remplissage',
          width: 16,
          height: 16,
          background: 'Blanc',
        ),
      );
      await session.flush();
      session.setNumber('tool:fill', 'color', 0xFFFF0000);
      session.selectTool('fill');
      session.floodFill(
        x: 3,
        y: 3,
        tolerance: 100,
        contiguous: true,
        sampleAll: false,
      );
      await session.flush();
      expect(session.history.last.label, 'Remplissage — Fond');
      const viewport = CanvasViewportRequest(
        x: 0,
        y: 0,
        width: 16,
        height: 16,
        outWidth: 16,
        outHeight: 16,
      );
      await session.requestViewport(viewport);
      final filled = session.canvasFrame!;
      for (final offset in [0, (15 * 16 + 15) * 4]) {
        expect(filled.pixels[offset], 255);
        expect(filled.pixels[offset + 1], 0);
        expect(filled.pixels[offset + 2], 0);
        expect(filled.pixels[offset + 3], 255);
      }

      session.undo();
      await session.flush();
      await session.requestViewport(viewport);
      final undone = session.canvasFrame!;
      for (final offset in [0, (15 * 16 + 15) * 4]) {
        expect(undone.pixels[offset], 255);
        expect(undone.pixels[offset + 1], 255);
        expect(undone.pixels[offset + 2], 255);
        expect(undone.pixels[offset + 3], 255);
      }
    });

    test('outils M4 : un trait annulé ne laisse aucune trace', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Annulation',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.selectTool('draw');
      session.setNumber('tool:draw', 'size', 10);
      session.setNumber('tool:draw', 'opacity', 1);
      session.setNumber('tool:draw', 'flow', 1);
      session.setNumber('tool:draw', 'hardness', 1);
      session.setNumber('tool:draw', 'smoothing', 0);
      session.setNumber('tool:draw', 'color', 0xFFFF0000);
      final historyBefore = session.history.length;
      session.beginStroke(x: 10, y: 20);
      session.updateStroke(x: 40, y: 20);
      session.cancelStroke();
      await session.flush();
      expect(session.history.length, historyBefore);
      expect(session.historyIndex, 0);
      await session.requestViewport(
        const CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 64,
          height: 64,
          outWidth: 64,
          outHeight: 64,
        ),
      );
      final frame = session.canvasFrame!;
      final alpha = frame.pixels[(20 * 64 + 20) * 4 + 3];
      expect(alpha, 0);
    }, skip: skipReason);

    test('M5 : réglage avec contrôles, contournement et profil', () async {
      final exposure = catalog.adjustments.firstWhere(
        (a) => a.id == 'exposure',
      );
      final control = exposure.controls.firstWhere((c) => c.id == 'exposure');
      session.applyAdjustmentWithControls(exposure, numbers: {'exposure': 0.5});
      await session.flush();
      expect(session.lastError, isNull);
      expect(session.appliedAdjustments.length, 2);
      expect(session.appliedAdjustments.first.spec.id, 'exposure');
      expect(session.history.last.label, 'Réglage — Exposition');
      expect(session.numberValue('adj:adj-1', control), closeTo(0.5, 1e-9));

      expect(session.previewBypass, isFalse);
      session.setPreviewBypass(true);
      await session.flush();
      expect(session.previewBypass, isTrue);
      session.setPreviewBypass(false);
      await session.flush();
      expect(session.previewBypass, isFalse);

      session.setDocumentProfile('Display P3');
      await session.flush();
      expect(session.document?.colorSpace, 'Display P3');
      expect(session.history.last.label, 'Profil — Display P3');

      final historyLength = session.history.length;
      session.setDocumentProfile('Profil inconnu');
      await session.flush();
      final error = session.lastError;
      expect(error, isA<ffi.PixelityError>());
      expect((error! as ffi.PixelityError).code, 'invalid_profile');
      expect(session.document?.colorSpace, 'Display P3');
      expect(session.history.length, historyLength);

      session.undo();
      await session.flush();
      expect(session.document?.colorSpace, 'sRGB');
    });

    test('M5 : histogramme sur un petit document', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Histogramme',
          width: 32,
          height: 32,
          background: 'Transparent',
        ),
      );
      await session.flush();
      final histogram = await session.computeHistogram();
      expect(session.lastError, isNull);
      expect(histogram, isNotNull);
      expect(histogram!.isValid, isTrue);
      expect(histogram.red.every((count) => count == 0), isTrue);
      expect(histogram.green.every((count) => count == 0), isTrue);
      expect(histogram.blue.every((count) => count == 0), isTrue);
      expect(histogram.luma.every((count) => count == 0), isTrue);
    });

    test('requestViewport fournit une frame 32×32', () async {
      expect(session.canvasFrame, isNull);

      final received = Completer<void>();
      void listener() {
        if (session.canvasFrame != null && !received.isCompleted) {
          received.complete();
        }
      }

      session.canvasFrameListenable.addListener(listener);
      addTearDown(() => session.canvasFrameListenable.removeListener(listener));

      const request = CanvasViewportRequest(
        x: 0,
        y: 0,
        width: 512,
        height: 512,
        outWidth: 32,
        outHeight: 32,
      );
      await session.requestViewport(request);
      await received.future.timeout(const Duration(seconds: 5));

      final frame = session.canvasFrame;
      expect(frame, isNotNull);
      expect(frame!.width, 32);
      expect(frame.height, 32);
      expect(frame.pixels.length, 32 * 32 * 4);
      expect(frame.revision, greaterThanOrEqualTo(0));
      expect(frame.isValid, isTrue);
    });
    test('import de fichier : SVG en calque vectoriel', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Import',
          width: 100,
          height: 100,
          background: 'Transparent',
        ),
      );
      await session.flush();
      final svg = Uint8List.fromList(
        utf8.encode(
          '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20" '
          'viewBox="0 0 40 20"><rect width="40" height="20" fill="#ff0000"/></svg>',
        ),
      );
      final imported = await session.importLayerBytes(svg, name: 'logo.svg');
      expect(imported, isTrue);
      expect(session.lastError, isNull);
      final layer = session.layers.first;
      expect(layer.kind, LayerKind.vector);
      expect(layer.name, 'logo');
      expect(layer.vector?.path.subpaths, isNotEmpty);
      expect(layer.vector?.fill?.colorArgb, 0xFFFF0000);
      expect(session.selectedLayer?.id, layer.id);
      expect(session.history.last.label, 'Forme — logo');
    });

    test('M7 : commandes vectorielles sémantiques via FfiSession', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Vecteur',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.addVectorLayer(_sampleVector(), name: 'Logo');
      await session.flush();
      expect(session.lastError, isNull);
      final created = session.selectedLayer!;
      expect(created.kind, LayerKind.vector);
      expect(created.name, 'Logo');
      expect(created.subtitle, 'Vecteur');
      expect(session.history.last.label, 'Forme — Logo');
      expect(session.history.last.icon, Icons.category_outlined);
      final vector = created.vector!;
      expect(vector.shape?.kind, 'roundedRectangle');
      expect(vector.shape?.x, 10);
      expect(vector.shape?.width, 60);
      expect(vector.shape?.cornerRadius, 6);
      expect(vector.shape?.sides, 7);
      expect(vector.path.subpaths.length, 1);
      expect(vector.path.subpaths.first.closed, isTrue);
      expect(vector.path.subpaths.first.nodes.length, 2);
      expect(vector.path.subpaths.first.nodes.first.smooth, isTrue);
      expect(vector.path.subpaths.first.nodes.first.inHandle?.x, -2);
      expect(vector.path.subpaths.first.nodes.first.outHandle?.y, -1);
      final fill = vector.fill!;
      expect(fill.kind, 'linear');
      expect(fill.start?.x, 10);
      expect(fill.end?.y, 60);
      expect(fill.stops.length, 2);
      expect(fill.stops[0].colorArgb, 0xFFFF0000);
      expect(fill.stops[1].colorArgb, 0x800000FF);
      final stroke = vector.stroke!;
      expect(stroke.colorArgb, 0xFF102030);
      expect(stroke.width, closeTo(2.5, 1e-6));
      expect(stroke.cap, 'round');
      expect(stroke.join, 'bevel');
      expect(stroke.dash, [4, 2]);
      expect(stroke.opacity, closeTo(0.75, 1e-6));
      expect(vector.fillRule, 'evenodd');

      // Remplissage dégradé sémantique : la forme paramétrique reste intacte.
      session.setVectorFill(
        created.id,
        const FillData.radial(
          center: VectorPointData(50, 50),
          radius: 25,
          stops: [GradientStopData(0.5, 0xFFFFFFFF)],
        ),
      );
      await session.flush();
      expect(session.lastError, isNull);
      var layer = session.layers.firstWhere((l) => l.id == created.id);
      expect(layer.vector?.shape, isNotNull);
      expect(layer.vector?.fill?.kind, 'radial');
      expect(layer.vector?.fill?.center?.x, 50);
      expect(layer.vector?.fill?.radius, 25);
      expect(session.history.last.label, 'Modifier le tracé — Logo');

      // Ajout d'une forme au calque existant : conversion en tracé libre.
      session.appendShapeToVectorLayer(
        created.id,
        const ShapeGeometryData(
          kind: 'rectangle',
          x: 0,
          y: 0,
          width: 10,
          height: 10,
        ),
        fill: const FillData.solid(0xFF112233),
        stroke: const PathStrokeData(colorArgb: 0xFF445566, width: 2),
      );
      await session.flush();
      expect(session.lastError, isNull);
      layer = session.layers.firstWhere((l) => l.id == created.id);
      expect(layer.subtitle, 'Tracé · 2 sous-tracé(s)');
      expect(layer.vector?.shape, isNull);
      expect(layer.vector?.path.subpaths.length, 2);
      expect(layer.vector?.fill?.kind, 'solid');
      expect(layer.vector?.fill?.colorArgb, 0xFF112233);
      expect(layer.vector?.stroke?.width, 2);
      expect(layer.vector?.fillRule, 'evenodd');

      // Contour sémantique.
      session.setVectorStroke(created.id, null);
      await session.flush();
      expect(session.lastError, isNull);
      layer = session.layers.firstWhere((l) => l.id == created.id);
      expect(layer.vector?.stroke, isNull);
      expect(session.history.last.label, 'Modifier le tracé — Logo');
    });

    test(
      'PP.5 : vecteurs enrichis multiples et opacité de trait via FFI',
      () async {
        session.createDocument(
          NewDocumentSpec(
            name: 'Vecteurs enrichis',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        await session.flush();
        session.addVectorLayer(
          VectorData(
            path: _rectPath(4, 4, 48, 40),
            fills: const [
              FillData.solid(0xFFE04020),
              FillData.linear(
                start: VectorPointData(4, 4),
                end: VectorPointData(52, 44),
                stops: [
                  GradientStopData(0, 0x80FFD040),
                  GradientStopData(1, 0xFF20C080),
                ],
              ),
            ],
            strokes: const [
              PathStrokeData(
                colorArgb: 0xFF102030,
                width: 4,
                cap: 'round',
                join: 'round',
                opacity: 0.5,
              ),
              PathStrokeData(
                colorArgb: 0xFFFFFFFF,
                width: 2,
                dash: [4, 2],
                opacity: 1.0,
              ),
            ],
          ),
          name: 'Enrichi',
        );
        await session.flush();
        expect(session.lastError, isNull);
        final vector = session.selectedLayer!.vector!;
        expect(vector.fills.length, 2);
        expect(vector.fills[1].kind, 'linear');
        expect(vector.strokes.length, 2);
        expect(vector.strokes[0].opacity, closeTo(0.5, 1e-6));
        expect(vector.strokes[1].opacity, closeTo(1.0, 1e-6));
        expect(vector.strokes[1].dash, [4, 2]);
        expect(vector.effectiveFills.length, 2);
        expect(vector.effectiveStrokes.length, 2);
        expect(vector.fill?.colorArgb, 0xFFE04020);
        expect(vector.stroke?.opacity, closeTo(0.5, 1e-6));
      },
    );

    test(
      'M7 : édition de nœuds coalescée en un geste et un historique',
      () async {
        session.createDocument(
          NewDocumentSpec(
            name: 'Nœuds',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        await session.flush();
        session.addVectorLayer(
          VectorData(
            path: VectorPathData([
              SubpathData(
                nodes: const [
                  PathNodeData(point: VectorPointData(10, 10)),
                  PathNodeData(point: VectorPointData(30, 10)),
                  PathNodeData(point: VectorPointData(30, 30)),
                ],
                closed: false,
              ),
            ]),
            fill: const FillData.solid(0xFFFFFFFF),
          ),
          name: 'Tracé',
        );
        await session.flush();
        final id = session.selectedLayer!.id;
        final historyBefore = session.history.length;
        session.beginNodeEdit(id);
        session.updateNodeDrag(id, 0, 0, 'anchor', 12, 11);
        session.updateNodeDrag(id, 0, 0, 'anchor', 14, 12);
        session.updateNodeDrag(id, 0, 0, 'anchor', 16, 13);
        session.endNodeEdit();
        await session.flush();
        expect(session.lastError, isNull);
        final layer = session.layers.firstWhere((l) => l.id == id);
        expect(layer.vector!.path.subpaths.single.nodes.first.point.x, 16);
        expect(layer.vector!.path.subpaths.single.nodes.first.point.y, 13);
        expect(session.history.length, historyBefore + 1);
        expect(session.history.last.label, 'Modifier le tracé — Tracé');

        // Annulation d'un geste restaure le tracé initial sans historique.
        session.beginNodeEdit(id);
        session.updateNodeDrag(id, 0, 1, 'anchor', 40, 20);
        session.cancelNodeEdit();
        await session.flush();
        expect(session.lastError, isNull);
        final cancelled = session.layers.firstWhere((l) => l.id == id);
        expect(cancelled.vector!.path.subpaths.single.nodes[1].point.x, 30);
        expect(session.history.length, historyBefore + 1);

        // Suppression, insertion et bascule lisse.
        session.insertNode(id, 0, 0);
        await session.flush();
        expect(session.lastError, isNull);
        var nodes = session.layers
            .firstWhere((l) => l.id == id)
            .vector!
            .path
            .subpaths
            .single
            .nodes;
        expect(nodes.length, 4);
        expect(nodes[1].point.x, closeTo(23, 0.1));
        session.deleteNode(id, 0, 1);
        await session.flush();
        expect(session.lastError, isNull);
        session.setNodeSmooth(id, 0, 0);
        await session.flush();
        expect(session.lastError, isNull);
        nodes = session.layers
            .firstWhere((l) => l.id == id)
            .vector!
            .path
            .subpaths
            .single
            .nodes;
        expect(nodes.length, 3);
        expect(nodes.first.smooth, isTrue);
        expect(nodes.first.inHandle, isNotNull);
        expect(nodes.first.outHandle, isNotNull);
      },
    );

    test(
      'M7 : arrondi d\'un coin droit remplace un nœud par deux nœuds tangents',
      () async {
        session.createDocument(
          NewDocumentSpec(
            name: 'Coin arrondi',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        await session.flush();
        session.addVectorLayer(
          VectorData(
            path: VectorPathData([
              SubpathData(
                nodes: const [
                  PathNodeData(point: VectorPointData(10, 10)),
                  PathNodeData(point: VectorPointData(30, 10)),
                  PathNodeData(point: VectorPointData(30, 30)),
                ],
                closed: false,
              ),
            ]),
            fill: const FillData.solid(0xFFFFFFFF),
          ),
          name: 'Tracé',
        );
        await session.flush();
        final id = session.selectedLayer!.id;
        session.roundNodeCorner(id, 0, 1, 5);
        await session.flush();
        expect(session.lastError, isNull);
        final nodes = session.layers
            .firstWhere((l) => l.id == id)
            .vector!
            .path
            .subpaths
            .single
            .nodes;
        expect(nodes.length, 4);
        expect(nodes[1].point.x, closeTo(25, 0.01));
        expect(nodes[1].point.y, closeTo(10, 0.01));
        expect(nodes[2].point.x, closeTo(30, 0.01));
        expect(nodes[2].point.y, closeTo(15, 0.01));
        expect(nodes[1].inHandle, isNull);
        expect(nodes[1].outHandle, isNotNull);
        expect(nodes[2].inHandle, isNotNull);
        expect(nodes[2].outHandle, isNull);
        expect(session.history.last.label, 'Arrondir le coin — Tracé');

        // Ajustement du rayon sur le même congé (nœud tangent sélectionné).
        session.roundNodeCorner(id, 0, 1, 8);
        await session.flush();
        expect(session.lastError, isNull);
        var adjusted = session.layers
            .firstWhere((l) => l.id == id)
            .vector!
            .path
            .subpaths
            .single
            .nodes;
        expect(adjusted.length, 4);
        expect(adjusted[1].point.x, closeTo(22, 0.01));
        expect(adjusted[1].point.y, closeTo(10, 0.01));
        expect(adjusted[2].point.x, closeTo(30, 0.01));
        expect(adjusted[2].point.y, closeTo(18, 0.01));

        // Rayon nul : retour au coin net d'origine.
        session.roundNodeCorner(id, 0, 2, 0);
        await session.flush();
        expect(session.lastError, isNull);
        adjusted = session.layers
            .firstWhere((l) => l.id == id)
            .vector!
            .path
            .subpaths
            .single
            .nodes;
        expect(adjusted.length, 3);
        expect(adjusted[1].point.x, closeTo(30, 0.01));
        expect(adjusted[1].point.y, closeTo(10, 0.01));
        expect(adjusted[1].inHandle, isNull);
        expect(adjusted[1].outHandle, isNull);
      },
    );

    test(
      'M7 : position précise d\'un nœud via FFI avec historique dédié',
      () async {
        session.createDocument(
          NewDocumentSpec(
            name: 'Nœud précis',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        await session.flush();
        session.addVectorLayer(
          VectorData(
            path: VectorPathData([
              SubpathData(
                nodes: const [
                  PathNodeData(point: VectorPointData(10, 10)),
                  PathNodeData(
                    point: VectorPointData(30, 10),
                    outHandle: VectorPointData(2, 0),
                    smooth: true,
                  ),
                  PathNodeData(point: VectorPointData(30, 30)),
                ],
                closed: false,
              ),
            ]),
            fill: const FillData.solid(0xFFFFFFFF),
          ),
          name: 'Tracé',
        );
        await session.flush();
        final id = session.selectedLayer!.id;
        session.setNodePosition(id, 0, 1, 42.5, -7.25);
        await session.flush();
        expect(session.lastError, isNull);
        final node = session.layers
            .firstWhere((l) => l.id == id)
            .vector!
            .path
            .subpaths
            .single
            .nodes[1];
        expect(node.point.x, closeTo(42.5, 0.001));
        expect(node.point.y, closeTo(-7.25, 0.001));
        expect(node.outHandle, isNotNull);
        expect(node.outHandle!.x, closeTo(2, 0.001));
        expect(node.outHandle!.y, closeTo(0, 0.001));
        expect(node.smooth, isTrue);
        expect(session.history.last.label, 'Déplacer le nœud — Tracé');

        session.setNodePosition(id, 0, 1, double.nan, 0);
        await session.flush();
        final error = session.lastError;
        expect(error, isA<ffi.PixelityError>());
        expect((error! as ffi.PixelityError).code, 'invalid_node_position');
      },
    );

    test('M7 : glissement de nœud live sans rebuild UI et coalescé', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Nœuds live',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.addVectorLayer(
        VectorData(
          path: VectorPathData([
            SubpathData(
              nodes: const [
                PathNodeData(point: VectorPointData(10, 10)),
                PathNodeData(point: VectorPointData(30, 10)),
                PathNodeData(point: VectorPointData(30, 30)),
              ],
              closed: false,
            ),
          ]),
          fill: const FillData.solid(0xFFFFFFFF),
        ),
        name: 'Tracé',
      );
      await session.flush();
      await Future<void>.delayed(const Duration(milliseconds: 40));
      final id = session.selectedLayer!.id;
      final historyBefore = session.history.length;
      var uiNotifications = 0;
      var liveNotifications = 0;
      var uiAfterEnd = false;
      session.addListener(() {
        uiNotifications++;
        if (liveNotifications > 0) uiAfterEnd = true;
      });
      void onLive() => liveNotifications++;
      session.liveStateListenable.addListener(onLive);
      addTearDown(() => session.liveStateListenable.removeListener(onLive));

      session.beginNodeEdit(id);
      for (var i = 1; i <= 6; i++) {
        session.updateNodeDrag(id, 0, 0, 'anchor', 10.0 + i, 11.0 + i);
      }
      await Future<void>.delayed(const Duration(milliseconds: 100));
      expect(liveNotifications, greaterThan(0));
      expect(uiNotifications, 0, reason: 'aucun rebuild UI pendant le geste');

      session.endNodeEdit();
      await Future<void>.delayed(const Duration(milliseconds: 120));
      expect(uiAfterEnd, isTrue);
      expect(session.lastError, isNull);
      expect(session.history.length, historyBefore + 1);
      expect(session.history.last.label, 'Modifier le tracé — Tracé');
      final layer = session.layers.firstWhere((l) => l.id == id);
      final node = layer.vector!.path.subpaths.single.nodes.first;
      expect(node.point.x, closeTo(16, 0.001));
      expect(node.point.y, closeTo(17, 0.001));

      // Un geste annulé ne laisse ni trace ni entrée d'historique.
      session.beginNodeEdit(id);
      session.updateNodeDrag(id, 0, 1, 'anchor', 45, 22);
      session.cancelNodeEdit();
      await Future<void>.delayed(const Duration(milliseconds: 100));
      expect(session.history.length, historyBefore + 1);
      final restored = session.layers
          .firstWhere((l) => l.id == id)
          .vector!
          .path
          .subpaths
          .single
          .nodes[1];
      expect(restored.point.x, closeTo(30, 0.001));
    });

    test('M7 : ajout de forme sur un calque vectoriel vide', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Vecteur vide',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      await session.flush();
      final id = session.selectedLayer!.id;
      expect(session.selectedLayer!.vector, isNull);
      session.appendShapeToVectorLayer(
        id,
        const ShapeGeometryData(
          kind: 'rectangle',
          x: 5,
          y: 6,
          width: 20,
          height: 12,
        ),
        fill: const FillData.solid(0xFF336699),
      );
      await session.flush();
      expect(session.lastError, isNull);
      final layer = session.layers.firstWhere((l) => l.id == id);
      expect(layer.kind, LayerKind.vector);
      expect(layer.vector, isNotNull);
      expect(layer.vector!.shape, isNull);
      expect(layer.vector!.path.subpaths, hasLength(1));
      expect(layer.vector!.fill?.colorArgb, 0xFF336699);
      expect(layer.subtitle, 'Tracé · 1 sous-tracé(s)');
    });

    test('M7 : addTextLayer / updateTextLayer / setLayerStyle', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Texte',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.addTextLayer(_sampleText());
      await session.flush();
      expect(session.lastError, isNull);
      final created = session.selectedLayer!;
      expect(created.kind, LayerKind.text);
      expect(created.name, 'Texte — Bonjour le monde entie…');
      expect(created.subtitle, 'Archivo · 52 px');
      expect(session.history.last.label, 'Texte — Archivo');
      expect(session.history.last.icon, Icons.title);
      final text = created.text!;
      expect(text.content, 'Bonjour le monde entier et au-delà');
      expect(text.fontFamily, 'Archivo');
      expect(text.fontSize, 52);
      expect(text.fontWeight, 700);
      expect(text.colorArgb, 0xFF123456);
      expect(text.align, 'center');
      expect(text.tracking, closeTo(0.05, 1e-6));
      expect(text.lineHeight, closeTo(1.3, 1e-6));
      expect(text.ligatures, isFalse);
      expect(text.x, 12);
      expect(text.y, 24);
      expect(text.boxWidth, 300);
      expect(text.boxHeight, 160);
      expect(text.overflow, 'clip');
      expect(text.italic, isTrue);
      expect(text.kerning, closeTo(0.01, 1e-6));
      expect(text.baselineShift, 2);
      expect(text.horizontalScale, closeTo(1.1, 1e-6));
      expect(text.verticalScale, closeTo(0.9, 1e-6));
      expect(text.underline, isTrue);
      expect(text.strikethrough, isFalse);
      expect(text.spaceBefore, 4);
      expect(text.spaceAfter, 6);
      expect(text.firstLineIndent, 8);
      expect(text.startIndent, 2);
      expect(text.endIndent, 3);
      expect(text.hyphenation, isTrue);
      expect(text.direction, 'ltr');
      expect(text.origin, 'point');
      expect(text.pointOrigin?.x, 14);
      expect(text.pointOrigin?.y, 26);
      expect(text.characterRuns, hasLength(1));
      expect(text.characterRuns.first.range.start, 0);
      expect(text.characterRuns.first.range.length, 4);
      expect(text.characterRuns.first.style.fontFamily, 'Inter');
      expect(text.characterRuns.first.style.fontSize, 32);
      expect(text.characterRuns.first.style.fontWeight, 600);
      expect(text.characterRuns.first.style.colorArgb, 0xFFFF0000);
      expect(text.characterRuns.first.style.strikethrough, isTrue);
      expect(text.paragraphRuns, hasLength(1));
      expect(text.paragraphRuns.first.style.align, 'right');
      expect(text.paragraphRuns.first.style.lineHeight, closeTo(1.5, 1e-6));
      expect(text.paragraphRuns.first.style.direction, 'rtl');
      expect(text.pathLayerId, 'l-path');
      expect(text.pathOffset, closeTo(0.25, 1e-6));
      expect(text.pathFlip, isTrue);
      expect(text.pathSpacing, closeTo(0.1, 1e-6));

      final updated = _sampleText().copyWith(
        content: 'Nouveau contenu',
        fontFamily: 'Inter',
        fontSize: 24,
        align: 'right',
        boxWidth: 240,
        boxHeight: 120,
        clearPath: true,
        pathFlip: false,
      );
      session.updateTextLayer(created.id, updated);
      await session.flush();
      final layer = session.layers.firstWhere((l) => l.id == created.id);
      expect(layer.name, 'Texte — Nouveau contenu');
      expect(layer.subtitle, 'Inter · 24 px');
      expect(layer.text?.content, 'Nouveau contenu');
      expect(layer.text?.align, 'right');
      expect(layer.text?.boxWidth, 240);
      expect(layer.text?.boxHeight, 120);
      // Les styles riches et métadonnées PSD sont préservés par copyWith.
      expect(layer.text?.origin, 'point');
      expect(layer.text?.characterRuns, hasLength(1));
      expect(layer.text?.paragraphRuns, hasLength(1));
      expect(layer.text?.pathLayerId, isNull);
      expect(
        session.history.last.label,
        'Modifier le texte — Texte — Nouveau contenu',
      );
      expect(session.history.last.icon, Icons.edit_outlined);

      session.setLayerStyle(created.id, _sampleStyle());
      await session.flush();
      expect(session.lastError, isNull);
      var styled = session.layers.firstWhere((l) => l.id == created.id);
      expect(styled.styles, isNotNull);
      expect(styled.styles!.stroke?.colorArgb, 0xFF804020);
      expect(styled.styles!.stroke?.width, 3);
      expect(styled.styles!.stroke?.position, 'outside');
      expect(styled.styles!.shadows.length, 1);
      expect(styled.styles!.shadows.first.colorArgb, 0x80000000);
      expect(styled.styles!.shadows.first.offsetY, 4);
      expect(styled.styles!.fill?.kind, 'solid');
      expect(styled.styles!.fill?.colorArgb, 0x80AABBCC);
      expect(
        session.history.last.label,
        'Style de calque — Texte — Nouveau contenu',
      );
      expect(session.history.last.icon, Icons.auto_awesome);

      // Un style vide est normalisé à None côté cœur.
      session.setLayerStyle(created.id, const LayerStyleData());
      await session.flush();
      styled = session.layers.firstWhere((l) => l.id == created.id);
      expect(styled.styles, isNull);

      session.setLayerStyle(created.id, _sampleStyle());
      await session.flush();
      session.setLayerStyle(created.id, null);
      await session.flush();
      styled = session.layers.firstWhere((l) => l.id == created.id);
      expect(styled.styles, isNull);
    });

    test(
      'M7 : sauvegarde .pixelity et réouverture des calques vector/text/styles',
      () async {
        session.createDocument(
          NewDocumentSpec(
            name: 'Archive M7',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        await session.flush();
        session.addVectorLayer(_sampleVector(), name: 'Logo');
        await session.flush();
        final vectorId = session.selectedLayer!.id;
        session.setLayerStyle(vectorId, _sampleStyle());
        session.addTextLayer(_sampleText().copyWith(pathLayerId: vectorId));
        await session.flush();
        expect(session.lastError, isNull);
        final textId = session.selectedLayer!.id;

        final bytes = await session.saveNativeDocument();
        expect(session.lastError, isNull);
        expect(bytes, isNotNull);
        expect(bytes!.sublist(0, 4), [0x50, 0x4B, 0x03, 0x04]);

        final other = await FfiSession.create();
        addTearDown(other.dispose);
        final opened = await other.openDocumentBytes(
          bytes,
          name: 'm7.pixelity',
        );
        expect(opened, isTrue);
        expect(other.lastError, isNull);
        expect(other.document?.name, 'Archive M7');
        expect(other.layers.length, 3);

        final vector = other.layers.firstWhere((l) => l.id == vectorId);
        expect(vector.kind, LayerKind.vector);
        expect(vector.vector?.shape?.kind, 'roundedRectangle');
        expect(vector.vector?.shape?.x, 10);
        expect(vector.vector?.path.subpaths.single.nodes.first.smooth, isTrue);
        expect(vector.vector?.fill?.kind, 'linear');
        expect(vector.vector?.fill?.stops[0].colorArgb, 0xFFFF0000);
        expect(vector.vector?.stroke?.cap, 'round');
        expect(vector.vector?.stroke?.dash, [4, 2]);
        expect(vector.vector?.fillRule, 'evenodd');
        expect(vector.styles?.stroke?.position, 'outside');
        expect(vector.styles?.shadows.single.colorArgb, 0x80000000);
        expect(vector.styles?.fill?.colorArgb, 0x80AABBCC);

        final text = other.layers.firstWhere((l) => l.id == textId);
        expect(text.kind, LayerKind.text);
        expect(text.name, 'Texte — Bonjour le monde entie…');
        expect(text.text?.content, 'Bonjour le monde entier et au-delà');
        expect(text.text?.fontFamily, 'Archivo');
        expect(text.text?.fontSize, 52);
        expect(text.text?.colorArgb, 0xFF123456);
        expect(text.text?.align, 'center');
        expect(text.text?.boxWidth, 300);
        expect(text.text?.boxHeight, 160);
        expect(text.text?.origin, 'point');
        expect(text.text?.characterRuns, hasLength(1));
        expect(text.text?.paragraphRuns, hasLength(1));
        expect(text.text?.pathLayerId, vectorId);
        expect(text.text?.pathFlip, isTrue);
        expect(text.text?.pathSpacing, closeTo(0.1, 1e-6));
      },
    );

    test('M7 : opération booléenne entre rectangles', () async {
      // Dépend du moteur vectoriel réel (`boolean_operation` est un squelette
      // dans ce worktree : ce test échoue localement sur le tracé non vide).
      session.createDocument(
        NewDocumentSpec(
          name: 'Booléen',
          width: 128,
          height: 128,
          background: 'Transparent',
        ),
      );
      await session.flush();
      VectorData rect(double x, double y) => VectorData(
        shape: ShapeGeometryData(
          kind: 'rectangle',
          x: x,
          y: y,
          width: 40,
          height: 40,
        ),
        path: _rectPath(x, y, 40, 40),
        fill: const FillData.solid(0xFF336699),
      );
      session.addVectorLayer(rect(0, 0), name: 'Base');
      await session.flush();
      final baseId = session.selectedLayer!.id;
      session.addVectorLayer(rect(20, 20), name: 'Autre');
      await session.flush();
      final otherId = session.selectedLayer!.id;

      session.booleanVectorLayers(baseId, otherId, 'union');
      await session.flush();
      expect(session.lastError, isNull);
      expect(session.layers.any((l) => l.id == otherId), isFalse);
      final base = session.layers.firstWhere((l) => l.id == baseId);
      expect(base.vector?.shape, isNull);
      expect(
        base.vector?.path.subpaths.isNotEmpty,
        isTrue,
        reason: 'l’union de deux rectangles doit produire un tracé non vide',
      );
      expect(base.kind, LayerKind.vector);
      expect(session.history.last.label, 'Union — Base');
      expect(session.history.last.icon, Icons.join_full);
    });

    test(
      'M7 : opération booléenne invalide remonte une erreur typée',
      () async {
        session.booleanVectorLayers('l-1', 'l-2', 'inconnue');
        await session.flush();
        final error = session.lastError;
        expect(error, isA<ffi.PixelityError>());
        expect((error! as ffi.PixelityError).code, 'invalid_operation');
      },
    );

    test('M7 : conversion texte → contour', () async {
      // Dépend du moteur texte réel (`text_to_path` est un squelette dans ce
      // worktree : ce test échoue localement avec `text_unavailable`).
      session.createDocument(
        NewDocumentSpec(
          name: 'Contour',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.addTextLayer(
        _sampleText().copyWith(
          content: 'Logo',
          fontFamily: 'Inter',
          fontSize: 32,
          colorArgb: 0xFF336699,
        ),
      );
      await session.flush();
      final textId = session.selectedLayer!.id;
      session.convertTextToVector(textId);
      await session.flush();
      expect(session.lastError, isNull);
      final converted = session.layers.firstWhere((l) => l.id == textId);
      expect(converted.kind, LayerKind.vector);
      expect(converted.name, 'Contour — Texte — Logo');
      expect(converted.subtitle, 'Contour vectoriel');
      expect(converted.text, isNull);
      expect(converted.vector?.shape, isNull);
      expect(converted.vector?.path.subpaths.isNotEmpty, isTrue);
      expect(converted.vector?.fill?.kind, 'solid');
      expect(converted.vector?.fill?.colorArgb, 0xFF336699);
      expect(session.history.last.label, 'Convertir en contour — Texte — Logo');
      expect(session.history.last.icon, Icons.gesture);
    });

    test(
      'M8 : un calque vide a une taille nulle, le pinceau la définit',
      () async {
        session.createDocument(
          NewDocumentSpec(
            name: 'Bornes',
            width: 512,
            height: 512,
            background: 'Transparent',
          ),
        );
        await session.flush();
        expect(session.layers.single.width, 0);
        expect(session.layers.single.height, 0);

        session.selectTool('draw');
        session.setNumber('tool:draw', 'color', 0xFFFF0000);
        for (final entry in {
          'size': 12.0,
          'hardness': 1.0,
          'opacity': 1.0,
          'flow': 1.0,
          'smoothing': 0.0,
        }.entries) {
          session.setNumber('tool:draw', entry.key, entry.value);
        }
        await session.flush();
        session.beginStroke(x: 300, y: 300);
        session.updateStroke(x: 330, y: 310);
        session.endStroke();
        await session.flush();
        final painted = session.layers.single;
        expect(painted.width, greaterThan(0));
        expect(painted.height, greaterThan(0));
        expect(painted.width, lessThan(512));
        expect(painted.height, lessThan(512));

        session.addLayer();
        await session.flush();
        final blank = session.selectedLayer!;
        expect(blank.width, 0);
        expect(blank.height, 0);
      },
    );

    test('M7 : conversion erreurs typées et booléen erreurs typées', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Erreurs M7',
          width: 32,
          height: 32,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.convertTextToVector('l-404');
      await session.flush();
      var error = session.lastError;
      expect(error, isA<ffi.PixelityError>());
      expect((error! as ffi.PixelityError).code, 'layer_not_found');

      session.convertTextToVector('l-1');
      await session.flush();
      error = session.lastError;
      expect(error, isA<ffi.PixelityError>());
      expect((error! as ffi.PixelityError).code, 'not_text_layer');

      session.booleanVectorLayers('l-404', 'l-1', 'union');
      await session.flush();
      error = session.lastError;
      expect(error, isA<ffi.PixelityError>());
      expect((error! as ffi.PixelityError).code, 'layer_not_found');

      session.booleanVectorLayers('l-1', 'l-404', 'union');
      await session.flush();
      error = session.lastError;
      expect(error, isA<ffi.PixelityError>());
      expect((error! as ffi.PixelityError).code, 'layer_not_found');

      session.addTextLayer(_sampleText());
      await session.flush();
      final textId = session.selectedLayer!.id;
      session.booleanVectorLayers('l-1', textId, 'union');
      await session.flush();
      error = session.lastError;
      expect(error, isA<ffi.PixelityError>());
      expect((error! as ffi.PixelityError).code, 'not_boolean_layer');
    });
    test(
      'cropLayers rogne le calque sélectionné sans redimensionner le document',
      () async {
        session.createDocument(
          NewDocumentSpec(
            name: 'CropLayers',
            width: 64,
            height: 64,
            background: 'Transparent',
          ),
        );
        await session.flush();
        session.selectTool('draw');
        final brush = catalog.toolById('draw')!;
        for (final entry in {
          'size': 10.0,
          'opacity': 1.0,
          'flow': 1.0,
          'hardness': 1.0,
          'smoothing': 0.0,
          'color': 0xFFFF0000,
        }.entries) {
          if (entry.key == 'color') {
            final color = brush.options.firstWhere((o) => o.id == 'color');
            session.setNumber('tool:draw', color.id, entry.value);
          } else {
            final opt = brush.options.firstWhere((o) => o.id == entry.key);
            session.setNumber('tool:draw', opt.id, entry.value);
          }
        }
        session.beginStroke(x: 10, y: 30);
        session.updateStroke(x: 50, y: 30);
        session.endStroke();
        await session.flush();

        const viewport = CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 64,
          height: 64,
          outWidth: 64,
          outHeight: 64,
        );
        await session.requestViewport(viewport);
        final before = session.canvasFrame!;
        int beforePixel(int x, int y, int c) =>
            before.pixels[(y * 64 + x) * 4 + c];
        expect(beforePixel(50, 30, 0), 255);
        expect(beforePixel(50, 30, 3), 255);

        final revisionBefore = session.contentRevision;
        final event = Completer<void>();
        void onChanged() {
          if (!event.isCompleted) event.complete();
        }

        session.addListener(onChanged);
        session.cropLayers(x: 0, y: 0, width: 32, height: 64);
        await event.future.timeout(const Duration(seconds: 5));
        session.removeListener(onChanged);
        expect(session.contentRevision, greaterThan(revisionBefore));
        expect(session.document?.width, 64);
        expect(session.document?.height, 64);
        final croppedLayer = session.layers.first;
        expect(croppedLayer.hasMask, isFalse);
        // Les bornes du calque s'adaptent au contenu réellement conservé.
        expect(croppedLayer.width, inInclusiveRange(1, 32));
        expect(croppedLayer.height, inInclusiveRange(1, 64));
        expect(session.history.last.label, 'Rogner — Calque 1');

        // Sans bouger de calque, la frame suivante reflète immédiatement le rognage.
        await session.requestViewport(viewport);
        final after = session.canvasFrame!;
        final region = after.updatedRegion;
        int afterPixel(int x, int y, int c) {
          if (region == null) return after.pixels[(y * 64 + x) * 4 + c];
          final left = region.left.round();
          final top = region.top.round();
          final width = region.width.round();
          final height = region.height.round();
          if (x < left || y < top || x >= left + width || y >= top + height) {
            return before.pixels[(y * 64 + x) * 4 + c];
          }
          return after.pixels[((y - top) * width + (x - left)) * 4 + c];
        }

        expect(afterPixel(10, 30, 0), 255);
        expect(afterPixel(10, 30, 3), 255);
        expect(afterPixel(50, 30, 3), 0);
      },
    );
  }, skip: skipReason);
}
