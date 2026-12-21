import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/pill_slider.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/tool_bottom_router.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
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

void main() {
  test('Saturer vit dans Dessin et Tampon utilise les pilules du bas', () {
    expect(usesBottomToolPill('lightBrush'), isFalse);
    expect(usesBottomToolPill('draw'), isTrue);
    expect(usesBottomToolPill('patch'), isTrue);
    expect(catalog.hiddenRailToolIds.contains('detailBrush'), isTrue);
  });

  testWidgets('Saturer est un mode de Dessin qui expose les réglages communs', (
    tester,
  ) async {
    final session = await _pumpTool(tester, 'draw');
    await tester.tap(find.byKey(const ValueKey('draw-mode-Saturer')));
    await tester.pumpAndSettle();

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
    'Tampon & réparation expose ses options dans deux pilules horizontales',
    (tester) async {
      final session = await _pumpTool(tester, 'patch');

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsNWidgets(2));
      final settings = find.byKey(const ValueKey('bottom-pill-patch'));
      final options = find.byKey(const ValueKey('bottom-pill-patch-options'));
      expect(settings, findsOneWidget);
      expect(options, findsOneWidget);
      expect(tester.getSize(settings).width, 46);
      expect(tester.getSize(options).width, 46);
      expect(tester.getSize(settings).height, 6 * 40 + 6);
      expect(tester.getSize(options).height, 2 * 40 + 6);
      expect(
        tester.getRect(settings).top,
        lessThan(tester.getRect(options).top),
      );
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Text),
        ),
        findsNothing,
      );

      final tool = catalog.toolById('patch')!;
      final controls = {
        for (final control in tool.options) control.id: control,
      };
      const standardSize = Size(40, 40);

      final modeOptions = const [
        'Clonage',
        'Objet',
        'Réparation',
        'Correcteur',
      ];
      for (final option in modeOptions) {
        final button = find.byKey(
          ValueKey('control-option-tool:patch-mode-$option'),
        );
        expect(button, findsOneWidget, reason: option);
        expect(tester.getSize(button), standardSize, reason: option);
        expect(find.byTooltip(option), findsOneWidget);
      }
      final modeTops = [
        for (final option in modeOptions)
          tester
              .getTopLeft(
                find.byKey(ValueKey('control-option-tool:patch-mode-$option')),
              )
              .dy,
      ];
      for (var i = 1; i < modeTops.length; i++) {
        expect(modeTops[i - 1], lessThan(modeTops[i]));
      }

      for (final id in const ['size', 'hardness']) {
        final trigger = find.byKey(ValueKey('control-slider-tool:patch-$id'));
        expect(trigger, findsOneWidget, reason: id);
        expect(tester.getSize(trigger), standardSize, reason: id);
        expect(find.byTooltip(controls[id]!.label), findsOneWidget);
      }
      for (final id in const ['aligned', 'sampleAll']) {
        final toggle = find.byKey(ValueKey('control-toggle-tool:patch-$id'));
        expect(toggle, findsOneWidget, reason: id);
        expect(tester.getSize(toggle), standardSize, reason: id);
        expect(find.byTooltip(controls[id]!.label), findsOneWidget);
      }
      expect(
        tester
            .getCenter(
              find.byKey(const ValueKey('control-toggle-tool:patch-aligned')),
            )
            .dy,
        lessThan(
          tester
              .getCenter(
                find.byKey(
                  const ValueKey('control-toggle-tool:patch-sampleAll'),
                ),
              )
              .dy,
        ),
      );
      expect(find.byType(PillSlider), findsNothing);

      await tester.tap(
        find.byKey(const ValueKey('control-option-tool:patch-mode-Clonage')),
      );
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:patch', controls['mode']!), 'Clonage');

      // Dureté : pilule de curseur à droite du bouton.
      final hardnessTrigger = find.byKey(
        const ValueKey('control-slider-tool:patch-hardness'),
      );
      await tester.tap(hardnessTrigger);
      await tester.pumpAndSettle();
      final sliderPill = find.byKey(const ValueKey('patch-value-slider-pill'));
      expect(sliderPill, findsOneWidget);
      expect(
        find.byKey(const ValueKey('patch-value-slider-hardness')),
        findsOneWidget,
      );
      final sliderRect = tester.getRect(sliderPill);
      expect(sliderRect.left, greaterThanOrEqualTo(0));
      expect(sliderRect.right, lessThanOrEqualTo(1200));
      tester
          .widget<Slider>(
            find.descendant(of: sliderPill, matching: find.byType(Slider)),
          )
          .onChanged!(0.25);
      await tester.pumpAndSettle();
      expect(
        session.numberValue('tool:patch', controls['hardness']!),
        closeTo(0.25, 1e-9),
      );
      await tester.tap(hardnessTrigger);
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);

      // Alignement et échantillonnage de tous les calques.
      final aligned = find.byKey(
        const ValueKey('control-toggle-tool:patch-aligned'),
      );
      final sampleAll = find.byKey(
        const ValueKey('control-toggle-tool:patch-sampleAll'),
      );
      expect(session.numberValue('tool:patch', controls['aligned']!), 1);
      expect(session.numberValue('tool:patch', controls['sampleAll']!), 0);
      await tester.tap(aligned);
      await tester.tap(sampleAll);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:patch', controls['aligned']!), 0);
      expect(session.numberValue('tool:patch', controls['sampleAll']!), 1);
    },
  );
}
