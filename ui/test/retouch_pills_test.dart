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
  return session;
}

void main() {
  test('Éclaircir / Assombrir, Détails et Tampon utilisent les pilules du bas', () {
    expect(usesBottomToolPill('lightBrush'), isTrue);
    expect(usesBottomToolPill('detailBrush'), isTrue);
    expect(usesBottomToolPill('patch'), isTrue);
  });

  testWidgets(
    'Éclaircir / Assombrir expose ses options dans deux pilules horizontales',
    (tester) async {
      final session = await _pumpTool(tester, 'lightBrush');

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsNWidgets(2));
      final settings = find.byKey(
        const ValueKey('bottom-pill-lightBrush'),
      );
      final rangePill = find.byKey(
        const ValueKey('bottom-pill-lightBrush-range'),
      );
      expect(settings, findsOneWidget);
      expect(rangePill, findsOneWidget);
      expect(tester.getSize(settings).height, 46);
      expect(tester.getSize(rangePill).height, 46);
      expect(tester.getSize(settings).width, 4 * 40 + 6);
      expect(tester.getSize(rangePill).width, 3 * 40 + 6);
      expect(
        tester.getRect(settings).left,
        lessThan(tester.getRect(rangePill).left),
      );
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Text),
        ),
        findsNothing,
      );

      final tool = catalog.toolById('lightBrush')!;
      final controls = {
        for (final control in tool.options) control.id: control,
      };
      const standardSize = Size(40, 40);

      final mode = find.byKey(
        const ValueKey('control-choice-tool:lightBrush-mode'),
      );
      expect(mode, findsOneWidget);
      final modeOptions = const ['Éclaircir', 'Assombrir'];
      for (final option in modeOptions) {
        final button = find.byKey(
          ValueKey('control-option-tool:lightBrush-mode-$option'),
        );
        expect(button, findsOneWidget, reason: option);
        expect(tester.getSize(button), standardSize, reason: option);
        expect(find.byTooltip(option), findsOneWidget);
      }
      final modeLefts = [
        for (final option in modeOptions)
          tester
              .getTopLeft(
                find.byKey(
                  ValueKey('control-option-tool:lightBrush-mode-$option'),
                ),
              )
              .dx,
      ];
      expect(modeLefts[0], lessThan(modeLefts[1]));

      for (final id in const ['size', 'exposure']) {
        final trigger = find.byKey(
          ValueKey('control-slider-tool:lightBrush-$id'),
        );
        expect(trigger, findsOneWidget, reason: id);
        expect(tester.getSize(trigger), standardSize, reason: id);
        expect(find.byTooltip(controls[id]!.label), findsOneWidget);
      }

      final range = find.byKey(
        const ValueKey('control-choice-tool:lightBrush-range'),
      );
      expect(range, findsOneWidget);
      final rangeOptions = const [
        'Tons moyens',
        'Ombres',
        'Hautes lumières',
      ];
      for (final option in rangeOptions) {
        final button = find.byKey(
          ValueKey('control-option-tool:lightBrush-range-$option'),
        );
        expect(button, findsOneWidget, reason: option);
        expect(tester.getSize(button), standardSize, reason: option);
        expect(find.byTooltip(option), findsOneWidget);
      }
      final rangeLefts = [
        for (final option in rangeOptions)
          tester
              .getTopLeft(
                find.byKey(
                  ValueKey('control-option-tool:lightBrush-range-$option'),
                ),
              )
              .dx,
      ];
      expect(rangeLefts[0], lessThan(rangeLefts[1]));
      expect(rangeLefts[1], lessThan(rangeLefts[2]));
      expect(find.byType(PillSlider), findsNothing);

      await tester.tap(
        find.byKey(const ValueKey('control-option-tool:lightBrush-mode-Assombrir')),
      );
      await tester.pumpAndSettle();
      expect(
        session.choiceValue('tool:lightBrush', controls['mode']!),
        'Assombrir',
      );
      await tester.tap(
        find.byKey(const ValueKey('control-option-tool:lightBrush-range-Ombres')),
      );
      await tester.pumpAndSettle();
      expect(
        session.choiceValue('tool:lightBrush', controls['range']!),
        'Ombres',
      );

      // Exposition : pilule de curseur à droite du bouton.
      final exposureTrigger = find.byKey(
        const ValueKey('control-slider-tool:lightBrush-exposure'),
      );
      await tester.tap(exposureTrigger);
      await tester.pumpAndSettle();
      final sliderPill = find.byKey(
        const ValueKey('lightBrush-value-slider-pill'),
      );
      expect(sliderPill, findsOneWidget);
      expect(
        find.byKey(const ValueKey('lightBrush-value-slider-exposure')),
        findsOneWidget,
      );
      expect(
        tester.getRect(sliderPill).left,
        greaterThanOrEqualTo(tester.getRect(exposureTrigger).right + 4),
      );
      tester
          .widget<Slider>(
            find.descendant(
              of: sliderPill,
              matching: find.byType(Slider),
            ),
          )
          .onChanged!(0.75);
      await tester.pumpAndSettle();
      expect(
        session.numberValue('tool:lightBrush', controls['exposure']!),
        closeTo(0.75, 1e-9),
      );
      await tester.tap(exposureTrigger);
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);
    },
  );

  testWidgets('Détails expose ses options dans une pilule horizontale', (
    tester,
  ) async {
    final session = await _pumpTool(tester, 'detailBrush');

    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(BottomPill), findsOneWidget);
    final pill = find.byKey(const ValueKey('bottom-pill-detailBrush'));
    expect(pill, findsOneWidget);
    expect(tester.getSize(pill).height, 46);
    expect(tester.getSize(pill).width, 5 * 40 + 6);
    expect(
      find.descendant(
        of: find.byType(BottomToolPill),
        matching: find.byType(Text),
      ),
      findsNothing,
    );

    final tool = catalog.toolById('detailBrush')!;
    final controls = {
      for (final control in tool.options) control.id: control,
    };
    const standardSize = Size(40, 40);

    final modeOptions = const ['Netteté', 'Adoucir', 'Saturer'];
    for (final option in modeOptions) {
      final button = find.byKey(
        ValueKey('control-option-tool:detailBrush-mode-$option'),
      );
      expect(button, findsOneWidget, reason: option);
      expect(tester.getSize(button), standardSize, reason: option);
      expect(find.byTooltip(option), findsOneWidget);
    }
    final modeLefts = [
      for (final option in modeOptions)
        tester
            .getTopLeft(
              find.byKey(
                ValueKey('control-option-tool:detailBrush-mode-$option'),
              ),
            )
            .dx,
    ];
    expect(modeLefts[0], lessThan(modeLefts[1]));
    expect(modeLefts[1], lessThan(modeLefts[2]));

    for (final id in const ['size', 'strength']) {
      final trigger = find.byKey(
        ValueKey('control-slider-tool:detailBrush-$id'),
      );
      expect(trigger, findsOneWidget, reason: id);
      expect(tester.getSize(trigger), standardSize, reason: id);
      expect(find.byTooltip(controls[id]!.label), findsOneWidget);
    }
    expect(find.byType(PillSlider), findsNothing);

    await tester.tap(
      find.byKey(const ValueKey('control-option-tool:detailBrush-mode-Adoucir')),
    );
    await tester.pumpAndSettle();
    expect(
      session.choiceValue('tool:detailBrush', controls['mode']!),
      'Adoucir',
    );

    // Force : pilule de curseur à droite du bouton.
    final strengthTrigger = find.byKey(
      const ValueKey('control-slider-tool:detailBrush-strength'),
    );
    await tester.tap(strengthTrigger);
    await tester.pumpAndSettle();
    final sliderPill = find.byKey(
      const ValueKey('detailBrush-value-slider-pill'),
    );
    expect(sliderPill, findsOneWidget);
    expect(
      find.byKey(const ValueKey('detailBrush-value-slider-strength')),
      findsOneWidget,
    );
    expect(
      tester.getRect(sliderPill).left,
      greaterThanOrEqualTo(tester.getRect(strengthTrigger).right + 4),
    );
    tester
        .widget<Slider>(
          find.descendant(of: sliderPill, matching: find.byType(Slider)),
        )
        .onChanged!(0.8);
    await tester.pumpAndSettle();
    expect(
      session.numberValue('tool:detailBrush', controls['strength']!),
      closeTo(0.8, 1e-9),
    );
    await tester.tap(strengthTrigger);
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
      final options = find.byKey(
        const ValueKey('bottom-pill-patch-options'),
      );
      expect(settings, findsOneWidget);
      expect(options, findsOneWidget);
      expect(tester.getSize(settings).height, 46);
      expect(tester.getSize(options).height, 46);
      expect(tester.getSize(settings).width, 6 * 40 + 6);
      expect(tester.getSize(options).width, 2 * 40 + 6);
      expect(
        tester.getRect(settings).left,
        lessThan(tester.getRect(options).left),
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
      final modeLefts = [
        for (final option in modeOptions)
          tester
              .getTopLeft(
                find.byKey(
                  ValueKey('control-option-tool:patch-mode-$option'),
                ),
              )
              .dx,
      ];
      for (var i = 1; i < modeLefts.length; i++) {
        expect(modeLefts[i - 1], lessThan(modeLefts[i]));
      }

      for (final id in const ['size', 'hardness']) {
        final trigger = find.byKey(
          ValueKey('control-slider-tool:patch-$id'),
        );
        expect(trigger, findsOneWidget, reason: id);
        expect(tester.getSize(trigger), standardSize, reason: id);
        expect(find.byTooltip(controls[id]!.label), findsOneWidget);
      }
      for (final id in const ['aligned', 'sampleAll']) {
        final toggle = find.byKey(
          ValueKey('control-toggle-tool:patch-$id'),
        );
        expect(toggle, findsOneWidget, reason: id);
        expect(tester.getSize(toggle), standardSize, reason: id);
        expect(find.byTooltip(controls[id]!.label), findsOneWidget);
      }
      expect(
        tester.getCenter(
          find.byKey(const ValueKey('control-toggle-tool:patch-aligned')),
        ).dx,
        lessThan(
          tester
              .getCenter(
                find.byKey(
                  const ValueKey('control-toggle-tool:patch-sampleAll'),
                ),
              )
              .dx,
        ),
      );
      expect(find.byType(PillSlider), findsNothing);

      await tester.tap(
        find.byKey(const ValueKey('control-option-tool:patch-mode-Clonage')),
      );
      await tester.pumpAndSettle();
      expect(
        session.choiceValue('tool:patch', controls['mode']!),
        'Clonage',
      );

      // Dureté : pilule de curseur à droite du bouton.
      final hardnessTrigger = find.byKey(
        const ValueKey('control-slider-tool:patch-hardness'),
      );
      await tester.tap(hardnessTrigger);
      await tester.pumpAndSettle();
      final sliderPill = find.byKey(
        const ValueKey('patch-value-slider-pill'),
      );
      expect(sliderPill, findsOneWidget);
      expect(
        find.byKey(const ValueKey('patch-value-slider-hardness')),
        findsOneWidget,
      );
      expect(
        tester.getRect(sliderPill).left,
        greaterThanOrEqualTo(tester.getRect(hardnessTrigger).right + 4),
      );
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
