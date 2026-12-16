import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/core/widgets.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/tool_bottom_router.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

const List<String> _retouchTools = [
  'clone',
  'repair',
  'smudge',
  'dodge',
  'burn',
  'sharpenBrush',
  'softenBrush',
  'saturate',
  'warp',
];

Future<MockSession> _pumpEditor(
  WidgetTester tester, {
  Set<String> migratedBottomPillTools = kMigratedBottomPillTools,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
  addTearDown(tester.view.reset);
  final session = MockSession();
  addTearDown(session.dispose);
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
    'les 9 outils de retouche sont accessibles depuis le rail et ouvrent leurs réglages',
    (tester) async {
      final session = await _pumpEditor(tester);
      final imageTools = find.byKey(const ValueKey('rail-pill-image-tools'));
      final scrollable = find.descendant(
        of: imageTools,
        matching: find.byType(Scrollable),
      );

      for (final id in _retouchTools) {
        final tool = catalog.toolById(id)!;
        final button = find.byKey(ValueKey('rail-tool-$id'));
        await tester.scrollUntilVisible(
          button,
          100,
          scrollable: scrollable,
        );
        await tester.pumpAndSettle();
        await tester.tap(button);
        await tester.pumpAndSettle();

        expect(session.activeToolId, id);
        expect(find.byType(ToolSettingsPanel), findsOneWidget, reason: id);
        expect(
          find.byType(BottomToolPill),
          findsNothing,
          reason: '$id n\'est pas migré vers la pastille du bas par défaut',
        );
        expect(
          find.descendant(
            of: find.byType(PanelHeader),
            matching: find.text(tool.name),
          ),
          findsOneWidget,
          reason: '$id : titre du panneau',
        );
        for (final option in tool.options) {
          expect(
            find.byKey(
              ValueKey('control-${option.kind.name}-tool:$id-${option.id}'),
            ),
            findsOneWidget,
            reason: '$id/${option.id}',
          );
        }
      }

      // Un réglage de retouche modifie bien la session de l'outil actif.
      session.selectTool('warp');
      await tester.pumpAndSettle();
      final sizeSpec = catalog
          .toolById('warp')!
          .options
          .firstWhere((option) => option.id == 'size');
      final slider = find.descendant(
        of: find.byKey(const ValueKey('control-slider-tool:warp-size')),
        matching: find.byType(Slider),
      );
      expect(slider, findsOneWidget);
      tester.widget<Slider>(slider).onChanged!(222);
      await tester.pump();
      expect(session.numberValue('tool:warp', sizeSpec), closeTo(222, 1e-9));

      session.selectTool('repair');
      await tester.pumpAndSettle();
      final toggle = find.byKey(
        const ValueKey('control-toggle-tool:repair-sampleAll'),
      );
      await tester.ensureVisible(toggle);
      await tester.tap(toggle);
      await tester.pump();
      final sampleAll = catalog
          .toolById('repair')!
          .options
          .firstWhere((option) => option.id == 'sampleAll');
      expect(session.numberValue('tool:repair', sampleAll), 1);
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
      session.selectTool('clone');
      await tester.pumpAndSettle();
      final sizeSpec = catalog
          .toolById('clone')!
          .options
          .firstWhere((option) => option.id == 'size');
      final slider = find.descendant(
        of: find.byKey(const ValueKey('control-slider-tool:clone-size')),
        matching: find.byType(Slider),
      );
      expect(slider, findsOneWidget);
      tester.widget<Slider>(slider).onChanged!(120);
      await tester.pump();
      expect(session.numberValue('tool:clone', sizeSpec), closeTo(120, 1e-9));
    },
  );
}
