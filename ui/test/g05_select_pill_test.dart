import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/domain/controls.dart';
import 'package:imagin/domain/session.dart';
import 'package:imagin/features/editor/bottom_select_controls.dart';
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

/// Session de test simulant une sélection active et mémorisant les actions.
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

Future<void> _tapControlLabel(
  WidgetTester tester,
  Key key,
  String label,
) async {
  final control = find.byKey(key);
  final text = find.descendant(of: control, matching: find.text(label));
  final target = text.evaluate().isNotEmpty ? text : control;
  await tester.ensureVisible(target);
  await tester.pumpAndSettle();
  await tester.tap(target);
  await tester.pumpAndSettle();
}

Future<void> _tapChoiceOption(
  WidgetTester tester,
  Key key,
  String option,
) async {
  final control = find.byKey(key);
  var inControl = find.descendant(of: control, matching: find.text(option));
  if (inControl.evaluate().isEmpty) {
    await tester.ensureVisible(control);
    await tester.pumpAndSettle();
    await tester.tap(control);
    await tester.pumpAndSettle();
    inControl = find.text(option);
  }
  final target = inControl.last;
  await tester.ensureVisible(target);
  await tester.pumpAndSettle();
  await tester.tap(target);
  await tester.pumpAndSettle();
}

Future<void> _pumpStandalone(WidgetTester tester, MockSession session) async {
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: Scaffold(
        body: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: BottomSelectControls(session: session),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
}

void main() {
  final select = catalog.toolById('select')!;
  ControlSpec spec(String id) => select.options.firstWhere((o) => o.id == id);

  const actionIds = <String>[
    'invert',
    'grow',
    'shrink',
    'featherSelection',
    'mask',
    'clearSelection',
  ];

  group('BottomSelectControls', () {
    testWidgets(
      'affiche formes, mode, curseurs, bascule et actions contextuelles',
      (tester) async {
        _useSurface(tester, const Size(2200, 1000));
        final session = MockSession();
        addTearDown(session.dispose);
        session.selectTool('select');

        await _pumpStandalone(tester, session);

        // Formes : clé, options et icônes.
        final shapeKey = const ValueKey('control-choice-tool:select-shape');
        expect(find.byKey(shapeKey), findsOneWidget);
        final shapeControl = find.byKey(shapeKey);
        for (final shape in catalog.selectShapes) {
          final option = find.descendant(
            of: shapeControl,
            matching: find.text(shape),
          );
          expect(option, findsOneWidget);
        }
        final shapeIcons = {
          'Rectangle': Icons.crop_square,
          'Ellipse': Icons.circle_outlined,
          'Lasso': Icons.gesture,
          'Lasso polygonal': Icons.polyline,
        };
        for (final entry in shapeIcons.entries) {
          expect(
            find.descendant(
              of: shapeControl,
              matching: find.byIcon(entry.value),
            ),
            findsOneWidget,
            reason: 'Icône de ${entry.key}',
          );
        }

        final shapeSpec = spec('shape');
        expect(session.choiceValue('tool:select', shapeSpec), 'Rectangle');
        await _tapChoiceOption(tester, shapeKey, 'Ellipse');
        expect(session.choiceValue('tool:select', shapeSpec), 'Ellipse');

        // Mode : clé et mise à jour du choix.
        final modeKey = const ValueKey('control-choice-tool:select-mode');
        expect(find.byKey(modeKey), findsOneWidget);
        final modeSpec = spec('mode');
        expect(session.choiceValue('tool:select', modeSpec), 'Nouveau');
        await _tapChoiceOption(tester, modeKey, 'Ajouter');
        expect(session.choiceValue('tool:select', modeSpec), 'Ajouter');

        // Curseurs : clés et Slider présent ; le glissement met à jour.
        for (final id in ['feather', 'smooth', 'growRadius']) {
          expect(
            find.byKey(ValueKey('control-slider-tool:select-$id')),
            findsOneWidget,
          );
        }
        final featherKey = const ValueKey('control-slider-tool:select-feather');
        final featherSpec = spec('feather');
        expect(session.numberValue('tool:select', featherSpec), 0);
        final featherSlider = find.descendant(
          of: find.byKey(featherKey),
          matching: find.byType(Slider),
        );
        expect(featherSlider, findsOneWidget);
        await tester.ensureVisible(featherSlider);
        await tester.pumpAndSettle();
        await tester.drag(featherSlider, const Offset(30, 0));
        await tester.pumpAndSettle();
        final featherValue = session
            .numberValue('tool:select', featherSpec)
            .toDouble();
        expect(featherValue, isNot(0));
        expect(featherValue, inInclusiveRange(0, 250));

        // Bascule : toucher le libellé inverse la valeur.
        final antialiasKey = const ValueKey(
          'control-toggle-tool:select-antialias',
        );
        expect(find.byKey(antialiasKey), findsOneWidget);
        final antialiasSpec = spec('antialias');
        expect(session.numberValue('tool:select', antialiasSpec), 1);
        await _tapControlLabel(tester, antialiasKey, 'Lisser les bords');
        expect(session.numberValue('tool:select', antialiasSpec), 0);

        // Les six actions sont présentes.
        for (final id in actionIds) {
          expect(
            find.byKey(ValueKey('control-action-tool:select-$id')),
            findsOneWidget,
            reason: 'Action $id',
          );
        }
      },
    );

    testWidgets(
      'sans sélection, les actions sont inertes ; avec sélection, elles appellent runToolAction',
      (tester) async {
        _useSurface(tester, const Size(2200, 1000));

        // Sans sélection : aucun plantage, aucun effet inattendu.
        final plain = MockSession();
        addTearDown(plain.dispose);
        plain.selectTool('select');
        await _pumpStandalone(tester, plain);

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

        // Avec sélection active : l'action est exécutée et un toast s'affiche.
        final selecting = _SelectingSession();
        addTearDown(selecting.dispose);
        selecting.selectTool('select');
        await _pumpStandalone(tester, selecting);

        expect(selecting.hasSelection, isTrue);
        expect(find.byKey(invertKey), findsOneWidget);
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
    testWidgets('migre select par défaut vers BottomToolPill', (tester) async {
      _useSurface(tester, const Size(1200, 900));
      final session = MockSession();
      addTearDown(session.dispose);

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
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(
        find.byKey(const ValueKey('control-choice-tool:select-shape')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-choice-tool:select-mode')),
        findsOneWidget,
      );
      for (final id in actionIds) {
        expect(
          find.byKey(ValueKey('control-action-tool:select-$id')),
          findsOneWidget,
          reason: 'Action $id',
        );
      }
      expect(tester.takeException(), isNull);
    });

    testWidgets('aucun débordement en taille téléphone avec select actif', (
      tester,
    ) async {
      _useSurface(tester, const Size(390, 844));
      final session = MockSession();
      addTearDown(session.dispose);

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
        find.byKey(const ValueKey('control-choice-tool:select-shape')),
        findsOneWidget,
      );
      expect(tester.takeException(), isNull);
    });
  });
}
