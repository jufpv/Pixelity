import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void _useSurface(WidgetTester tester, [Size size = const Size(1200, 900)]) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

Future<MockSession> _pumpWand(WidgetTester tester) async {
  _useSurface(tester);
  final session = MockSession();
  addTearDown(session.dispose);
  session.selectLayer('l-bg');
  session.selectTool('wand');
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await tester.pumpAndSettle();
  await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-wand')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('rail-tool-wand')));
  await tester.pumpAndSettle();
  return session;
}

void main() {
  testWidgets(
    'Sélection par couleur expose ses options dans des pilules horizontales',
    (tester) async {
      final session = await _pumpWand(tester);

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsNWidgets(3));
      for (final key in const [
        'bottom-pill-wand',
        'bottom-pill-wand-mode',
        'bottom-pill-wand-actions',
      ]) {
        expect(find.byKey(ValueKey(key)), findsOneWidget, reason: key);
      }
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Text),
        ),
        findsNothing,
      );

      final settings = find.byKey(const ValueKey('bottom-pill-wand'));
      final modePill = find.byKey(const ValueKey('bottom-pill-wand-mode'));
      final actions = find.byKey(const ValueKey('bottom-pill-wand-actions'));
      expect(tester.getSize(settings).width, 46);
      expect(tester.getSize(modePill).width, 46);
      expect(tester.getSize(actions).width, 46);
      expect(tester.getSize(settings).height, 4 * 40 + 6);
      expect(tester.getSize(modePill).height, 6 * 40 + 6);
      expect(tester.getSize(actions).height, 6 * 40 + 6);
      expect(
        tester.getRect(settings).top,
        lessThan(tester.getRect(modePill).top),
      );
      expect(
        tester.getRect(modePill).top,
        lessThan(tester.getRect(actions).top),
      );

      final tool = catalog.toolById('wand')!;
      final controls = {
        for (final control in tool.options) control.id: control,
      };
      const standardSize = Size(40, 40);
      for (final id in const [
        'tolerance',
        'smoothness',
        'feather',
        'growRadius',
      ]) {
        final trigger = find.byKey(ValueKey('control-slider-tool:wand-$id'));
        expect(trigger, findsOneWidget, reason: id);
        expect(tester.getSize(trigger), standardSize, reason: id);
        expect(find.byTooltip(controls[id]!.label), findsOneWidget);
      }
      for (final id in const ['contiguous', 'sampleAll']) {
        final toggle = find.byKey(ValueKey('control-toggle-tool:wand-$id'));
        expect(toggle, findsOneWidget, reason: id);
        expect(tester.getSize(toggle), standardSize, reason: id);
        expect(find.byTooltip(controls[id]!.label), findsOneWidget);
      }
      final mode = find.byKey(const ValueKey('control-choice-tool:wand-mode'));
      expect(mode, findsOneWidget);
      for (final option in const [
        'Nouveau',
        'Ajouter',
        'Soustraire',
        'Intersection',
      ]) {
        final button = find.byKey(
          ValueKey('control-option-tool:wand-mode-$option'),
        );
        expect(button, findsOneWidget, reason: option);
        expect(tester.getSize(button), standardSize, reason: option);
        expect(find.byTooltip(option), findsOneWidget);
      }
      final modeTops = [
        for (final option in const [
          'Nouveau',
          'Ajouter',
          'Soustraire',
          'Intersection',
        ])
          tester
              .getTopLeft(
                find.byKey(ValueKey('control-option-tool:wand-mode-$option')),
              )
              .dy,
      ];
      for (var i = 1; i < modeTops.length; i++) {
        expect(modeTops[i - 1], lessThan(modeTops[i]));
      }
      for (final id in const [
        'invert',
        'grow',
        'shrink',
        'featherSelection',
        'mask',
        'clearSelection',
      ]) {
        final action = find.byKey(ValueKey('control-action-tool:wand-$id'));
        expect(action, findsOneWidget, reason: id);
        expect(tester.getSize(action), standardSize, reason: id);
        expect(find.byTooltip(controls[id]!.label), findsOneWidget);
      }

      // Tolérance : pilule de curseur à droite du bouton.
      final toleranceTrigger = find.byKey(
        const ValueKey('control-slider-tool:wand-tolerance'),
      );
      await tester.tap(toleranceTrigger);
      await tester.pumpAndSettle();
      final sliderPill = find.byKey(const ValueKey('wand-value-slider-pill'));
      expect(sliderPill, findsOneWidget);
      expect(
        find.byKey(const ValueKey('wand-value-slider-tolerance')),
        findsOneWidget,
      );
      final sliderRect = tester.getRect(sliderPill);
      expect(sliderRect.left, greaterThanOrEqualTo(0));
      expect(sliderRect.right, lessThanOrEqualTo(1200));
      tester
          .widget<Slider>(
            find.descendant(of: sliderPill, matching: find.byType(Slider)),
          )
          .onChanged!(42);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:wand', controls['tolerance']!), 42);
      await tester.tap(toleranceTrigger);
      await tester.pumpAndSettle();
      expect(find.byType(Slider), findsNothing);

      // Mode et bascules mettent à jour la session.
      await tester.tap(
        find.byKey(const ValueKey('control-option-tool:wand-mode-Ajouter')),
      );
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:wand', controls['mode']!), 'Ajouter');

      final contiguous = find.byKey(
        const ValueKey('control-toggle-tool:wand-contiguous'),
      );
      final sampleAll = find.byKey(
        const ValueKey('control-toggle-tool:wand-sampleAll'),
      );
      expect(session.numberValue('tool:wand', controls['contiguous']!), 1);
      expect(session.numberValue('tool:wand', controls['sampleAll']!), 0);
      await tester.tap(contiguous);
      await tester.tap(sampleAll);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:wand', controls['contiguous']!), 0);
      expect(session.numberValue('tool:wand', controls['sampleAll']!), 1);
    },
  );

  testWidgets(
    'Sélection par couleur suit Sélection dans la seconde pilule principale',
    (tester) async {
      _useSurface(tester);
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final primary = find.byKey(const ValueKey('rail-pill-primary-tools'));
      final selection = find.byKey(const ValueKey('rail-pill-selection-tools'));
      final hand = find.byKey(const ValueKey('rail-tool-hand'));
      final layerSelect = find.byKey(const ValueKey('rail-tool-layerSelect'));
      final select = find.byKey(const ValueKey('rail-tool-select'));
      final wand = find.byKey(const ValueKey('rail-tool-wand'));
      for (final button in [hand, layerSelect]) {
        expect(find.descendant(of: primary, matching: button), findsOneWidget);
        expect(find.descendant(of: selection, matching: button), findsNothing);
      }
      for (final button in [select, wand]) {
        expect(
          find.descendant(of: selection, matching: button),
          findsOneWidget,
        );
        expect(find.descendant(of: primary, matching: button), findsNothing);
      }
      expect(
        tester.getCenter(hand).dy,
        lessThan(tester.getCenter(layerSelect).dy),
      );
      expect(tester.getCenter(select).dy, lessThan(tester.getCenter(wand).dy));
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('rail-pill-photo-tools')),
          matching: wand,
        ),
        findsNothing,
      );
    },
  );
}
