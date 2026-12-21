import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/tool_bottom_router.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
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
    'les outils déplacés dans Dessin disparaissent du rail et Déformation reste sans options',
    (tester) async {
      final session = await _pumpEditor(tester);
      final scrollable = find.descendant(
        of: find.byKey(const ValueKey('editor-rail')),
        matching: find.byType(Scrollable),
      );
      expect(scrollable, findsOneWidget);

      for (final hidden in const ['detailBrush', 'patch', 'fill', 'warp']) {
        expect(
          find.byKey(ValueKey('rail-tool-$hidden')),
          findsNothing,
          reason: hidden,
        );
      }

      // La Déformation n'est plus un outil racine : elle est portée par le
      // mode Déformation de Disposition, sans options hors canevas.
      final arrangeButton = find.byKey(const ValueKey('rail-tool-arrange'));
      await tester.ensureVisible(arrangeButton);
      await tester.pumpAndSettle();
      await tester.tap(arrangeButton);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('arrange-mode-Déformation')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'arrange');
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsOneWidget);
      expect(find.byKey(const ValueKey('bottom-pill-warp')), findsNothing);
      expect(
        find.byKey(const ValueKey('bottom-pill-warp-actions')),
        findsNothing,
      );
      for (final key in const [
        'control-choice-tool:arrange-warpMode',
        'control-slider-tool:arrange-size',
        'control-slider-tool:arrange-strength',
      ]) {
        expect(find.byKey(ValueKey(key)), findsNothing, reason: key);
      }
      expect(find.byKey(const ValueKey('canvas-overlay')), findsOneWidget);

      // Clonage et Réparation sont des modes de Dessin, sans pastille Tampon.
      session.selectTool('draw');
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('draw-mode-Clonage')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('bottom-pill-patch')), findsNothing);
      expect(
        find.byKey(const ValueKey('bottom-pill-patch-options')),
        findsNothing,
      );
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
