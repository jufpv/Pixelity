import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/panels/adjustments_panel.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('les outils pilotent seuls le volet de détails', (tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    // Le rail est découpé en trois pilules distinctes ; l'icône palette est
    // dans la pilule des couleurs avec les deux pastilles.
    expect(find.byKey(const ValueKey('rail-pill-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-panels')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-colors')), findsOneWidget);
    // Les trois pilules ont la même largeur (celle du rail).
    final toolsSize = tester.getSize(find.byKey(const ValueKey('rail-pill-tools')));
    final panelsSize = tester.getSize(find.byKey(const ValueKey('rail-pill-panels')));
    final colorsSize = tester.getSize(find.byKey(const ValueKey('rail-pill-colors')));
    expect(toolsSize.width, 46);
    expect(panelsSize.width, toolsSize.width);
    expect(colorsSize.width, toolsSize.width);
    // La pilule couleurs est placée au-dessus de la pilule outils.
    final colorsTop = tester.getTopLeft(find.byKey(const ValueKey('rail-pill-colors'))).dy;
    final toolsTop = tester.getTopLeft(find.byKey(const ValueKey('rail-pill-tools'))).dy;
    final panelsTop = tester.getTopLeft(find.byKey(const ValueKey('rail-pill-panels'))).dy;
    expect(colorsTop, lessThan(toolsTop));
    expect(toolsTop, lessThan(panelsTop));
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-colors')),
        matching: find.byKey(const ValueKey('rail-panel-Couleur')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-colors')),
        matching: find.byKey(const ValueKey('rail-color-foreground')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-colors')),
        matching: find.byKey(const ValueKey('rail-color-background')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-panels')),
        matching: find.byKey(const ValueKey('rail-panel-Couleur')),
      ),
      findsNothing,
    );
    // Le bouton « Réglages de l'outil » du rail a disparu.
    expect(find.byKey(const ValueKey('rail-panel-Outils')), findsNothing);
    // L'outil actif (pinceau) expose son volet par défaut.
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.text('Pinceau'), findsOneWidget);

    // La palette de la pilule couleurs ouvre le panneau Couleur.
    await tester.tap(find.byKey(const ValueKey('rail-panel-Couleur')));
    await tester.pumpAndSettle();
    expect(find.text('Couleur'), findsWidgets);
    expect(find.byType(ToolSettingsPanel), findsNothing);

    // Ouvrir un autre panneau puis cliquer sur le pinceau : l'autre panneau
    // ferme, les réglages du pinceau s'ouvrent.
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);

    await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.text('Pinceau'), findsOneWidget);
    expect(session.activeToolId, 'brush');

    // Deuxième clic sur le pinceau : le volet se ferme, l'outil reste actif.
    await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(session.activeToolId, 'brush');

    // Choisir un autre outil ouvre ses propres réglages.
    await tester.tap(find.byKey(const ValueKey('rail-tool-selectRect')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'selectRect');
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.text('Rectangle de sélection'), findsOneWidget);

    // Un panneau ouvert est remplacé par les réglages de l'outil cliqué, même
    // s'il s'agit de l'outil déjà actif.
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-selectRect')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsOneWidget);

    // Changer d'outil garde le volet ouvert ; un second clic le ferme sans
    // perdre la configuration de l'outil.
    session.setNumber('tool:selectRect', 'feather', 42);
    await tester.tap(find.byKey(const ValueKey('rail-tool-lasso')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'lasso');
    expect(find.text('Lasso'), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('rail-tool-selectRect')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.text('42 px'), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('rail-tool-selectRect')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(session.activeToolId, 'selectRect');

    await tester.tap(find.byKey(const ValueKey('rail-tool-selectRect')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.text('42 px'), findsOneWidget);
  });
}
