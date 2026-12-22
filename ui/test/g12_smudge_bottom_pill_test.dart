import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets(
    'le mode Estompe du Dessin utilise les variables communes sans force dédiée',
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
      // Le switch est seul dans sa pilule ; l'Estompe n'a aucune option propre.
      expect(find.byType(BottomPill), findsNWidgets(2));
      expect(
        find.byKey(const ValueKey('bottom-pill-draw-mode')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('bottom-pill-draw')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('bottom-pill-draw-options')),
        findsNothing,
      );

      final tool = catalog.toolById('draw')!;
      final sizeSpec = tool.options.firstWhere((o) => o.id == 'size');
      final opacitySpec = tool.options.firstWhere((o) => o.id == 'opacity');
      expect(tool.options.any((o) => o.id == 'finger'), isFalse);
      expect(tool.options.any((o) => o.id == 'strength'), isFalse);

      // Variables communes uniquement : type, taille, opacité, dureté, couleur.
      for (final key in const [
        'brush-type-selector',
        'control-slider-tool:draw-size',
        'control-slider-tool:draw-opacity',
        'control-slider-tool:draw-hardness',
        'control-color-tool:draw-color',
      ]) {
        final finder = find.byKey(ValueKey(key));
        expect(finder, findsOneWidget, reason: key);
        expect(tester.getSize(finder), const Size(40, 40), reason: key);
      }
      for (final removed in const [
        'control-slider-tool:draw-strength',
        'control-slider-tool:draw-pressure',
        'control-toggle-tool:draw-restore',
        'control-choice-tool:draw-blend',
        'control-slider-tool:draw-flow',
        'control-slider-tool:draw-smoothing',
        'control-slider-tool:draw-spacing',
      ]) {
        expect(find.byKey(ValueKey(removed)), findsNothing, reason: removed);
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
        matching: find.byType(CenterReturnSlider),
      );
      final trackWidth = tester.getSize(sizeSlider).width;
      await tester.drag(sizeSlider, Offset((trackWidth - 16) * (80 / 499), 0));
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', sizeSpec), 120);
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-size')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);

      // Curseur d'opacité commun, utilisé par l'Estompe.
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-opacity')),
      );
      await tester.pumpAndSettle();
      final opacityPill = find.byKey(
        const ValueKey('draw-value-slider-opacity'),
      );
      expect(opacityPill, findsOneWidget);
      tester
          .widget<Slider>(
            find.descendant(of: opacityPill, matching: find.byType(Slider)),
          )
          .onChanged!(0.75);
      await tester.pumpAndSettle();
      expect(
        session.numberValue('tool:draw', opacitySpec),
        closeTo(0.75, 1e-9),
      );
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-opacity')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);
    },
  );
}
