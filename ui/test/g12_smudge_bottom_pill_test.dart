import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/pill_slider.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets(
    'l\'Estompe expose ses options dans une pilule du bas sans panneau latéral',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('smudge');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.ensureVisible(
        find.byKey(const ValueKey('rail-tool-smudge')),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-smudge')));
      await tester.pumpAndSettle();

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsOneWidget);
      expect(find.byKey(const ValueKey('bottom-pill-smudge')), findsOneWidget);

      final tool = catalog.toolById('smudge')!;
      final sizeSpec = tool.options.firstWhere((o) => o.id == 'size');
      final strengthSpec = tool.options.firstWhere((o) => o.id == 'strength');
      final fingerSpec = tool.options.firstWhere((o) => o.id == 'finger');

      for (final key in const [
        'control-slider-tool:smudge-size',
        'control-slider-tool:smudge-strength',
        'control-toggle-tool:smudge-finger',
      ]) {
        final finder = find.byKey(ValueKey(key));
        expect(finder, findsOneWidget, reason: key);
        expect(tester.getSize(finder), const Size(40, 40), reason: key);
      }
      expect(find.byType(PillSlider), findsNothing);

      // Curseur de taille au-dessus du bouton.
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:smudge-size')),
      );
      await tester.pumpAndSettle();
      final sizePill = find.byKey(
        const ValueKey('smudge-value-slider-size'),
      );
      expect(sizePill, findsOneWidget);
      expect(find.byType(PillSlider), findsOneWidget);
      final sizeSlider = find.descendant(
        of: sizePill,
        matching: find.byType(Slider),
      );
      tester.widget<Slider>(sizeSlider).onChanged!(120);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:smudge', sizeSpec), 120);
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:smudge-size')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);

      // Curseur de force.
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:smudge-strength')),
      );
      await tester.pumpAndSettle();
      final strengthPill = find.byKey(
        const ValueKey('smudge-value-slider-strength'),
      );
      expect(strengthPill, findsOneWidget);
      tester
          .widget<Slider>(
            find.descendant(
              of: strengthPill,
              matching: find.byType(Slider),
            ),
          )
          .onChanged!(0.8);
      await tester.pumpAndSettle();
      expect(
        session.numberValue('tool:smudge', strengthSpec),
        closeTo(0.8, 1e-9),
      );
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:smudge-strength')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);

      // Bascule « doigt ».
      final finger = find.byKey(
        const ValueKey('control-toggle-tool:smudge-finger'),
      );
      expect(session.numberValue('tool:smudge', fingerSpec), 1);
      await tester.tap(finger);
      await tester.pump();
      expect(session.numberValue('tool:smudge', fingerSpec), 0);
    },
  );
}
