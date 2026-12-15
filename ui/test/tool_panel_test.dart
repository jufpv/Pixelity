import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/panels/adjustments_panel.dart';
import 'package:imagin/features/editor/panels/color_panel.dart';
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

    // Le rail droit porte trois pilules distinctes : outils principaux,
    // couleurs, autres outils ; la pilule des panneaux est à gauche.
    expect(find.byKey(const ValueKey('rail-pill-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-primary-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-panels')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-colors')), findsOneWidget);
    // Toutes les pilules ont la même largeur (celle du rail).
    final toolsSize = tester.getSize(find.byKey(const ValueKey('rail-pill-tools')));
    final primarySize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-primary-tools')),
    );
    final panelsSize = tester.getSize(find.byKey(const ValueKey('rail-pill-panels')));
    final colorsSize = tester.getSize(find.byKey(const ValueKey('rail-pill-colors')));
    expect(toolsSize.width, 46);
    expect(primarySize.width, toolsSize.width);
    expect(panelsSize.width, toolsSize.width);
    expect(colorsSize.width, toolsSize.width);
    // Ordre vertical à droite : outils principaux, couleurs, autres outils.
    final primaryTop = tester.getTopLeft(
      find.byKey(const ValueKey('rail-pill-primary-tools')),
    ).dy;
    final colorsTop = tester.getTopLeft(find.byKey(const ValueKey('rail-pill-colors'))).dy;
    final toolsTop = tester.getTopLeft(find.byKey(const ValueKey('rail-pill-tools'))).dy;
    expect(primaryTop, lessThan(colorsTop));
    expect(colorsTop, lessThan(toolsTop));
    // La pilule des panneaux est placée à gauche de l'écran, séparée du rail
    // droit des outils.
    final panelsLeft = tester.getTopLeft(
      find.byKey(const ValueKey('rail-pill-panels')),
    ).dx;
    final primaryLeft = tester.getTopLeft(
      find.byKey(const ValueKey('rail-pill-primary-tools')),
    ).dx;
    expect(panelsLeft, lessThan(primaryLeft));
    expect(panelsLeft, lessThan(100));
    // Tous les boutons de pilule (outils et panneaux) partagent la même taille
    // et donc la même zone de clic.
    final handSize = tester.getSize(find.byKey(const ValueKey('rail-tool-hand')));
    for (final key in const [
      'rail-tool-arrange',
      'rail-tool-brush',
      'rail-panel-Calques',
      'rail-panel-Réglages',
    ]) {
      final size = tester.getSize(find.byKey(ValueKey(key)));
      expect(size, handSize, reason: 'taille de bouton différente pour $key');
    }
    // La pilule sous les couleurs contient Main, Disposition, Sélection et
    // Recadrage, dans cet ordre, et ces outils n'apparaissent pas en double
    // dans l'autre pilule.
    final primaryPill = find.byKey(const ValueKey('rail-pill-primary-tools'));
    final primaryIds = ['hand', 'arrange', 'select', 'crop'];
    for (final id in primaryIds) {
      expect(
        find.descendant(of: primaryPill, matching: find.byKey(ValueKey('rail-tool-$id'))),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('rail-pill-tools')),
          matching: find.byKey(ValueKey('rail-tool-$id')),
        ),
        findsNothing,
      );
    }
    for (var i = 1; i < primaryIds.length; i++) {
      final prev = tester
          .getTopLeft(find.byKey(ValueKey('rail-tool-${primaryIds[i - 1]}')))
          .dy;
      final curr = tester
          .getTopLeft(find.byKey(ValueKey('rail-tool-${primaryIds[i]}')))
          .dy;
      expect(prev, lessThan(curr));
    }
    // L'icône palette a quitté la pilule couleurs : il ne reste que les deux
    // pastilles.
    expect(find.byKey(const ValueKey('rail-panel-Couleur')), findsNothing);
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-colors')),
        matching: find.byType(Icon),
      ),
      findsNothing,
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
    // Les deux pastilles sont superposées (l'avant-plan par-dessus, décalé en
    // bas à gauche par rapport à l'arrière-plan en haut à droite).
    final fgRect = tester.getRect(
      find.byKey(const ValueKey('rail-color-foreground')),
    );
    final bgRect = tester.getRect(
      find.byKey(const ValueKey('rail-color-background')),
    );
    expect(fgRect.left, lessThan(bgRect.left));
    expect(fgRect.top, greaterThan(bgRect.top));
    expect(fgRect.overlaps(bgRect), isTrue);
    // Le bouton « Réglages de l'outil » du rail a disparu.
    expect(find.byKey(const ValueKey('rail-panel-Outils')), findsNothing);
    // L'outil actif (pinceau) expose son volet par défaut.
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.text('Pinceau'), findsOneWidget);

    // L'outil Pipette a été retiré du rail : seule la pipette du panneau
    // Couleur subsiste.
    expect(find.byKey(const ValueKey('rail-tool-eyedropper')), findsNothing);

    // Toucher une pastille de la pilule couleurs ouvre le panneau Couleur, dont
    // l'en-tête porte l'icône palette à gauche du titre.
    await tester.tap(find.byKey(const ValueKey('rail-color-foreground')));
    await tester.pumpAndSettle();
    expect(find.text('Couleur'), findsWidgets);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byType(ColorPanel), findsOneWidget);
    // Le panneau Couleur, issu du rail droit, s'ouvre à droite.
    expect(
      tester.getCenter(find.byType(ColorPanel)).dx,
      greaterThan(600),
    );
    expect(
      find.descendant(
        of: find.byType(ColorPanel),
        matching: find.byIcon(Icons.palette_outlined),
      ),
      findsOneWidget,
    );
    expect(find.byTooltip('Pipette'), findsOneWidget);

    // Ouvrir un autre panneau puis cliquer sur le pinceau : l'autre panneau
    // ferme, les réglages du pinceau s'ouvrent.
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsOneWidget);
    expect(find.byType(ColorPanel), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    // Un panneau de la pilule gauche s'ouvre à gauche.
    expect(
      tester.getCenter(find.byType(AdjustmentsPanel)).dx,
      lessThan(600),
    );

    await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    // Le panneau d'outil s'ouvre à droite.
    expect(
      tester.getCenter(find.byType(ToolSettingsPanel)).dx,
      greaterThan(600),
    );
    expect(find.text('Pinceau'), findsOneWidget);
    expect(session.activeToolId, 'brush');

    // Deuxième clic sur le pinceau : le volet se ferme, l'outil reste actif.
    await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(session.activeToolId, 'brush');

    // L'outil de sélection unifié remplace les quatre formes : un seul bouton
    // dans le rail, et le choix de la forme dans le panneau.
    expect(find.byKey(const ValueKey('rail-tool-select')), findsOneWidget);
    for (final legacy in ['selectRect', 'selectEllipse', 'lasso', 'polygon']) {
      expect(find.byKey(ValueKey('rail-tool-$legacy')), findsNothing);
    }
    await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'select');
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.text('Sélection'), findsWidgets);
    expect(
      find.byKey(const ValueKey('control-choice-tool:select-shape')),
      findsOneWidget,
    );
    expect(find.text('Rectangle'), findsOneWidget);
    expect(find.text('Ellipse'), findsOneWidget);
    expect(find.text('Lasso'), findsOneWidget);
    expect(find.text('Lasso polygonal'), findsOneWidget);
    // Chaque forme est illustrée par sa petite icône dans le panneau.
    final shapeChoice = find.byKey(
      const ValueKey('control-choice-tool:select-shape'),
    );
    for (final icon in const [
      Icons.crop_square,
      Icons.circle_outlined,
      Icons.gesture,
      Icons.polyline,
    ]) {
      expect(
        find.descendant(of: shapeChoice, matching: find.byIcon(icon)),
        findsOneWidget,
      );
    }
    await tester.tap(find.text('Ellipse'));
    await tester.pumpAndSettle();
    final shapeOption = session.activeTool.options.firstWhere(
      (option) => option.id == 'shape',
    );
    expect(session.choiceValue('tool:select', shapeOption), 'Ellipse');

    // Un panneau ouvert est remplacé par les réglages de l'outil cliqué, même
    // s'il s'agit de l'outil déjà actif.
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsOneWidget);

    // Changer d'outil garde le volet ouvert ; un second clic le ferme sans
    // perdre la configuration de l'outil.
    session.setNumber('tool:select', 'feather', 42);
    await tester.tap(find.byKey(const ValueKey('rail-tool-crop')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'crop');
    expect(find.text('Recadrage'), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.text('42 px'), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(session.activeToolId, 'select');

    await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.text('42 px'), findsOneWidget);
  });


  testWidgets('la Main est en tête, sans panneau, et l\'outil Zoom a disparu', (
    tester,
  ) async {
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

    expect(find.byKey(const ValueKey('rail-tool-zoom')), findsNothing);
    expect(find.byKey(const ValueKey('rail-tool-hand')), findsOneWidget);
    final handTop =
        tester.getTopLeft(find.byKey(const ValueKey('rail-tool-hand'))).dy;
    final nextTop =
        tester.getTopLeft(find.byKey(const ValueKey('rail-tool-arrange'))).dy;
    expect(handTop, lessThan(nextTop));

    // L'outil par défaut (pinceau) expose son panneau ; cliquer la Main la
    // sélectionne et ferme le panneau sans en ouvrir un autre.
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('rail-tool-hand')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'hand');
    expect(find.byType(ToolSettingsPanel), findsNothing);

    // La Main referme aussi un panneau non lié à un outil.
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('rail-tool-hand')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(session.activeToolId, 'hand');
  });

  testWidgets('le défilement de la liste des outils survit aux clics', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 560);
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

    final toolsPill = find.byKey(const ValueKey('rail-pill-tools'));
    final scrollable = find.descendant(
      of: toolsPill,
      matching: find.byType(Scrollable),
    );
    await tester.scrollUntilVisible(
      find.byKey(const ValueKey('rail-tool-pen')),
      120,
      scrollable: scrollable,
    );
    await tester.pumpAndSettle();
    final before = tester.state<ScrollableState>(scrollable).position.pixels;
    expect(before, greaterThan(0));

    // Sélectionner l'outil (ouverture du panneau) ne remonte pas la liste.
    await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'pen');
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(
      tester.state<ScrollableState>(scrollable).position.pixels,
      closeTo(before, 0.5),
    );

    // Second clic (fermeture du panneau) : la position reste inchangée.
    await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      tester.state<ScrollableState>(scrollable).position.pixels,
      closeTo(before, 0.5),
    );
  });
}
