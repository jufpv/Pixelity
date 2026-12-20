import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/tool_bottom_router.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

const List<String> _retouchTools = ['patch', 'detailBrush', 'warp'];

Future<MockSession> _pumpEditor(
  WidgetTester tester, {
  Set<String> migratedBottomPillTools = kMigratedBottomPillTools,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
  addTearDown(tester.view.reset);
  final session = MockSession();
  addTearDown(session.dispose);
  session.selectLayer('l-bg');
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(
        session: session,
        migratedBottomPillTools: migratedBottomPillTools,
      ),
    ),
  );
  await tester.pumpAndSettle();
  return session;
}

void main() {
  testWidgets(
    'les outils photo fusionnés sont accessibles depuis le rail et ouvrent leurs réglages',
    (tester) async {
      final session = await _pumpEditor(tester);
      final scrollable = find.descendant(
        of: find.byKey(const ValueKey('editor-rail')),
        matching: find.byType(Scrollable),
      );
      expect(scrollable, findsOneWidget);

      for (final (id, pillKey) in const [
        ('detailBrush', 'bottom-pill-detailBrush'),
        ('patch', 'bottom-pill-patch'),
      ]) {
        final close = find.byKey(const ValueKey('bottom-options-close-button'));
        if (close.evaluate().isNotEmpty) {
          await tester.tap(close);
          await tester.pumpAndSettle();
        }
        final button = find.byKey(ValueKey('rail-tool-$id'));
        await tester.ensureVisible(button);
        await tester.pumpAndSettle();
        await tester.tap(button);
        await tester.pumpAndSettle();
        expect(session.activeToolId, id);
        expect(find.byType(ToolSettingsPanel), findsNothing, reason: id);
        expect(find.byType(BottomToolPill), findsOneWidget, reason: id);
        expect(find.byKey(ValueKey(pillKey)), findsOneWidget, reason: id);
      }

      // La Déformation n'est plus un outil racine : elle est portée par le
      // mode Déformation de Disposition, avec les mêmes pilules de réglages.
      await tester.tap(
        find.byKey(const ValueKey('bottom-options-close-button')),
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('rail-tool-warp')), findsNothing);
      final arrangeButton = find.byKey(const ValueKey('rail-tool-arrange'));
      await tester.scrollUntilVisible(
        arrangeButton,
        100,
        scrollable: scrollable,
      );
      await tester.pumpAndSettle();
      await tester.tap(arrangeButton);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('arrange-mode-Déformation')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'arrange');
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byKey(const ValueKey('bottom-pill-warp')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('bottom-pill-warp-actions')),
        findsOneWidget,
      );
      final sizeSpec = catalog
          .toolById('arrange')!
          .options
          .firstWhere((option) => option.id == 'size');
      final sizeTrigger = find.byKey(
        const ValueKey('control-slider-tool:arrange-size'),
      );
      await tester.tap(sizeTrigger);
      await tester.pumpAndSettle();
      final slider = find.descendant(
        of: find.byKey(const ValueKey('warp-value-slider-pill')),
        matching: find.byType(Slider),
      );
      expect(slider, findsOneWidget);
      tester.widget<Slider>(slider).onChanged!(222);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:arrange', sizeSpec), closeTo(222, 1e-9));
      await tester.tap(sizeTrigger);
      await tester.pumpAndSettle();

      session.selectTool('patch');
      await tester.pumpAndSettle();
      final toggle = find.byKey(
        const ValueKey('control-toggle-tool:patch-sampleAll'),
      );
      await tester.ensureVisible(toggle);
      await tester.tap(toggle);
      await tester.pump();
      final sampleAll = catalog
          .toolById('patch')!
          .options
          .firstWhere((option) => option.id == 'sampleAll');
      expect(session.numberValue('tool:patch', sampleAll), 1);
    },
  );

  testWidgets(
    'les descripteurs de retouche sont compatibles avec la pastille du bas lorsqu\'ils sont migrés',
    (tester) async {
      final session = await _pumpEditor(
        tester,
        migratedBottomPillTools: {
          ...kMigratedBottomPillTools,
          ..._retouchTools,
        },
      );

      for (final id in _retouchTools) {
        final tool = catalog.toolById(id)!;
        session.selectTool(id);
        await tester.pumpAndSettle();
        expect(find.byType(BottomToolPill), findsOneWidget, reason: id);
        expect(find.byType(ToolSettingsPanel), findsNothing, reason: id);
        for (final option in tool.options) {
          expect(
            find.byKey(
              ValueKey('control-${option.kind.name}-tool:$id-${option.id}'),
            ),
            findsOneWidget,
            reason: '$id/${option.id} dans la pastille',
          );
        }
      }

      // Les contrôles de la pastille écrivent dans la session de l'outil.
      session.selectTool('patch');
      await tester.pumpAndSettle();
      final sizeSpec = catalog
          .toolById('patch')!
          .options
          .firstWhere((option) => option.id == 'size');
      final sizeTrigger = find.byKey(
        const ValueKey('control-slider-tool:patch-size'),
      );
      await tester.tap(sizeTrigger);
      await tester.pumpAndSettle();
      final slider = find.descendant(
        of: find.byKey(const ValueKey('patch-value-slider-pill')),
        matching: find.byType(Slider),
      );
      expect(slider, findsOneWidget);
      tester.widget<Slider>(slider).onChanged!(120);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:patch', sizeSpec), closeTo(120, 1e-9));
    },
  );
}
