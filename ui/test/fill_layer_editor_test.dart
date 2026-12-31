import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/style_panel.dart';

import 'support/mock_session.dart';

Future<void> _tapVisible(WidgetTester tester, Finder finder) async {
  await tester.ensureVisible(finder);
  await tester.pumpAndSettle();
  await tester.tap(finder);
  await tester.pumpAndSettle();
}

void _setSlider(WidgetTester tester, String key, double value) {
  final slider = find.descendant(
    of: find.byKey(ValueKey(key)),
    matching: find.byType(Slider),
  );
  expect(slider, findsOneWidget, reason: 'curseur $key introuvable');
  tester.widget<Slider>(slider).onChanged!(value);
}

PixelityLayer _layerById(MockSession session, String id) =>
    session.layers.firstWhere((layer) => layer.id == id);

void main() {
  testWidgets(
    'StylePanel édite le remplissage et le masque vectoriel d\'un calque Fill',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(480, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Remplissage', width: 200, height: 100),
      );
      session.addFillLayer(const FillData.solid(0xFF3B82F6), name: 'Fond');
      final layerId = session.selectedLayer!.id;
      expect(session.selectedLayer!.kind, LayerKind.fill);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(body: StylePanel(session: session)),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(const ValueKey('fill-layer-editor')), findsOneWidget);
      expect(find.byKey(const ValueKey('fill-layer-kind')), findsOneWidget);
      expect(find.byKey(const ValueKey('fill-layer-mask')), findsOneWidget);
      // Le panneau de style générique n'affiche pas son remplissage de style
      // en double pour un calque de remplissage.
      expect(find.byKey(const ValueKey('style-fill-mode')), findsNothing);

      // Couleur unie
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('fill-layer-color-${0xFFE4572E}')),
      );
      var layer = _layerById(session, layerId);
      expect(layer.fill!.kind, 'solid');
      expect(layer.fill!.colorArgb, 0xFFE4572E);

      // Passage en dégradé linéaire : conserve la couleur de départ.
      final kindWrap = find.byKey(const ValueKey('fill-layer-kind'));
      await _tapVisible(
        tester,
        find.descendant(of: kindWrap, matching: find.text('Dégradé linéaire')),
      );
      layer = _layerById(session, layerId);
      var fill = layer.fill!;
      expect(fill.kind, 'linear');
      expect(fill.stops, hasLength(2));
      expect(fill.stops.first.colorArgb, 0xFFE4572E);
      expect(fill.start!.x, closeTo(0, 0.01));
      expect(fill.start!.y, closeTo(50, 0.01));
      expect(fill.end!.x, closeTo(200, 0.01));
      expect(fill.end!.y, closeTo(50, 0.01));

      // Couleur de fin
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('fill-layer-end-${0xFFF0C808}')),
      );
      fill = _layerById(session, layerId).fill!;
      expect(fill.stops.last.colorArgb, 0xFFF0C808);

      // Angle du dégradé linéaire (90° : haut vers bas).
      _setSlider(tester, 'fill-layer-angle', 90);
      await tester.pumpAndSettle();
      fill = _layerById(session, layerId).fill!;
      expect(fill.kind, 'linear');
      expect(fill.start!.x, closeTo(100, 0.01));
      expect(fill.start!.y, closeTo(0, 0.01));
      expect(fill.end!.x, closeTo(100, 0.01));
      expect(fill.end!.y, closeTo(100, 0.01));

      // Passage en dégradé radial : centre et rayon du document.
      await _tapVisible(
        tester,
        find.descendant(of: kindWrap, matching: find.text('Dégradé radial')),
      );
      fill = _layerById(session, layerId).fill!;
      expect(fill.kind, 'radial');
      expect(fill.center!.x, closeTo(100, 0.01));
      expect(fill.center!.y, closeTo(50, 0.01));
      expect(fill.radius, closeTo(100, 0.01));
      expect(fill.stops.first.colorArgb, 0xFFE4572E);
      expect(fill.stops.last.colorArgb, 0xFFF0C808);

      _setSlider(tester, 'fill-layer-radius', 60);
      await tester.pumpAndSettle();
      _setSlider(tester, 'fill-layer-center-x', 25);
      await tester.pumpAndSettle();
      fill = _layerById(session, layerId).fill!;
      expect(fill.kind, 'radial');
      expect(fill.radius, closeTo(60, 0.01));
      expect(fill.center!.x, closeTo(50, 0.01));
      expect(fill.center!.y, closeTo(50, 0.01));

      // Masque ellipse en coordonnées document.
      final maskWrap = find.byKey(const ValueKey('fill-layer-mask'));
      await _tapVisible(
        tester,
        find.descendant(of: maskWrap, matching: find.text('Ellipse')),
      );
      layer = _layerById(session, layerId);
      var mask = layer.vectorMask!;
      expect(mask.shape, isNotNull);
      expect(mask.shape!.kind, 'ellipse');
      expect(mask.shape!.x, 0);
      expect(mask.shape!.y, 0);
      expect(mask.shape!.width, 200);
      expect(mask.shape!.height, 100);
      expect(mask.path.subpaths, hasLength(1));
      expect(mask.path.subpaths.first.closed, isTrue);
      expect(mask.path.subpaths.first.nodes, hasLength(4));

      // Bouton de retrait du masque.
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('fill-layer-mask-clear')),
      );
      expect(_layerById(session, layerId).vectorMask, isNull);

      // Masque rectangle puis retour à « Aucun ».
      await _tapVisible(
        tester,
        find.descendant(of: maskWrap, matching: find.text('Rectangle')),
      );
      mask = _layerById(session, layerId).vectorMask!;
      expect(mask.shape!.kind, 'rectangle');
      expect(mask.shape!.width, 200);
      expect(mask.shape!.height, 100);
      expect(mask.path.subpaths.single.nodes, hasLength(4));

      await _tapVisible(
        tester,
        find.descendant(of: maskWrap, matching: find.text('Aucun')),
      );
      expect(_layerById(session, layerId).vectorMask, isNull);

      // Retour en couleur unie depuis le dégradé radial.
      await _tapVisible(
        tester,
        find.descendant(of: kindWrap, matching: find.text('Couleur')),
      );
      fill = _layerById(session, layerId).fill!;
      expect(fill.kind, 'solid');
      expect(fill.colorArgb, 0xFFE4572E);
    },
  );

  testWidgets(
    'ajout d\'un calque Remplissage et édition via le panneau Propriétés de sélection de calque',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Remplissage', width: 160, height: 120),
      );
      session.selectTool('hand');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
      await tester.pumpAndSettle();

      // Aucun bouton d'édition de remplissage sans calque Fill sélectionné.
      expect(
        find.byKey(const ValueKey('layer-select-edit-fill')),
        findsNothing,
      );

      // Ajout via le bouton « Ajouter » de la barre d'action du panneau Calques.
      await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('layers-bottom-add')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('add-layer-type-fill')), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('add-layer-type-fill')));
      await tester.pumpAndSettle();

      final fillLayer = session.layers.first;
      expect(fillLayer.kind, LayerKind.fill);
      expect(fillLayer.fill!.kind, 'solid');
      expect(fillLayer.fill!.colorArgb, 0xFF3B82F6);
      expect(session.selectedLayer!.id, fillLayer.id);

      // Le bouton d'édition apparaît dans le panneau Propriétés de
      // Sélection de calque.
      await tester.tap(
        find.byKey(const ValueKey('layers-bottom-tab-properties')),
      );
      await tester.pumpAndSettle();
      final editButton = find.byKey(const ValueKey('layer-select-edit-fill'));
      expect(editButton, findsOneWidget);
      await _tapVisible(tester, editButton);
      expect(
        find.byKey(const ValueKey('fill-layer-editor-dialog')),
        findsOneWidget,
      );

      // Modification de la couleur unie dans la boîte de dialogue.
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('fill-layer-color-${0xFF2DD4BF}')),
      );
      expect(_layerById(session, fillLayer.id).fill!.colorArgb, 0xFF2DD4BF);

      // Modification du masque vectoriel.
      final maskWrap = find.byKey(const ValueKey('fill-layer-mask'));
      await _tapVisible(
        tester,
        find.descendant(of: maskWrap, matching: find.text('Ellipse')),
      );
      final mask = _layerById(session, fillLayer.id).vectorMask!;
      expect(mask.shape!.kind, 'ellipse');
      expect(mask.shape!.width, 160);
      expect(mask.shape!.height, 120);

      await tester.tap(find.byKey(const ValueKey('fill-layer-editor-close')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('fill-layer-editor-dialog')),
        findsNothing,
      );
    },
  );

  testWidgets(
    'dégradé linéaire/radial : ajout, édition et suppression d\'arrêts (> 2)',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Arrêts', width: 200, height: 100),
      );
      session.addFillLayer(const FillData.solid(0xFF3B82F6), name: 'Fond');
      final layerId = session.selectedLayer!.id;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Align(
              alignment: Alignment.topLeft,
              child: SizedBox(
                width: 340,
                height: 560,
                child: StylePanel(session: session),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final kindWrap = find.byKey(const ValueKey('fill-layer-kind'));
      await _tapVisible(
        tester,
        find.descendant(of: kindWrap, matching: find.text('Dégradé linéaire')),
      );

      var fill = _layerById(session, layerId).fill!;
      expect(fill.kind, 'linear');
      expect(fill.stops, hasLength(2));
      expect(fill.stops[0].offset, closeTo(0, 1e-9));
      expect(fill.stops[0].colorArgb, 0xFF3B82F6);
      expect(fill.stops[1].offset, closeTo(1, 1e-9));
      expect(fill.stops[1].colorArgb, 0xFF2DD4BF);

      // Ajout d'un arrêt : milieu du plus grand intervalle et couleur
      // interpolée.
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('fill-layer-stop-add')),
      );
      fill = _layerById(session, layerId).fill!;
      expect(fill.stops, hasLength(3));
      expect(fill.stops[0].offset, closeTo(0, 1e-9));
      expect(fill.stops[1].offset, closeTo(0.5, 1e-9));
      expect(fill.stops[1].colorArgb, 0xFF34ABDB);
      expect(fill.stops[2].offset, closeTo(1, 1e-9));
      expect(fill.stops[2].colorArgb, 0xFF2DD4BF);
      expect(
        find.byKey(const ValueKey('fill-layer-stop-1-offset-value')),
        findsOneWidget,
      );

      // Modification de l'offset de l'arrêt intermédiaire.
      _setSlider(tester, 'fill-layer-stop-1-offset', 0.25);
      await tester.pumpAndSettle();
      fill = _layerById(session, layerId).fill!;
      expect(fill.stops, hasLength(3));
      expect(fill.stops[1].offset, closeTo(0.25, 1e-9));
      expect(
        tester
            .widget<Text>(
              find.byKey(const ValueKey('fill-layer-stop-1-offset-value')),
            )
            .data,
        '0.25',
      );

      // Modification de la couleur de l'arrêt intermédiaire via le sélecteur.
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('fill-layer-stop-1-color')),
      );
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
      );
      await tester.tap(find.byKey(const ValueKey('color-picker-close')));
      await tester.pumpAndSettle();
      fill = _layerById(session, layerId).fill!;
      expect(fill.stops, hasLength(3));
      expect(fill.stops[1].colorArgb, 0xFFE4572E);
      expect(fill.stops[0].colorArgb, 0xFF3B82F6);
      expect(fill.stops[2].colorArgb, 0xFF2DD4BF);

      // Passage en dégradé radial : les trois arrêts sont conservés.
      await _tapVisible(
        tester,
        find.descendant(of: kindWrap, matching: find.text('Dégradé radial')),
      );
      fill = _layerById(session, layerId).fill!;
      expect(fill.kind, 'radial');
      expect(fill.stops, hasLength(3));
      expect(fill.stops[0].colorArgb, 0xFF3B82F6);
      expect(fill.stops[1].offset, closeTo(0.25, 1e-9));
      expect(fill.stops[1].colorArgb, 0xFFE4572E);
      expect(fill.stops[2].colorArgb, 0xFF2DD4BF);

      // Le réglage du rayon conserve la liste complète des arrêts.
      _setSlider(tester, 'fill-layer-radius', 60);
      await tester.pumpAndSettle();
      fill = _layerById(session, layerId).fill!;
      expect(fill.radius, closeTo(60, 1e-9));
      expect(fill.stops, hasLength(3));
      expect(fill.stops[1].colorArgb, 0xFFE4572E);

      // Suppression de l'arrêt intermédiaire.
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('fill-layer-stop-1-remove')),
      );
      fill = _layerById(session, layerId).fill!;
      expect(fill.stops, hasLength(2));
      expect(fill.stops[0].colorArgb, 0xFF3B82F6);
      expect(fill.stops[1].colorArgb, 0xFF2DD4BF);
      expect(
        tester
            .widget<IconButton>(
              find.byKey(const ValueKey('fill-layer-stop-0-remove')),
            )
            .onPressed,
        isNull,
      );

      // Retour en linéaire : la liste à deux arrêts est toujours utilisée.
      await _tapVisible(
        tester,
        find.descendant(of: kindWrap, matching: find.text('Dégradé linéaire')),
      );
      fill = _layerById(session, layerId).fill!;
      expect(fill.kind, 'linear');
      expect(fill.stops, hasLength(2));
      expect(fill.stops[0].colorArgb, 0xFF3B82F6);
      expect(fill.stops[1].colorArgb, 0xFF2DD4BF);
    },
  );

  testWidgets(
    'masque vectoriel : géométrie rectangle/ellipse éditable et personnalisé préservé',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Masque', width: 200, height: 100),
      );
      session.addFillLayer(const FillData.solid(0xFF3B82F6), name: 'Fond');
      final layerId = session.selectedLayer!.id;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Align(
              alignment: Alignment.topLeft,
              child: SizedBox(
                width: 340,
                height: 560,
                child: StylePanel(session: session),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final maskWrap = find.byKey(const ValueKey('fill-layer-mask'));
      // Aucun contrôle de géométrie sans masque.
      expect(find.byKey(const ValueKey('fill-layer-mask-x')), findsNothing);

      await _tapVisible(
        tester,
        find.descendant(of: maskWrap, matching: find.text('Ellipse')),
      );
      var mask = _layerById(session, layerId).vectorMask!;
      expect(mask.shape!.kind, 'ellipse');
      expect(mask.shape!.x, 0);
      expect(mask.shape!.y, 0);
      expect(mask.shape!.width, 200);
      expect(mask.shape!.height, 100);
      expect(mask.path.subpaths.single.closed, isTrue);
      expect(mask.path.subpaths.single.nodes, hasLength(4));

      // Édition de la géométrie en coordonnées document.
      _setSlider(tester, 'fill-layer-mask-x', 20);
      await tester.pumpAndSettle();
      _setSlider(tester, 'fill-layer-mask-y', 10);
      await tester.pumpAndSettle();
      _setSlider(tester, 'fill-layer-mask-width', 120);
      await tester.pumpAndSettle();
      _setSlider(tester, 'fill-layer-mask-height', 80);
      await tester.pumpAndSettle();

      mask = _layerById(session, layerId).vectorMask!;
      expect(mask.shape!.kind, 'ellipse');
      expect(mask.shape!.x, closeTo(20, 1e-9));
      expect(mask.shape!.y, closeTo(10, 1e-9));
      expect(mask.shape!.width, closeTo(120, 1e-9));
      expect(mask.shape!.height, closeTo(80, 1e-9));
      final ellipseBounds = vectorPathBounds(mask.path)!;
      expect(ellipseBounds.left, closeTo(20, 1e-6));
      expect(ellipseBounds.top, closeTo(10, 1e-6));
      expect(ellipseBounds.width, closeTo(120, 1e-6));
      expect(ellipseBounds.height, closeTo(80, 1e-6));

      // Les valeurs hors bornes sont ramenées dans le canevas, sans NaN.
      _setSlider(tester, 'fill-layer-mask-x', double.nan);
      await tester.pumpAndSettle();
      _setSlider(tester, 'fill-layer-mask-x', 999);
      await tester.pumpAndSettle();
      mask = _layerById(session, layerId).vectorMask!;
      expect(mask.shape!.x, closeTo(200, 1e-9));
      _setSlider(tester, 'fill-layer-mask-width', 0);
      await tester.pumpAndSettle();
      mask = _layerById(session, layerId).vectorMask!;
      expect(mask.shape!.width, closeTo(1, 1e-9));
      _setSlider(tester, 'fill-layer-mask-x', 20);
      await tester.pumpAndSettle();
      _setSlider(tester, 'fill-layer-mask-width', 120);
      await tester.pumpAndSettle();

      // Passage en rectangle : la géométrie courante est conservée et le
      // tracé fermé est reconstruit en cohérence.
      await _tapVisible(
        tester,
        find.descendant(of: maskWrap, matching: find.text('Rectangle')),
      );
      mask = _layerById(session, layerId).vectorMask!;
      expect(mask.shape!.kind, 'rectangle');
      expect(mask.shape!.x, closeTo(20, 1e-9));
      expect(mask.shape!.y, closeTo(10, 1e-9));
      expect(mask.shape!.width, closeTo(120, 1e-9));
      expect(mask.shape!.height, closeTo(80, 1e-9));
      expect(mask.path.subpaths, hasLength(1));
      expect(mask.path.subpaths.single.closed, isTrue);
      expect(mask.path.subpaths.single.nodes, hasLength(4));
      final corners = mask.path.subpaths.single.nodes;
      expect(corners[0].point.x, closeTo(20, 1e-6));
      expect(corners[0].point.y, closeTo(10, 1e-6));
      expect(corners[2].point.x, closeTo(140, 1e-6));
      expect(corners[2].point.y, closeTo(90, 1e-6));

      // Un masque personnalisé reste affiché et intact tant que l'utilisateur
      // ne choisit pas une autre forme.
      session.setLayerVectorMask(
        layerId,
        VectorData(
          path: VectorPathData([
            SubpathData(
              closed: true,
              nodes: const [
                PathNodeData(point: VectorPointData(10, 10)),
                PathNodeData(point: VectorPointData(90, 10)),
                PathNodeData(point: VectorPointData(50, 80)),
              ],
            ),
          ]),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        find.descendant(of: maskWrap, matching: find.text('Personnalisé')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('fill-layer-mask-x')), findsNothing);
      mask = _layerById(session, layerId).vectorMask!;
      expect(mask.shape, isNull);
      expect(mask.path.subpaths.single.nodes, hasLength(3));

      // Rester sur « Personnalisé » ne détruit pas le masque.
      await _tapVisible(
        tester,
        find.descendant(of: maskWrap, matching: find.text('Personnalisé')),
      );
      mask = _layerById(session, layerId).vectorMask!;
      expect(mask.shape, isNull);
      expect(mask.path.subpaths.single.nodes, hasLength(3));

      // Choisir explicitement Rectangle remplace le masque personnalisé par un
      // plein canevas document.
      await _tapVisible(
        tester,
        find.descendant(of: maskWrap, matching: find.text('Rectangle')),
      );
      mask = _layerById(session, layerId).vectorMask!;
      expect(mask.shape!.kind, 'rectangle');
      expect(mask.shape!.x, 0);
      expect(mask.shape!.y, 0);
      expect(mask.shape!.width, 200);
      expect(mask.shape!.height, 100);
    },
  );
}
