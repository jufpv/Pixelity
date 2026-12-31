import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/elastic_slider.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:pixelity/features/editor/vector_tools.dart';
import 'package:material_ui/material_ui.dart';

void _useSurface(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

Future<MockSession> _pumpShapeEditor(
  WidgetTester tester, {
  Size size = const Size(1200, 900),
}) async {
  _useSurface(tester, size);
  final session = MockSession();
  addTearDown(session.dispose);
  session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('rail-tool-shape')));
  await tester.pumpAndSettle();
  return session;
}

void main() {
  setUp(() {
    selectedShapeKind.value = 'rectangle';
  });

  tearDown(() {
    selectedShapeKind.value = 'rectangle';
  });

  testWidgets(
    'l\'outil Forme expose toutes ses formes dans le carrousel de Propriétés',
    (tester) async {
      final session = await _pumpShapeEditor(tester);

      expect(session.activeToolId, 'shape');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomPill), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-shapes')), findsNothing);
      expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
      expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
      expect(find.byKey(const ValueKey('shape-more-button')), findsNothing);
      expect(find.byKey(const ValueKey('shape-more-window')), findsNothing);
      expect(find.byKey(const ValueKey('pen-mode-Formes')), findsNothing);
      expect(find.byKey(const ValueKey('pen-mode-Plume')), findsNothing);

      // Toutes les formes, Carré compris, sont dans le carrousel du panneau
      // Propriétés, sans sous-niveau.
      expect(vectorShapeLibrary, hasLength(8));
      expect(primaryShapeLibrary, isEmpty);
      expect(moreShapeLibrary.any((spec) => spec.kind == 'rectangle'), isTrue);
      expect(
        find.byKey(const ValueKey('shape-chip-roundedRectangle')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('shape-chip-diamond')), findsNothing);
      final properties = find.byKey(const ValueKey('shape-properties-panel'));
      expect(properties, findsOneWidget);
      final carousel = find.byKey(const ValueKey('shape-options-carousel'));
      expect(carousel, findsOneWidget);
      expect(
        find.descendant(
          of: properties,
          matching: find.byKey(const ValueKey('shape-options-switch')),
        ),
        findsOneWidget,
      );
      final fade = find.byKey(const ValueKey('shape-options-carousel-fade'));
      expect(fade, findsOneWidget);
      expect(tester.widget<ShaderMask>(fade).blendMode, BlendMode.dstIn);
      final carouselScroll = find.descendant(
        of: carousel,
        matching: find.byType(SingleChildScrollView),
      );
      expect(carouselScroll, findsOneWidget);
      expect(
        tester.widget<SingleChildScrollView>(carouselScroll).scrollDirection,
        Axis.horizontal,
      );
      final carouselScrollable = find.descendant(
        of: carousel,
        matching: find.byType(Scrollable),
      );
      expect(
        tester
            .state<ScrollableState>(carouselScrollable)
            .position
            .maxScrollExtent,
        greaterThan(0),
      );
      for (final spec in vectorShapeLibrary) {
        final chip = find.byKey(ValueKey('shape-chip-${spec.kind}'));
        expect(chip, findsOneWidget, reason: spec.kind);
        expect(
          find.descendant(of: carousel, matching: chip),
          findsOneWidget,
          reason: '${spec.kind} dans le carrousel',
        );
      }
      expect(find.byTooltip('Carré'), findsOneWidget);
      expect(find.byTooltip('Rond'), findsOneWidget);

      // Choisir une forme depuis le carrousel met à jour l'outil actif.
      final star = find.byKey(const ValueKey('shape-chip-star'));
      await tester.ensureVisible(star);
      await tester.pumpAndSettle();
      await tester.tap(star);
      await tester.pumpAndSettle();
      expect(selectedShapeKind.value, 'star');
      expect(tester.widget<PillButton>(star).active, isTrue);

      // Panneau Propriétés ouvert automatiquement : les trois réglages de style
      // sont compacts, icône à gauche et commande à droite, sans libellés.
      expect(properties, findsOneWidget);
      final fill = find.byKey(const ValueKey('control-color-tool:shape-fill'));
      final stroke = find.byKey(
        const ValueKey('control-color-tool:shape-stroke'),
      );
      final strokeWidth = find.byKey(
        const ValueKey('control-slider-tool:shape-strokeWidth'),
      );
      for (final entry in {
        'fill': fill,
        'stroke': stroke,
        'strokeWidth': strokeWidth,
      }.entries) {
        expect(
          find.descendant(of: properties, matching: entry.value),
          findsOneWidget,
          reason: entry.key,
        );
      }
      for (final label in const ['Remplissage', 'Contour', 'Épaisseur']) {
        expect(
          find.descendant(of: properties, matching: find.text(label)),
          findsNothing,
          reason: label,
        );
      }
      final fillIcon = find.descendant(
        of: fill,
        matching: find.byIcon(Icons.format_color_fill),
      );
      final fillOption = find.byKey(
        const ValueKey('pen-color-option-tool:shape-fill'),
      );
      final strokeIcon = find.descendant(
        of: stroke,
        matching: find.byIcon(Icons.border_color),
      );
      final strokeOption = find.byKey(
        const ValueKey('pen-color-option-tool:shape-stroke'),
      );
      final widthIcon = find.descendant(
        of: strokeWidth,
        matching: find.byIcon(Icons.line_weight),
      );
      final widthSlider = find.descendant(
        of: strokeWidth,
        matching: find.byType(ElasticSlider),
      );
      expect(fillIcon, findsOneWidget);
      expect(fillOption, findsOneWidget);
      expect(strokeIcon, findsOneWidget);
      expect(strokeOption, findsOneWidget);
      expect(widthIcon, findsOneWidget);
      expect(widthSlider, findsOneWidget);
      expect(tester.widget<ElasticSlider>(widthSlider).max, 500);
      expect(
        find.byKey(const ValueKey('shape-stroke-width-preview')),
        findsNothing,
      );

      final leadingX = tester.getCenter(fillIcon).dx;
      for (final (label, icon, control) in [
        ('fill', fillIcon, fillOption),
        ('stroke', strokeIcon, strokeOption),
        ('strokeWidth', widthIcon, widthSlider),
      ]) {
        final iconCenter = tester.getCenter(icon);
        final controlCenter = tester.getCenter(control);
        expect(iconCenter.dx, closeTo(leadingX, 0.5), reason: label);
        expect(controlCenter.dx, greaterThan(iconCenter.dx), reason: label);
        expect(
          (iconCenter.dy - controlCenter.dy).abs(),
          lessThan(1.5),
          reason: '$label aligné verticalement',
        );
      }
      expect(tester.getCenter(fill).dy, lessThan(tester.getCenter(stroke).dy));
      expect(
        tester.getCenter(stroke).dy,
        lessThan(tester.getCenter(strokeWidth).dy),
      );
      expect(
        find.descendant(of: strokeWidth, matching: find.text('0 px')),
        findsOneWidget,
      );
      expect(find.byType(PillSlider), findsNothing);

      // Épaisseur : curseur élastique en ligne dans Propriétés, sans popup.
      final strokeWidthSpec = catalog
          .toolById('shape')!
          .options
          .firstWhere((o) => o.id == 'strokeWidth');
      final widthTravel = tester.getSize(widthSlider).width - 16;
      await tester.drag(widthSlider, Offset(widthTravel * (4 / 500), 0));
      await tester.pumpAndSettle();
      expect(
        session.numberValue('tool:shape', strokeWidthSpec),
        closeTo(4, 1e-9),
      );
      expect(
        find.descendant(of: strokeWidth, matching: find.text('4 px')),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'la Plume expose ses actions de nœuds dans le carrousel de Propriétés',
    (tester) async {
      _useSurface(tester, const Size(1200, 900));
      final session = MockSession();
      addTearDown(session.dispose);
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();

      expect(session.activeToolId, 'pen');
      expect(
        find.byKey(const ValueKey('pen-properties-panel')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('pen-options-carousel')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('pen-options-carousel-fade')),
        findsOneWidget,
      );
      for (final key in const [
        'vector-node-add',
        'vector-node-delete',
        'vector-node-type',
        'vector-node-position',
        'vector-node-round',
      ]) {
        expect(
          find.descendant(
            of: find.byKey(const ValueKey('pen-options-carousel')),
            matching: find.byKey(ValueKey(key)),
          ),
          findsOneWidget,
          reason: key,
        );
      }
      // Les réglages de style restent sous le carrousel.
      expect(
        find.byKey(const ValueKey('control-color-tool:pen-fill')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-color-tool:pen-stroke')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:pen-strokeWidth')),
        findsOneWidget,
      );
      // La bibliothèque de formes n'appartient plus à la Plume.
      expect(find.byKey(const ValueKey('shape-more-button')), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-shapes')), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-nodes')), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-pen-mode')), findsNothing);
      // La validation de l'ébauche est déplacée dans le panneau Propriétés.
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
      expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('pen-properties-panel')),
          matching: find.byKey(const ValueKey('pen-terminate-path')),
        ),
        findsOneWidget,
      );
      expect(find.text('Terminer tracé'), findsOneWidget);
    },
  );

  testWidgets(
    'Sélection de calque n\'expose plus les booléens dans les pilules de droite',
    (tester) async {
      final session = await _pumpShapeEditor(tester);
      session.selectTool('layerSelect');
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'layerSelect');
      expect(find.byKey(const ValueKey('bottom-pill-booleans')), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-shapes')), findsNothing);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      for (final action in const [
        'union',
        'subtract',
        'intersect',
        'exclude',
      ]) {
        expect(find.byKey(ValueKey('vector-boolean-$action')), findsNothing);
      }
      expect(find.byType(BottomToolPill), findsNothing);
      expect(
        find.byKey(const ValueKey('layer-select-properties-panel')),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'les pilules Forme et Sélection de calque suivent l\'ordre demandé',
    (tester) async {
      final session = await _pumpShapeEditor(tester);

      // Le rail reste visible ; le carrousel et le style vivent dans le
      // panneau Propriétés.
      expect(find.byKey(const ValueKey('bottom-pill-shapes')), findsNothing);
      expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('shape-properties-panel')),
        findsOneWidget,
      );
      double y(String key) => tester.getCenter(find.byKey(ValueKey(key))).dy;
      expect(
        y('shape-options-carousel'),
        lessThan(y('control-color-tool:shape-fill')),
      );
      expect(
        y('control-color-tool:shape-fill'),
        lessThan(y('control-color-tool:shape-stroke')),
      );
      expect(
        y('control-color-tool:shape-stroke'),
        lessThan(y('control-slider-tool:shape-strokeWidth')),
      );
      expect(find.byKey(const ValueKey('shape-corner-radius')), findsNothing);
      expect(find.byKey(const ValueKey('shape-more-button')), findsNothing);

      // Changer d'outil passe par la sélection : les booléens ne sont plus
      // dans les pilules de droite.
      session.selectTool('layerSelect');
      await tester.pumpAndSettle();
      expect(find.byType(BottomToolPill), findsNothing);
      expect(
        find.byKey(const ValueKey('layer-select-properties-panel')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('bottom-pill-booleans')), findsNothing);
      for (final action in const [
        'union',
        'subtract',
        'intersect',
        'exclude',
      ]) {
        expect(find.byKey(ValueKey('vector-boolean-$action')), findsNothing);
      }
    },
  );

  testWidgets(
    'l\'outil Forme laisse le rail visible à gauche et ouvre le carrousel dans Propriétés',
    (tester) async {
      await _pumpShapeEditor(tester, size: const Size(1200, 900));
      expect(
        find.byKey(const ValueKey('layers-bottom-header')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('shape-properties-panel')),
        findsOneWidget,
      );
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);

      final rail = tester.getRect(find.byKey(const ValueKey('editor-rail')));
      expect(rail.left, closeTo(8, 1));
      expect(rail.width, closeTo(46, 0.5));
      expect(rail.top, closeTo(62, 1));
      expect(rail.bottom, closeTo(900 - 8, 1));
      final shapeCarousel = tester.getRect(
        find.byKey(const ValueKey('shape-options-carousel')),
      );
      final header = tester.getRect(
        find.byKey(const ValueKey('layers-bottom-header')),
      );
      expect(shapeCarousel.bottom, lessThanOrEqualTo(header.top + 0.5));
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('shape-properties-panel')),
          matching: find.byType(ElasticSlider),
        ),
        findsOneWidget,
      );
      expect(tester.takeException(), isNull);
    },
  );
}
