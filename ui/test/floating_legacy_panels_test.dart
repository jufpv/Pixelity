import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/floating_card.dart';
import 'package:pixelity/core/floating_panel_transition.dart';
import 'package:pixelity/core/floating_window.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/history_panel.dart';
import 'package:pixelity/features/editor/panels/text_panel.dart';
import 'package:pixelity/features/editor/tool_bottom_router.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

import 'support/mock_session.dart';

Future<MockSession> _pumpEditor(
  WidgetTester tester, {
  bool legacyToolPanel = false,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
  addTearDown(tester.view.reset);
  final session = MockSession();
  addTearDown(session.dispose);
  session.selectLayer('l-title');
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(
        session: session,
        migratedBottomPillTools: legacyToolPanel
            ? const {}
            : kMigratedBottomPillTools,
      ),
    ),
  );
  await tester.pumpAndSettle();
  return session;
}

void _expectFloatingPanel(WidgetTester tester, String panelId) {
  expect(find.byKey(ValueKey('photo-panel-sheet-$panelId')), findsOneWidget);
  expect(find.byType(FloatingWindow), findsOneWidget);
  expect(find.byType(FloatingPanelTransition), findsOneWidget);
  expect(find.byKey(const ValueKey('editor-panel-left')), findsNothing);
  expect(find.byKey(const ValueKey('editor-panel-right')), findsNothing);
  final card = tester.widget<FloatingCard>(
    find.byKey(ValueKey('photo-panel-$panelId')),
  );
  expect(card.backgroundColor, Pal.surfaceAlt);
  expect(card.onClose, isNotNull);
  final rect = tester.getRect(find.byKey(ValueKey('photo-panel-$panelId')));
  expect((rect.center.dx - 600).abs(), lessThan(2));
  expect(rect.width, lessThanOrEqualTo(324));
}

void main() {
  testWidgets(
    'Texte, Historique et Outil utilisent la fenêtre flottante opaque commune',
    (tester) async {
      await _pumpEditor(tester);

      // Texte : l'outil Texte puis son bouton Modifier le texte.
      await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('text-edit-button')));
      await tester.pumpAndSettle();
      expect(find.byType(TextPanel), findsOneWidget);
      _expectFloatingPanel(tester, 'Texte');
      await tester.tap(find.byKey(const ValueKey('photo-panel-close-Texte')));
      await tester.pumpAndSettle();
      expect(find.byType(TextPanel), findsNothing);

      // Historique (appui long sur Annuler)
      await tester.longPress(find.byKey(const ValueKey('editor-undo-button')));
      await tester.pumpAndSettle();
      expect(find.byType(HistoryPanel), findsOneWidget);
      _expectFloatingPanel(tester, 'Historique');
      await tester.tap(
        find.byKey(const ValueKey('photo-panel-close-Historique')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(HistoryPanel), findsNothing);

      // L'outil Texte migré affiche déjà ses pilules dédiées.
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(
        find.byKey(const ValueKey('bottom-pill-text-actions')),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'le panneau de repli Outil reste dans la fenêtre flottante opaque',
    (tester) async {
      await _pumpEditor(tester, legacyToolPanel: true);
      await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
      await tester.pumpAndSettle();
      expect(find.byType(ToolSettingsPanel), findsOneWidget);
      _expectFloatingPanel(tester, 'Outil');
      await tester.tap(find.byKey(const ValueKey('photo-panel-close-Outil')));
      await tester.pumpAndSettle();
      expect(find.byType(ToolSettingsPanel), findsNothing);
    },
  );
}
