import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void _useSurface(WidgetTester tester, [Size size = const Size(1200, 900)]) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

Future<MockSession> _pumpSelect(WidgetTester tester) async {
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
  await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
  await tester.pumpAndSettle();
  return session;
}

void main() {
  test(
    'la Sélection intégrée remplace l’ancien outil de sélection par couleur',
    () {
      expect(catalog.primarySelectionToolIds, ['select']);
      expect(catalog.hiddenRailToolIds.contains('wand'), isTrue);
      final select = catalog.toolById('select')!;
      final shape = select.options.firstWhere((option) => option.id == 'shape');
      expect(shape.options, ['Rectangle', 'Couleur']);
      expect(shape.defaultChoice, 'Rectangle');
      final mode = select.options.firstWhere((option) => option.id == 'mode');
      expect(mode.options, ['Nouveau', 'Ajouter', 'Soustraire']);
    },
  );

  testWidgets(
    'la Sélection expose la pilule switch de forme en haut et les options de Sélection',
    (tester) async {
      final session = await _pumpSelect(tester);

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsNWidgets(4));
      final clearPill = find.byKey(const ValueKey('bottom-pill-select-clear'));
      final shapePill = find.byKey(const ValueKey('bottom-pill-select-shape'));
      final optionsPill = find.byKey(const ValueKey('bottom-pill-select'));
      final invertPill = find.byKey(
        const ValueKey('bottom-pill-select-invert'),
      );
      expect(clearPill, findsOneWidget);
      expect(shapePill, findsOneWidget);
      expect(optionsPill, findsOneWidget);
      expect(invertPill, findsOneWidget);
      expect(tester.getSize(clearPill).width, 46);
      expect(tester.getSize(clearPill).height, 40 + 6);
      expect(tester.getSize(shapePill).width, 46);
      expect(tester.getSize(shapePill).height, 2 * 40 + 6);
      expect(
        tester.getTopLeft(clearPill).dy,
        greaterThan(
          tester
              .getTopLeft(find.byKey(const ValueKey('bottom-options-close')))
              .dy,
        ),
      );
      expect(
        tester.getTopLeft(shapePill).dy,
        greaterThan(tester.getTopLeft(clearPill).dy),
      );
      expect(
        tester.getTopLeft(shapePill).dy,
        lessThan(tester.getTopLeft(optionsPill).dy),
      );
      expect(
        tester.getTopLeft(optionsPill).dy,
        lessThan(tester.getTopLeft(invertPill).dy),
      );
      expect(tester.widget<BottomPill>(clearPill), isA<BottomPill>());
      expect(
        find.descendant(
          of: clearPill,
          matching: find.byKey(
            const ValueKey('control-action-tool:select-clearSelection'),
          ),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-pill-select')),
          matching: find.byKey(
            const ValueKey('control-action-tool:select-clearSelection'),
          ),
        ),
        findsNothing,
      );
      expect(
        find.descendant(
          of: invertPill,
          matching: find.byKey(
            const ValueKey('control-action-tool:select-invert'),
          ),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: shapePill,
          matching: find.byKey(const ValueKey('select-shape-switch')),
        ),
        findsOneWidget,
      );
      for (final (shape, icon) in const [
        ('Rectangle', Icons.crop_square),
        ('Couleur', Icons.invert_colors),
      ]) {
        final option = find.byKey(ValueKey('select-shape-$shape'));
        expect(option, findsOneWidget, reason: shape);
        expect(tester.getSize(option), const Size(40, 40), reason: shape);
        expect(
          find.descendant(of: option, matching: find.byIcon(icon)),
          findsOneWidget,
          reason: shape,
        );
      }
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Text),
        ),
        findsNothing,
      );

      final select = catalog.toolById('select')!;
      final shapeSpec = select.options.firstWhere((o) => o.id == 'shape');
      final modeSpec = select.options.firstWhere((o) => o.id == 'mode');
      expect(session.choiceValue('tool:select', shapeSpec), 'Rectangle');
      expect(session.choiceValue('tool:select', modeSpec), 'Nouveau');

      // Le switch de forme reste en haut et pilote la session.
      await tester.tap(find.byKey(const ValueKey('select-shape-Couleur')));
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:select', shapeSpec), 'Couleur');
      expect(find.byType(BottomPill), findsNWidgets(4));

      // La forme Couleur ne garde que les options déjà présentes pour
      // Sélection : modes (=, +, -) et actions Inverser / Effacer.
      final modeChoice = find.byKey(
        const ValueKey('control-choice-tool:select-mode'),
      );
      expect(modeChoice, findsOneWidget);
      for (final option in const ['Nouveau', 'Ajouter', 'Soustraire']) {
        expect(
          find.byKey(ValueKey('control-option-tool:select-mode-$option')),
          findsOneWidget,
          reason: option,
        );
      }
      for (final action in const ['invert', 'clearSelection']) {
        expect(
          find.byKey(ValueKey('control-action-tool:select-$action')),
          findsOneWidget,
          reason: action,
        );
      }
      for (final legacy in const [
        'bottom-pill-wand',
        'bottom-pill-wand-mode',
        'bottom-pill-wand-actions',
        'control-slider-tool:wand-tolerance',
        'control-slider-tool:wand-smoothness',
        'control-slider-tool:wand-feather',
        'control-slider-tool:wand-growRadius',
        'control-toggle-tool:wand-contiguous',
        'control-toggle-tool:wand-sampleAll',
        'control-choice-tool:wand-mode',
        'control-action-tool:wand-invert',
        'control-action-tool:wand-grow',
        'control-action-tool:wand-shrink',
        'control-action-tool:wand-featherSelection',
        'control-action-tool:wand-mask',
        'control-slider-tool:select-feather',
        'control-toggle-tool:select-contiguous',
        'control-slider-tool:select-smoothness',
        'control-toggle-tool:select-sampleAll',
      ]) {
        expect(find.byKey(ValueKey(legacy)), findsNothing, reason: legacy);
      }
      expect(find.byKey(const ValueKey('rail-tool-wand')), findsNothing);

      // Les modes de Sélection restent partagés entre Rectangle et Couleur.
      await tester.tap(
        find.byKey(const ValueKey('control-option-tool:select-mode-Ajouter')),
      );
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:select', modeSpec), 'Ajouter');
      await tester.tap(find.byKey(const ValueKey('select-shape-Rectangle')));
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:select', shapeSpec), 'Rectangle');
      expect(session.choiceValue('tool:select', modeSpec), 'Ajouter');
    },
  );
}
