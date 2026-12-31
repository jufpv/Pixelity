import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/layers_panel.dart';
import 'package:pixelity/features/editor/sidebar_groups.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('les calques se réorganisent par appui long, sans flèches', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(360, 700);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: SizedBox(
            width: 320,
            child: ListenableBuilder(
              listenable: session,
              builder: (_, _) => LayersPanel(session: session),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    // Les boutons Monter/Descendre ont disparu du pied du panneau.
    expect(find.byTooltip('Monter'), findsNothing);
    expect(find.byTooltip('Descendre'), findsNothing);
    expect(find.byIcon(Icons.arrow_upward), findsNothing);
    expect(find.byIcon(Icons.arrow_downward), findsNothing);
    // Masque et verrouillage restent dans le menu contextuel ; le « + »
    // d'ajout vit dans l'en-tête du panneau bas, plus dans la liste.
    expect(find.byTooltip('Ajouter un masque'), findsNothing);
    expect(find.byTooltip('Verrouiller'), findsNothing);
    expect(
      find.descendant(
        of: find.byType(LayersPanel),
        matching: find.byTooltip('Nouveau calque'),
      ),
      findsNothing,
    );
    expect(
      find.descendant(
        of: find.byType(LayersPanel),
        matching: find.byKey(const ValueKey('layer-add-button')),
      ),
      findsNothing,
    );

    // La barre du haut du panneau Calques a été supprimée.
    expect(find.text('Calques'), findsNothing);
    expect(find.byTooltip('Nouveau groupe'), findsNothing);
    expect(find.byKey(const ValueKey('panel-close-button')), findsNothing);

    expect(session.layers.first.id, 'l-title');
    expect(session.layers[1].id, 'l-bg');
    final firstTile = find.byKey(const ValueKey('layer-item-l-title'));
    expect(firstTile, findsOneWidget);

    // Appui long puis glissement vers le bas : le calque est déplacé dans
    // la pile.
    final gesture = await tester.startGesture(tester.getCenter(firstTile));
    await tester.pump(const Duration(milliseconds: 700));
    await gesture.moveBy(const Offset(0, 140));
    await tester.pump(const Duration(milliseconds: 200));
    await gesture.up();
    await tester.pumpAndSettle();

    expect(session.layers.first.id, 'l-bg');
    expect(session.layers.indexWhere((l) => l.id == 'l-title'), greaterThan(0));
  });

  testWidgets('le bouton d\'un groupe replie et redéploie ses descendants', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(360, 700);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-title');
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: SizedBox(
            width: 320,
            child: ListenableBuilder(
              listenable: session,
              builder: (_, _) => LayersPanel(session: session),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(const ValueKey('layer-tile-l-group')), findsOneWidget);
    expect(find.byKey(const ValueKey('layer-tile-l-cutout')), findsOneWidget);
    expect(find.byKey(const ValueKey('layer-tile-l-adjust')), findsOneWidget);
    // Le groupe déployé et ses descendants tiennent dans une seule boîte.
    final groupBox = find.byKey(const ValueKey('layer-group-box-l-group'));
    expect(groupBox, findsOneWidget);
    for (final id in const ['l-group', 'l-cutout', 'l-adjust']) {
      expect(
        find.descendant(
          of: groupBox,
          matching: find.byKey(ValueKey('layer-tile-$id')),
        ),
        findsOneWidget,
        reason: id,
      );
    }

    await tester.tap(find.byKey(const ValueKey('layer-group-toggle-l-group')));
    await tester.pumpAndSettle();
    expect(
      session.layers.firstWhere((l) => l.id == 'l-group').expanded,
      isFalse,
    );
    expect(find.byKey(const ValueKey('layer-tile-l-group')), findsOneWidget);
    expect(groupBox, findsNothing);
    expect(find.byKey(const ValueKey('layer-tile-l-cutout')), findsNothing);
    expect(find.byKey(const ValueKey('layer-tile-l-adjust')), findsNothing);
    expect(
      session.selectedLayer?.id,
      'l-title',
      reason: 'le clic sur la flèche ne sélectionne pas le groupe',
    );

    await tester.tap(find.byKey(const ValueKey('layer-group-toggle-l-group')));
    await tester.pumpAndSettle();
    expect(
      session.layers.firstWhere((l) => l.id == 'l-group').expanded,
      isTrue,
    );
    expect(
      find.byKey(const ValueKey('layer-group-box-l-group')),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('layer-tile-l-cutout')), findsOneWidget);
    expect(find.byKey(const ValueKey('layer-tile-l-adjust')), findsOneWidget);
  });

  testWidgets('le glissement ne pose aucun fond Material sombre sur la ligne', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: SizedBox(width: 320, child: LayersPanel(session: session)),
        ),
      ),
    );
    await tester.pumpAndSettle();
    final list = tester.widget<ReorderableListView>(
      find.byType(ReorderableListView),
    );
    const child = SizedBox(key: ValueKey('drag-proxy-test'));
    final decorated = list.proxyDecorator!(
      child,
      0,
      const AlwaysStoppedAnimation<double>(1.0),
    );
    expect(
      identical(decorated, child),
      isTrue,
      reason: 'le proxy de glissement garde exactement la ligne, sans fond',
    );
  });

  testWidgets(
    'la zone de scroll des calques ne prend que leur hauteur et laisse passer les gestes vides',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 700);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      var backgroundTaps = 0;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Stack(
              children: [
                Positioned.fill(
                  child: GestureDetector(
                    key: const ValueKey('layers-test-background'),
                    behavior: HitTestBehavior.opaque,
                    onTap: () => backgroundTaps++,
                    child: const ColoredBox(color: Colors.black),
                  ),
                ),
                Align(
                  alignment: Alignment.centerLeft,
                  child: SizedBox(
                    width: 260,
                    height: 600,
                    child: LayersSidebar(session: session),
                  ),
                ),
              ],
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final sidebarRect = tester.getRect(find.byType(LayersSidebar));
      final scrollRect = tester.getRect(
        find.descendant(
          of: find.byType(LayersSidebar),
          matching: find.byType(SingleChildScrollView),
        ),
      );
      // La zone scrollable est centrée verticalement et plus courte que la
      // sidebar tant que les calques tiennent à l'écran.
      expect(scrollRect.height, lessThan(sidebarRect.height * 0.8));
      expect(scrollRect.center.dy, closeTo(sidebarRect.center.dy, 1));

      // Un appui dans la zone vide au-dessus des calques atteint le canevas.
      final topEmpty = Offset(scrollRect.center.dx, sidebarRect.top + 20);
      await tester.tapAt(topEmpty);
      await tester.pumpAndSettle();
      expect(backgroundTaps, 1);

      // Un appui dans la zone vide sous les calques atteint aussi le canevas.
      final bottomEmpty = Offset(scrollRect.center.dx, sidebarRect.bottom - 20);
      await tester.tapAt(bottomEmpty);
      await tester.pumpAndSettle();
      expect(backgroundTaps, 2);

      // Un appui sur un calque reste capté par sa ligne.
      await tester.tap(find.byKey(const ValueKey('layer-tile-l-bg')));
      await tester.pumpAndSettle();
      expect(session.selectedLayer?.id, 'l-bg');
      expect(backgroundTaps, 2);
    },
  );

  testWidgets(
    'les calques sont déployés dans le panneau bas dédié sur grand écran',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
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

      // L'en-tête est visible en bas à droite ; le corps se déploie au clic.
      expect(
        find.byKey(const ValueKey('layers-bottom-header')),
        findsOneWidget,
      );
      expect(find.byType(LayersPanel), findsNothing);
      await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsOneWidget);

      final layersZone = find.byKey(const ValueKey('layers-bottom-panel'));
      final rect = tester.getRect(layersZone);
      expect(rect.right, closeTo(1200 - 8, 0.5));
      expect(rect.width, closeTo(300, 0.5));
      expect(rect.bottom, closeTo(900 - 8, 0.5));
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('layers-bottom-body')),
          matching: find.byType(LayersPanel),
        ),
        findsOneWidget,
      );
      // Aucun ShaderMask ancêtre ne casse le BackdropFilter des lignes.
      expect(
        find.ancestor(
          of: find.descendant(
            of: layersZone,
            matching: find.byType(BackdropFilter),
          ),
          matching: find.byType(ShaderMask),
        ),
        findsNothing,
      );
      final rowGlass = tester.widgetList<GlassPanel>(
        find.descendant(of: layersZone, matching: find.byType(GlassPanel)),
      );
      expect(rowGlass, isNotEmpty);
      for (final glass in rowGlass) {
        if (glass.radius == 12) {
          expect(glass.blur, Pal.pillBlur);
        }
      }

      expect(find.byKey(const ValueKey('editor-layers-pill')), findsNothing);
      expect(find.byKey(const ValueKey('rail-panel-Calques')), findsNothing);
      final addLayerButton = find.byKey(const ValueKey('layers-bottom-add'));
      expect(addLayerButton, findsOneWidget);
      expect(
        find.descendant(of: layersZone, matching: addLayerButton),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byType(LayersPanel),
          matching: find.byKey(const ValueKey('layer-add-button')),
        ),
        findsNothing,
      );

      // La flèche de déroulage d'un groupe est tout à droite et centrée
      // verticalement dans sa ligne.
      final groupTile = find.byKey(const ValueKey('layer-tile-l-group'));
      final groupArrow = find.descendant(
        of: groupTile,
        matching: find.byIcon(Icons.expand_more),
      );
      expect(groupArrow, findsOneWidget);
      final groupTileRect = tester.getRect(groupTile);
      final arrowCenter = tester.getCenter(groupArrow);
      expect(arrowCenter.dx, greaterThan(groupTileRect.right - 30));
      expect(arrowCenter.dy, closeTo(groupTileRect.center.dy, 1));
      expect(
        arrowCenter.dx,
        greaterThan(
          tester
              .getCenter(find.byKey(const ValueKey('layer-thumbnail-l-group')))
              .dx,
        ),
      );

      // Les lignes suivent la structure du panneau de calques : vignette,
      // nom + sous-titre et interrupteur de visibilité, sur toute la largeur.
      final titleTile = find.byKey(const ValueKey('layer-tile-l-title'));
      final bgTile = find.byKey(const ValueKey('layer-tile-l-bg'));
      expect(tester.getSize(titleTile).width, closeTo(284, 1));
      expect(
        tester.getSize(find.byKey(const ValueKey('layer-thumbnail-l-title'))),
        const Size(44, 44),
      );
      expect(
        find.descendant(of: layersZone, matching: find.text('Titre')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('layer-visibility-l-title')),
        findsOneWidget,
      );
      final selectedGlass = tester.widget<GlassPanel>(titleTile);
      final normalGlass = tester.widget<GlassPanel>(bgTile);
      expect(selectedGlass.tint, layerRowSelectedTint);
      expect(normalGlass.tint, layerRowTint);

      final layerCount = session.layers.length;
      await tester.tap(addLayerButton);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('add-layer-type-dialog')),
        findsOneWidget,
      );
      for (final key in const [
        'add-layer-type-pixel',
        'add-layer-type-vector',
        'add-layer-type-text',
        'add-layer-type-divider',
        'add-layer-type-import',
      ]) {
        expect(find.byKey(ValueKey(key)), findsOneWidget);
      }
      expect(find.text('Importer'), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('add-layer-type-pixel')));
      await tester.pumpAndSettle();
      expect(session.layers.length, layerCount + 1);
      expect(session.layers.first.kind, LayerKind.raster);

      await tester.tap(addLayerButton);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('add-layer-type-vector')));
      await tester.pumpAndSettle();
      expect(session.layers.first.kind, LayerKind.vector);

      await tester.tap(addLayerButton);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('add-layer-type-text')));
      await tester.pumpAndSettle();
      expect(session.layers.first.kind, LayerKind.text);
    },
  );
  test(
    'glisser un calque dans un groupe et déplacer un groupe reste cohérent',
    () {
      final session = MockSession();
      addTearDown(session.dispose);

      // Dépose l'arrière-plan juste après l'en-tête du groupe : il devient son
      // premier enfant (profondeur 1).
      session.moveLayer('l-bg', 1);
      expect(session.layers.map((l) => l.id).toList(), [
        'l-title',
        'l-group',
        'l-bg',
        'l-adjust',
        'l-cutout',
      ]);
      expect(session.layers.map((l) => l.depth).toList(), [0, 0, 1, 1, 1]);

      // Déplacer le groupe déplace tout son sous-arbre sans le casser.
      session.moveLayer('l-group', -1);
      expect(session.layers.map((l) => l.id).toList(), [
        'l-group',
        'l-bg',
        'l-adjust',
        'l-cutout',
        'l-title',
      ]);
      expect(session.layers.map((l) => l.depth).toList(), [0, 1, 1, 1, 0]);

      // Sortir un enfant du groupe le remet à la profondeur 0.
      session.moveLayer('l-bg', -1);
      expect(session.layers.map((l) => l.id).toList(), [
        'l-bg',
        'l-group',
        'l-adjust',
        'l-cutout',
        'l-title',
      ]);
      expect(session.layers.map((l) => l.depth).toList(), [0, 0, 1, 1, 0]);
    },
  );

  testWidgets(
    'sélectionner un groupe dans la liste sélectionne normalement ses enfants',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(360, 700);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: SizedBox(
              width: 320,
              child: ListenableBuilder(
                listenable: session,
                builder: (_, _) => LayersPanel(session: session),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const ValueKey('layer-tile-l-group')));
      await tester.pumpAndSettle();
      expect(session.selectedLayerIds, {'l-adjust', 'l-cutout'});
      expect(session.selectedLayerIds.contains('l-group'), isFalse);
      // Le calque raster enfant est choisi comme cible principale des outils.
      expect(session.selectedLayer?.id, 'l-cutout');

      for (final id in const ['l-group', 'l-adjust', 'l-cutout']) {
        final glass = tester.widget<GlassPanel>(
          find.byKey(ValueKey('layer-tile-$id')),
        );
        expect(glass.tint, isNotNull, reason: '$id doit être surligné');
      }
      for (final id in const ['l-title', 'l-bg']) {
        final glass = tester.widget<GlassPanel>(
          find.byKey(ValueKey('layer-tile-$id')),
        );
        expect(
          glass.tint,
          layerRowTint,
          reason: '$id ne doit pas être surligné',
        );
      }

      // Un clic sur un calque déjà sélectionné n'ouvre plus le menu : seul le
      // bouton « … » de la ligne l'ouvre.
      final groupTile = find.byKey(const ValueKey('layer-tile-l-group'));
      await tester.tap(groupTile);
      await tester.pumpAndSettle();
      expect(find.text('Grouper'), findsNothing);
      await tester.tap(find.byKey(const ValueKey('layer-menu-button-l-group')));
      await tester.pumpAndSettle();
      expect(find.text('Grouper'), findsOneWidget);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('layer-menu-name')),
          matching: find.text('Sujet'),
        ),
        findsOneWidget,
      );
      await tester.tapAt(const Offset(5, 5));
      await tester.pumpAndSettle();

      // Un clic sur un enfant d'un groupe sélectionné réduit la sélection à
      // cet enfant sans ouvrir de menu ; un second clic non plus, le bouton
      // « … » ouvre le menu.
      final childTile = find.byKey(const ValueKey('layer-tile-l-cutout'));
      await tester.tap(childTile);
      await tester.pumpAndSettle();
      expect(session.selectedLayerIds, {'l-cutout'});
      expect(session.selectedLayer?.id, 'l-cutout');
      expect(find.text('Grouper'), findsNothing);
      final groupGlass = tester.widget<GlassPanel>(groupTile);
      expect(groupGlass.tint, layerRowTint);
      await tester.tap(childTile);
      await tester.pumpAndSettle();
      expect(find.text('Grouper'), findsNothing);
      await tester.tap(
        find.byKey(const ValueKey('layer-menu-button-l-cutout')),
      );
      await tester.pumpAndSettle();
      expect(find.text('Grouper'), findsOneWidget);
    },
  );

  test('supprimer un groupe supprime tous ses enfants', () {
    final session = MockSession();
    addTearDown(session.dispose);

    // Groupe imbriqué dans « Sujet » : toute la descendance doit partir.
    session.groupLayer('l-cutout');
    expect(session.layers.length, 6);
    session.deleteLayer('l-group');
    expect(session.layers.map((l) => l.id).toList(), ['l-title', 'l-bg']);
    expect(session.selectedLayer?.id, 'l-title');
  });

  testWidgets('un calque vectoriel expose l\'action Fusionner les tracés', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(360, 700);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.addVectorLayer(
      const VectorData(
        shape: ShapeGeometryData(
          kind: 'rectangle',
          x: 10,
          y: 10,
          width: 40,
          height: 40,
        ),
        path: VectorPathData([
          SubpathData(
            nodes: [
              PathNodeData(point: VectorPointData(10, 10)),
              PathNodeData(point: VectorPointData(50, 10)),
              PathNodeData(point: VectorPointData(50, 50)),
              PathNodeData(point: VectorPointData(10, 50)),
            ],
            closed: true,
          ),
          SubpathData(
            nodes: [
              PathNodeData(point: VectorPointData(30, 30)),
              PathNodeData(point: VectorPointData(70, 30)),
              PathNodeData(point: VectorPointData(70, 70)),
              PathNodeData(point: VectorPointData(30, 70)),
            ],
            closed: true,
          ),
        ]),
      ),
      name: 'Formes',
    );
    final layerId = session.selectedLayer!.id;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: SizedBox(
            width: 320,
            child: ListenableBuilder(
              listenable: session,
              builder: (_, _) => LayersPanel(session: session),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(ValueKey('layer-menu-button-$layerId')));
    await tester.pumpAndSettle();
    expect(find.text('Fusionner les tracés'), findsOneWidget);
    await tester.tap(
      find.byKey(const ValueKey('layer-menu-action-mergePaths')),
    );
    await tester.pumpAndSettle();
    expect(session.history.last.label, 'Fusionner les tracés — Formes');
    final layer = session.layers.firstWhere((l) => l.id == layerId);
    expect(layer.vector!.shape, isNull);
  });

  testWidgets(
    'chaque ligne de calque expose Dupliquer, Renommer et Supprimer',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(360, 700);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: SizedBox(
              width: 320,
              child: ListenableBuilder(
                listenable: session,
                builder: (_, _) => LayersPanel(session: session),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Chaque ligne expose un bouton « … » avant l'interrupteur, qui seul
      // ouvre le menu d'actions.
      expect(
        find.byIcon(Icons.more_horiz),
        findsNWidgets(session.layers.length),
      );
      expect(
        find.byTooltip('Options du calque'),
        findsNWidgets(session.layers.length),
      );
      expect(find.byTooltip('Dupliquer'), findsNothing);
      expect(find.byTooltip('Renommer'), findsNothing);
      expect(find.byTooltip('Supprimer'), findsNothing);
      for (final layer in session.layers) {
        final button = find.byKey(ValueKey('layer-menu-button-${layer.id}'));
        final toggle = find.byKey(ValueKey('layer-visibility-${layer.id}'));
        expect(button, findsOneWidget);
        expect(toggle, findsOneWidget);
        expect(
          tester.getCenter(button).dx,
          lessThan(tester.getCenter(toggle).dx),
          reason: 'le « … » doit être à gauche de l\'interrupteur',
        );
      }

      final menu = find.byKey(const ValueKey('layer-tile-l-title'));
      Future<void> openMenu() async {
        await tester.tap(
          find.byKey(const ValueKey('layer-menu-button-l-title')),
        );
        await tester.pumpAndSettle();
      }

      // Un clic sur un autre calque le sélectionne sans ouvrir de menu.
      await tester.tap(find.byKey(const ValueKey('layer-tile-l-bg')));
      await tester.pumpAndSettle();
      expect(session.selectedLayer?.id, 'l-bg');
      expect(find.text('Grouper'), findsNothing);
      // Clic sur l-title : sélection seule.
      await tester.tap(menu);
      await tester.pumpAndSettle();
      expect(session.selectedLayer?.id, 'l-title');
      expect(find.text('Grouper'), findsNothing);
      // Un clic sur le calque déjà sélectionné n'ouvre toujours pas le menu.
      await tester.tap(menu);
      await tester.pumpAndSettle();
      expect(find.text('Grouper'), findsNothing);
      // Le bouton « … » ouvre le menu d'actions.
      await openMenu();
      expect(find.text('Grouper'), findsOneWidget);
      expect(find.text('Dupliquer'), findsOneWidget);
      expect(find.text('Renommer'), findsOneWidget);
      expect(find.text('Supprimer'), findsOneWidget);
      expect(find.text('Masquer'), findsOneWidget);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('layer-menu-name')),
          matching: find.text('Titre'),
        ),
        findsOneWidget,
      );
      expect(find.byTooltip('Masquer'), findsWidgets);
      await tester.tap(
        find.byKey(const ValueKey('layer-menu-action-visibility')),
      );
      await tester.pumpAndSettle();
      expect(session.layers.first.visible, isFalse);
      await openMenu();
      expect(find.text('Afficher'), findsOneWidget);
      await tester.tap(
        find.byKey(const ValueKey('layer-menu-action-visibility')),
      );
      await tester.pumpAndSettle();
      expect(session.layers.first.visible, isTrue);

      // Le réglage du mode de fusion est accessible depuis le menu.
      await openMenu();
      await tester.tap(find.byKey(const ValueKey('layer-menu-action-blend')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('layer-blend-option-Produit')),
        findsOneWidget,
      );
      await tester.tap(
        find.byKey(const ValueKey('layer-blend-option-Produit')),
      );
      await tester.pumpAndSettle();
      expect(session.layers.first.blend, 'Produit');

      // Le réglage de l'opacité est accessible depuis le menu.
      await openMenu();
      await tester.tap(find.byKey(const ValueKey('layer-menu-action-opacity')));
      await tester.pumpAndSettle();
      final slider = find.byKey(const ValueKey('layer-opacity-slider'));
      expect(slider, findsOneWidget);
      tester.widget<Slider>(slider).onChanged!(0.4);
      await tester.pump();
      await tester.tap(find.text('Appliquer'));
      await tester.pumpAndSettle();
      expect(session.layers.first.opacity, closeTo(0.4, 1e-9));

      await openMenu();
      await tester.tap(find.byKey(const ValueKey('layer-menu-action-rename')));
      await tester.pumpAndSettle();
      expect(find.text('Renommer le calque'), findsOneWidget);
      await tester.tap(find.text('Annuler'));
      await tester.pumpAndSettle();

      final count = session.layers.length;
      await openMenu();
      await tester.tap(
        find.byKey(const ValueKey('layer-menu-action-duplicate')),
      );
      await tester.pumpAndSettle();
      expect(session.layers.length, count + 1);

      await openMenu();
      await tester.tap(find.byKey(const ValueKey('layer-menu-action-delete')));
      await tester.pumpAndSettle();
      expect(session.layers.length, count);
    },
  );

  testWidgets('action Grouper crée un groupe et y place le calque', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(360, 700);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: SizedBox(
            width: 320,
            child: ListenableBuilder(
              listenable: session,
              builder: (_, _) => LayersPanel(session: session),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final bgTile = find.byKey(const ValueKey('layer-tile-l-bg'));
    await tester.tap(bgTile);
    await tester.pumpAndSettle();
    expect(session.selectedLayer?.id, 'l-bg');
    expect(find.text('Grouper'), findsNothing);
    await tester.tap(bgTile);
    await tester.pumpAndSettle();
    expect(find.text('Grouper'), findsNothing);
    await tester.tap(find.byKey(const ValueKey('layer-menu-button-l-bg')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('layer-menu-action-group')));
    await tester.pumpAndSettle();

    expect(session.layers.length, 6);
    final group = session.layers[1];
    expect(group.isGroup, isTrue);
    expect(session.selectedLayerIds, {'l-bg'});
    expect(group.name, 'Groupe');
    expect(group.depth, 0);
    expect(session.layers[2].id, 'l-bg');
    expect(session.layers[2].depth, 1);
    expect(session.layers[0].id, 'l-title');
    expect(session.layers[0].depth, 0);
    expect(session.layers[3].id, 'l-group');
    expect(session.layers[3].depth, 0);
    expect(session.layers[4].depth, 1);
    expect(session.layers[5].depth, 1);
    expect(session.selectedLayer?.id, 'l-bg');
  });

  testWidgets(
    'chaque ligne de calque affiche une petite icône de type en haut à gauche',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(360, 900);
      addTearDown(tester.view.reset);
      final session = MockSession();
      addTearDown(session.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: SizedBox(
              width: 320,
              child: ListenableBuilder(
                listenable: session,
                builder: (_, _) => LayersPanel(session: session),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final expected = {
        'l-title': Icons.title,
        'l-bg': Icons.photo_outlined,
        'l-group': Icons.folder_outlined,
        'l-adjust': Icons.tune,
        'l-cutout': Icons.photo_outlined,
      };
      for (final entry in expected.entries) {
        final badge = find.byKey(ValueKey('layer-type-icon-${entry.key}'));
        expect(badge, findsOneWidget, reason: entry.key);
        expect(
          find.descendant(of: badge, matching: find.byIcon(entry.value)),
          findsOneWidget,
          reason: entry.key,
        );
      }
      // Ajouter un calque vectoriel affiche son icône de type.
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      final vectorId = session.selectedLayer!.id;
      await tester.pumpAndSettle();
      final vectorBadge = find.byKey(ValueKey('layer-type-icon-$vectorId'));
      expect(vectorBadge, findsOneWidget);
      expect(
        find.descendant(
          of: vectorBadge,
          matching: find.byIcon(Icons.polyline_outlined),
        ),
        findsOneWidget,
      );
    },
  );
}
