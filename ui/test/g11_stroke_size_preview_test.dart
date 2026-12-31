import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

Future<MockSession> _pumpDraw(
  WidgetTester tester, {
  String mode = 'Peinture',
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
  addTearDown(tester.view.reset);
  final session = MockSession();
  addTearDown(session.dispose);
  session.selectLayer('l-bg');
  session.selectTool('draw');
  session.setChoice('tool:draw', 'mode', mode);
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
  await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-properties')));
  await tester.pumpAndSettle();
  return session;
}

void main() {
  testWidgets(
    'le mode Peinture expose un curseur de taille en ligne dans Propriétés',
    (tester) async {
      final session = await _pumpDraw(tester);
      final sizeSpec = catalog
          .toolById('draw')!
          .options
          .firstWhere((option) => option.id == 'size');

      final row = find.byKey(const ValueKey('control-slider-tool:draw-size'));
      expect(row, findsOneWidget);
      final slider = find.descendant(of: row, matching: find.byType(Slider));
      expect(slider, findsOneWidget);
      expect(
        find.byKey(const ValueKey('draw-value-slider-pill')),
        findsNothing,
      );
      expect(
        find.descendant(of: row, matching: find.text('40 px')),
        findsOneWidget,
      );

      // La valeur se met à jour en ligne et reste synchronisée avec la session.
      final sliderWidth = tester.getSize(slider).width;
      await tester.drag(slider, Offset(sliderWidth * 0.25, 0));
      await tester.pumpAndSettle();
      final updated = session.numberValue('tool:draw', sizeSpec);
      expect(updated, greaterThan(40));
      expect(
        find.descendant(of: row, matching: find.text('${updated.round()} px')),
        findsOneWidget,
      );
      expect(tester.widget<Slider>(slider).value, closeTo(updated, 1e-9));
    },
  );

  testWidgets(
    'le mode Gomme partage le même curseur de taille en ligne dans Propriétés',
    (tester) async {
      final session = await _pumpDraw(tester, mode: 'Gomme');
      final sizeSpec = catalog
          .toolById('draw')!
          .options
          .firstWhere((option) => option.id == 'size');

      final row = find.byKey(const ValueKey('control-slider-tool:draw-size'));
      expect(row, findsOneWidget);
      final slider = find.descendant(of: row, matching: find.byType(Slider));
      expect(slider, findsOneWidget);
      expect(
        find.descendant(of: row, matching: find.text('40 px')),
        findsOneWidget,
      );

      tester.widget<Slider>(slider).onChanged!(120);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', sizeSpec), closeTo(120, 1e-9));
      expect(
        find.descendant(of: row, matching: find.text('120 px')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('draw-value-slider-pill')),
        findsNothing,
      );
    },
  );

  testWidgets(
    'le curseur de taille reste en ligne et modifiable sans fenêtre flottante',
    (tester) async {
      await _pumpDraw(tester);
      final slider = find.descendant(
        of: find.byKey(const ValueKey('control-slider-tool:draw-size')),
        matching: find.byType(Slider),
      );
      expect(slider, findsOneWidget);
      await tester.tap(slider);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('draw-value-slider-pill')),
        findsNothing,
      );
      expect(slider, findsOneWidget);
    },
  );
}
