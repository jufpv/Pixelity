import 'package:flutter_test/flutter_test.dart';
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
      await tester.tap(find.byKey(const ValueKey('layers-bottom-header')));
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const ValueKey('layers-bottom-tab-properties')),
      );
      await tester.pumpAndSettle();

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      // Le switch est seul dans sa pilule ; l'Estompe n'a aucune option propre.
      expect(find.byType(BottomPill), findsOneWidget);
      expect(
        find.byKey(const ValueKey('bottom-pill-draw-mode')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('bottom-pill-draw')), findsNothing);
      expect(
        find.byKey(const ValueKey('bottom-pill-draw-options')),
        findsNothing,
      );

      final tool = catalog.toolById('draw')!;
      final sizeSpec = tool.options.firstWhere((o) => o.id == 'size');
      final opacitySpec = tool.options.firstWhere((o) => o.id == 'opacity');
      expect(tool.options.any((o) => o.id == 'finger'), isFalse);
      expect(tool.options.any((o) => o.id == 'strength'), isFalse);

      // Variables communes dans le panneau Propriétés : type, couleur, taille,
      // opacité, dureté.
      final properties = find.byKey(
        const ValueKey('draw-properties-panel'),
      );
      expect(properties, findsOneWidget);
      for (final key in const [
        'brush-type-selector',
        'control-slider-tool:draw-size',
        'control-slider-tool:draw-opacity',
        'control-slider-tool:draw-hardness',
        'control-color-tool:draw-color',
      ]) {
        expect(
          find.descendant(of: properties, matching: find.byKey(ValueKey(key))),
          findsOneWidget,
          reason: key,
        );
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

      // Curseur de taille partagé, en ligne dans Propriétés.
      final sizeSlider = find.descendant(
        of: find.byKey(const ValueKey('control-slider-tool:draw-size')),
        matching: find.byType(Slider),
      );
      expect(sizeSlider, findsOneWidget);
      tester.widget<Slider>(sizeSlider).onChanged!(120);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', sizeSpec), closeTo(120, 1e-9));

      // Curseur d'opacité commun, utilisé par l'Estompe.
      final opacitySlider = find.descendant(
        of: find.byKey(const ValueKey('control-slider-tool:draw-opacity')),
        matching: find.byType(Slider),
      );
      expect(opacitySlider, findsOneWidget);
      tester.widget<Slider>(opacitySlider).onChanged!(0.75);
      await tester.pumpAndSettle();
      expect(
        session.numberValue('tool:draw', opacitySpec),
        closeTo(0.75, 1e-9),
      );
    },
  );
}
