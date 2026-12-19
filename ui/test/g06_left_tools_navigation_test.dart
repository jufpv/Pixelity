import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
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

Future<MockSession> _pumpEditor(WidgetTester tester, Size size) async {
  _useSurface(tester, size);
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
  return session;
}

Future<void> _tapKey(WidgetTester tester, String key) async {
  await tester.tap(find.byKey(ValueKey(key)));
  await tester.pumpAndSettle();
}

Future<void> _closeOptions(WidgetTester tester) async {
  final close = find.byKey(const ValueKey('bottom-options-close-button'));
  if (close.evaluate().isNotEmpty) {
    await tester.tap(close);
    await tester.pumpAndSettle();
  }
}

void _expectLeftToolState(WidgetTester tester, MockSession session, String id) {
  expect(session.activeToolId, id);
  expect(
    find.byType(ToolSettingsPanel),
    findsNothing,
    reason: 'aucun panneau latéral ne doit s\'ouvrir pour $id',
  );
  if (id == 'hand') {
    expect(
      find.byType(BottomToolPill),
      findsNothing,
      reason: 'la Main ne montre ni pilule ni panneau',
    );
  } else {
    expect(
      find.byType(BottomToolPill),
      findsOneWidget,
      reason: '$id doit utiliser la pilule du bas',
    );
    expect(
      find.byKey(const ValueKey('bottom-tool-pill-surface')),
      findsOneWidget,
      reason: 'une seule pilule du bas pour $id',
    );
  }
  expect(
    tester.takeException(),
    isNull,
    reason: 'exception ou overflow pour $id',
  );
}

void main() {
  const leftTools = <String>['arrange', 'select', 'hand'];

  testWidgets(
    'les outils de gauche n\'ouvrent plus de panneau latéral et Réglages se referme au suivant',
    (tester) async {
      final session = await _pumpEditor(tester, const Size(1200, 900));

      for (var i = 0; i < leftTools.length; i++) {
        final id = leftTools[i];
        if (session.activeToolId != id) {
          await _tapKey(tester, 'rail-tool-$id');
        }
        _expectLeftToolState(tester, session, id);

        if (id == 'hand') {
          // En mode Main, seule la pilule Main / Sélection de calque reste.
          expect(
            find.byKey(const ValueKey('rail-pill-primary-tools')),
            findsOneWidget,
          );
          for (final key in const [
            'rail-pill-crop-tools',
            'rail-pill-selection-tools',
            'rail-pill-drawing-tools',
            'rail-pill-warp-tools',
            'rail-pill-photo-tools',
          ]) {
            expect(find.byKey(ValueKey(key)), findsNothing, reason: key);
          }
          continue;
        }

        // Fermer les options de l'outil courant ramène la barre d'outils.
        await _closeOptions(tester);

        // Un panneau non lié à un outil s'ouvre correctement...
        await _tapKey(tester, 'rail-panel-Réglages');
        expect(find.byType(AdjustmentsPanel), findsOneWidget);
        expect(find.byType(ToolSettingsPanel), findsNothing);

        // ...puis se referme dès qu'on sélectionne l'outil de gauche suivant.
        final nextId = leftTools[i + 1];
        await _tapKey(tester, 'rail-tool-$nextId');
        expect(
          find.byType(AdjustmentsPanel),
          findsNothing,
          reason: 'Réglages doit se fermer en sélectionnant $nextId',
        );
        expect(session.activeToolId, nextId);
        _expectLeftToolState(tester, session, nextId);
      }
    },
  );

  testWidgets(
    'la pilule du bas expose uniquement les contrôles de l\'outil de gauche actif',
    (tester) async {
      final session = await _pumpEditor(tester, const Size(1200, 900));

      const cases = <(String, String)>[
        ('select', 'control-choice-tool:select-mode'),
        ('arrange', 'control-action-tool:arrange-align'),
        ('crop', 'control-choice-tool:crop-ratio'),
      ];

      String? previousKey;
      for (final (id, key) in cases) {
        await _closeOptions(tester);
        await _tapKey(tester, 'rail-tool-$id');
        _expectLeftToolState(tester, session, id);
        expect(
          find.byKey(ValueKey(key)),
          findsOneWidget,
          reason: 'contrôle spécifique attendu pour $id : $key',
        );
        if (previousKey != null && previousKey != key) {
          expect(
            find.byKey(ValueKey(previousKey)),
            findsNothing,
            reason:
                'l\'ancien contrôle $previousKey ne doit pas rester pour $id',
          );
        }
        expect(
          find.byType(BottomToolPill),
          findsOneWidget,
          reason: 'pas de pilule résiduelle pour $id',
        );
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(find.byType(AdjustmentsPanel), findsNothing);
        expect(tester.takeException(), isNull);
        previousKey = key;
      }
    },
  );

  testWidgets(
    'un outil non migré conserve son panneau latéral et ferme la pilule du bas',
    (tester) async {
      final session = await _pumpEditor(tester, const Size(1200, 900));

      // On part d'un outil à pilule du bas pour éviter que le pinceau, déjà
      // actif au démarrage, ne referme simplement son panneau.
      await _tapKey(tester, 'rail-tool-select');
      _expectLeftToolState(tester, session, 'select');

      session.selectLayer('l-title');
      await tester.pumpAndSettle();
      await _closeOptions(tester);
      final textButton = find.byKey(const ValueKey('rail-tool-text'));
      await tester.ensureVisible(textButton);
      await tester.pumpAndSettle();
      await _tapKey(tester, 'rail-tool-text');
      expect(session.activeToolId, 'text');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byType(ToolSettingsPanel), findsOneWidget);
      expect(find.byType(AdjustmentsPanel), findsNothing);
      expect(
        find.byKey(const ValueKey('control-choice-tool:crop-ratio')),
        findsNothing,
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'sur téléphone, parcourir les outils de gauche n\'entraîne aucune erreur',
    (tester) async {
      final session = await _pumpEditor(tester, const Size(390, 844));

      for (final id in leftTools) {
        await _closeOptions(tester);
        await _tapKey(tester, 'rail-tool-$id');
        _expectLeftToolState(tester, session, id);
      }
    },
  );
  testWidgets(
    'Sélection est un outil distinct de Disposition dans la pilule principale',
    (tester) async {
      final session = await _pumpEditor(tester, const Size(1200, 900));
      final selectButton = find.byKey(const ValueKey('rail-tool-select'));
      expect(selectButton, findsOneWidget);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('rail-pill-selection-tools')),
          matching: selectButton,
        ),
        findsOneWidget,
      );

      await _tapKey(tester, 'rail-tool-arrange');
      expect(
        find.byKey(const ValueKey('arrange-selection-toggle')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-action-tool:arrange-align')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-choice-tool:select-mode')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('bottom-tool-pill-secondary-surface')),
        findsNothing,
      );

      await _closeOptions(tester);
      await _tapKey(tester, 'rail-tool-select');
      expect(session.activeToolId, 'select');
      final modeChoice = find.byKey(
        const ValueKey('control-choice-tool:select-mode'),
      );
      expect(modeChoice, findsOneWidget);
      for (final icon in const [Icons.drag_handle, Icons.add, Icons.remove]) {
        expect(
          find.descendant(of: modeChoice, matching: find.byIcon(icon)),
          findsOneWidget,
        );
      }
      expect(
        find.byKey(const ValueKey('bottom-tool-pill-secondary-surface')),
        findsNothing,
      );
    },
  );
}
