import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/features/editor/panels/adjustments_panel.dart';
import 'package:imagin/features/editor/panels/effects_panel.dart';
import 'package:imagin/features/editor/panels/history_panel.dart';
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

    // Rail droit : outils images, outils vectoriels, outils texte.
    // Rail gauche : panneaux, outils principaux puis pilule secondaire.
    expect(find.byKey(const ValueKey('rail-pill-image-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-vector-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-text-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-primary-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-lower-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('editor-layers-pill')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-pill-colors')), findsNothing);
    // Toutes les pilules ont la même largeur (celle du rail).
    final imageSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-image-tools')),
    );
    final vectorSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-vector-tools')),
    );
    final textSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-text-tools')),
    );
    final primarySize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-primary-tools')),
    );
    final lowerSize = tester.getSize(
      find.byKey(const ValueKey('rail-pill-lower-tools')),
    );
    final panelsSize = tester.getSize(find.byKey(const ValueKey('editor-layers-pill')));
    expect(imageSize.width, 46);
    expect(vectorSize.width, imageSize.width);
    expect(textSize.width, imageSize.width);
    expect(primarySize.width, imageSize.width);
    expect(lowerSize.width, imageSize.width);
    expect(panelsSize.width, imageSize.width);
    // Ordre vertical à droite : texte, vectoriel, pixels.
    final imageTop = tester.getTopLeft(
      find.byKey(const ValueKey('rail-pill-image-tools')),
    ).dy;
    final vectorTop = tester.getTopLeft(
      find.byKey(const ValueKey('rail-pill-vector-tools')),
    ).dy;
    final textTop = tester.getTopLeft(
      find.byKey(const ValueKey('rail-pill-text-tools')),
    ).dy;
    expect(textTop, lessThan(vectorTop));
    expect(vectorTop, lessThan(imageTop));
    // Dans l'en-tête, la pilule Calques est juste à droite de Quitter ;
    // les outils principaux et la pilule secondaire restent dans le rail gauche.
    final backTopLeft = tester.getTopLeft(
      find.byKey(const ValueKey('editor-back-pill')),
    );
    final layersTopLeft = tester.getTopLeft(
      find.byKey(const ValueKey('editor-layers-pill')),
    );
    final primaryTopLeft = tester.getTopLeft(
      find.byKey(const ValueKey('rail-pill-primary-tools')),
    );
    final lowerTopLeft = tester.getTopLeft(
      find.byKey(const ValueKey('rail-pill-lower-tools')),
    );
    final railLeft = tester.getTopLeft(
      find.byKey(const ValueKey('rail-pill-image-tools')),
    ).dx;
    expect(layersTopLeft.dx, greaterThan(backTopLeft.dx));
    expect(layersTopLeft.dy, backTopLeft.dy);
    expect(backTopLeft.dx, lessThan(railLeft));
    expect(primaryTopLeft.dx, backTopLeft.dx);
    expect(lowerTopLeft.dx, backTopLeft.dx);
    expect(primaryTopLeft.dy, greaterThan(layersTopLeft.dy));
    expect(lowerTopLeft.dy, greaterThan(primaryTopLeft.dy));
    // La pilule inférieure gauche porte Réglages puis Recadrage.
    final lowerPill = find.byKey(const ValueKey('rail-pill-lower-tools'));
    expect(
      find.descendant(
        of: lowerPill,
        matching: find.byKey(const ValueKey('rail-panel-Réglages')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: lowerPill,
        matching: find.byKey(const ValueKey('rail-tool-crop')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('editor-layers-pill')),
        matching: find.byKey(const ValueKey('rail-panel-Réglages')),
      ),
      findsNothing,
    );
    // Les outils bruts et vectoriels sont répartis dans les deux pilules.
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-image-tools')),
        matching: find.byKey(const ValueKey('rail-tool-brush')),
      ),
      findsOneWidget,
    );
    // Le panneau Effets est dans la pilule des outils images, plus à gauche.
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-image-tools')),
        matching: find.byKey(const ValueKey('rail-panel-Effets')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('editor-layers-pill')),
        matching: find.byKey(const ValueKey('rail-panel-Effets')),
      ),
      findsNothing,
    );
    // En tête des outils images : Gomme nº1, Pinceau nº2.
    final imagePill = find.byKey(const ValueKey('rail-pill-image-tools'));
    final imageToolButtons = find
        .descendant(
          of: imagePill,
          matching: find.byWidgetPredicate(
            (widget) =>
                widget.key is ValueKey<String> &&
                (widget.key! as ValueKey<String>).value.startsWith('rail-tool-'),
          ),
        )
        .evaluate()
        .toList()
      ..sort(
        (a, b) => tester
            .getTopLeft(find.byKey(a.widget.key!))
            .dy
            .compareTo(tester.getTopLeft(find.byKey(b.widget.key!)).dy),
      );
    expect(
      imageToolButtons.take(2).map((element) => element.widget.key),
      [
        const ValueKey('rail-tool-erase'),
        const ValueKey('rail-tool-brush'),
      ],
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-vector-tools')),
        matching: find.byKey(const ValueKey('rail-tool-pen')),
      ),
      findsOneWidget,
    );
    // Les outils texte ont leur propre pilule, séparée du vectoriel.
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-text-tools')),
        matching: find.byKey(const ValueKey('rail-tool-text')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-text-tools')),
        matching: find.byKey(const ValueKey('rail-tool-pathText')),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-vector-tools')),
        matching: find.byKey(const ValueKey('rail-tool-text')),
      ),
      findsNothing,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-text-tools')),
        matching: find.byKey(const ValueKey('rail-tool-pen')),
      ),
      findsNothing,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-image-tools')),
        matching: find.byKey(const ValueKey('rail-tool-pen')),
      ),
      findsNothing,
    );
    // Les boutons inactifs ont une icône blanche ; l'outil actif (pinceau)
    // a un fond rond blanc et une icône noire.
    for (final key in const [
      'rail-tool-hand',
      'rail-tool-erase',
      'rail-panel-Calques',
      'rail-panel-Effets',
    ]) {
      final icon = tester.widget<Icon>(
        find.descendant(
          of: find.byKey(ValueKey(key)),
          matching: find.byType(Icon),
        ),
      );
      expect(icon.color, Colors.white, reason: 'icône non blanche pour $key');
    }
    final activeBrush = find.byKey(const ValueKey('rail-tool-brush'));
    final activeIcon = tester.widget<Icon>(
      find.descendant(of: activeBrush, matching: find.byType(Icon)),
    );
    expect(activeIcon.color, Colors.black);
    final activeMaterial = tester.widget<Material>(
      find.descendant(of: activeBrush, matching: find.byType(Material)),
    );
    expect(activeMaterial.color, Colors.white);
    expect(activeMaterial.shape, const CircleBorder());
    // Tous les boutons de pilule (outils et panneaux) partagent la même taille
    // et donc la même zone de clic.
    final handSize = tester.getSize(find.byKey(const ValueKey('rail-tool-hand')));
    for (final key in const [
      'rail-tool-arrange',
      'rail-tool-brush',
      'rail-tool-pen',
      'rail-tool-text',
      'rail-panel-Calques',
      'rail-panel-Réglages',
    ]) {
      final size = tester.getSize(find.byKey(ValueKey(key)));
      expect(size, handSize, reason: 'taille de bouton différente pour $key');
    }
    // La pilule principale gauche contient Main, Disposition, Édition de
    // tracés et Sélection, dans cet ordre, sans doublon ailleurs.
    final primaryPill = find.byKey(const ValueKey('rail-pill-primary-tools'));
    final primaryIds = ['hand', 'arrange', 'nodes', 'select'];
    for (final id in primaryIds) {
      expect(
        find.descendant(of: primaryPill, matching: find.byKey(ValueKey('rail-tool-$id'))),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('rail-pill-image-tools')),
          matching: find.byKey(ValueKey('rail-tool-$id')),
        ),
        findsNothing,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('rail-pill-vector-tools')),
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
    expect(
      find.descendant(
        of: primaryPill,
        matching: find.byKey(const ValueKey('rail-tool-crop')),
      ),
      findsNothing,
    );
    // Plus de panneau couleur global ni de pastilles globales.
    expect(find.byKey(const ValueKey('rail-panel-Couleur')), findsNothing);
    expect(find.byKey(const ValueKey('rail-pill-colors')), findsNothing);
    // Le bouton « Réglages de l'outil » du rail a disparu.
    expect(find.byKey(const ValueKey('rail-panel-Outils')), findsNothing);
    // L'outil actif (pinceau) expose son volet par défaut.
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.text('Pinceau'), findsOneWidget);

    // L'outil Pipette a été retiré du rail.
    expect(find.byKey(const ValueKey('rail-tool-eyedropper')), findsNothing);

    // Chaque outil porte sa propre couleur : le sélecteur est ouvert depuis
    // le contrôle de l'outil, pas depuis un panneau global.
    await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    final textColorRow = find.byKey(
      const ValueKey('control-color-tool:text-color'),
    );
    await tester.ensureVisible(textColorRow);
    await tester.pumpAndSettle();
    await tester.tap(textColorRow);
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
    expect(find.byTooltip('Pipette'), findsOneWidget);
    await tester.tap(
      find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
    );
    await tester.pumpAndSettle();
    final textColor = catalog
        .toolById('text')!
        .options
        .firstWhere((option) => option.id == 'color');
    final brushColor = catalog
        .toolById('brush')!
        .options
        .firstWhere((option) => option.id == 'color');
    expect(session.numberValue('tool:text', textColor).toInt(), 0xFFE4572E);
    expect(
      session.numberValue('tool:brush', brushColor).toInt(),
      catalog.defaultToolColor,
      reason: 'la couleur du pinceau reste indépendante',
    );
    await tester.tap(find.byTooltip('Fermer').last);
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('color-picker-sheet')), findsNothing);

    // Ouvrir un autre panneau puis cliquer sur le pinceau : l'autre panneau
    // ferme, les réglages du pinceau s'ouvrent.
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsOneWidget);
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

    // Rouvrir un panneau de droite (pinceau) puis cliquer un outil de la
    // pilule gauche : le panneau de droite se ferme et celui de gauche s'ouvre.
    await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
    await tester.pumpAndSettle();
    expect(
      tester.getCenter(find.byType(ToolSettingsPanel)).dx,
      greaterThan(600),
    );

    // L'outil de sélection unifié remplace les quatre formes : un seul bouton
    // dans le rail, et le choix de la forme dans la pilule du bas.
    expect(find.byKey(const ValueKey('rail-tool-select')), findsOneWidget);
    for (final legacy in ['selectRect', 'selectEllipse', 'lasso', 'polygon']) {
      expect(find.byKey(ValueKey('rail-tool-$legacy')), findsNothing);
    }
    final selectRailButton = find.byKey(const ValueKey('rail-tool-select'));
    await tester.ensureVisible(selectRailButton);
    await tester.pumpAndSettle();
    await tester.tap(selectRailButton);
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'select');
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      find.byKey(const ValueKey('control-choice-tool:select-shape')),
      findsOneWidget,
    );
    expect(find.text('Rectangle'), findsOneWidget);
    expect(find.text('Ellipse'), findsOneWidget);
    expect(find.text('Lasso'), findsOneWidget);
    expect(find.text('Lasso polygonal'), findsOneWidget);
    // Chaque forme est illustrée par sa petite icône dans la pilule.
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
    final ellipseOption = find.descendant(
      of: shapeChoice,
      matching: find.text('Ellipse'),
    );
    await tester.ensureVisible(ellipseOption);
    await tester.pumpAndSettle();
    await tester.tap(ellipseOption);
    await tester.pumpAndSettle();
    final shapeOption = session.activeTool.options.firstWhere(
      (option) => option.id == 'shape',
    );
    expect(session.choiceValue('tool:select', shapeOption), 'Ellipse');

    // Un panneau ouvert est remplacé par la pilule de l'outil cliqué, même
    // s'il s'agit de l'outil déjà actif.
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);

    // Changer d'outil garde la configuration ; un second clic sur l'outil
    // migré conserve la pilule du bas sans ouvrir de panneau latéral.
    session.setNumber('tool:select', 'feather', 42);
    await tester.tap(find.byKey(const ValueKey('rail-tool-crop')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'crop');
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      find.byKey(const ValueKey('control-slider-tool:crop-straighten')),
      findsOneWidget,
    );
    await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.text('42 px'), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
    await tester.pumpAndSettle();
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(session.activeToolId, 'select');
    expect(find.text('42 px'), findsOneWidget);
  });


  testWidgets('l\'édition de tracés est à gauche sous Disposition', (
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

    // L'outil n'est plus dans la pilule vectorielle de droite.
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-vector-tools')),
        matching: find.byKey(const ValueKey('rail-tool-nodes')),
      ),
      findsNothing,
    );
    // Il est dans la pilule gauche, juste sous Disposition.
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-primary-tools')),
        matching: find.byKey(const ValueKey('rail-tool-nodes')),
      ),
      findsOneWidget,
    );
    final arrangeTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-tool-arrange')))
        .dy;
    final nodesTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-tool-nodes')))
        .dy;
    final selectTop = tester
        .getTopLeft(find.byKey(const ValueKey('rail-tool-select')))
        .dy;
    expect(nodesTop, greaterThan(arrangeTop));
    expect(nodesTop, lessThan(selectTop));

    await tester.tap(find.byKey(const ValueKey('rail-tool-nodes')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'nodes');
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      find.byKey(const ValueKey('control-toggle-tool:nodes-showHandles')),
      findsOneWidget,
    );
    expect(
      find.byKey(const ValueKey('control-toggle-tool:nodes-rubberBand')),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('vector-node-delete')), findsOneWidget);
    expect(find.byKey(const ValueKey('vector-node-add')), findsOneWidget);
    expect(find.byKey(const ValueKey('vector-boolean-union')), findsOneWidget);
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
    expect(find.byType(BottomToolPill), findsNothing);

    // La Main referme aussi un panneau non lié à un outil.
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('rail-tool-hand')));
    await tester.pumpAndSettle();
    expect(find.byType(AdjustmentsPanel), findsNothing);
    expect(find.byType(BottomToolPill), findsNothing);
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

    final toolsPill = find.byKey(const ValueKey('rail-pill-image-tools'));
    final scrollable = find.descendant(
      of: toolsPill,
      matching: find.byType(Scrollable),
    );
    await tester.scrollUntilVisible(
      find.byKey(const ValueKey('rail-tool-warp')),
      120,
      scrollable: scrollable,
    );
    await tester.pumpAndSettle();
    final before = tester.state<ScrollableState>(scrollable).position.pixels;
    expect(before, greaterThan(0));

    // Sélectionner l'outil (ouverture du panneau) ne remonte pas la liste.
    await tester.tap(find.byKey(const ValueKey('rail-tool-warp')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'warp');
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(
      tester.state<ScrollableState>(scrollable).position.pixels,
      closeTo(before, 0.5),
    );

    // Second clic (fermeture du panneau) : la position reste inchangée.
    await tester.tap(find.byKey(const ValueKey('rail-tool-warp')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(
      tester.state<ScrollableState>(scrollable).position.pixels,
      closeTo(before, 0.5),
    );
  });


  testWidgets('le panneau Pinceau expose préréglages et personnalisation', (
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

    // Le panneau Pinceau contient les pinceaux préconfigurés.
    expect(find.byKey(const ValueKey('brush-preset-Douce ronde')), findsOneWidget);
    expect(find.byKey(const ValueKey('brush-preset-Ronde nette')), findsOneWidget);
    expect(find.byKey(const ValueKey('brush-preset-Aquarelle')), findsOneWidget);

    // Choisir un préréglage configure réellement l'outil Pinceau.
    await tester.tap(find.byKey(const ValueKey('brush-preset-Douce ronde')));
    await tester.pumpAndSettle();
    final brushTool = catalog.tools.firstWhere((tool) => tool.id == 'brush');
    double value(String id) => session
        .numberValue(
          'tool:brush',
          brushTool.options.firstWhere((option) => option.id == id),
        )
        .toDouble();
    expect(value('size'), 80);
    expect(value('hardness'), closeTo(0.1, 0.001));
    expect(value('opacity'), 1);
    expect(value('flow'), closeTo(0.8, 0.001));
    expect(value('spacing'), closeTo(0.08, 0.001));

    // La personnalisation est proposée en bas du panneau.
    final panelScrollable = find.descendant(
      of: find.byType(ToolSettingsPanel),
      matching: find.byWidgetPredicate(
        (widget) =>
            widget is Scrollable && widget.axisDirection == AxisDirection.down,
      ),
    );
    await tester.scrollUntilVisible(
      find.byKey(const ValueKey('brush-customize')),
      200,
      scrollable: panelScrollable,
    );
    expect(find.byKey(const ValueKey('brush-customize')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('control-slider-tool:brush-size')),
      findsOneWidget,
    );

    // La bibliothèque de formes n'est plus un panneau séparé : elle vit dans
    // l'outil Forme de la barre d'outils de droite.
    await tester.tap(find.byKey(const ValueKey('editor-more-button')));
    await tester.pumpAndSettle();
    expect(find.text('Bibliothèque de formes'), findsNothing);
    expect(find.text('Règles'), findsOneWidget);
    expect(find.text('Grille'), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('rail-tool-shape')));
    await tester.pumpAndSettle();
    expect(find.byType(ToolSettingsPanel), findsOneWidget);
    expect(find.byKey(const ValueKey('shape-presets')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('shape-preset-Rectangle')),
      findsOneWidget,
    );
    expect(
      find.byKey(const ValueKey('control-slider-tool:shape-strokeWidth')),
      findsOneWidget,
    );
  });


  testWidgets('le panneau Effets s\'ouvre à droite depuis la pilule images', (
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

    await tester.tap(find.byKey(const ValueKey('rail-panel-Effets')));
    await tester.pumpAndSettle();
    expect(find.byType(EffectsPanel), findsOneWidget);
    expect(tester.getCenter(find.byType(EffectsPanel)).dx, greaterThan(600));
    expect(find.byType(ToolSettingsPanel), findsNothing);
  });

  testWidgets(
    'retour en pastille au-dessus du rail gauche et document centré sous le header',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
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

      final backPill = find.byKey(const ValueKey('editor-back-pill'));
      final layersPill = find.byKey(const ValueKey('editor-layers-pill'));
      expect(backPill, findsOneWidget);
      expect(layersPill, findsOneWidget);
      expect(find.byTooltip('Retour aux documents'), findsOneWidget);
      final backRect = tester.getRect(backPill);
      final layersRect = tester.getRect(layersPill);
      expect(backRect.left, lessThan(100));
      expect(backRect.width, 46);
      expect(backRect.top, lessThan(50), reason: 'pastilles accrochées en haut');
      expect(layersRect.left, closeTo(backRect.right + 6, 0.5));
      expect(layersRect.top, closeTo(backRect.top, 0.5));
      expect(
        find.descendant(
          of: layersPill,
          matching: find.byKey(const ValueKey('rail-panel-Calques')),
        ),
        findsOneWidget,
      );

      final docPill = find.byKey(const ValueKey('editor-document-pill'));
      expect(docPill, findsOneWidget);
      final docRect = tester.getRect(docPill);
      expect(docRect.center.dx, closeTo(215, 1.5));
      expect(docRect.top, lessThan(50));
      expect(
        find.descendant(
          of: docPill,
          matching: find.text('Painted Hills'),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: docPill,
          matching: find.textContaining('5472 × 2736 px'),
        ),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'annuler est une pastille sous le header ; appui long ouvre l\'historique',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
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

      expect(find.byTooltip('Rétablir'), findsNothing);
      final undoPill = find.byKey(const ValueKey('editor-undo-pill'));
      final undoButton = find.byKey(const ValueKey('editor-undo-button'));
      final moreButton = find.byKey(const ValueKey('editor-more-button'));
      final zoomChip = find.byKey(const ValueKey('editor-zoom-chip'));
      expect(undoPill, findsOneWidget);
      expect(moreButton, findsOneWidget);
      expect(zoomChip, findsOneWidget);
      expect(
        find.descendant(of: undoPill, matching: zoomChip),
        findsOneWidget,
      );
      final rect = tester.getRect(undoPill);
      expect(rect.top, lessThan(50));
      expect(rect.width, greaterThan(46));
      expect(rect.right, lessThanOrEqualTo(430));
      expect(
        find.descendant(
          of: undoPill,
          matching: find.byKey(const ValueKey('editor-undo-button')),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(of: undoPill, matching: moreButton),
        findsOneWidget,
      );
      // Les trois boutons de la pastille ont la taille standard des boutons
      // de pilule (46 × 40) ; le zoom n'a pas de fond décoré.
      final standardButtonSize = tester.getSize(
        find.byKey(const ValueKey('rail-tool-hand')),
      );
      expect(tester.getSize(undoButton), standardButtonSize);
      expect(tester.getSize(moreButton), standardButtonSize);
      expect(tester.getSize(zoomChip), standardButtonSize);
      expect(
        find.descendant(
          of: zoomChip,
          matching: find.byType(DecoratedBox),
        ),
        findsNothing,
      );
      final undoCenter = tester.getCenter(undoButton);
      final zoomCenter = tester.getCenter(zoomChip);
      final moreCenter = tester.getCenter(moreButton);
      expect((undoCenter.dy - moreCenter.dy).abs(), lessThan(1));
      expect((zoomCenter.dy - moreCenter.dy).abs(), lessThan(1));
      expect(undoCenter.dx, lessThan(zoomCenter.dx));
      expect(zoomCenter.dx, lessThan(moreCenter.dx));

      final before = session.historyIndex;
      await tester.longPress(undoButton);
      await tester.pumpAndSettle();
      expect(find.byType(HistoryPanel), findsOneWidget);
      expect(session.historyIndex, before);
      await tester.tap(find.byTooltip('Fermer'));
      await tester.pumpAndSettle();
      expect(find.byType(HistoryPanel), findsNothing);

      await tester.tap(undoButton);
      await tester.pumpAndSettle();
      expect(session.historyIndex, before - 1);

      // L'entrée Historique a quitté le menu Plus.
      await tester.tap(find.byKey(const ValueKey('editor-more-button')));
      await tester.pumpAndSettle();
      expect(find.text('Historique'), findsNothing);
      expect(find.text('Exporter le document'), findsOneWidget);
    },
  );

  testWidgets(
    'les groupes de pilules gauche et droite sont centrés verticalement sous le header',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 1400);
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

      // Zone de contenu sous la rangée de pastilles d'en-tête : de y=62 à
      // y=1392 sur cet écran sans barre système.
      const contentCenter = (62.0 + 1392.0) / 2;

      final leftTop = tester
          .getTopLeft(find.byKey(const ValueKey('rail-pill-primary-tools')))
          .dy;
      final leftBottom = tester
          .getBottomLeft(find.byKey(const ValueKey('rail-pill-lower-tools')))
          .dy;
      expect((leftTop + leftBottom) / 2, closeTo(contentCenter, 1.5));

      final rightTop = tester
          .getTopLeft(find.byKey(const ValueKey('rail-pill-text-tools')))
          .dy;
      final rightBottom = tester
          .getBottomLeft(find.byKey(const ValueKey('rail-pill-image-tools')))
          .dy;
      expect((rightTop + rightBottom) / 2, closeTo(contentCenter, 1.5));
    },
  );
}
