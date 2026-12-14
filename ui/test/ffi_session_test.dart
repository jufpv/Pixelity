import 'dart:async';
import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/data/ffi_session.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/domain/controls.dart';
import 'package:imagin/domain/models.dart';
import 'package:imagin/domain/session.dart';
import 'package:imagin/src/rust/api/dto.dart' as ffi;
import 'package:imagin/src/rust/api/engine.dart' show createSession;
import 'package:imagin/src/rust/frb_generated.dart';
import 'package:material_ui/material_ui.dart';

/// Retrouve la bibliothèque native construite par `cargo build -p imagin-ffi`.
String? _libraryPath() {
  final override = Platform.environment['IMAGIN_FFI_LIB'];
  if (override != null && override.isNotEmpty) return override;
  final fileName = Platform.isMacOS
      ? 'libimagin_ffi.dylib'
      : 'libimagin_ffi.so';
  for (final profile in ['debug', 'release']) {
    final file = File('../core/target/$profile/$fileName');
    if (file.existsSync()) return file.absolute.path;
  }
  return null;
}

void main() {
  final libraryPath = _libraryPath();
  final skipReason = libraryPath == null
      ? 'libimagin_ffi absente — lancez `cd core && cargo build -p imagin-ffi`'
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

    test('addLayer sans sélection insère en tête comme MockSession', () async {
      final mock = MockSession();
      addTearDown(mock.dispose);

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

    test('jumpHistory invalide remonte une ImaginError typée', () async {
      session.jumpHistory(99);
      await session.flush();
      final error = session.lastError;
      expect(error, isA<ffi.ImaginError>());
      expect((error! as ffi.ImaginError).code, 'invalid_history_index');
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

    test('exportDocument reprend le libellé simulé', () async {
      final message = await session.exportDocument(ExportSettings());
      expect(
        message,
        startsWith(
          'Export simulé — Painted Hills.png '
          '(5472 px de large, PNG · qualité 90 % · taille d\'origine · sRGB)',
        ),
      );
    });

    test('exportDocument sans document retourne le message du cœur', () async {
      session.closeDocument();
      await session.flush();
      expect(session.document, isNull);
      final message = await session.exportDocument(ExportSettings());
      expect(message, 'Aucun document ouvert.');
    });

    test('pushHistory convertit l\'icône en nom stable', () async {
      session.pushHistory('Export du document', Icons.file_download_outlined);
      await session.flush();
      expect(session.history.last.label, 'Export du document');
      expect(session.history.last.icon, Icons.file_download_outlined);
    });

    test('outils M4 : sélection, pinceau, recadrage et transformations', () async {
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

      session.setForegroundColor(0xFFFF0000);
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

      session.selectTool('brush');
      session.setNumber('tool:brush', 'size', 10);
      session.setNumber('tool:brush', 'opacity', 1);
      session.setNumber('tool:brush', 'flow', 1);
      session.setNumber('tool:brush', 'hardness', 1);
      session.setNumber('tool:brush', 'smoothing', 0);
      session.beginStroke(x: 5, y: 30);
      session.updateStroke(x: 15, y: 30);
      session.updateStroke(x: 25, y: 30);
      session.endStroke();
      await session.flush();
      expect(session.history.last.label, 'Pinceau');
      expect(session.contentRevision, greaterThan(0));
      expect(session.foregroundColor, 0xFFFF0000);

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
      expect(session.layers.firstWhere((l) => l.id == layerId).transform.e, closeTo(4, 1e-5));
      session.flipLayer(layerId, horizontal: true);
      await session.flush();
      expect(session.layers.firstWhere((l) => l.id == layerId).transform.a, closeTo(-1, 1e-5));
      session.resetLayerTransform(layerId);
      await session.flush();
      expect(session.layers.firstWhere((l) => l.id == layerId).transform.a, closeTo(1, 1e-5));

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
      expect(session.layers.firstWhere((l) => l.id == layerId).hasMask, isTrue);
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
      session.selectTool('brush');
      session.setNumber('tool:brush', 'size', 10);
      session.setNumber('tool:brush', 'opacity', 1);
      session.setNumber('tool:brush', 'flow', 1);
      session.setNumber('tool:brush', 'hardness', 1);
      session.setNumber('tool:brush', 'smoothing', 0);
      session.setForegroundColor(0xFFFF0000);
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
      session.applyAdjustmentWithControls(
        exposure,
        numbers: {'exposure': 0.5},
      );
      await session.flush();
      expect(session.lastError, isNull);
      expect(session.appliedAdjustments.length, 2);
      expect(session.appliedAdjustments.first.spec.id, 'exposure');
      expect(session.history.last.label, 'Réglage — Exposition');
      expect(
        session.numberValue('adj:adj-1', control),
        closeTo(0.5, 1e-9),
      );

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
      expect(error, isA<ffi.ImaginError>());
      expect((error! as ffi.ImaginError).code, 'invalid_profile');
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

      session.addListener(listener);
      addTearDown(() => session.removeListener(listener));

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
  }, skip: skipReason);
}
