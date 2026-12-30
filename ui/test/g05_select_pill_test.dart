import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/blender_select_icons.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/editor/bottom_select_controls.dart';
import 'package:pixelity/features/editor/bottom_tool_controls.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

class _SelectingSession extends MockSession {
  final List<String> actions = <String>[];

  @override
  SelectionSummary? get selection => const SelectionSummary(
    x: 10,
    y: 20,
    width: 200,
    height: 150,
    coverage: 0.25,
  );

  @override
  bool get hasSelection => true;

  @override
  void runToolAction(String ownerId, String controlId) {
    actions.add('$ownerId/$controlId');
    super.runToolAction(ownerId, controlId);
  }
}

void _useSurface(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

Future<void> _pumpStandalone(
  WidgetTester tester,
  MockSession session, {
  Widget? child,
}) async {
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: Scaffold(
        body: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: child ?? BottomSelectControls(session: session),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
}

void main() {
  final select = catalog.toolById('select')!;
  ControlSpec spec(String id) => select.options.firstWhere((o) => o.id == id);

  group('BottomSelectControls', () {
    testWidgets('n\'affiche que le mode en icônes Blender', (tester) async {
      _useSurface(tester, const Size(2200, 1000));
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('select');

      await _pumpStandalone(tester, session);

      // Forme et libellés retirés.
      expect(
        find.byKey(const ValueKey('control-choice-tool:select-shape')),
        findsNothing,
      );
      expect(find.text('Forme'), findsNothing);
      expect(find.text('Mode'), findsNothing);
      expect(find.text('Modes'), findsNothing);

      // Mode : trois icônes seules, sans texte visible.
      final modeKey = const ValueKey('control-choice-tool:select-mode');
      expect(find.byKey(modeKey), findsOneWidget);
      final modeControl = find.byKey(modeKey);
      for (final hidden in const ['Nouveau', 'Ajouter', 'Soustraire']) {
        expect(
          find.descendant(of: modeControl, matching: find.text(hidden)),
          findsNothing,
        );
        expect(find.byTooltip(hidden), findsOneWidget);
      }
      final modeIcons = {
        'Nouveau': BlenderSelectIconKind.selectSet,
        'Ajouter': BlenderSelectIconKind.selectExtend,
        'Soustraire': BlenderSelectIconKind.selectSubtract,
      };
      for (final entry in modeIcons.entries) {
        final icon = tester.widget<BlenderSelectIcon>(
          find
              .descendant(
                of: modeControl,
                matching: find.byType(BlenderSelectIcon),
              )
              .at(modeIcons.keys.toList().indexOf(entry.key)),
        );
        expect(icon.kind, entry.value, reason: 'Icône du mode ${entry.key}');
      }
      final modeSpec = spec('mode');
      expect(modeSpec.options, ['Nouveau', 'Ajouter', 'Soustraire']);
      expect(session.choiceValue('tool:select', modeSpec), 'Nouveau');
      final addIcon = find
          .descendant(of: modeControl, matching: find.byType(BlenderSelectIcon))
          .at(1);
      await tester.ensureVisible(addIcon);
      await tester.pumpAndSettle();
      await tester.tap(addIcon);
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:select', modeSpec), 'Ajouter');
      final removeIcon = find
          .descendant(of: modeControl, matching: find.byType(BlenderSelectIcon))
          .at(2);
      await tester.tap(removeIcon);
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:select', modeSpec), 'Soustraire');

      // Réglages et actions supprimés.
      for (final removedKey in const [
        'control-slider-tool:select-feather',
        'control-toggle-tool:select-antialias',
        'control-slider-tool:select-smooth',
        'control-slider-tool:select-growRadius',
        'control-action-tool:select-grow',
        'control-action-tool:select-shrink',
        'control-action-tool:select-featherSelection',
        'control-action-tool:select-mask',
      ]) {
        expect(find.byKey(ValueKey(removedKey)), findsNothing);
      }
      expect(
        find.descendant(
          of: find.byType(BottomSelectControls),
          matching: find.byType(Slider),
        ),
        findsNothing,
      );

      expect(tester.getSize(modeControl), const Size(120, 40));
      expect(find.byType(BottomControlDivider), findsNothing);
      // Les deux actions vivent dans leurs propres pilules standard.
      for (final id in const ['invert', 'clearSelection']) {
        expect(
          find.descendant(
            of: find.byType(BottomSelectControls),
            matching: find.byKey(ValueKey('control-action-tool:select-$id')),
          ),
          findsNothing,
          reason: 'Action $id hors de la pilule des modes',
        );
      }
    });

    testWidgets(
      'la pilule dédiée Effacer la sélection est séparée et standard',
      (tester) async {
        _useSurface(tester, const Size(390, 844));
        final session = _SelectingSession();
        addTearDown(session.dispose);
        session.selectLayer('l-bg');
        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: Scaffold(body: EditorScreen(session: session)),
          ),
        );
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
        await tester.pumpAndSettle();

        final clearPill = find.byKey(
          const ValueKey('bottom-pill-select-clear'),
        );
        final shapePill = find.byKey(
          const ValueKey('bottom-pill-select-shape'),
        );
        final optionsPill = find.byKey(const ValueKey('bottom-pill-select'));
        final invertPill = find.byKey(
          const ValueKey('bottom-pill-select-invert'),
        );
        expect(clearPill, findsOneWidget);
        expect(shapePill, findsOneWidget);
        expect(optionsPill, findsOneWidget);
        expect(invertPill, findsOneWidget);
        final clearTop = tester.getTopLeft(clearPill).dy;
        final shapeTop = tester.getTopLeft(shapePill).dy;
        final optionsTop = tester.getTopLeft(optionsPill).dy;
        final invertTop = tester.getTopLeft(invertPill).dy;
        expect(
          clearTop,
          greaterThan(
            tester
                .getTopLeft(find.byKey(const ValueKey('bottom-options-close')))
                .dy,
          ),
        );
        expect(clearTop, lessThan(shapeTop));
        expect(shapeTop, lessThan(optionsTop));
        expect(optionsTop, lessThan(invertTop));
        expect(tester.widget<BottomPill>(clearPill), isA<BottomPill>());
        expect(
          tester.widget<BottomPill>(clearPill).child,
          isA<BottomSelectClearSelectionControls>(),
        );
        expect(
          tester.widget<BottomPill>(invertPill).child,
          isA<BottomSelectInvertControls>(),
        );

        final clearButton = find.descendant(
          of: clearPill,
          matching: find.byKey(
            const ValueKey('control-action-tool:select-clearSelection'),
          ),
        );
        expect(clearButton, findsOneWidget);
        await tester.tap(clearButton);
        await tester.pump();
        expect(session.actions, contains('tool:select/clearSelection'));

        final invertButton = find.descendant(
          of: invertPill,
          matching: find.byKey(
            const ValueKey('control-action-tool:select-invert'),
          ),
        );
        expect(invertButton, findsOneWidget);
        await tester.tap(invertButton);
        await tester.pump();
        expect(session.actions, contains('tool:select/invert'));
      },
    );

    testWidgets(
      'sans sélection, les actions sont inertes ; avec sélection, elles appellent runToolAction',
      (tester) async {
        _useSurface(tester, const Size(2200, 1000));

        final plain = MockSession();
        addTearDown(plain.dispose);
        plain.selectTool('select');
        await _pumpStandalone(
          tester,
          plain,
          child: BottomSelectInvertControls(session: plain),
        );

        final invertKey = const ValueKey('control-action-tool:select-invert');
        expect(find.byKey(invertKey), findsOneWidget);
        await tester.ensureVisible(find.byKey(invertKey));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(invertKey), warnIfMissed: false);
        await tester.pump();
        expect(tester.takeException(), isNull);
        expect(plain.activeToolId, 'select');
        await tester.pump(const Duration(seconds: 4));
        await tester.pumpAndSettle();

        final selecting = _SelectingSession();
        addTearDown(selecting.dispose);
        selecting.selectTool('select');
        await _pumpStandalone(
          tester,
          selecting,
          child: BottomSelectInvertControls(session: selecting),
        );

        expect(selecting.hasSelection, isTrue);
        await tester.ensureVisible(find.byKey(invertKey));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(invertKey));
        await tester.pump();
        expect(selecting.actions, contains('tool:select/invert'));
        expect(tester.takeException(), isNull);
        await tester.pump(const Duration(seconds: 4));
        await tester.pumpAndSettle();
      },
    );
  });

  group('EditorScreen — Sélection dans la pilule du bas', () {
    testWidgets('sélectionne l\'outil Sélection depuis la pilule principale', (
      tester,
    ) async {
      _useSurface(tester, const Size(1200, 900));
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

      final selectRailButton = find.byKey(const ValueKey('rail-tool-select'));
      expect(selectRailButton, findsOneWidget);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('rail-pill-selection-tools')),
          matching: selectRailButton,
        ),
        findsOneWidget,
      );
      await tester.tap(selectRailButton);
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'select');
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(
        find.byKey(const ValueKey('arrange-selection-toggle')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('bottom-tool-pill-secondary-surface')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-choice-tool:select-shape')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-choice-tool:select-mode')),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-pill-select-clear')),
          matching: find.byKey(
            const ValueKey('control-action-tool:select-clearSelection'),
          ),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-pill-select-invert')),
          matching: find.byKey(
            const ValueKey('control-action-tool:select-invert'),
          ),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-pill-select')),
          matching: find.byKey(
            const ValueKey('control-action-tool:select-invert'),
          ),
        ),
        findsNothing,
      );
      expect(tester.takeException(), isNull);
    });

    testWidgets('aucun débordement en taille téléphone avec select actif', (
      tester,
    ) async {
      _useSurface(tester, const Size(390, 844));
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

      expect(session.activeToolId, 'select');
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(
        find.byKey(const ValueKey('bottom-tool-pill-secondary-surface')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-choice-tool:select-mode')),
        findsOneWidget,
      );
      expect(tester.takeException(), isNull);
    });
  });
}
