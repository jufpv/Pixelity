import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/layer_select_icon.dart';
import 'package:pixelity/core/pen_tool_icon.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/adjustments_panel.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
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
  const leftTools = <String>['arrange', 'select'];

  testWidgets(
    'les outils de gauche n\'ouvrent plus de panneau latéral et Réglages se referme avec les options',
    (tester) async {
      final session = await _pumpEditor(tester, const Size(1200, 900));
      expect(find.byKey(const ValueKey('rail-tool-hand')), findsNothing);

      for (final id in leftTools) {
        if (session.activeToolId != id) {
          await _tapKey(tester, 'rail-tool-$id');
        }
        _expectLeftToolState(tester, session, id);

        // Fermer les options de l'outil courant ramène le mode racine (Main)
        // et réaffiche la barre d'outils.
        await _closeOptions(tester);
        expect(session.activeToolId, 'hand');
        _expectLeftToolState(tester, session, 'hand');
        expect(
          find.byKey(const ValueKey('rail-pill-layer-select-tools')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('rail-pill-drawing-tools')),
          findsOneWidget,
        );

        // Un panneau non lié à un outil s'ouvre correctement depuis Photo...
        await _tapKey(tester, 'rail-tool-photo');
        await _tapKey(tester, 'rail-panel-Réglages');
        expect(find.byType(AdjustmentsPanel), findsOneWidget);
        expect(find.byType(ToolSettingsPanel), findsNothing);

        // ...puis se referme à la fermeture des options, qui sélectionne la
        // Main et réaffiche la barre d'outils.
        await _closeOptions(tester);
        expect(find.byType(AdjustmentsPanel), findsNothing);
        expect(session.activeToolId, 'hand');
        _expectLeftToolState(tester, session, 'hand');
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
    'l\'outil Texte utilise ses pilules dédiées sans panneau latéral',
    (tester) async {
      final session = await _pumpEditor(tester, const Size(1200, 900));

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
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(AdjustmentsPanel), findsNothing);
      expect(find.byType(BottomPill), findsOneWidget);
      expect(find.byKey(const ValueKey('bottom-pill-text')), findsOneWidget);
      expect(find.byKey(const ValueKey('text-align-button')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('bottom-pill-text-actions')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('bottom-pill-text-values')),
        findsNothing,
      );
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

  testWidgets(
    'le bouton retour des options affiche l’icône de l’outil parent et une bulle rouge avec flèche blanche',
    (tester) async {
      final session = await _pumpEditor(tester, const Size(1200, 900));

      Future<void> verifyCloseButton(String toolId) async {
        await _tapKey(tester, 'rail-tool-$toolId');
        final close = find.byKey(const ValueKey('bottom-options-close-button'));
        expect(close, findsOneWidget);
        expect(
          find.descendant(
            of: close,
            matching: find.byKey(const ValueKey('options-close-tool-icon')),
          ),
          findsOneWidget,
        );
        final badge = find.byKey(const ValueKey('options-close-back-badge'));
        expect(badge, findsOneWidget);
        final decoration =
            tester.widget<Container>(badge).decoration! as BoxDecoration;
        expect(decoration.color, Pal.danger);
        expect(decoration.shape, BoxShape.circle);
        final arrow = find.byKey(const ValueKey('options-close-back-arrow'));
        expect(arrow, findsOneWidget);
        expect(tester.widget<Icon>(arrow).color, Colors.white);
        final closeRect = tester.getRect(close);
        final badgeRect = tester.getRect(badge);
        expect(badgeRect.center.dx, lessThan(closeRect.center.dx));
        expect(badgeRect.center.dy, lessThan(closeRect.center.dy));
        expect(
          badgeRect.overlaps(tester.getRect(close)),
          isTrue,
          reason: 'la bulle chevauche l’icône du bouton',
        );
      }

      await verifyCloseButton('draw');
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-options-close-button')),
          matching: find.byIcon(Icons.brush),
        ),
        findsOneWidget,
      );
      await _closeOptions(tester);

      await verifyCloseButton('pen');
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-options-close-button')),
          matching: find.byType(PenToolIcon),
        ),
        findsOneWidget,
      );
      await _closeOptions(tester);

      await verifyCloseButton('layerSelect');
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-options-close-button')),
          matching: find.byType(LayerSelectIcon),
        ),
        findsOneWidget,
      );
      expect(session.activeToolId, 'layerSelect');
    },
  );
}
