import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/vector_tools.dart';
import 'package:material_ui/material_ui.dart';

VectorData _twoSubpathsVector() => const VectorData(
  path: VectorPathData([
    SubpathData(
      nodes: [
        PathNodeData(point: VectorPointData(10, 10)),
        PathNodeData(point: VectorPointData(40, 10)),
        PathNodeData(point: VectorPointData(40, 40)),
      ],
      closed: true,
    ),
    SubpathData(
      nodes: [
        PathNodeData(point: VectorPointData(60, 20)),
        PathNodeData(point: VectorPointData(90, 20)),
        PathNodeData(point: VectorPointData(60, 60)),
      ],
      closed: true,
    ),
  ]),
  fill: FillData.solid(0xFFFF0000),
);

Future<MockSession> _vectorSession() async {
  final session = MockSession();
  session.createDocument(
    const NewDocumentSpec(name: 'Vecteurs', width: 100, height: 100),
  );
  session.addVectorLayer(_twoSubpathsVector(), name: 'Mon tracé');
  session.selectTool('pen');
  return session;
}

void main() {
  setUp(() {
    penShapeMode.value = false;
  });

  tearDown(() {
    penShapeMode.value = false;
  });

  test('les couleurs et le contour de l\'outil Forme modifient le calque vecteur actif', () async {
    final session = await _vectorSession();
    addTearDown(session.dispose);
    final layerId = session.selectedLayer!.id;

    session.setNumber('tool:shape', 'fill', 0xFF00FF00);
    var layer = session.layers.firstWhere((l) => l.id == layerId);
    expect(layer.vector!.fill!.colorArgb, 0xFF00FF00);
    expect(layer.vector!.path.subpaths, hasLength(2));
    expect(session.history.last.label, 'Modifier le tracé — Mon tracé');

    // Une couleur de contour sans épaisseur ne crée pas de trait.
    session.setNumber('tool:shape', 'stroke', 0xFF0000FF);
    layer = session.layers.firstWhere((l) => l.id == layerId);
    expect(layer.vector!.stroke, isNull);

    // L'épaisseur crée le contour avec la couleur choisie, sur les 2 tracés.
    session.setNumber('tool:shape', 'strokeWidth', 4);
    layer = session.layers.firstWhere((l) => l.id == layerId);
    expect(layer.vector!.stroke!.colorArgb, 0xFF0000FF);
    expect(layer.vector!.stroke!.width, 4);
    expect(layer.vector!.path.subpaths, hasLength(2));

    // Changer la couleur du contour met à jour le trait existant.
    session.setNumber('tool:shape', 'stroke', 0xFF112233);
    layer = session.layers.firstWhere((l) => l.id == layerId);
    expect(layer.vector!.stroke!.colorArgb, 0xFF112233);
    expect(layer.vector!.stroke!.width, 4);

    // Épaisseur 0 retire le contour.
    session.setNumber('tool:shape', 'strokeWidth', 0);
    layer = session.layers.firstWhere((l) => l.id == layerId);
    expect(layer.vector!.stroke, isNull);

    // Sur un calque raster, les réglages restent de simples valeurs d'outil.
    final rasterId = session.layers
        .firstWhere((l) => l.kind == LayerKind.raster)
        .id;
    session.selectLayer(rasterId);
    session.setNumber('tool:shape', 'fill', 0xFFABCDEF);
    layer = session.layers.firstWhere((l) => l.id == layerId);
    expect(layer.vector!.fill!.colorArgb, 0xFF00FF00);
  });

  testWidgets(
    'la pastille de remplissage de la pilule Forme met à jour le calque vecteur',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = await _vectorSession();
      addTearDown(session.dispose);
      final layerId = session.selectedLayer!.id;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('shape-more-button')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('shape-chip-rectangle')));
      await tester.pumpAndSettle();

      await tester.tap(
        find.byKey(const ValueKey('control-color-tool:shape-fill')),
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
      await tester.tap(
        find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
      );
      await tester.pumpAndSettle();
      await tester.tap(
        find
            .descendant(
              of: find.byKey(const ValueKey('color-picker-sheet')),
              matching: find.byTooltip('Fermer'),
            )
            .last,
      );
      await tester.pumpAndSettle();

      final layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.fill!.colorArgb, 0xFFE4572E);
      expect(layer.vector!.path.subpaths, hasLength(2));
    },
  );

  test('le remplissage dégradé de l\'outil Forme s\'applique au calque vecteur actif', () async {
    final session = await _vectorSession();
    addTearDown(session.dispose);
    final layerId = session.selectedLayer!.id;

    session.setShapeFillGradient(
      const ShapeFillGradientData(
        kind: 'linear',
        stops: [
          GradientStopData(0, 0xFF0000FF),
          GradientStopData(1, 0xFFFF0000),
        ],
      ),
    );
    var layer = session.layers.firstWhere((l) => l.id == layerId);
    var fill = layer.vector!.fill!;
    expect(fill.kind, 'linear');
    expect(fill.stops.map((s) => s.colorArgb), [0xFF0000FF, 0xFFFF0000]);
    expect(fill.start!.x, closeTo(10, 0.01));
    expect(fill.end!.x, closeTo(90, 0.01));
    expect(fill.start!.y, closeTo(35, 0.01));
    expect(session.shapeFillGradient, isNotNull);

    session.setShapeFillGradient(
      const ShapeFillGradientData(
        kind: 'radial',
        stops: [
          GradientStopData(0, 0xFF00FF00),
          GradientStopData(1, 0xFF000000),
        ],
      ),
    );
    layer = session.layers.firstWhere((l) => l.id == layerId);
    fill = layer.vector!.fill!;
    expect(fill.kind, 'radial');
    expect(fill.center!.x, closeTo(50, 0.01));
    expect(fill.center!.y, closeTo(35, 0.01));
    expect(fill.radius, closeTo(40, 0.01));

    // L'angle oriente le dégradé linéaire (90° = haut vers bas).
    session.setShapeFillGradient(
      const ShapeFillGradientData(
        kind: 'linear',
        angleDegrees: 90,
        stops: [
          GradientStopData(0, 0xFF0000FF),
          GradientStopData(1, 0xFFFF0000),
        ],
      ),
    );
    layer = session.layers.firstWhere((l) => l.id == layerId);
    fill = layer.vector!.fill!;
    expect(fill.kind, 'linear');
    expect(fill.start!.x, closeTo(50, 0.01));
    expect(fill.start!.y, closeTo(10, 0.01));
    expect(fill.end!.x, closeTo(50, 0.01));
    expect(fill.end!.y, closeTo(60, 0.01));
    expect(
      ShapeFillGradientData.fromFill(fill)!.angleDegrees,
      closeTo(90, 0.01),
    );

    // Dégradé de contour : s'applique au trait du calque vecteur actif.
    session.setNumber('tool:shape', 'strokeWidth', 4);
    session.setShapeStrokeGradient(
      const ShapeFillGradientData(
        kind: 'linear',
        stops: [
          GradientStopData(0, 0xFF112233),
          GradientStopData(1, 0xFF445566),
        ],
      ),
    );
    layer = session.layers.firstWhere((l) => l.id == layerId);
    var stroke = layer.vector!.stroke!;
    expect(stroke.width, 4);
    expect(stroke.gradient, isNotNull);
    expect(stroke.gradient!.kind, 'linear');
    expect(stroke.gradient!.stops.first.colorArgb, 0xFF112233);
    expect(stroke.gradient!.stops.last.colorArgb, 0xFF445566);
    expect(stroke.gradient!.start!.x, closeTo(10, 0.01));
    expect(stroke.gradient!.end!.x, closeTo(90, 0.01));

    // Changer l'épaisseur conserve le dégradé de contour.
    session.setNumber('tool:shape', 'strokeWidth', 6);
    layer = session.layers.firstWhere((l) => l.id == layerId);
    stroke = layer.vector!.stroke!;
    expect(stroke.width, 6);
    expect(stroke.gradient, isNotNull);
    expect(stroke.gradient!.kind, 'linear');

    // Revenir à une couleur de contour unie efface le dégradé de contour.
    session.setNumber('tool:shape', 'stroke', 0xFF778899);
    layer = session.layers.firstWhere((l) => l.id == layerId);
    stroke = layer.vector!.stroke!;
    expect(stroke.colorArgb, 0xFF778899);
    expect(stroke.gradient, isNull);
    expect(session.shapeStrokeGradient, isNull);

    // Revenir à une couleur fixe efface le dégradé de l'outil.
    session.setNumber('tool:shape', 'fill', 0xFF00FF00);
    layer = session.layers.firstWhere((l) => l.id == layerId);
    expect(layer.vector!.fill!.kind, 'solid');
    expect(layer.vector!.fill!.colorArgb, 0xFF00FF00);
    expect(session.shapeFillGradient, isNull);
  });

  test(
    'les dégradés de l\'outil Plume sont indépendants de ceux de Forme',
    () async {
      final session = await _vectorSession();
      addTearDown(session.dispose);
      final layerId = session.selectedLayer!.id;

      session.setShapeFillGradient(
        const ShapeFillGradientData(
          kind: 'linear',
          stops: [
            GradientStopData(0, 0xFFFF0000),
            GradientStopData(1, 0xFF0000FF),
          ],
        ),
      );
      session.setPenFillGradient(
        const ShapeFillGradientData(
          kind: 'linear',
          angleDegrees: 90,
          stops: [
            GradientStopData(0, 0xFF00FF00),
            GradientStopData(1, 0xFF000000),
          ],
        ),
      );
      var layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.fill!.kind, 'linear');
      expect(layer.vector!.fill!.stops.first.colorArgb, 0xFF00FF00);
      expect(session.penFillGradient, isNotNull);
      expect(session.shapeFillGradient, isNotNull);

      // Dégradé de contour Plume, réappliqué après changement d'épaisseur.
      session.setNumber('tool:pen', 'strokeWidth', 4);
      session.setPenStrokeGradient(
        const ShapeFillGradientData(
          kind: 'radial',
          stops: [
            GradientStopData(0, 0xFF112233),
            GradientStopData(1, 0xFF445566),
          ],
        ),
      );
      layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.stroke!.gradient, isNotNull);
      expect(layer.vector!.stroke!.gradient!.kind, 'radial');
      expect(session.penStrokeGradient, isNotNull);
      session.setNumber('tool:pen', 'strokeWidth', 6);
      layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.stroke!.width, 6);
      expect(layer.vector!.stroke!.gradient, isNotNull);

      // Une couleur fixe efface le dégradé Plume sans toucher à Forme.
      session.setNumber('tool:pen', 'fill', 0xFF00FF00);
      layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.fill!.kind, 'solid');
      expect(layer.vector!.fill!.colorArgb, 0xFF00FF00);
      expect(session.penFillGradient, isNull);
      expect(session.shapeFillGradient, isNotNull);
      session.setNumber('tool:pen', 'stroke', 0xFF778899);
      layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.stroke!.gradient, isNull);
      expect(session.penStrokeGradient, isNull);
      expect(session.shapeFillGradient, isNotNull);
    },
  );

  testWidgets(
    'le sélecteur de remplissage Plume active le dégradé sur le calque',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = await _vectorSession();
      addTearDown(session.dispose);
      final layerId = session.selectedLayer!.id;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();
      expect(penShapeMode.value, isFalse);
      await tester.tap(
        find.byKey(const ValueKey('control-color-tool:pen-fill')),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('color-picker-mode-linear')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('color-picker-mode-radial')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const ValueKey('color-picker-mode-linear')));
      await tester.pumpAndSettle();
      var layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.fill!.kind, 'linear');
      expect(session.penFillGradient, isNotNull);
      expect(session.shapeFillGradient, isNull);
      expect(
        find.byKey(const ValueKey('canvas-gradient-overlay')),
        findsOneWidget,
      );

      await tester.tap(
        find
            .descendant(
              of: find.byKey(const ValueKey('color-picker-sheet')),
              matching: find.byTooltip('Fermer'),
            )
            .last,
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsNothing);
      expect(session.shapeGradientOverlayVisible, isFalse);
      expect(
        find.byKey(const ValueKey('canvas-gradient-overlay')),
        findsNothing,
      );
      layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.fill!.kind, 'linear');

      // Réouverture : le dégradé Plume actif est reflété.
      await tester.tap(
        find.byKey(const ValueKey('control-color-tool:pen-fill')),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-0')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const ValueKey('color-picker-mode-solid')));
      await tester.pumpAndSettle();
      layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.fill!.kind, 'solid');
      expect(session.penFillGradient, isNull);
    },
  );

  testWidgets(
    'le sélecteur de remplissage Forme active et désactive le dégradé',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = await _vectorSession();
      addTearDown(session.dispose);
      final layerId = session.selectedLayer!.id;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('shape-more-button')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('shape-chip-rectangle')));
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const ValueKey('control-color-tool:shape-fill')),
      );
      await tester.pumpAndSettle();

      // Le remplissage de forme est compatible gradient : la ligne des modes
      // est visible et le sélecteur s'ouvre en couleur fixe.
      expect(
        find.byKey(const ValueKey('color-picker-mode-linear')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-0')),
        findsNothing,
      );

      await tester.tap(find.byKey(const ValueKey('color-picker-mode-linear')));
      await tester.pumpAndSettle();
      var layer = session.layers.firstWhere((l) => l.id == layerId);
      var fill = layer.vector!.fill!;
      expect(fill.kind, 'linear');
      expect(fill.stops.length, 2);
      expect(fill.stops.first.colorArgb, 0xFFFF0000);
      // Le canvas visualise l'angle et les puces du dégradé actif.
      expect(
        find.byKey(const ValueKey('canvas-gradient-overlay')),
        findsOneWidget,
      );

      // Le curseur d'angle oriente le dégradé du calque.
      final angleSlider = find.byKey(
        const ValueKey('color-picker-gradient-angle-slider'),
      );
      expect(angleSlider, findsOneWidget);
      tester.widget<Slider>(angleSlider).onChanged!(90);
      await tester.pumpAndSettle();
      layer = session.layers.firstWhere((l) => l.id == layerId);
      fill = layer.vector!.fill!;
      expect(fill.start!.x, closeTo(50, 0.01));
      expect(fill.start!.y, closeTo(10, 0.01));
      expect(fill.end!.y, closeTo(60, 0.01));

      // Modifier la couleur du second arrêt met à jour le calque vecteur.
      await tester.tap(
        find.byKey(const ValueKey('color-picker-gradient-stop-1')),
      );
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
      );
      await tester.pumpAndSettle();
      layer = session.layers.firstWhere((l) => l.id == layerId);
      fill = layer.vector!.fill!;
      expect(fill.kind, 'linear');
      expect(fill.stops.last.colorArgb, 0xFFE4572E);

      // Déplacer la puce la rapproche du centre et met à jour le dégradé.
      await tester.drag(
        find.byKey(const ValueKey('color-picker-gradient-stop-1')),
        const Offset(-50, 0),
      );
      await tester.pumpAndSettle();
      layer = session.layers.firstWhere((l) => l.id == layerId);
      fill = layer.vector!.fill!;
      final movedStop = fill.stops.lastWhere(
        (stop) => stop.colorArgb == 0xFFE4572E,
      );
      expect(movedStop.offset, lessThan(1));
      expect(movedStop.offset, greaterThan(0.5));

      await tester.tap(
        find
            .descendant(
              of: find.byKey(const ValueKey('color-picker-sheet')),
              matching: find.byTooltip('Fermer'),
            )
            .last,
      );
      await tester.pumpAndSettle();
      layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.fill!.kind, 'linear');
      // La prévisualisation canvas n'apparaît plus popup fermé.
      expect(
        find.byKey(const ValueKey('canvas-gradient-overlay')),
        findsNothing,
      );

      // Réouverture : le sélecteur reflète le dégradé actif et la
      // prévisualisation canvas réapparaît.
      await tester.tap(
        find.byKey(const ValueKey('control-color-tool:shape-fill')),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-0')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-1')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('canvas-gradient-overlay')),
        findsOneWidget,
      );
      // Sélectionner la deuxième puce la met en surbrillance sur le canvas.
      expect(session.shapeGradientSelectedStop, 0);
      await tester.tap(
        find.byKey(const ValueKey('color-picker-gradient-stop-1')),
      );
      await tester.pumpAndSettle();
      expect(session.shapeGradientSelectedStop, 1);

      // Retour en couleur fixe : le calque redevient un remplissage uni.
      await tester.tap(find.byKey(const ValueKey('color-picker-mode-solid')));
      await tester.pumpAndSettle();
      layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.fill!.kind, 'solid');
      expect(layer.vector!.fill!.colorArgb, 0xFFE4572E);
      expect(session.shapeFillGradient, isNull);
      expect(
        find.byKey(const ValueKey('canvas-gradient-overlay')),
        findsNothing,
      );
    },
  );

  testWidgets(
    'le sélecteur de contour Forme applique un dégradé au trait du calque',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = await _vectorSession();
      addTearDown(session.dispose);
      final layerId = session.selectedLayer!.id;
      session.setNumber('tool:shape', 'strokeWidth', 4);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('shape-more-button')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('shape-chip-rectangle')));
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const ValueKey('control-color-tool:shape-stroke')),
      );
      await tester.pumpAndSettle();

      expect(
        find.byKey(const ValueKey('color-picker-mode-linear')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const ValueKey('color-picker-mode-linear')));
      await tester.pumpAndSettle();
      var layer = session.layers.firstWhere((l) => l.id == layerId);
      var stroke = layer.vector!.stroke!;
      expect(stroke.gradient, isNotNull);
      expect(stroke.gradient!.kind, 'linear');
      expect(stroke.gradient!.stops.length, 2);
      expect(
        find.byKey(const ValueKey('canvas-gradient-overlay')),
        findsOneWidget,
      );

      // Ajouter un arrêt met à jour le dégradé de contour.
      await tester.tap(
        find.byKey(const ValueKey('color-picker-gradient-add-stop')),
      );
      await tester.pumpAndSettle();
      layer = session.layers.firstWhere((l) => l.id == layerId);
      stroke = layer.vector!.stroke!;
      expect(stroke.gradient!.stops.length, 3);

      // Retour en couleur fixe : le contour redevient uni.
      await tester.tap(find.byKey(const ValueKey('color-picker-mode-solid')));
      await tester.pumpAndSettle();
      layer = session.layers.firstWhere((l) => l.id == layerId);
      stroke = layer.vector!.stroke!;
      expect(stroke.gradient, isNull);
      expect(session.shapeStrokeGradient, isNull);
      expect(
        find.byKey(const ValueKey('canvas-gradient-overlay')),
        findsNothing,
      );
    },
  );

  testWidgets(
    'remplissage Plume : un tracé sans remplissage reçoit une couleur opaque',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Vecteurs', width: 100, height: 100),
      );
      final base = _twoSubpathsVector();
      session.addVectorLayer(VectorData(path: base.path), name: 'Tracé');
      final layerId = session.selectedLayer!.id;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();
      expect(penShapeMode.value, isFalse);
      await tester.tap(
        find.byKey(const ValueKey('control-color-tool:pen-fill')),
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
      // Le sélecteur s'ouvre sur une couleur opaque et non alpha 0.
      expect(find.textContaining('1.00)'), findsWidgets);

      await tester.tap(
        find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
      );
      await tester.pumpAndSettle();
      await tester.tap(
        find
            .descendant(
              of: find.byKey(const ValueKey('color-picker-sheet')),
              matching: find.byTooltip('Fermer'),
            )
            .last,
      );
      await tester.pumpAndSettle();

      final layer = session.layers.firstWhere((l) => l.id == layerId);
      expect(layer.vector!.fill, isNotNull);
      expect(layer.vector!.fill!.colorArgb, 0xFFE4572E);
    },
  );
}
