import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/elastic_slider.dart';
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
  await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('shape-more-button')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('shape-chip-rectangle')));
  await tester.pumpAndSettle();
  return session;
}

void main() {
  setUp(() {
    selectedShapeKind.value = 'rectangle';
    penShapeMode.value = false;
  });

  tearDown(() {
    selectedShapeKind.value = 'rectangle';
    penShapeMode.value = false;
  });

  testWidgets(
    'le mode Formes de la Plume expose formes en pilule et style compact dans Propriétés',
    (tester) async {
      final session = await _pumpShapeEditor(tester);

      expect(session.activeToolId, 'pen');
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      // Les options de style ont quitté la colonne du bas pour Propriétés.
      expect(find.byType(BottomPill), findsNWidgets(3));
      for (final key in const [
        'bottom-pill-pen-mode',
        'bottom-pill-nodes',
        'pen-validate-pill',
      ]) {
        expect(find.byKey(ValueKey(key)), findsOneWidget, reason: key);
      }
      expect(find.byKey(const ValueKey('pen-bottom-pill')), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-booleans')), findsNothing);
      expect(find.byKey(const ValueKey('shape-more-button')), findsOneWidget);

      // Aucun texte visible dans la zone d'actions du bas.
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Text),
        ),
        findsNothing,
      );

      // Toutes les formes, Carré compris, sont dans « Formes ».
      expect(vectorShapeLibrary, hasLength(8));
      expect(primaryShapeLibrary, isEmpty);
      expect(moreShapeLibrary.any((spec) => spec.kind == 'rectangle'), isTrue);
      expect(
        find.byKey(const ValueKey('shape-chip-roundedRectangle')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('shape-chip-diamond')), findsNothing);
      expect(find.byKey(const ValueKey('pen-mode-Formes')), findsNothing);
      expect(find.byKey(const ValueKey('pen-mode-Plume')), findsOneWidget);
      final modePill = find.byKey(const ValueKey('bottom-pill-pen-mode'));
      final shapesPill = find.byKey(const ValueKey('bottom-pill-shapes'));
      expect(
        find.descendant(
          of: modePill,
          matching: find.byKey(const ValueKey('pen-mode-switch')),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(of: modePill, matching: shapesPill),
        findsOneWidget,
      );
      expect(find.byTooltip('Carré'), findsNothing);
      expect(find.byTooltip('Rond'), findsNothing);
      expect(find.byTooltip('Formes'), findsOneWidget);
      for (final spec in moreShapeLibrary) {
        expect(
          find.byKey(ValueKey('shape-chip-${spec.kind}')),
          findsNothing,
          reason: spec.kind,
        );
      }

      // Le bouton « Formes » utilise l'icône catégorie regroupant
      // carré, triangle et rond, et ouvre toute la bibliothèque.
      final moreButton = find.byKey(const ValueKey('shape-more-button'));
      expect(
        find.descendant(
          of: moreButton,
          matching: find.byIcon(Icons.category_outlined),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: moreButton,
          matching: find.byIcon(Icons.more_horiz),
        ),
        findsNothing,
      );
      expect(tester.getSize(moreButton), const Size(40, 40));
      await tester.tap(moreButton);
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('shape-more-window')), findsOneWidget);
      for (final spec in moreShapeLibrary) {
        expect(
          find.byKey(ValueKey('shape-chip-${spec.kind}')),
          findsOneWidget,
          reason: spec.kind,
        );
      }
      expect(find.text('Carré'), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('shape-more-window-close')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('shape-more-window')), findsNothing);

      // Panneau Propriétés ouvert automatiquement : les trois réglages de style
      // sont compacts, icône à gauche et commande à droite, sans libellés.
      final properties = find.byKey(const ValueKey('pen-properties-panel'));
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
      final preview = find.byKey(const ValueKey('shape-stroke-width-preview'));
      expect(preview, findsOneWidget);
      expect(
        tester.getCenter(preview).dx,
        closeTo(tester.getCenter(widthSlider).dx, 0.5),
      );
      expect(
        tester.getRect(preview).bottom,
        lessThanOrEqualTo(tester.getRect(widthSlider).top + 0.5),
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
          .toolById('pen')!
          .options
          .firstWhere((o) => o.id == 'strokeWidth');
      final widthTravel = tester.getSize(widthSlider).width - 16;
      await tester.drag(widthSlider, Offset(widthTravel * (4 / 40), 0));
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
    'la première pilule affiche directement les formes sous la Plume',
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

      expect(penShapeMode.value, isFalse);
      expect(find.byKey(const ValueKey('pen-mode-Plume')), findsOneWidget);
      expect(find.byKey(const ValueKey('pen-mode-Formes')), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-shapes')), findsOneWidget);
      expect(find.byKey(const ValueKey('shape-more-button')), findsOneWidget);
      // Le panneau Propriétés s'ouvre dès le clic sur la Plume avec ses
      // réglages de style.
      expect(
        find.byKey(const ValueKey('pen-properties-panel')),
        findsOneWidget,
      );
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
      for (final spec in moreShapeLibrary) {
        expect(
          find.byKey(ValueKey('shape-chip-${spec.kind}')),
          findsNothing,
          reason: spec.kind,
        );
      }
      await tester.tap(find.byKey(const ValueKey('shape-more-button')));
      await tester.pumpAndSettle();
      for (final spec in moreShapeLibrary) {
        expect(
          find.byKey(ValueKey('shape-chip-${spec.kind}')),
          findsOneWidget,
          reason: spec.kind,
        );
      }
      expect(find.byKey(const ValueKey('shape-chip-diamond')), findsNothing);
      await tester.tap(find.byKey(const ValueKey('shape-more-window-close')));
      await tester.pumpAndSettle();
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
      expect(
        find.byKey(const ValueKey('bottom-pill-layer-select')),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'les pilules Forme et Sélection de calque suivent l\'ordre demandé',
    (tester) async {
      final session = await _pumpShapeEditor(tester);

      // La colonne gauche garde les pilules outil/nœuds/validation ; le style
      // vit dans le panneau Propriétés.
      double y(String key) => tester.getCenter(find.byKey(ValueKey(key))).dy;
      expect(y('bottom-pill-pen-mode'), lessThan(y('bottom-pill-nodes')));
      expect(y('bottom-pill-nodes'), lessThan(y('pen-validate-pill')));
      expect(
        y('control-color-tool:shape-fill'),
        lessThan(y('control-color-tool:shape-stroke')),
      );
      expect(
        y('control-color-tool:shape-stroke'),
        lessThan(y('control-slider-tool:shape-strokeWidth')),
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:shape-cornerRadius')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('shape-more-button')), findsOneWidget);

      // Changer d'outil passe par le retour aux outils puis la sélection :
      // les booléens ne sont plus dans les pilules de droite.
      await tester.tap(
        find.byKey(const ValueKey('bottom-options-close-button')),
      );
      await tester.pumpAndSettle();
      session.selectTool('layerSelect');
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('bottom-pill-layer-select')),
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
    'la colonne d\'actions défile verticalement avec des pilules verticales',
    (tester) async {
      const screenHeight = 360.0;
      final session = await _pumpShapeEditor(
        tester,
        size: const Size(390, screenHeight),
      );

      expect(find.byType(BottomToolPill), findsOneWidget);
      final scroll = find.byKey(const ValueKey('bottom-tool-pill-scroll'));
      expect(scroll, findsOneWidget);
      final outer = tester.widget<SingleChildScrollView>(scroll);
      expect(outer.scrollDirection, Axis.vertical);
      expect(outer.physics, isA<ClampingScrollPhysics>());
      final scrollables = find.descendant(
        of: find.byType(BottomToolPill),
        matching: find.byType(Scrollable),
      );
      expect(scrollables, findsOneWidget);
      expect(
        tester.state<ScrollableState>(scrollables).position.maxScrollExtent,
        greaterThan(0),
      );
      // Colonne trop haute pour l'écran : ancrée à gauche, elle défile.
      final viewport = tester.getRect(scroll);
      expect(viewport.left, closeTo(8, 1));
      expect(viewport.right, closeTo(8 + 46, 1));
      expect(viewport.top, closeTo(62, 1));
      expect(viewport.bottom, closeTo(screenHeight - 8, 1));
      expect(
        find.descendant(
          of: scroll,
          matching: find.byKey(const ValueKey('bottom-options-close')),
        ),
        findsOneWidget,
      );
      for (final key in const [
        'bottom-pill-pen-mode',
        'bottom-pill-nodes',
        'pen-validate-pill',
      ]) {
        final pill = find.byKey(ValueKey(key));
        expect(pill, findsOneWidget, reason: key);
        expect(tester.getSize(pill).width, 46, reason: key);
        expect(
          find.descendant(of: pill, matching: find.byType(Scrollable)),
          findsNothing,
          reason: '$key : contenu vertical sans défilement interne',
        );
      }
      final shapes = find.byKey(const ValueKey('bottom-pill-shapes'));
      expect(shapes, findsOneWidget);
      expect(
        find.descendant(of: shapes, matching: find.byType(Scrollable)),
        findsNothing,
      );
      expect(tester.getSize(shapes).height, 40);

      // Même sur un petit écran, le curseur d'épaisseur reste en ligne dans
      // le panneau Propriétés et pilote la session.
      await tester.ensureVisible(
        find.byKey(const ValueKey('control-slider-tool:shape-strokeWidth')),
      );
      await tester.pumpAndSettle();
      final slider = find.descendant(
        of: find.byKey(const ValueKey('control-slider-tool:shape-strokeWidth')),
        matching: find.byType(ElasticSlider),
      );
      expect(slider, findsOneWidget);
      expect(find.byType(PillSlider), findsNothing);
      final travel = tester.getSize(slider).width - 16;
      await tester.drag(slider, Offset(travel * (8 / 40), 0));
      await tester.pumpAndSettle();
      expect(
        session.numberValue(
          'tool:shape',
          catalog
              .toolById('pen')!
              .options
              .firstWhere((o) => o.id == 'strokeWidth'),
        ),
        closeTo(8, 1e-9),
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('la colonne d\'options reste à gauche sous le header', (
    tester,
  ) async {
    await _pumpShapeEditor(tester, size: const Size(1200, 900));
    // Le panneau Propriétés s'ouvre automatiquement au clic sur la Plume.
    expect(find.byKey(const ValueKey('layers-bottom-header')), findsOneWidget);
    expect(find.byKey(const ValueKey('pen-properties-panel')), findsOneWidget);

    final zone = tester.getRect(
      find.byKey(const ValueKey('bottom-tool-pill-scroll')),
    );
    final mode = tester.getRect(
      find.byKey(const ValueKey('bottom-pill-pen-mode')),
    );
    final nodes = tester.getRect(
      find.byKey(const ValueKey('bottom-pill-nodes')),
    );
    final validate = tester.getRect(
      find.byKey(const ValueKey('pen-validate-pill')),
    );
    final shapes = tester.getRect(
      find.byKey(const ValueKey('bottom-pill-shapes')),
    );
    final close = tester.getRect(
      find.byKey(const ValueKey('bottom-options-close')),
    );
    expect(zone.left, closeTo(8, 1));
    expect(zone.right, closeTo(8 + 46, 1));
    // La zone de scroll prend la hauteur réelle du contenu (et non toute la
    // colonne) et reste centrée verticalement : les zones vides au-dessus et
    // au-dessous laissent passer les gestes.
    expect(zone.top, greaterThan(62));
    expect(zone.bottom, lessThan(900 - 8));
    expect(zone.center.dy, closeTo((62 + 900 - 8) / 2, 1));
    expect(zone.height, closeTo(validate.bottom - close.top + 56, 1));
    // La croix de fermeture est en tête du contenu scrollable, suivie des
    // pilules d'options ; le groupe est centré verticalement dans la colonne
    // comme la colonne des outils de base.
    expect(close.bottom, lessThan(mode.top));
    expect(mode.top - close.bottom, closeTo(8, 1));
    expect(mode.top, lessThan(nodes.top));
    expect(nodes.top, lessThan(validate.top));
    expect((close.top + validate.bottom) / 2, closeTo(zone.center.dy, 1));
    expect(mode.center.dx, closeTo(nodes.center.dx, 0.5));
    expect(nodes.center.dx, closeTo(validate.center.dx, 0.5));
    expect(mode.width, 46);
    expect(nodes.width, 46);
    expect(validate.width, 46);
    expect(mode.height, 2 * 40 + 6);
    expect(nodes.height, 5 * 40 + 6);
    expect(validate.height, 1 * 40 + 6);
    expect(shapes.height, 40);
    expect(shapes.bottom, lessThanOrEqualTo(mode.bottom + 0.5));
    expect(
      find.descendant(
        of: find.byType(BottomToolPill),
        matching: find.byType(ElasticSlider),
      ),
      findsNothing,
    );
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('pen-properties-panel')),
        matching: find.byType(ElasticSlider),
      ),
      findsOneWidget,
    );
    expect(tester.takeException(), isNull);
  });
}
