import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/tool_bottom_router.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void _useSurface(WidgetTester tester) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
  addTearDown(tester.view.reset);
}

Future<MockSession> _pumpTool(WidgetTester tester, String toolId) async {
  _useSurface(tester);
  final session = MockSession();
  addTearDown(session.dispose);
  session.selectLayer('l-bg');
  session.selectTool(toolId);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await tester.pumpAndSettle();
  await tester.ensureVisible(find.byKey(ValueKey('rail-tool-$toolId')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(ValueKey('rail-tool-$toolId')));
  await tester.pumpAndSettle();
  return session;
}

Future<void> _selectDrawMode(WidgetTester tester, String mode) async {
  if (const {'Peinture', 'Estompe', 'Remplissage', 'Gomme'}.contains(mode) ==
      false) {
    await tester.tap(find.byKey(const ValueKey('draw-more-button')));
    await tester.pumpAndSettle();
  }
  final option = find.byKey(ValueKey('draw-mode-$mode'));
  expect(option, findsOneWidget, reason: mode);
  await tester.tap(option);
  await tester.pumpAndSettle();
}

void main() {
  test('Saturer, Clonage et Réparation vivent dans Dessin', () {
    expect(usesBottomToolPill('lightBrush'), isFalse);
    expect(usesBottomToolPill('draw'), isTrue);
    expect(catalog.hiddenRailToolIds.contains('detailBrush'), isTrue);
    expect(catalog.hiddenRailToolIds.contains('patch'), isTrue);
  });

  testWidgets('Saturer est un mode de Dessin qui expose les réglages communs', (
    tester,
  ) async {
    final session = await _pumpTool(tester, 'draw');
    await _selectDrawMode(tester, 'Saturer');

    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(BottomPill), findsNWidgets(2));
    expect(find.byKey(const ValueKey('bottom-pill-detailBrush')), findsNothing);
    expect(find.byKey(const ValueKey('bottom-pill-draw-mode')), findsOneWidget);
    final mainPill = find.byKey(const ValueKey('bottom-pill-draw'));
    expect(mainPill, findsOneWidget);
    expect(
      find.descendant(
        of: find.byType(BottomToolPill),
        matching: find.byType(Text),
      ),
      findsNothing,
    );

    final tool = catalog.toolById('draw')!;
    final modeSpec = tool.options.firstWhere((option) => option.id == 'mode');
    expect(session.choiceValue('tool:draw', modeSpec), 'Saturer');
    final controls = {for (final control in tool.options) control.id: control};
    const standardSize = Size(40, 40);

    for (final key in const [
      'brush-type-selector',
      'control-slider-tool:draw-size',
      'control-slider-tool:draw-opacity',
      'control-slider-tool:draw-hardness',
      'control-color-tool:draw-color',
    ]) {
      final finder = find.descendant(
        of: mainPill,
        matching: find.byKey(ValueKey(key)),
      );
      expect(finder, findsOneWidget, reason: key);
      expect(tester.getSize(finder), standardSize, reason: key);
    }
    for (final absent in const [
      'control-slider-tool:detailBrush-size',
      'control-slider-tool:detailBrush-strength',
      'control-slider-tool:draw-strength',
    ]) {
      expect(find.byKey(ValueKey(absent)), findsNothing, reason: absent);
    }
    expect(find.byType(PillSlider), findsNothing);

    // Opacité : variable commune partagée avec les autres modes de Dessin.
    final opacityTrigger = find.byKey(
      const ValueKey('control-slider-tool:draw-opacity'),
    );
    await tester.tap(opacityTrigger);
    await tester.pumpAndSettle();
    final sliderPill = find.byKey(const ValueKey('draw-value-slider-pill'));
    expect(sliderPill, findsOneWidget);
    expect(
      find.byKey(const ValueKey('draw-value-slider-opacity')),
      findsOneWidget,
    );
    tester
        .widget<Slider>(
          find.descendant(of: sliderPill, matching: find.byType(Slider)),
        )
        .onChanged!(0.8);
    await tester.pumpAndSettle();
    expect(
      session.numberValue('tool:draw', controls['opacity']!),
      closeTo(0.8, 1e-9),
    );
    await tester.tap(opacityTrigger);
    await tester.pumpAndSettle();
    expect(find.byType(PillSlider), findsNothing);
  });

  testWidgets(
    'Clonage et Réparation sont des modes de Dessin sans options Tampon héritées',
    (tester) async {
      final session = await _pumpTool(tester, 'draw');
      final tool = catalog.toolById('draw')!;
      final modeSpec = tool.options.firstWhere((option) => option.id == 'mode');
      final opacitySpec = tool.options.firstWhere(
        (option) => option.id == 'opacity',
      );
      final mainPill = find.byKey(const ValueKey('bottom-pill-draw'));
      const commonKeys = [
        'brush-type-selector',
        'control-slider-tool:draw-size',
        'control-slider-tool:draw-opacity',
        'control-slider-tool:draw-hardness',
        'control-color-tool:draw-color',
      ];

      for (final mode in const ['Clonage', 'Réparation']) {
        await _selectDrawMode(tester, mode);

        expect(session.choiceValue('tool:draw', modeSpec), mode);
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(find.byType(BottomToolPill), findsOneWidget);
        expect(find.byType(BottomPill), findsNWidgets(2));
        expect(find.byKey(const ValueKey('bottom-pill-patch')), findsNothing);
        expect(
          find.byKey(const ValueKey('bottom-pill-patch-options')),
          findsNothing,
        );
        for (final key in commonKeys) {
          expect(
            find.descendant(of: mainPill, matching: find.byKey(ValueKey(key))),
            findsOneWidget,
            reason: '$mode / $key',
          );
        }
        for (final absent in const [
          'control-choice-tool:patch-mode',
          'control-option-tool:patch-mode-Clonage',
          'control-option-tool:patch-mode-Réparation',
          'control-slider-tool:patch-size',
          'control-slider-tool:patch-hardness',
          'control-toggle-tool:patch-aligned',
          'control-toggle-tool:patch-sampleAll',
          'control-slider-tool:draw-strength',
          'control-toggle-tool:draw-aligned',
          'control-toggle-tool:draw-sampleAll',
        ]) {
          expect(find.byKey(ValueKey(absent)), findsNothing, reason: absent);
        }
      }

      // Les contrôles partagés pilotent toujours la session de Dessin.
      final opacityTrigger = find.byKey(
        const ValueKey('control-slider-tool:draw-opacity'),
      );
      await tester.tap(opacityTrigger);
      await tester.pumpAndSettle();
      final sliderPill = find.byKey(const ValueKey('draw-value-slider-pill'));
      tester
          .widget<Slider>(
            find.descendant(of: sliderPill, matching: find.byType(Slider)),
          )
          .onChanged!(0.6);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', opacitySpec), closeTo(0.6, 1e-9));
    },
  );
}
