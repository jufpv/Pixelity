import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/core/widgets.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/panels/layers_panel.dart';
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
    // Options supprimées du panneau : masque, verrouillage et ajout de calque.
    expect(find.byTooltip('Ajouter un masque'), findsNothing);
    expect(find.byTooltip('Verrouiller'), findsNothing);
    expect(
      find.descendant(
        of: find.byType(LayersPanel),
        matching: find.byTooltip('Nouveau calque'),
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

  testWidgets('les calques vivent dans une zone scrollable large à gauche', (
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

    await tester.tap(find.byKey(const ValueKey('rail-panel-Calques')));
    await tester.pumpAndSettle();
    expect(find.byType(LayersPanel), findsOneWidget);

    final layersZone = find.byKey(const ValueKey('editor-layers-panel'));
    final rect = tester.getRect(layersZone);
    expect(rect.left, 8);
    // La zone s'adapte à la largeur des lignes compactes.
    expect(rect.width, greaterThan(46));
    expect(rect.width, lessThan(160));
    expect(rect.top, 62);
    expect(rect.bottom, lessThanOrEqualTo(900 - 8 + 0.5));
    // Même fondu progressif et même défilement borné que la zone de droite.
    final mask = find.descendant(
      of: layersZone,
      matching: find.byType(ShaderMask),
    );
    expect(mask, findsOneWidget);
    expect(tester.widget<ShaderMask>(mask).blendMode, BlendMode.dstIn);
    // Aucun fond de zone : seules les lignes de calques sont des pilules.
    final rowGlass = tester.widgetList<GlassPanel>(
      find.descendant(of: layersZone, matching: find.byType(GlassPanel)),
    );
    expect(rowGlass, isNotEmpty);
    for (final glass in rowGlass) {
      expect(glass.radius, 12);
      expect(glass.blur, 22);
    }
    final scroll = tester.widget<SingleChildScrollView>(
      find.descendant(
        of: layersZone,
        matching: find.byType(SingleChildScrollView),
      ),
    );
    expect(scroll.physics, isA<ClampingScrollPhysics>());

    // Le bouton d'ajout de calque est à droite du toggle Calques dans la
    // même pilule d'en-tête.
    final layersToggle = find.byKey(const ValueKey('rail-panel-Calques'));
    final addLayerButton = find.byKey(
      const ValueKey('editor-add-layer-button'),
    );
    expect(addLayerButton, findsOneWidget);
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('editor-layers-pill')),
        matching: addLayerButton,
      ),
      findsOneWidget,
    );
    expect(
      tester.getCenter(addLayerButton).dx,
      greaterThan(tester.getCenter(layersToggle).dx),
    );

    // Les lignes sont compactes, sans nom ni sous-titre, et en style pilule.
    final titleTile = find.byKey(const ValueKey('layer-tile-l-title'));
    final bgTile = find.byKey(const ValueKey('layer-tile-l-bg'));
    expect(tester.getSize(titleTile).width, lessThan(200));
    expect(
      tester.getSize(find.byKey(const ValueKey('layer-thumbnail-l-title'))),
      const Size(68, 68),
    );
    expect(
      find.descendant(of: layersZone, matching: find.text('Titre')),
      findsNothing,
    );
    expect(
      find.descendant(of: layersZone, matching: find.text('Archivo · 96 px')),
      findsNothing,
    );
    final selectedGlass = tester.widget<GlassPanel>(titleTile);
    final normalGlass = tester.widget<GlassPanel>(bgTile);
    expect(selectedGlass.tint, isNotNull);
    expect(selectedGlass.tint!.a, closeTo(0.75, 0.01));
    expect(selectedGlass.tint!.r, 1);
    expect(selectedGlass.tint!.g, 1);
    expect(selectedGlass.tint!.b, 1);
    expect(selectedGlass.borderColor, isNull);
    expect(normalGlass.tint, isNull);
    expect(normalGlass.borderColor, isNull);
    final content = tester.widget<Padding>(
      find.byKey(const ValueKey('layer-content-l-title')),
    );
    final padding = content.padding as EdgeInsets;
    expect(padding.left, padding.right);

    // Avec peu de calques, le bloc est centré verticalement dans la zone.
    final firstRow = tester.getRect(
      find.byKey(const ValueKey('layer-tile-l-title')),
    );
    final lastRow = tester.getRect(
      find.byKey(const ValueKey('layer-tile-l-cutout')),
    );
    expect((firstRow.top + lastRow.bottom) / 2, closeTo(rect.center.dy, 2));

    final layerCount = session.layers.length;
    await tester.tap(addLayerButton);
    await tester.pumpAndSettle();
    expect(session.layers.length, layerCount + 1);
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

      expect(find.byKey(const ValueKey('layer-menu-l-title')), findsOneWidget);
      expect(find.byTooltip('Dupliquer'), findsNothing);
      expect(find.byTooltip('Renommer'), findsNothing);
      expect(find.byTooltip('Supprimer'), findsNothing);

      final menu = find.byKey(const ValueKey('layer-menu-l-title'));
      await tester.tap(menu);
      await tester.pumpAndSettle();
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
      expect(find.byTooltip('Masquer'), findsNothing);
      await tester.tap(
        find.byKey(const ValueKey('layer-menu-action-visibility')),
      );
      await tester.pumpAndSettle();
      expect(session.layers.first.visible, isFalse);
      await tester.tap(menu);
      await tester.pumpAndSettle();
      expect(find.text('Afficher'), findsOneWidget);
      await tester.tap(
        find.byKey(const ValueKey('layer-menu-action-visibility')),
      );
      await tester.pumpAndSettle();
      expect(session.layers.first.visible, isTrue);

      // Le réglage du mode de fusion est accessible depuis le menu.
      await tester.tap(menu);
      await tester.pumpAndSettle();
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
      await tester.tap(menu);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('layer-menu-action-opacity')));
      await tester.pumpAndSettle();
      final slider = find.byKey(const ValueKey('layer-opacity-slider'));
      expect(slider, findsOneWidget);
      tester.widget<Slider>(slider).onChanged!(0.4);
      await tester.pump();
      await tester.tap(find.text('Appliquer'));
      await tester.pumpAndSettle();
      expect(session.layers.first.opacity, closeTo(0.4, 1e-9));

      await tester.tap(menu);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('layer-menu-action-rename')));
      await tester.pumpAndSettle();
      expect(find.text('Renommer le calque'), findsOneWidget);
      await tester.tap(find.text('Annuler'));
      await tester.pumpAndSettle();

      final count = session.layers.length;
      await tester.tap(menu);
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const ValueKey('layer-menu-action-duplicate')),
      );
      await tester.pumpAndSettle();
      expect(session.layers.length, count + 1);

      await tester.tap(menu);
      await tester.pumpAndSettle();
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

    await tester.tap(find.byKey(const ValueKey('layer-menu-l-bg')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('layer-menu-action-group')));
    await tester.pumpAndSettle();

    expect(session.layers.length, 6);
    final group = session.layers[1];
    expect(group.isGroup, isTrue);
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
    expect(session.selectedLayer?.id, group.id);
  });
}
