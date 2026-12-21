import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/ffi_session.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/src/rust/frb_generated.dart';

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

void main() {
  final libraryPath = _libraryPath();
  final skipReason = libraryPath == null
      ? 'libpixelity_ffi absente — lancez `cd core && cargo build -p pixelity-ffi`'
      : null;

  group('FfiSession cache', () {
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

    test('les getters répétés réutilisent les mêmes vues immuables', () {
      final document = session.document;
      final layers = session.layers;
      final selected = session.selectedLayer;
      final recents = session.recents;
      final applied = session.appliedAdjustments;
      final history = session.history;
      final preview = session.preview;
      final activeTool = session.activeTool;
      final activeToolId = session.activeToolId;

      expect(identical(session.document, document), isTrue);
      expect(identical(session.document, session.document), isTrue);
      expect(identical(session.layers, layers), isTrue);
      expect(identical(session.layers.first, layers.first), isTrue);
      expect(identical(session.selectedLayer, selected), isTrue);
      expect(selected, isNotNull);
      final matchingLayer = layers.firstWhere(
        (layer) => layer.id == selected!.id,
      );
      expect(identical(selected, matchingLayer), isTrue);
      expect(identical(session.recents, recents), isTrue);
      if (recents.isNotEmpty) {
        expect(identical(session.recents.first, recents.first), isTrue);
      }
      expect(identical(session.appliedAdjustments, applied), isTrue);
      expect(
        identical(session.appliedAdjustments.first, applied.first),
        isTrue,
      );
      expect(identical(session.history, history), isTrue);
      expect(identical(session.history.first, history.first), isTrue);
      expect(identical(session.preview, preview), isTrue);
      expect(session.activeToolId, activeToolId);
      expect(identical(session.activeTool, activeTool), isTrue);
      expect(identical(session.activeTool, session.activeTool), isTrue);

      expect(() => layers.add(layers.first), throwsUnsupportedError);
      expect(() => recents.clear(), throwsUnsupportedError);
      expect(() => applied.clear(), throwsUnsupportedError);
      expect(() => history.clear(), throwsUnsupportedError);
    });

    test('le cache est invalidé par les changements d\'instantané', () async {
      final exposure = catalog.adjustments.firstWhere(
        (adjustment) => adjustment.id == 'exposure',
      );
      final exposureControl = exposure.controls.firstWhere(
        (control) => control.id == 'exposure',
      );
      final previewBefore = session.preview;
      final layersBefore = session.layers;
      final appliedBefore = session.appliedAdjustments;

      session.setNumber('adj:adj-1', exposureControl.id, 0.75);
      await session.flush();
      expect(
        session.numberValue('adj:adj-1', exposureControl),
        closeTo(0.75, 1e-9),
      );
      expect(session.preview.exposure, closeTo(0.75, 1e-9));
      expect(identical(session.preview, previewBefore), isFalse);
      expect(identical(session.preview, session.preview), isTrue);
      expect(identical(session.layers, layersBefore), isFalse);
      expect(identical(session.layers, session.layers), isTrue);
      expect(identical(session.appliedAdjustments, appliedBefore), isFalse);
      expect(
        identical(session.appliedAdjustments, session.appliedAdjustments),
        isTrue,
      );

      final historyBefore = session.history;
      session.toggleRulers();
      await session.flush();
      expect(session.showRulers, isTrue);
      expect(identical(session.history, historyBefore), isFalse);
      expect(identical(session.layers, session.layers), isTrue);

      final toolBefore = session.activeTool;
      final toolIdBefore = session.activeToolId;
      final nextToolId = toolIdBefore == 'draw' ? 'select' : 'draw';
      session.selectTool(nextToolId);
      await session.flush();
      expect(session.activeToolId, nextToolId);
      expect(session.activeToolId, isNot(toolIdBefore));
      expect(identical(session.activeTool, toolBefore), isFalse);
      expect(session.activeTool.id, nextToolId);
      expect(identical(session.activeTool, session.activeTool), isTrue);

      final layersBeforeAdd = session.layers;
      final selectedBeforeAdd = session.selectedLayer;
      session.addLayer(name: 'Calque cache');
      await session.flush();
      expect(session.layers.length, layersBeforeAdd.length + 1);
      expect(identical(session.layers, layersBeforeAdd), isFalse);
      expect(session.layers.first.name, startsWith('Calque cache'));
      expect(identical(session.selectedLayer, selectedBeforeAdd), isFalse);
      final selectedId =
          session.snapshot.selectedLayer ?? session.layers.first.id;
      expect(session.selectedLayer?.id, selectedId);
      expect(
        identical(
          session.selectedLayer,
          session.layers.firstWhere((layer) => layer.id == selectedId),
        ),
        isTrue,
      );

      final documentBefore = session.document;
      final layersBeforeCreate = session.layers;
      session.createDocument(
        const NewDocumentSpec(
          name: 'Document cache',
          width: 40,
          height: 30,
          background: 'Transparent',
        ),
      );
      await session.flush();
      expect(session.document?.name, 'Document cache');
      expect((session.document?.width, session.document?.height), (40, 30));
      expect(identical(session.document, documentBefore), isFalse);
      expect(identical(session.document, session.document), isTrue);
      expect(identical(session.layers, layersBeforeCreate), isFalse);
      expect(session.layers.first.name, 'Calque 1');
    });

    test('le cache de sélection et de recadrage suit les commandes', () async {
      final initialWidth = session.document!.width;
      session.selectRectangle(
        x: 0,
        y: 0,
        width: 32,
        height: 64,
        antialias: false,
      );
      await session.flush();
      final selection = session.selection;
      expect(selection, isNotNull);
      expect(identical(session.selection, selection), isTrue);
      expect(selection!.width, 32);

      session.clearSelection();
      await session.flush();
      expect(session.selection, isNull);

      session.applyCrop(x: 0, y: 0, width: 32, height: 64, angleDegrees: 0);
      await session.flush();
      final crop = session.crop;
      expect(crop, isNotNull);
      expect(identical(session.crop, crop), isTrue);
      expect(session.document?.width, 32);
      final document = session.document;
      expect(identical(session.document, document), isTrue);

      session.clearCrop();
      await session.flush();
      expect(session.crop, isNull);
      expect(identical(session.document, document), isFalse);
      expect(session.document?.width, initialWidth);
    });

    test('recherche de contrôles : plusieurs propriétaires, défauts et maj', () async {
      final exposure = catalog.adjustments.firstWhere(
        (adjustment) => adjustment.id == 'exposure',
      );
      final exposureControl = exposure.controls.firstWhere(
        (control) => control.id == 'exposure',
      );
      final contrastControl = exposure.controls.firstWhere(
        (control) => control.id == 'contrast',
      );
      final brush = catalog.toolById('draw')!;
      final sizeControl = brush.options.firstWhere(
        (option) => option.id == 'size',
      );
      final colorControl = brush.options.firstWhere(
        (option) => option.id == 'color',
      );
      final select = catalog.toolById('select')!;
      final modeControl = select.options.firstWhere(
        (option) => option.id == 'mode',
      );

      session.selectTool('select');
      session.setNumber('adj:adj-1', exposureControl.id, 0.35);
      session.setNumber('adj:adj-1', contrastControl.id, -0.2);
      session.setNumber('tool:draw', sizeControl.id, 24);
      session.setNumber('tool:draw', colorControl.id, 0xFFFF0000);
      session.setChoice('tool:select', modeControl.id, 'Ajouter');
      await session.flush();

      for (var i = 0; i < 5; i++) {
        expect(
          session.numberValue('adj:adj-1', exposureControl),
          closeTo(0.35, 1e-9),
        );
        expect(
          session.numberValue('adj:adj-1', contrastControl),
          closeTo(-0.2, 1e-9),
        );
        expect(
          session.numberValue('tool:draw', sizeControl),
          closeTo(24, 1e-9),
        );
        expect(
          session.numberValue('tool:draw', colorControl),
          closeTo(0xFFFF0000, 1e-9),
        );
        expect(session.choiceValue('tool:select', modeControl), 'Ajouter');
      }

      // Un autre propriétaire retombe sur le défaut du descripteur.
      expect(
        session.numberValue('adj:adj-1', sizeControl),
        sizeControl.defaultValue,
      );
      expect(
        session.numberValue('tool:select', exposureControl),
        exposureControl.defaultValue,
      );
      expect(
        session.choiceValue('tool:draw', modeControl),
        modeControl.defaultChoice,
      );
      const unknownNumber = ControlSpec(
        id: 'inconnu',
        label: 'Inconnu',
        kind: ControlKind.slider,
        defaultValue: 12,
      );
      const unknownChoice = ControlSpec(
        id: 'inconnu',
        label: 'Inconnu',
        kind: ControlKind.choice,
        options: ['A', 'B'],
        defaultChoice: 'B',
      );
      expect(session.numberValue('adj:adj-1', unknownNumber), 12);
      expect(session.choiceValue('adj:adj-1', unknownChoice), 'B');

      // Une nouvelle valeur invalide la table et reste isolée par propriétaire.
      session.setNumber('adj:adj-1', exposureControl.id, 0.8);
      await session.flush();
      expect(
        session.numberValue('adj:adj-1', exposureControl),
        closeTo(0.8, 1e-9),
      );
      expect(
        session.numberValue('adj:adj-1', contrastControl),
        closeTo(-0.2, 1e-9),
      );
      expect(session.numberValue('tool:draw', sizeControl), closeTo(24, 1e-9));
      expect(session.choiceValue('tool:select', modeControl), 'Ajouter');
    });
  }, skip: skipReason);
}
