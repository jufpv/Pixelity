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
    'le mode Estompe du Dessin expose ses options dans les pilules du bas',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('draw');
      session.setChoice('tool:draw', 'mode', 'Estompe');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsNWidgets(3));
      expect(
        find.byKey(const ValueKey('bottom-pill-draw-mode')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('bottom-pill-draw')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('bottom-pill-draw-options')),
        findsOneWidget,
      );

      final tool = catalog.toolById('draw')!;
      final sizeSpec = tool.options.firstWhere((o) => o.id == 'size');
      final strengthSpec = tool.options.firstWhere((o) => o.id == 'strength');
      expect(tool.options.any((o) => o.id == 'finger'), isFalse);

      for (final key in const [
        'control-slider-tool:draw-size',
        'control-slider-tool:draw-strength',
      ]) {
        final finder = find.byKey(ValueKey(key));
        expect(finder, findsOneWidget, reason: key);
        expect(tester.getSize(finder), const Size(40, 40), reason: key);
      }
      expect(
        find.byKey(const ValueKey('control-slider-tool:draw-pressure')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-toggle-tool:draw-restore')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-choice-tool:draw-blend')),
        findsNothing,
      );
      for (final hidden in const [
        'control-slider-tool:draw-flow',
        'control-slider-tool:draw-smoothing',
        'control-slider-tool:draw-spacing',
      ]) {
        expect(find.byKey(ValueKey(hidden)), findsNothing, reason: hidden);
      }
      expect(find.byType(PillSlider), findsNothing);

      // Curseur de taille partagé.
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-size')),
      );
      await tester.pumpAndSettle();
      final sizePill = find.byKey(const ValueKey('draw-value-slider-size'));
      expect(sizePill, findsOneWidget);
      expect(find.byType(PillSlider), findsOneWidget);
      final sizeSlider = find.descendant(
        of: sizePill,
        matching: find.byType(Slider),
      );
      tester.widget<Slider>(sizeSlider).onChanged!(120);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', sizeSpec), 120);
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-size')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);

      // Curseur de force de l'Estompe.
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-strength')),
      );
      await tester.pumpAndSettle();
      final strengthPill = find.byKey(
        const ValueKey('draw-value-slider-strength'),
      );
      expect(strengthPill, findsOneWidget);
      tester
          .widget<Slider>(
            find.descendant(of: strengthPill, matching: find.byType(Slider)),
          )
          .onChanged!(0.8);
      await tester.pumpAndSettle();
      expect(
        session.numberValue('tool:draw', strengthSpec),
        closeTo(0.8, 1e-9),
      );
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-strength')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);
    },
  );
}
