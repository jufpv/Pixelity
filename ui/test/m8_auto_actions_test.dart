import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/data/ffi_session.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/auto_actions_panel.dart';
import 'package:pixelity/src/rust/frb_generated.dart';
import 'package:material_ui/material_ui.dart';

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

Future<void> _pumpEditor(WidgetTester tester, MockSession session) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await tester.pumpAndSettle();
}

Future<void> _openAutoPanel(WidgetTester tester) async {
  await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
  await tester.pumpAndSettle();
  final entry = find.byKey(const ValueKey('rail-panel-Automatique'));
  expect(entry, findsOneWidget);
  await tester.tap(entry);
  await tester.pumpAndSettle();
  expect(find.byType(AutoActionsPanel), findsOneWidget);
}

void main() {
  group('MockSession actions automatiques M8', () {
    test(
      'amélioration ajoute des réglages non destructifs et une entrée',
      () async {
        final session = MockSession();
        addTearDown(session.dispose);
        final historyBefore = session.history.length;
        final appliedBefore = session.appliedAdjustments.length;

        final ok = await session.autoEnhance(strength: 0.8);
        expect(ok, isTrue);
        expect(session.lastErrorMessage, isNull);
        expect(session.history.length, historyBefore + 1);
        expect(
          session.history.last.label,
          'Amélioration automatique — Painted Hills',
        );
        expect(session.appliedAdjustments.length, greaterThan(appliedBefore));
      },
    );

    test(
      'suppression de fond produit un masque et refuse sans mutation',
      () async {
        final session = MockSession();
        addTearDown(session.dispose);
        final selectedText = session.selectedLayer!;
        expect(selectedText.kind, LayerKind.text);
        final historyBefore = session.history.length;
        expect(await session.removeBackground(), isFalse);
        expect(session.lastErrorMessage, contains('pas un calque raster'));
        expect(session.history.length, historyBefore);
        expect(selectedText.hasMask, isFalse);

        session.selectLayer('l-bg');
        session.toggleLayerLock('l-bg');
        expect(await session.removeBackground(), isFalse);
        expect(session.lastErrorMessage, contains('verrouillé'));
        expect(
          session.layers.firstWhere((l) => l.id == 'l-bg').hasMask,
          isFalse,
        );
        expect(session.history.length, historyBefore);

        session.toggleLayerLock('l-bg');
        expect(await session.removeBackground(), isTrue);
        expect(session.lastErrorMessage, isNull);
        expect(
          session.layers.firstWhere((l) => l.id == 'l-bg').hasMask,
          isTrue,
        );
        expect(
          session.history.last.label,
          'Suppression de fond — Arrière-plan',
        );
        expect(session.history.length, historyBefore + 1);
      },
    );

    test('recadrage automatique non destructif', () async {
      final session = MockSession();
      addTearDown(session.dispose);
      final historyBefore = session.history.length;
      final ok = await session.autoCrop(
        angleDegrees: 5,
        autoCrop: true,
        ratio: '1:1',
      );
      expect(ok, isTrue);
      expect(session.crop, isNotNull);
      expect(session.crop!.angleDegrees, 5);
      expect(session.crop!.width, session.crop!.height);
      expect(session.history.length, historyBefore + 1);
      expect(
        session.history.last.label,
        'Recadrage automatique — Painted Hills',
      );
      expect(session.document!.width, 5472);
      expect(session.document!.height, 2736);
    });

    test('super-résolution : facteurs, serveur refusé, garde 100 MP', () async {
      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Test', width: 64, height: 48),
      );
      expect(
        await session.superResolution(
          factor: 2,
          denoise: false,
          engine: 'Serveur',
        ),
        isFalse,
      );
      expect(session.lastErrorMessage, contains('serveur'));
      expect(session.document!.width, 64);
      expect(session.history.last.label, 'Nouveau document');

      expect(
        await session.superResolution(
          factor: 1.5,
          denoise: true,
          engine: 'Local (recommandé)',
        ),
        isTrue,
      );
      expect(session.document!.width, 96);
      expect(session.document!.height, 72);
      expect(session.history.last.label, 'Super résolution ×1,5 — Test');

      // Garde-fou > 100 MP sur un document virtuel 12000 × 10000.
      session.createDocument(
        const NewDocumentSpec(name: 'Énorme', width: 12000, height: 10000),
      );
      final historyBefore = session.history.length;
      expect(await session.superResolution(factor: 2), isFalse);
      expect(session.lastErrorMessage, contains('100 MP'));
      expect(session.document!.width, 12000);
      expect(session.history.length, historyBefore);
    });
  });

  group('Panneau Actions automatiques', () {
    testWidgets('ouvre le panneau et déclenche les quatre actions', (
      tester,
    ) async {
      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Actions', width: 64, height: 48),
      );
      session.selectLayer('l-1');
      session.selectTool('draw');
      await _pumpEditor(tester, session);

      await _openAutoPanel(tester);
      expect(find.text('AMÉLIORATION AUTOMATIQUE'), findsOneWidget);

      Future<void> tapAction(String key) async {
        final finder = find.byKey(ValueKey(key));
        final scrollable = find.descendant(
          of: find.byType(AutoActionsPanel),
          matching: find.byType(Scrollable),
        );
        await tester.scrollUntilVisible(
          finder,
          180,
          scrollable: scrollable.first,
        );
        await tester.tap(finder);
        await tester.pumpAndSettle();
      }

      await tapAction('auto-enhance-run');
      expect(session.history.last.label, 'Amélioration automatique — Actions');

      await tapAction('remove-background-run');
      expect(session.layers.firstWhere((l) => l.id == 'l-1').hasMask, isTrue);
      expect(session.history.last.label, 'Suppression de fond — Calque 1');

      await tapAction('auto-crop-run');
      expect(session.crop, isNotNull);
      expect(session.history.last.label, 'Recadrage automatique — Actions');

      await tapAction('super-resolution-run');
      expect(session.document!.width, 128);
      expect(session.document!.height, 96);
      expect(session.history.last.label, 'Super résolution ×2 — Actions');
    });
  });

  group('FfiSession actions automatiques M8', () {
    final libraryPath = _libraryPath();
    final skipReason = libraryPath == null
        ? 'libpixelity_ffi absente — lancez `cd core && cargo build -p pixelity-ffi`'
        : null;

    setUpAll(() async {
      if (libraryPath == null) return;
      await RustLib.init(externalLibrary: ExternalLibrary.open(libraryPath));
    });

    test(
      'amélioration, détourage, recadrage et super-résolution via le pont',
      () async {
        final session = await FfiSession.create();
        addTearDown(session.dispose);
        session.createDocument(
          const NewDocumentSpec(name: 'Pont M8', width: 64, height: 48),
        );
        await session.flush();
        final selected = session.selectedLayer!.id;

        expect(await session.autoEnhance(strength: 0.7), isTrue);
        await session.flush();
        expect(
          session.history.last.label,
          'Amélioration automatique — Pont M8',
        );
        expect(session.appliedAdjustments, isNotEmpty);

        expect(await session.removeBackground(layerId: selected), isTrue);
        await session.flush();
        expect(
          session.layers.firstWhere((l) => l.id == selected).hasMask,
          isTrue,
        );
        expect(
          session.history.last.label,
          startsWith('Suppression de fond — '),
        );

        expect(await session.autoCrop(ratio: '1:1'), isTrue);
        await session.flush();
        expect(session.crop, isNotNull);
        expect(session.history.last.label, 'Recadrage automatique — Pont M8');
        session.clearCrop();
        await session.flush();

        expect(
          await session.superResolution(factor: 2, denoise: false),
          isTrue,
        );
        await session.flush();
        expect(session.document!.width, 128);
        expect(session.document!.height, 96);
        expect(session.history.last.label, 'Super résolution ×2 — Pont M8');

        session.undo();
        await session.flush();
        expect(session.document!.width, 64);
        expect(session.document!.height, 48);

        expect(await session.superResolution(engine: 'Serveur'), isFalse);
        expect(session.lastErrorMessage, contains('serveur'));
      },
      skip: skipReason != null,
    );
  });
}
