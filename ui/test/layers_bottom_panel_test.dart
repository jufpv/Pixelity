import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/layers_bottom_panel.dart';
import 'package:pixelity/features/editor/panels/layers_panel.dart';

import 'support/mock_session.dart';

void main() {
  testWidgets('panneau dédié : en-tête permanent, clic et glissement', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(800, 600);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-bg');
    final expandedChanges = <bool>[];
    var addCalls = 0;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Align(
            alignment: Alignment.bottomLeft,
            child: SizedBox(
              width: 360,
              child: LayersBottomPanel(
                session: session,
                onAddLayer: () => addCalls++,
                onExpandedChanged: expandedChanges.add,
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    // En-tête permanent et replié par défaut.
    expect(find.byKey(const ValueKey('layers-bottom-header')), findsOneWidget);
    expect(find.text('Calques'), findsOneWidget);
    expect(find.textContaining('l-bg'), findsNothing);
    expect(find.byType(LayersPanel), findsNothing);
    expect(find.byKey(const ValueKey('layers-bottom-title')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('layers-bottom-mode-slider')),
      findsOneWidget,
    );
    // Plus de flèche animée à gauche de la pillule.
    expect(find.byKey(const ValueKey('layers-bottom-chevron')), findsNothing);
    // Replié : aucun des deux boutons n'est sélectionné.
    expect(
      find.byKey(const ValueKey('layers-bottom-mode-selection')),
      findsNothing,
    );
    expect(
      tester
          .widget<Text>(find.byKey(const ValueKey('layers-bottom-title')))
          .style
          ?.color,
      Pal.text,
    );
    expect(
      find.byKey(const ValueKey('layers-bottom-action-bar')),
      findsNothing,
    );
    // Replié, le panneau a la hauteur et le rayon d'une pilule d'outil.
    final panelFinder = find.byKey(const ValueKey('layers-bottom-panel'));
    expect(tester.getSize(panelFinder).height, closeTo(46, 0.5));
    expect(tester.widget<GlassPanel>(panelFinder).radius, 23);

    // Clic : le corps se déroule au-dessus de l'en-tête, qui reste en bas.
    final headerBefore = tester.getRect(
      find.byKey(const ValueKey('layers-bottom-header')),
    );
    await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
    await tester.pumpAndSettle();
    expect(find.byType(LayersPanel), findsOneWidget);
    expect(
      find.byKey(const ValueKey('layers-bottom-mode-selection')),
      findsOneWidget,
    );
    expect(expandedChanges, [true]);
    expect(tester.widget<GlassPanel>(panelFinder).radius, 23);
    final headerAfter = tester.getRect(
      find.byKey(const ValueKey('layers-bottom-header')),
    );
    expect(headerBefore.height, closeTo(46, 0.5));
    expect(headerAfter.height, closeTo(46, 0.5));
    expect(headerAfter, headerBefore, reason: 'en-tête immobile en bas');
    final body = tester.getRect(
      find.byKey(const ValueKey('layers-bottom-body')),
    );
    expect(body.bottom, lessThanOrEqualTo(headerBefore.top));
    final actionBar = find.byKey(const ValueKey('layers-bottom-action-bar'));
    expect(actionBar, findsOneWidget);
    expect(
      tester.getRect(actionBar).bottom,
      lessThanOrEqualTo(tester.getRect(find.byType(LayersPanel)).top + 0.5),
    );
    expect(
      find.descendant(of: actionBar, matching: find.byType(Text)),
      findsNothing,
      reason: 'la barre d\'action est uniquement composée d\'icônes',
    );
    final actionsRect = tester.getRect(actionBar);
    final multiRect = tester.getRect(
      find.byKey(const ValueKey('layers-bottom-multi-select')),
    );
    final addRect = tester.getRect(
      find.byKey(const ValueKey('layers-bottom-add')),
    );
    expect(multiRect.center.dx, lessThan(actionsRect.center.dx));
    expect(addRect.center.dx, greaterThan(actionsRect.center.dx));
    for (final key in const [
      'layers-bottom-multi-select',
      'layers-bottom-add',
    ]) {
      final button = find.byKey(ValueKey(key));
      expect(button, findsOneWidget, reason: key);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('layers-bottom-header')),
          matching: button,
        ),
        findsNothing,
        reason: '$key doit être déplacé dans la barre d\'action',
      );
    }

    // Glissement vers le bas : le panneau se replie.
    await tester.drag(
      find.byKey(const ValueKey('layers-bottom-header')),
      const Offset(0, 60),
    );
    await tester.pumpAndSettle();
    expect(find.byType(LayersPanel), findsNothing);
    expect(expandedChanges, [true, false]);

    // Glissement vers le haut : le panneau se redéploie.
    await tester.drag(
      find.byKey(const ValueKey('layers-bottom-header')),
      const Offset(0, -60),
    );
    await tester.pumpAndSettle();
    expect(find.byType(LayersPanel), findsOneWidget);
    expect(expandedChanges, [true, false, true]);

    // Le « + » de l'en-tête ajoute un calque sans replier le panneau.
    await tester.tap(find.byKey(const ValueKey('layers-bottom-add')));
    await tester.pumpAndSettle();
    expect(addCalls, 1);
    expect(find.byType(LayersPanel), findsOneWidget);
    // En-tête simplifié : aucun séparateur entre la liste et l'en-tête.
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('layers-bottom-panel')),
        matching: find.byType(Divider),
      ),
      findsNothing,
    );
  });

  testWidgets(
    'le slider du panneau bascule entre Calques et Propriétés du calque',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Align(
              alignment: Alignment.bottomLeft,
              child: SizedBox(
                width: 360,
                child: LayersBottomPanel(
                  session: session,
                  initiallyExpanded: true,
                  propertiesContent: const SizedBox(
                    key: ValueKey('test-properties-content'),
                    height: 42,
                  ),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Calques'), findsOneWidget);
      expect(find.text('Propriétés'), findsOneWidget);
      expect(find.byType(LayersPanel), findsOneWidget);
      expect(
        find.byKey(const ValueKey('layers-bottom-action-bar')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('layers-bottom-properties-empty')),
        findsNothing,
      );
      final panelWidth = tester
          .getSize(find.byKey(const ValueKey('layers-bottom-panel')))
          .width;
      final slider = find.byKey(const ValueKey('layers-bottom-mode-slider'));
      expect(tester.getSize(slider).width, greaterThan(panelWidth - 80));
      expect(
        find.descendant(of: slider, matching: find.byType(Icon)),
        findsNothing,
        reason: 'le grand switch affiche uniquement du texte',
      );

      await tester.tap(
        find.byKey(const ValueKey('layers-bottom-tab-properties')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsNothing);
      expect(
        find.byKey(const ValueKey('layers-bottom-action-bar')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('test-properties-content')),
        findsOneWidget,
      );

      // Revenir aux calques.
      await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
      await tester.pumpAndSettle();
      expect(find.text('Calques'), findsOneWidget);
      expect(find.byType(LayersPanel), findsOneWidget);
      expect(
        find.byKey(const ValueKey('test-properties-content')),
        findsNothing,
      );

      // Replier puis choisir Propriétés depuis l'en-tête ouvre le panneau.
      await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsNothing);
      await tester.tap(
        find.byKey(const ValueKey('layers-bottom-tab-properties')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsNothing);
      expect(
        find.byKey(const ValueKey('test-properties-content')),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'le bouton de sélection multiple dans la barre d\'action active le choix multiple',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-title');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Align(
              alignment: Alignment.bottomLeft,
              child: SizedBox(
                width: 360,
                child: LayersBottomPanel(
                  session: session,
                  initiallyExpanded: true,
                  onAddLayer: () {},
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final multiButton = find.byKey(
        const ValueKey('layers-bottom-multi-select'),
      );
      final addButton = find.byKey(const ValueKey('layers-bottom-add'));
      expect(multiButton, findsOneWidget);
      expect(addButton, findsOneWidget);
      final multiRect = tester.getRect(multiButton);
      final addRect = tester.getRect(addButton);
      expect(multiRect.right, lessThanOrEqualTo(addRect.left));
      expect(multiRect.center.dy, closeTo(addRect.center.dy, 0.5));

      Future<void> tapLayer(String id) async {
        final tile = find.byKey(ValueKey('layer-tile-$id'));
        await tester.ensureVisible(tile);
        await tester.pumpAndSettle();
        await tester.tap(tile);
        await tester.pumpAndSettle();
      }

      await tester.tap(multiButton);
      await tester.pumpAndSettle();
      await tapLayer('l-bg');
      expect(session.selectedLayerIds, {'l-title', 'l-bg'});
      await tapLayer('l-bg');
      expect(session.selectedLayerIds, {'l-title'});

      // Un appui sur un groupe ajoute puis retire tous ses enfants visibles.
      await tapLayer('l-group');
      expect(session.selectedLayerIds, {'l-title', 'l-adjust', 'l-cutout'});
      await tapLayer('l-group');
      expect(session.selectedLayerIds, {'l-title'});

      // Un calque masqué est exclu de la sélection multiple.
      session.toggleLayerVisibility('l-bg');
      await tester.pumpAndSettle();
      await tapLayer('l-bg');
      expect(session.selectedLayerIds, {'l-title'});
      session.toggleLayerVisibility('l-bg');
      await tester.pumpAndSettle();

      // Désactiver le mode revient à la sélection simple par appui.
      await tester.tap(multiButton);
      await tester.pumpAndSettle();
      await tapLayer('l-bg');
      expect(session.selectedLayerIds, {'l-bg'});
    },
  );

  testWidgets(
    'le switch de visibilité se met à jour pour un calque non sélectionné',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-title');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Align(
              alignment: Alignment.bottomLeft,
              child: SizedBox(
                width: 360,
                child: LayersBottomPanel(
                  session: session,
                  initiallyExpanded: true,
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      String toggleLabel(String id) {
        final tooltip = tester.widget<Tooltip>(
          find.ancestor(
            of: find.byKey(ValueKey('layer-visibility-$id')),
            matching: find.byType(Tooltip),
          ),
        );
        return tooltip.message!;
      }

      expect(session.selectedLayer?.id, 'l-title');
      expect(toggleLabel('l-bg'), 'Masquer');
      session.toggleLayerVisibility('l-bg');
      await tester.pumpAndSettle();
      expect(session.selectedLayer?.id, 'l-title');
      expect(toggleLabel('l-bg'), 'Afficher');
      session.toggleLayerVisibility('l-bg');
      await tester.pumpAndSettle();
      expect(toggleLabel('l-bg'), 'Masquer');
    },
  );

  testWidgets(
    'grand écran : panneau Calques ancré en bas à droite, largeur bornée',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('draw');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final panel = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );
      expect(panel.right, closeTo(1200 - 8, 0.5));
      expect(panel.width, closeTo(300, 0.5));
      expect(panel.bottom, closeTo(900 - 8, 0.5));
      final rail = tester.getRect(find.byKey(const ValueKey('editor-rail')));
      expect(rail.left, closeTo(8, 0.5));
      expect(panel.left, greaterThan(rail.right));

      // Visible aussi pour un outil autre que Sélection de calque.
      expect(
        find.byKey(const ValueKey('layers-bottom-header')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'téléphone paysage : panneau ancré à droite, largeur bornée et zone sûre',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(844, 390);
      tester.view.padding = const FakeViewPadding(
        left: 44,
        right: 44,
        top: 24,
        bottom: 20,
      );
      tester.view.viewPadding = const FakeViewPadding(
        left: 44,
        right: 44,
        top: 24,
        bottom: 20,
      );
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('layerSelect');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final panel = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );
      final rail = tester.getRect(find.byKey(const ValueKey('editor-rail')));
      expect(panel.right, closeTo(844 - 44 - 8, 0.5));
      expect(panel.width, closeTo(300, 0.5));
      expect(panel.bottom, closeTo(390 - 20 - 8, 0.5));
      expect(rail.left, closeTo(44 + 8, 0.5));
      expect(panel.left, greaterThan(rail.right));
      expect(panel.top, greaterThan(rail.top));

      await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'la pillule elle-même n’est pas cliquable, seuls les deux boutons le sont',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Align(
              alignment: Alignment.bottomLeft,
              child: SizedBox(
                width: 300,
                child: LayersBottomPanel(session: session),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final header = tester.getRect(
        find.byKey(const ValueKey('layers-bottom-header')),
      );
      // Marges gauche/droite et haute/basse de la pillule, hors boutons.
      for (final point in [
        Offset(header.left + 3, header.center.dy),
        Offset(header.right - 3, header.center.dy),
        Offset(header.center.dx, header.top + 3),
        Offset(header.center.dx, header.bottom - 3),
      ]) {
        await tester.tapAt(point);
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey('layers-bottom-body-collapsed')),
          findsOneWidget,
        );
        expect(find.byType(LayersPanel), findsNothing);
      }

      // Seul un des deux boutons ouvre le panneau.
      await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsOneWidget);

      for (final point in [
        Offset(header.left + 3, header.center.dy),
        Offset(header.right - 3, header.center.dy),
        Offset(header.center.dx, header.top + 3),
        Offset(header.center.dx, header.bottom - 3),
      ]) {
        await tester.tapAt(point);
        await tester.pumpAndSettle();
        expect(find.byType(LayersPanel), findsOneWidget);
      }
    },
  );

  testWidgets(
    'sans propriétés, le bouton Propriétés est automatiquement désélectionné et grisé',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      const propertiesKey = ValueKey('test-properties-content');
      Widget build({Widget? propertiesContent}) => MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Align(
            alignment: Alignment.bottomLeft,
            child: SizedBox(
              width: 300,
              child: LayersBottomPanel(
                session: session,
                propertiesContent: propertiesContent,
              ),
            ),
          ),
        ),
      );

      await tester.pumpWidget(build());
      await tester.pumpAndSettle();

      // Aucune propriété : texte grisé et clic sans effet.
      expect(
        tester.widget<Text>(find.text('Propriétés')).style?.color,
        Pal.textFaint,
      );
      expect(tester.widget<Text>(find.text('Calques')).style?.color, Pal.text);
      await tester.tap(
        find.byKey(const ValueKey('layers-bottom-tab-properties')),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('layers-bottom-body-collapsed')),
        findsOneWidget,
      );
      expect(find.byType(LayersPanel), findsNothing);

      // Des propriétés deviennent disponibles : le bouton redevient actif.
      await tester.pumpWidget(
        build(
          propertiesContent: const SizedBox(key: propertiesKey, height: 42),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        tester.widget<Text>(find.text('Propriétés')).style?.color,
        Pal.text,
      );
      await tester.tap(
        find.byKey(const ValueKey('layers-bottom-tab-properties')),
      );
      await tester.pumpAndSettle();
      expect(find.byKey(propertiesKey), findsOneWidget);

      // Les propriétés disparaissent : désélection automatique au profit des
      // calques, bouton Propriétés grisé.
      await tester.pumpWidget(build());
      await tester.pumpAndSettle();
      expect(
        tester.widget<Text>(find.text('Propriétés')).style?.color,
        Pal.textFaint,
      );
      expect(find.byKey(propertiesKey), findsNothing);
      expect(find.byType(LayersPanel), findsOneWidget);
      final selection = tester.getRect(
        find.byKey(const ValueKey('layers-bottom-mode-selection')),
      );
      final layersTab = tester.getRect(
        find.byKey(const ValueKey('layers-bottom-tab-layers')),
      );
      expect(selection.center.dx, closeTo(layersTab.center.dx, 0.5));
    },
  );
  testWidgets(
    'la sélection de l’en-tête a des marges haut/bas égales à la marge droite',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Align(
              alignment: Alignment.bottomLeft,
              child: SizedBox(
                width: 300,
                child: LayersBottomPanel(
                  session: session,
                  propertiesContent: const SizedBox(
                    key: ValueKey('test-properties-content'),
                  ),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Onglet Propriétés sélectionné : la sélection occupe la moitié droite.
      await tester.tap(
        find.byKey(const ValueKey('layers-bottom-tab-properties')),
      );
      await tester.pumpAndSettle();

      final panel = tester.getRect(
        find.byKey(const ValueKey('layers-bottom-panel')),
      );
      final selection = tester.getRect(
        find.byKey(const ValueKey('layers-bottom-mode-selection')),
      );
      final rightMargin = panel.right - selection.right;
      final topMargin = selection.top - panel.top;
      final bottomMargin = panel.bottom - selection.bottom;
      expect(selection.height, closeTo(30, 0.5));
      expect(rightMargin, closeTo(8, 0.5));
      expect(topMargin, closeTo(rightMargin, 0.5));
      expect(bottomMargin, closeTo(rightMargin, 0.5));

      // Les deux boutons ont exactement la taille de la sélection : l'onde
      // de clic (InkWell) ne déborde ni en hauteur ni en largeur.
      final layersTab = tester.getRect(
        find.byKey(const ValueKey('layers-bottom-tab-layers')),
      );
      final propertiesTab = tester.getRect(
        find.byKey(const ValueKey('layers-bottom-tab-properties')),
      );
      for (final tab in [layersTab, propertiesTab]) {
        expect(tab.height, closeTo(selection.height, 0.5));
        expect(tab.width, closeTo(selection.width, 0.5));
        expect(tab.top, closeTo(selection.top, 0.5));
        expect(tab.bottom, closeTo(selection.bottom, 0.5));
      }
      expect(propertiesTab.left, closeTo(selection.left, 0.5));
      expect(propertiesTab.right, closeTo(selection.right, 0.5));
    },
  );

  testWidgets(
    'le panneau Calques/Propriétés respecte sa largeur maximale sur petit écran',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(420, 800);
      addTearDown(tester.view.reset);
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
      final panel = find.byKey(const ValueKey('layers-bottom-panel'));
      expect(panel, findsOneWidget);
      // Écran de 420 px (< 700) : la largeur reste plafonnée à 300 px.
      expect(tester.getSize(panel).width, closeTo(300, 0.5));

      // Sur un écran encore plus étroit, la largeur reste bornée par l'espace
      // disponible entre le rail gauche et le bord droit.
      tester.view.physicalSize = const Size(340, 800);
      await tester.pumpAndSettle();
      final available = 340 - (8 + 46 + 6) - 8;
      expect(tester.getSize(panel).width, closeTo(available.toDouble(), 0.5));
    },
  );
}
