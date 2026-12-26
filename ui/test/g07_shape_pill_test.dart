import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/boolean_icons.dart';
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
  await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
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

  testWidgets('le mode Formes de la Plume expose couleurs, valeurs et formes', (
    tester,
  ) async {
    final session = await _pumpShapeEditor(tester);

    expect(session.activeToolId, 'pen');
    expect(find.byType(BottomToolPill), findsOneWidget);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byType(BottomPill), findsNWidgets(4));
    for (final key in const [
      'bottom-pill-pen-mode',
      'pen-bottom-pill',
      'bottom-pill-nodes',
      'pen-validate-pill',
    ]) {
      expect(find.byKey(ValueKey(key)), findsOneWidget, reason: key);
    }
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

    // Par défaut : uniquement le Carré puis le bouton « … ».
    // Toutes les autres formes sont dans la fenêtre « Plus de formes ».
    expect(vectorShapeLibrary, hasLength(8));
    expect(primaryShapeLibrary, hasLength(1));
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
    expect(find.descendant(of: modePill, matching: shapesPill), findsOneWidget);
    expect(
      [
        for (final spec in primaryShapeLibrary)
          if (find
              .descendant(
                of: shapesPill,
                matching: find.byKey(ValueKey('shape-chip-${spec.kind}')),
              )
              .evaluate()
              .isNotEmpty)
            spec.kind,
      ],
      ['rectangle'],
    );
    for (final spec in primaryShapeLibrary) {
      final button = find.descendant(
        of: shapesPill,
        matching: find.byKey(ValueKey('shape-chip-${spec.kind}')),
      );
      expect(button, findsOneWidget, reason: spec.kind);
      expect(tester.getSize(button), const Size(40, 40), reason: spec.kind);
      expect(find.byTooltip(spec.label), findsOneWidget);
    }
    expect(find.byTooltip('Carré'), findsOneWidget);
    expect(find.byTooltip('Rond'), findsNothing);
    expect(find.byTooltip('Plus de formes'), findsOneWidget);
    for (final spec in moreShapeLibrary) {
      expect(
        find.byKey(ValueKey('shape-chip-${spec.kind}')),
        findsNothing,
        reason: spec.kind,
      );
    }

    // Le bouton « … » ouvre la fenêtre avec toutes les autres formes.
    final moreButton = find.byKey(const ValueKey('shape-more-button'));
    final moreRect = tester.getRect(moreButton);
    final squareRect = tester.getRect(
      find.byKey(const ValueKey('shape-chip-rectangle')),
    );
    expect(moreRect.top, greaterThanOrEqualTo(squareRect.bottom));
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
    await tester.tap(find.byKey(const ValueKey('shape-more-window-close')));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('shape-more-window')), findsNothing);

    // Même pilule de style que la Plume : Remplissage, Contour, Épaisseur,
    // dans l'ordre, en boutons 40 × 40.
    final controlsPill = find.byKey(const ValueKey('pen-bottom-pill'));
    expect(controlsPill, findsOneWidget);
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
        find.descendant(of: controlsPill, matching: entry.value),
        findsOneWidget,
        reason: entry.key,
      );
      expect(
        tester.getSize(entry.value),
        const Size(40, 40),
        reason: entry.key,
      );
    }
    expect(
      find.descendant(of: controlsPill, matching: find.byType(PillButton)),
      findsNWidgets(3),
    );
    expect(tester.getCenter(fill).dy, lessThan(tester.getCenter(stroke).dy));
    expect(
      tester.getCenter(stroke).dy,
      lessThan(tester.getCenter(strokeWidth).dy),
    );
    expect(
      find.byKey(const ValueKey('control-slider-tool:shape-cornerRadius')),
      findsNothing,
    );
    expect(
      find.descendant(
        of: strokeWidth,
        matching: find.byIcon(Icons.line_weight),
      ),
      findsOneWidget,
    );
    expect(
      find.descendant(of: controlsPill, matching: find.byType(Slider)),
      findsNothing,
    );
    expect(find.byType(PillSlider), findsNothing);

    // Appui sur l'épaisseur : le curseur réutilisable apparaît dans une
    // petite pilule à droite du bouton.
    final strokeWidthSpec = catalog
        .toolById('pen')!
        .options
        .firstWhere((o) => o.id == 'strokeWidth');
    await tester.tap(strokeWidth);
    await tester.pumpAndSettle();
    final sliderPill = find.byKey(const ValueKey('shape-value-slider-pill'));
    expect(sliderPill, findsOneWidget);
    expect(find.byType(PillSlider), findsOneWidget);
    expect(
      find.byKey(const ValueKey('shape-value-slider-strokeWidth')),
      findsOneWidget,
    );
    expect(
      find.descendant(of: sliderPill, matching: find.byType(Text)),
      findsNothing,
    );
    final popupRect = tester.getRect(sliderPill);
    expect(popupRect.left, greaterThanOrEqualTo(8 - 0.5));
    expect(popupRect.right, lessThanOrEqualTo(1200 - 8 + 0.5));
    expect(popupRect.top, greaterThanOrEqualTo(8 - 0.5));
    expect(popupRect.bottom, lessThanOrEqualTo(900 - 8 + 0.5));
    final slider = find.descendant(
      of: sliderPill,
      matching: find.byType(CenterReturnSlider),
    );
    expect(slider, findsOneWidget);

    // L'indicateur de tracé est centré au-dessus du curseur et suit la valeur.
    final preview = find.byKey(const ValueKey('shape-stroke-width-preview'));
    expect(preview, findsOneWidget);
    expect(find.descendant(of: sliderPill, matching: preview), findsNothing);
    expect(
      tester.getRect(preview).bottom,
      lessThanOrEqualTo(tester.getRect(sliderPill).top),
    );
    StrokeSizePreviewPainter previewPainter() =>
        tester
                .widget<CustomPaint>(
                  find.byKey(const ValueKey('stroke-size-preview-circle')),
                )
                .painter!
            as StrokeSizePreviewPainter;
    final painterBefore = previewPainter();
    final centerBefore = painterBefore.centerFor(const Size(198, 72));
    expect(tester.widget<StrokeSizePreview>(preview).value, 0);
    expect(centerBefore, const Offset(99, 36));

    final width = tester.getSize(slider).width;
    final dx = (width - 16) * 0.1;
    final gesture = await tester.startGesture(tester.getCenter(slider));
    await gesture.moveBy(Offset(dx, 0));
    await tester.pump();
    await gesture.up();
    await tester.pumpAndSettle();
    expect(session.numberValue('tool:shape', strokeWidthSpec), 4);
    final painterAfter = previewPainter();
    expect(tester.widget<StrokeSizePreview>(preview).value, 4);
    expect(find.text('4 px'), findsOneWidget);
    expect(painterAfter.centerFor(const Size(198, 72)), centerBefore);
    expect(
      painterAfter.diameter,
      closeTo((4 * painterAfter.displayScale).clamp(4.0, 64.0), 0.01),
    );

    // Second appui : la pilule de curseur se referme.
    await tester.tap(strokeWidth);
    await tester.pumpAndSettle();
    expect(sliderPill, findsNothing);
    expect(find.byType(PillSlider), findsNothing);

    // Un appui en dehors referme aussi la pilule de curseur.
    await tester.tap(strokeWidth);
    await tester.pumpAndSettle();
    expect(sliderPill, findsOneWidget);
    await tester.tapAt(const Offset(600, 450));
    await tester.pumpAndSettle();
    expect(sliderPill, findsNothing);
  });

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
      for (final spec in primaryShapeLibrary) {
        expect(
          find.byKey(ValueKey('shape-chip-${spec.kind}')),
          findsOneWidget,
          reason: spec.kind,
        );
      }
      expect(find.byKey(const ValueKey('shape-more-button')), findsOneWidget);
      for (final spec in moreShapeLibrary) {
        expect(
          find.byKey(ValueKey('shape-chip-${spec.kind}')),
          findsNothing,
          reason: spec.kind,
        );
      }
      expect(find.byKey(const ValueKey('shape-chip-diamond')), findsNothing);
    },
  );

  testWidgets(
    'Sélection de calque expose la pilule Booléens avec les 4 opérations',
    (tester) async {
      final session = await _pumpShapeEditor(tester);
      session.selectTool('layerSelect');
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'layerSelect');
      expect(find.byType(BottomPill), findsNWidgets(4));

      final booleansPill = find.byKey(const ValueKey('bottom-pill-booleans'));
      expect(booleansPill, findsOneWidget);
      expect(find.byKey(const ValueKey('bottom-pill-shapes')), findsNothing);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byKey(const ValueKey('shape-chip-star')), findsNothing);

      double y(String key) => tester.getCenter(find.byKey(ValueKey(key))).dy;
      // Les 4 opérations booléennes, en icônes 40 × 40.
      for (final action in const [
        'union',
        'subtract',
        'intersect',
        'exclude',
      ]) {
        final button = find.byKey(ValueKey('vector-boolean-$action'));
        expect(button, findsOneWidget, reason: action);
        expect(tester.getSize(button), const Size(40, 40), reason: action);
      }
      final booleanY = [
        for (final action in const [
          'union',
          'subtract',
          'intersect',
          'exclude',
        ])
          y('vector-boolean-$action'),
      ];
      for (var i = 1; i < booleanY.length; i++) {
        expect(booleanY[i - 1], lessThan(booleanY[i]));
      }
      // L'icône Exclusion est un XOR : deux disques pleins, intersection vide.
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('vector-boolean-exclude')),
          matching: find.byType(BooleanExclusionIcon),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('vector-boolean-exclude')),
          matching: find.byIcon(Icons.join_left),
        ),
        findsNothing,
      );
      // La Soustraction reprend la même géométrie de deux disques (A − B).
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('vector-boolean-subtract')),
          matching: find.byType(BooleanSubtractIcon),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('vector-boolean-subtract')),
          matching: find.byIcon(Icons.remove),
        ),
        findsNothing,
      );
    },
  );

  testWidgets(
    'les pilules Forme et Sélection de calque suivent l\'ordre demandé',
    (tester) async {
      final session = await _pumpShapeEditor(tester);

      // La première pilule regroupe le bouton Plume et les formes, suivie des
      // mêmes pilules de style, de nœuds et de validation que la Plume.
      double y(String key) => tester.getCenter(find.byKey(ValueKey(key))).dy;
      expect(y('bottom-pill-pen-mode'), lessThan(y('pen-bottom-pill')));
      expect(y('pen-bottom-pill'), lessThan(y('bottom-pill-nodes')));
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
      final shapeY = [
        for (final spec in primaryShapeLibrary) y('shape-chip-${spec.kind}'),
        y('shape-more-button'),
      ];
      for (var i = 1; i < shapeY.length; i++) {
        expect(shapeY[i - 1], lessThan(shapeY[i]));
      }

      // Changer d'outil passe par le retour aux outils puis la sélection.
      await tester.tap(
        find.byKey(const ValueKey('bottom-options-close-button')),
      );
      await tester.pumpAndSettle();
      session.selectTool('layerSelect');
      await tester.pumpAndSettle();
      final bools = [
        for (final action in const [
          'union',
          'subtract',
          'intersect',
          'exclude',
        ])
          y('vector-boolean-$action'),
      ];
      for (var i = 1; i < bools.length; i++) {
        expect(bools[i - 1], lessThan(bools[i]));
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
      // Colonne trop haute pour l'écran : ancrée à droite, elle défile.
      final viewport = tester.getRect(scroll);
      expect(viewport.right, closeTo(390 - 8, 1));
      expect(viewport.left, closeTo(390 - 8 - 46, 1));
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
        'pen-bottom-pill',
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
      expect(tester.getSize(shapes).height, 2 * 40);

      // Même sur un petit écran, le bouton ouvre le curseur à droite et reste
      // manipulable.
      final valueButton = find.byKey(
        const ValueKey('control-slider-tool:shape-strokeWidth'),
      );
      await tester.ensureVisible(valueButton);
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);
      await tester.tap(valueButton);
      await tester.pumpAndSettle();
      final sliderPill = find.byKey(const ValueKey('shape-value-slider-pill'));
      expect(sliderPill, findsOneWidget);
      final slider = find.descendant(
        of: sliderPill,
        matching: find.byType(CenterReturnSlider),
      );
      final trackWidth = tester.getSize(slider).width;
      await tester.drag(slider, Offset((trackWidth - 16) * 0.2, 0));
      await tester.pumpAndSettle();
      final popupRect = tester.getRect(sliderPill);
      expect(popupRect.left, greaterThanOrEqualTo(8 - 0.5));
      expect(popupRect.right, lessThanOrEqualTo(390 - 8 + 0.5));
      expect(popupRect.top, greaterThanOrEqualTo(8 - 0.5));
      expect(popupRect.bottom, lessThanOrEqualTo(screenHeight - 8 + 0.5));
      expect(
        session.numberValue(
          'tool:shape',
          catalog
              .toolById('pen')!
              .options
              .firstWhere((o) => o.id == 'strokeWidth'),
        ),
        greaterThan(0),
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('la colonne d\'options reste à droite sous le header', (
    tester,
  ) async {
    await _pumpShapeEditor(tester, size: const Size(1200, 900));
    // L'en-tête Calques reste visible en bas à gauche, replié.
    expect(find.byKey(const ValueKey('layers-bottom-header')), findsOneWidget);
    expect(find.byKey(const ValueKey('layers-bottom-body')), findsNothing);

    final zone = tester.getRect(
      find.byKey(const ValueKey('bottom-tool-pill-scroll')),
    );
    final mode = tester.getRect(
      find.byKey(const ValueKey('bottom-pill-pen-mode')),
    );
    final style = tester.getRect(find.byKey(const ValueKey('pen-bottom-pill')));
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
    expect(zone.right, closeTo(1200 - 8, 1));
    expect(zone.left, closeTo(1200 - 8 - 46, 1));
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
    expect(mode.top, lessThan(style.top));
    expect(style.top, lessThan(nodes.top));
    expect(nodes.top, lessThan(validate.top));
    expect((close.top + validate.bottom) / 2, closeTo(zone.center.dy, 1));
    expect(mode.center.dx, closeTo(style.center.dx, 0.5));
    expect(style.center.dx, closeTo(nodes.center.dx, 0.5));
    expect(nodes.center.dx, closeTo(validate.center.dx, 0.5));
    expect(mode.width, 46);
    expect(style.width, 46);
    expect(nodes.width, 46);
    expect(validate.width, 46);
    expect(style.height, 3 * 40 + 6);
    expect(nodes.height, 3 * 40 + 6);
    expect(validate.height, 1 * 40 + 6);
    expect(shapes.height, 2 * 40);
    expect(shapes.bottom, lessThanOrEqualTo(style.top + 0.5));
    expect(
      find.descendant(
        of: find.byType(BottomToolPill),
        matching: find.byType(Slider),
      ),
      findsNothing,
    );
    expect(tester.takeException(), isNull);
  });
}
