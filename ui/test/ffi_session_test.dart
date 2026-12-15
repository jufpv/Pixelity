import 'dart:async';
import 'dart:convert';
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

    test('masquer le fond sélectionné laisse un calque peignable', () async {
      session.openRecent(session.recents[2]);
      await session.flush();
      final background = session.layers[1].id;
      session.selectLayer(background);
      await session.flush();
      session.toggleLayerVisibility(background);
      await session.flush();
      expect(session.selectedLayer?.id, session.layers[0].id);
      expect(session.selectedLayer?.visible, isTrue);

      session.setForegroundColor(0xFFFFFF00);
      for (final entry in {
        'size': 40.0,
        'opacity': 1.0,
        'flow': 1.0,
        'hardness': 1.0,
        'smoothing': 0.0,
      }.entries) {
        session.setNumber('tool:brush', entry.key, entry.value);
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

    test('openRecent recharge l\'illustration de démonstration', () async {
      session.openRecent(session.recents[1]);
      await session.flush();
      expect(session.document?.name, 'Affiche Festival');
      expect(session.layers.map((layer) => layer.name), ['Calque 1', 'Arrière-plan']);

      await session.requestViewport(
        const CanvasViewportRequest(
          x: 0,
          y: 0,
          width: 2480,
          height: 3508,
          outWidth: 32,
          outHeight: 45,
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
      expect(opaque, isTrue, reason: 'la frame du récent ne doit pas être vide');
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

    test('M6 : exportDocumentFile PNG réel et exportDocument', () async {
      // Dépend des codecs réels d'imagin-io (stubs dans ce worktree).
      session.createDocument(
        NewDocumentSpec(
          name: 'Export',
          width: 32,
          height: 32,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.setForegroundColor(0xFFFF0000);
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

      final message = await session.exportDocument(
        ExportSettings(format: 'png'),
      );
      expect(message, startsWith('Export — Export.png (32 px de large, PNG'));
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
      for (final format in ['pdf', 'psd', 'svg', 'heic']) {
        final artifact = await session.exportDocumentFile(
          ExportSettings(format: format),
        );
        expect(artifact, isNull, reason: format);
        final error = session.lastError;
        expect(error, isA<ffi.ImaginError>(), reason: format);
        expect((error! as ffi.ImaginError).code, 'unsupported_format');
        final message = await session.exportDocument(
          ExportSettings(format: format),
        );
        expect(message, contains('non pris en charge'));
      }
    });

    test('M6 : sauvegarde native .imgn puis réouverture', () async {
      // Dépend du conteneur .imgn réel (stub dans ce worktree).
      session.createDocument(
        NewDocumentSpec(
          name: 'Sauvegarde',
          width: 16,
          height: 16,
          background: 'Transparent',
        ),
      );
      await session.flush();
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
        name: 'sauvegarde.imgn',
      );
      expect(opened, isTrue);
      expect(other.lastError, isNull);
      expect(other.document?.name, 'Sauvegarde');
      expect(other.layers.length, 2);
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
      expect(session.layers.first.subtitle, '1 × 1 px');
    });

    test('M6 : octets invalides renvoient une erreur typée', () async {
      final opened = await session.openDocumentBytes(
        Uint8List.fromList([0, 1, 2, 3]),
        name: 'mystere.bin',
      );
      expect(opened, isFalse);
      final error = session.lastError;
      expect(error, isA<ffi.ImaginError>());
      final code = (error! as ffi.ImaginError).code;
      expect(
        code == 'unsupported_format' || code == 'invalid_image',
        isTrue,
        reason: 'code inattendu : $code',
      );
    });

    test('M6 : reprise WAL après configuration du stockage', () async {
      // Dépend du WAL et de l'archive .imgn réels (stubs dans ce worktree).
      final directory = await Directory.systemTemp.createTemp('imagin_m6_');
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
        session.setChoice('tool:select', 'shape', 'Ellipse');
        await session.flush();
        expect(session.activeToolId, 'select');
        expect(session.activeTool.name, 'Sélection');
        final shapeOption = session.activeTool.options.firstWhere(
          (option) => option.id == 'shape',
        );
        expect(session.choiceValue('tool:select', shapeOption), 'Ellipse');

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

    test('commitStroke applique un trait complet en un seul lot', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Trait',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.setForegroundColor(0xFFFF0000);
      for (final entry in {
        'size': 10.0,
        'opacity': 1.0,
        'flow': 1.0,
        'hardness': 1.0,
        'smoothing': 0.0,
      }.entries) {
        session.setNumber('tool:brush', entry.key, entry.value);
      }
      await session.flush();
      await session.commitStroke(const [
        StrokeSample(x: 5, y: 30, pressure: 1, tiltX: 0, tiltY: 0),
        StrokeSample(x: 15, y: 30, pressure: 1, tiltX: 0, tiltY: 0),
        StrokeSample(x: 25, y: 30, pressure: 1, tiltX: 0, tiltY: 0),
      ]);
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

    test('commitStroke applique aussi un trait de gomme en un seul lot', () async {
      session.createDocument(
        NewDocumentSpec(
          name: 'Gomme',
          width: 64,
          height: 64,
          background: 'Transparent',
        ),
      );
      await session.flush();
      session.setForegroundColor(0xFFFF0000);
      session.selectTool('brush');
      for (final entry in {
        'size': 20.0,
        'opacity': 1.0,
        'flow': 1.0,
        'hardness': 1.0,
        'smoothing': 0.0,
      }.entries) {
        session.setNumber('tool:brush', entry.key, entry.value);
      }
      await session.flush();
      await session.commitStroke(const [
        StrokeSample(x: 8, y: 32, pressure: 1, tiltX: 0, tiltY: 0),
        StrokeSample(x: 32, y: 32, pressure: 1, tiltX: 0, tiltY: 0),
        StrokeSample(x: 56, y: 32, pressure: 1, tiltX: 0, tiltY: 0),
      ]);
      await session.flush();

      session.selectTool('erase');
      for (final entry in {
        'size': 10.0,
        'opacity': 1.0,
        'flow': 1.0,
        'hardness': 1.0,
        'smoothing': 0.0,
      }.entries) {
        session.setNumber('tool:erase', entry.key, entry.value);
      }
      await session.flush();
      await session.commitStroke(const [
        StrokeSample(x: 20, y: 32, pressure: 1, tiltX: 0, tiltY: 0),
        StrokeSample(x: 32, y: 32, pressure: 1, tiltX: 0, tiltY: 0),
        StrokeSample(x: 44, y: 32, pressure: 1, tiltX: 0, tiltY: 0),
      ]);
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
