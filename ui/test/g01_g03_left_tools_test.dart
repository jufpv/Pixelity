import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/domain/controls.dart';
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/panels/adjustments_panel.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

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
  expect(control, findsOneWidget);
  await tester.ensureVisible(control);
  await tester.pumpAndSettle();
  final text = find.descendant(of: control, matching: find.text(label));
  final target = text.evaluate().isNotEmpty ? text : control;
  await tester.tap(target);
  await tester.pumpAndSettle();
}

Future<void> _tapChoiceOption(
  WidgetTester tester,
  Key key,
  String option,
) async {
  final control = find.byKey(key);
  expect(control, findsOneWidget);
  await tester.ensureVisible(control);
  await tester.pumpAndSettle();
  var inControl = find.descendant(of: control, matching: find.text(option));
  if (inControl.evaluate().isEmpty) {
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

Future<void> _tapKey(WidgetTester tester, Key key) async {
  final target = find.byKey(key);
  expect(target, findsOneWidget);
  await tester.ensureVisible(target);
  await tester.pumpAndSettle();
  await tester.tap(target);
  await tester.pumpAndSettle();
}

void main() {
  group('G-01 Main dans la pilule du bas', () {
    testWidgets(
      'sélectionne la Main sans pilule ni panneau et referme un panneau ouvert',
      (tester) async {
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

        await _tapKey(tester, const ValueKey('rail-tool-hand'));
        expect(session.activeToolId, 'hand');
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(find.byType(BottomToolPill), findsNothing);

        // Un panneau non-outil s'ouvre depuis le rail, puis la Main le referme.
        await _tapKey(tester, const ValueKey('rail-panel-Réglages'));
        expect(find.byType(AdjustmentsPanel), findsOneWidget);

        await _tapKey(tester, const ValueKey('rail-tool-hand'));
        expect(session.activeToolId, 'hand');
        expect(find.byType(AdjustmentsPanel), findsNothing);
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(find.byType(BottomToolPill), findsNothing);
      },
    );
  });

  group('G-02 Recadrage dans la pilule du bas', () {
    testWidgets(
      'expose les contrôles du Recadrage dans la pilule et les pilote',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
        final session = MockSession();
        addTearDown(session.dispose);
        final crop = catalog.toolById('crop')!;
        ControlSpec option(String id) =>
            crop.options.firstWhere((o) => o.id == id);

        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: EditorScreen(session: session),
          ),
        );
        await tester.pumpAndSettle();

        await _tapKey(tester, const ValueKey('rail-tool-crop'));
        expect(session.activeToolId, 'crop');
        expect(find.byType(BottomToolPill), findsOneWidget);
        expect(find.byType(ToolSettingsPanel), findsNothing);

        final ratioKey = const ValueKey('control-choice-tool:crop-ratio');
        expect(find.byKey(ratioKey), findsOneWidget);
        final validateButton = find.byKey(
          const ValueKey('crop-validate-button'),
        );
        expect(validateButton, findsOneWidget);
        expect(
          find.descendant(
            of: validateButton,
            matching: find.byIcon(Icons.check),
          ),
          findsOneWidget,
        );
        final ratioControl = find.byKey(ratioKey);
        for (final option in const ['1:1', '4:3', '3:2', '16:9', '9:16']) {
          expect(
            find.descendant(of: ratioControl, matching: find.text(option)),
            findsOneWidget,
          );
        }
        // Libre et Original n'affichent que leur icône, avec un libellé
        // accessible en infobulle.
        for (final hidden in const ['Libre', 'Original']) {
          expect(
            find.descendant(of: ratioControl, matching: find.text(hidden)),
            findsNothing,
          );
          expect(find.byTooltip(hidden), findsOneWidget);
        }
        final originalIcon = find.descendant(
          of: ratioControl,
          matching: find.byIcon(Icons.crop_original),
        );
        final libreIcon = find.descendant(
          of: ratioControl,
          matching: find.byIcon(Icons.crop_free),
        );
        expect(originalIcon, findsOneWidget);
        expect(libreIcon, findsOneWidget);
        // Original est placé avant Libre.
        expect(
          tester.getCenter(originalIcon).dx,
          lessThan(tester.getCenter(libreIcon).dx),
        );
        // Plus aucun autre réglage de recadrage dans la pilule.
        for (final key in const [
          'control-slider-tool:crop-straighten',
          'control-choice-tool:crop-cropOverlay',
          'control-toggle-tool:crop-deleteOutside',
          'control-action-tool:crop-resetCrop',
        ]) {
          expect(find.byKey(ValueKey(key)), findsNothing);
        }
        expect(
          find.descendant(
            of: find.byType(BottomToolPill),
            matching: find.byType(Slider),
          ),
          findsNothing,
        );

        final ratio = option('ratio');
        expect(session.choiceValue('tool:crop', ratio), 'Libre');
        await _tapChoiceOption(tester, ratioKey, '16:9');
        expect(session.choiceValue('tool:crop', ratio), '16:9');
        await tester.ensureVisible(originalIcon);
        await tester.pumpAndSettle();
        await tester.tap(originalIcon);
        await tester.pumpAndSettle();
        expect(session.choiceValue('tool:crop', ratio), 'Original');
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets('ne déborde pas au format téléphone avec le Recadrage actif', (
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

      await _tapKey(tester, const ValueKey('rail-tool-crop'));
      expect(session.activeToolId, 'crop');
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets(
      'un second appui sur le Recadrage sélectionné quitte l\'outil',
      (tester) async {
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

        await _tapKey(tester, const ValueKey('rail-tool-crop'));
        expect(session.activeToolId, 'crop');
        expect(find.byType(BottomToolPill), findsOneWidget);

        await _tapKey(tester, const ValueKey('rail-tool-crop'));
        expect(session.activeToolId, 'hand');
        expect(find.byType(BottomToolPill), findsNothing);
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets('le bouton vert de validation applique et quitte l\'outil', (
      tester,
    ) async {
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

      await _tapKey(tester, const ValueKey('rail-tool-crop'));
      expect(session.activeToolId, 'crop');
      expect(
        find.byKey(const ValueKey('crop-validate-button')),
        findsOneWidget,
      );

      await _tapKey(tester, const ValueKey('crop-validate-button'));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'hand');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(tester.takeException(), isNull);
    });
  });

  group('G-03 Disposition dans la pilule du bas', () {
    testWidgets(
      'expose les actions et bascules de la Disposition dans la pilule',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
        final session = MockSession();
        addTearDown(session.dispose);
        final arrange = catalog.toolById('arrange')!;
        ControlSpec option(String id) =>
            arrange.options.firstWhere((o) => o.id == id);

        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: EditorScreen(session: session),
          ),
        );
        await tester.pumpAndSettle();

        await _tapKey(tester, const ValueKey('rail-tool-arrange'));
        expect(session.activeToolId, 'arrange');
        expect(find.byType(BottomToolPill), findsOneWidget);
        expect(find.byType(ToolSettingsPanel), findsNothing);

        for (final id in const [
          'align',
          'distribute',
          'flipH',
          'flipV',
          'rotate90',
          'resetTransform',
        ]) {
          expect(
            find.byKey(ValueKey('control-action-tool:arrange-$id')),
            findsOneWidget,
          );
        }
        for (final id in const ['smartGuides', 'scale']) {
          expect(
            find.byKey(ValueKey('control-toggle-tool:arrange-$id')),
            findsOneWidget,
          );
        }

        // Bascule Repères intelligents.
        final smartGuides = option('smartGuides');
        expect(session.numberValue('tool:arrange', smartGuides), 1);
        await _tapControlLabel(
          tester,
          const ValueKey('control-toggle-tool:arrange-smartGuides'),
          'Repères intelligents',
        );
        expect(session.numberValue('tool:arrange', smartGuides), 0);

        // Une action sur un calque sélectionné s'exécute sans exception.
        session.selectLayer(session.layers.first.id);
        await tester.pumpAndSettle();
        await _tapKey(
          tester,
          const ValueKey('control-action-tool:arrange-flipH'),
        );
        expect(tester.takeException(), isNull);

        // Laisse le toast éventuel expirer avant la fin du test.
        await tester.pump(const Duration(seconds: 4));
        await tester.pumpAndSettle();
      },
    );
  });

  group('Migration progressive', () {
    testWidgets(
      'le Pinceau non migré conserve le panneau latéral des réglages',
      (tester) async {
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

        // Quitte l'outil actif initial (Pinceau) via un outil migré, puis
        // revient sur le Pinceau : son panneau latéral doit être conservé.
        await _tapKey(tester, const ValueKey('rail-tool-crop'));
        await _tapKey(tester, const ValueKey('rail-tool-brush'));
        expect(session.activeToolId, 'brush');
        expect(find.byType(BottomToolPill), findsNothing);
        expect(find.byType(ToolSettingsPanel), findsOneWidget);
      },
    );
  });
}
