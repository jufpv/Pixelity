import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/choice_pill.dart';
import 'package:pixelity/core/floating_card.dart';
import 'package:pixelity/core/floating_window.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/layers_panel.dart';
import 'package:pixelity/features/editor/vector_tools.dart';
import 'package:material_ui/material_ui.dart';

RenderBackdropFilter _backdropOf(WidgetTester tester, Finder scope) {
  final filter = find.descendant(
    of: scope,
    matching: find.byType(BackdropFilter),
  );
  expect(filter, findsOneWidget);
  return tester.renderObject<RenderBackdropFilter>(filter);
}

void main() {
  testWidgets(
    'les pilules de l\'éditeur partagent un BackdropGroup, pas les panneaux',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('layerSelect');
      session.selectLayer('l-bg');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('layers-bottom-header')));
      await tester.pumpAndSettle();

      expect(find.byType(BackdropGroup), findsOneWidget);
      final pillScopes = [
        find.byKey(const ValueKey('editor-back-pill')),
        find.byKey(const ValueKey('editor-undo-pill')),
        find.byKey(const ValueKey('rail-pill-drawing-tools')),
        find.byKey(const ValueKey('rail-pill-photo-tools')),
      ];
      final keys = <Object?>[];
      for (final scope in pillScopes) {
        final render = _backdropOf(tester, scope);
        expect(render.backdropKey, isNotNull);
        keys.add(render.backdropKey);
      }
      for (final key in keys.skip(1)) {
        expect(identical(key, keys.first), isTrue);
      }

      // Les lignes de calques ne portent aucun flou individuel : seul le
      // panneau de calques applique le blur, avec le groupe partagé des
      // pilules de l'UI.
      final layerTile = find.byKey(const ValueKey('layer-tile-l-bg'));
      expect(layerTile, findsOneWidget);
      final selectedTileGlass = tester.widget<GlassPanel>(layerTile);
      expect(selectedTileGlass.grouped, isTrue);
      expect(selectedTileGlass.tint, layerRowSelectedTint);
      expect(selectedTileGlass.blurFactor, 0.0);
      expect(selectedTileGlass.shadow, isFalse);
      expect(
        find.descendant(of: layerTile, matching: find.byType(BackdropFilter)),
        findsNothing,
      );

      final unselectedTile = find.byKey(const ValueKey('layer-tile-l-title'));
      expect(unselectedTile, findsOneWidget);
      final unselectedTileGlass = tester.widget<GlassPanel>(unselectedTile);
      expect(unselectedTileGlass.grouped, isTrue);
      expect(unselectedTileGlass.tint, layerRowTint);
      expect(unselectedTileGlass.blurFactor, 0.0);
      expect(
        find.descendant(
          of: unselectedTile,
          matching: find.byType(BackdropFilter),
        ),
        findsNothing,
      );

      final layersPanel = find.byKey(const ValueKey('layers-bottom-panel'));
      final panelGlass = tester.widget<GlassPanel>(layersPanel);
      expect(panelGlass.grouped, isTrue);
      expect(panelGlass.blur, Pal.pillBlur);
      expect(panelGlass.tint, Pal.pillTint);
      expect(panelGlass.blurFactor, 1.0);
      final panelBackdrops = find.descendant(
        of: layersPanel,
        matching: find.byType(BackdropFilter),
      );
      expect(
        panelBackdrops,
        findsOneWidget,
        reason: 'un seul BackdropFilter, porté par le panneau',
      );
      final panelRender = tester.renderObject<RenderBackdropFilter>(
        panelBackdrops,
      );
      expect(panelRender.backdropKey, isNotNull);
      expect(identical(panelRender.backdropKey, keys.first), isTrue);

      // Les panneaux Photo (Effets, Styles, Automatique, Réglages) sont des
      // fenêtres flottantes opaques comme la couleur et le type de pinceau ;
      // les pilules de choix qu'elles contiennent rejoignent toujours le
      // groupe partagé de l'éditeur avec la même teinte et le même flou.
      await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('editor-panel-left')), findsNothing);
      final sheet = find.byKey(const ValueKey('photo-panel-sheet-Réglages'));
      expect(sheet, findsOneWidget);
      final cardFinder = find.byKey(const ValueKey('photo-panel-Réglages'));
      expect(
        tester.widget<FloatingCard>(cardFinder).backgroundColor,
        Pal.surfaceAlt,
      );
      expect(
        find.ancestor(of: cardFinder, matching: find.byType(GlassPanel)),
        findsNothing,
      );
      final sheetFilters = find.descendant(
        of: sheet,
        matching: find.byType(BackdropFilter),
      );
      expect(sheetFilters, findsWidgets);
      for (final filter in sheetFilters.evaluate()) {
        final render = filter.renderObject! as RenderBackdropFilter;
        expect(render.backdropKey, isNotNull);
        expect(identical(render.backdropKey, keys.first), isTrue);
      }
      final choicePills = find.descendant(
        of: sheet,
        matching: find.byType(ChoicePill),
      );
      expect(choicePills, findsWidgets);
      for (final choicePill in tester.widgetList<ChoicePill>(choicePills)) {
        final scope = find.byWidget(choicePill);
        final glass = tester.widget<GlassPanel>(
          find.descendant(of: scope, matching: find.byType(GlassPanel)),
        );
        expect(glass.tint, Pal.pillTint);
        expect(glass.blur, Pal.pillBlur);
        expect(glass.grouped, isTrue);
        final render = tester.renderObject<RenderBackdropFilter>(
          find.descendant(of: scope, matching: find.byType(BackdropFilter)),
        );
        expect(render.backdropKey, isNotNull);
        expect(identical(render.backdropKey, keys.first), isTrue);
      }
    },
  );

  testWidgets(
    'toutes les pilules et popups du bas partagent le groupe de flou de l\'éditeur',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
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
      await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
      await tester.pumpAndSettle();

      final rootKey = _backdropOf(
        tester,
        find.byKey(const ValueKey('editor-back-pill')),
      ).backdropKey;
      expect(rootKey, isNotNull);

      void expectSameBackdrop(Finder scope) {
        final filters = find
            .descendant(of: scope, matching: find.byType(BackdropFilter))
            .evaluate();
        expect(filters, isNotEmpty, reason: '$scope');
        for (final filter in filters) {
          final render = filter.renderObject! as RenderBackdropFilter;
          expect(render.backdropKey, isNotNull, reason: '$scope');
          expect(
            identical(render.backdropKey, rootKey),
            isTrue,
            reason: '$scope',
          );
        }
      }

      // Pilule du bas elle-même : teinte grise translucide issue du panneau
      // Couleurs, flou conservé dans le groupe partagé.
      final bottomPill = find.byKey(const ValueKey('bottom-pill-draw'));
      expectSameBackdrop(bottomPill);
      final bottomGlass = tester.widget<GlassPanel>(
        find.descendant(of: bottomPill, matching: find.byType(GlassPanel)),
      );
      expect(bottomGlass.tint, Pal.pillTint);
      expect(bottomGlass.tint!.withValues(alpha: 1), Pal.surfaceAlt);
      expect(bottomGlass.tint!.a, lessThan(1));
      expect(bottomGlass.blur, Pal.pillBlur);

      // Panneau Type de pinceau : même fenêtre flottante opaque que le
      // sélecteur de couleur, sans flou partagé ni GlassPanel.
      await tester.tap(find.byKey(const ValueKey('brush-type-selector')));
      await tester.pumpAndSettle();
      final typeSheet = find.byKey(const ValueKey('brush-type-sheet'));
      expect(typeSheet, findsOneWidget);
      expect(
        find.descendant(of: typeSheet, matching: find.byType(GlassPanel)),
        findsNothing,
      );
      expect(
        find.descendant(of: typeSheet, matching: find.byType(BackdropFilter)),
        findsNothing,
      );
      final typeCard = tester.widget<FloatingCard>(
        find.descendant(of: typeSheet, matching: find.byType(FloatingCard)),
      );
      expect(typeCard.backgroundColor, Pal.surfaceAlt);
      await tester.tap(find.byKey(const ValueKey('brush-type-close')));
      await tester.pumpAndSettle();
      expect(typeSheet, findsNothing);

      // Popup curseur de taille du pinceau.
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-size')),
      );
      await tester.pumpAndSettle();
      expectSameBackdrop(find.byKey(const ValueKey('draw-value-slider-pill')));
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-size')),
      );
      await tester.pumpAndSettle();

      // Popup curseur de taille en mode Gomme (outil Dessin fusionné).
      session.setChoice('tool:draw', 'mode', 'Gomme');
      await tester.pumpAndSettle();
      expectSameBackdrop(find.byKey(const ValueKey('bottom-pill-draw')));
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-size')),
      );
      await tester.pumpAndSettle();
      expectSameBackdrop(find.byKey(const ValueKey('draw-value-slider-pill')));
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-size')),
      );
      await tester.pumpAndSettle();

      // Popup curseur d'épaisseur du mode Formes et de Plume.
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      penShapeMode.value = true;
      session.selectTool('pen');
      await tester.pumpAndSettle();
      expectSameBackdrop(find.byKey(const ValueKey('pen-bottom-pill')));
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:shape-strokeWidth')),
      );
      await tester.pumpAndSettle();
      expectSameBackdrop(find.byKey(const ValueKey('shape-value-slider-pill')));
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:shape-strokeWidth')),
      );
      await tester.pumpAndSettle();

      penShapeMode.value = false;
      session.selectTool('pen');
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:pen-strokeWidth')),
      );
      await tester.pumpAndSettle();
      expectSameBackdrop(find.byKey(const ValueKey('pen-value-slider-pill')));
    },
  );

  testWidgets(
    'une fenêtre flottante garde son flou autonome même sous un groupe',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: BackdropGroup(
            child: Stack(
              children: [
                const Positioned(
                  left: 8,
                  top: 8,
                  child: Pill(child: SizedBox(width: 38, height: 38)),
                ),
                FloatingWindow(
                  windowKey: const ValueKey('window'),
                  child: const SizedBox(width: 160, height: 120),
                ),
              ],
            ),
          ),
        ),
      );

      final pillFilter = _backdropOf(tester, find.byType(Pill));
      expect(pillFilter.backdropKey, isNotNull);

      final windowFilter = find.descendant(
        of: find.byType(FloatingWindow),
        matching: find.byType(BackdropFilter),
      );
      expect(windowFilter, findsOneWidget);
      expect(
        tester.renderObject<RenderBackdropFilter>(windowFilter).backdropKey,
        isNull,
      );
    },
  );
}
