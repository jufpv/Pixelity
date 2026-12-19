import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/boolean_icons.dart';
import 'package:imagin/core/pill_slider.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/domain/models.dart';
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
import 'package:imagin/features/editor/vector_tools.dart';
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
    'l\'outil Forme expose 3 pilules d\'icônes : couleurs, valeurs et formes',
    (tester) async {
      final session = await _pumpShapeEditor(tester);

      expect(session.activeToolId, 'shape');
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomPill), findsNWidgets(3));
      for (final key in const [
        'bottom-pill-colors',
        'bottom-pill-values',
        'bottom-pill-shapes',
      ]) {
        expect(find.byKey(ValueKey(key)), findsOneWidget, reason: key);
      }
      expect(find.byKey(const ValueKey('bottom-pill-booleans')), findsNothing);
      expect(find.byKey(const ValueKey('shape-more-button')), findsNothing);

      // Aucun texte visible dans la zone d'actions du bas.
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Text),
        ),
        findsNothing,
      );

      // Les 10 formes, en boutons standard 40 × 40.
      final shapesPill = find.byKey(const ValueKey('bottom-pill-shapes'));
      for (final spec in vectorShapeLibrary) {
        final button = find.descendant(
          of: shapesPill,
          matching: find.byKey(ValueKey('shape-chip-${spec.kind}')),
        );
        expect(button, findsOneWidget, reason: spec.kind);
        expect(tester.getSize(button), const Size(40, 40), reason: spec.kind);
        expect(find.byTooltip(spec.label), findsOneWidget);
      }

      // Pilule 2 : trait puis remplissage, en boutons 40 × 40.
      final colorsPill = find.byKey(const ValueKey('bottom-pill-colors'));
      final stroke = find.byKey(
        const ValueKey('control-color-tool:shape-stroke'),
      );
      final fill = find.byKey(const ValueKey('control-color-tool:shape-fill'));
      expect(stroke, findsOneWidget);
      expect(fill, findsOneWidget);
      expect(tester.getSize(stroke), const Size(40, 40));
      expect(tester.getSize(fill), const Size(40, 40));
      expect(tester.getCenter(fill).dx, lessThan(tester.getCenter(stroke).dx));
      expect(colorsPill, findsOneWidget);

      // Pilule 3 : deux boutons d'icônes ; les curseurs sont masqués.
      final valuesPill = find.byKey(const ValueKey('bottom-pill-values'));
      final strokeWidth = find.byKey(
        const ValueKey('control-slider-tool:shape-strokeWidth'),
      );
      final cornerRadius = find.byKey(
        const ValueKey('control-slider-tool:shape-cornerRadius'),
      );
      expect(strokeWidth, findsOneWidget);
      expect(cornerRadius, findsOneWidget);
      expect(tester.getSize(strokeWidth), const Size(40, 40));
      expect(tester.getSize(cornerRadius), const Size(40, 40));
      expect(
        find.descendant(
          of: strokeWidth,
          matching: find.byIcon(Icons.line_weight),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: cornerRadius,
          matching: find.byIcon(Icons.rounded_corner),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(of: valuesPill, matching: find.byType(Slider)),
        findsNothing,
      );
      expect(find.byType(PillSlider), findsNothing);

      // Appui sur l'épaisseur : le curseur réutilisable apparaît dans une
      // petite pilule sous le bouton.
      final strokeWidthSpec = catalog
          .toolById('shape')!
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
      final triggerRect = tester.getRect(strokeWidth);
      final popupRect = tester.getRect(sliderPill);
      expect(popupRect.top, greaterThanOrEqualTo(triggerRect.bottom + 4));
      expect(popupRect.left, greaterThanOrEqualTo(8 - 0.5));
      expect(popupRect.right, lessThanOrEqualTo(1200 - 8 + 0.5));
      final slider = find.descendant(
        of: sliderPill,
        matching: find.byType(Slider),
      );
      expect(slider, findsOneWidget);

      // L'indicateur de tracé est placé au-dessus du curseur et suit la valeur.
      final preview = find.byKey(
        const ValueKey('shape-stroke-width-preview'),
      );
      expect(preview, findsOneWidget);
      expect(
        find.descendant(of: sliderPill, matching: preview),
        findsNothing,
      );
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
      final centerBefore = painterBefore.centerFor(const Size(192, 64));
      final thicknessBefore = painterBefore.diameter;
      expect(tester.widget<StrokeSizePreview>(preview).value, 0);

      tester.widget<Slider>(slider).onChanged!(4);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:shape', strokeWidthSpec), 4);
      final painterAfter = previewPainter();
      expect(tester.widget<StrokeSizePreview>(preview).value, 4);
      expect(
        painterAfter.centerFor(const Size(192, 64)).dx,
        greaterThan(centerBefore.dx),
      );
      expect(painterAfter.diameter, greaterThan(thicknessBefore));

      // Appui sur l'arrondi : le curseur change de cible dans la même pilule.
      await tester.tap(cornerRadius);
      await tester.pumpAndSettle();
      expect(sliderPill, findsOneWidget);
      expect(
        find.byKey(const ValueKey('shape-value-slider-cornerRadius')),
        findsOneWidget,
      );
      expect(preview, findsNothing);
      expect(
        find.descendant(
          of: sliderPill,
          matching: find.byIcon(Icons.rounded_corner),
        ),
        findsOneWidget,
      );
      // Second appui : la pilule de curseur se referme.
      await tester.tap(cornerRadius);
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
    },
  );

  testWidgets('l\'outil Booléens expose la pilule booléens déplacée', (
    tester,
  ) async {
    final session = await _pumpShapeEditor(tester);
    session.selectTool('boolean');
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'boolean');
    expect(find.byType(BottomPill), findsNWidgets(1));

    final booleansPill = find.byKey(const ValueKey('bottom-pill-booleans'));
    expect(booleansPill, findsOneWidget);
    expect(find.byKey(const ValueKey('bottom-pill-shapes')), findsNothing);
    expect(find.byType(ToolSettingsPanel), findsNothing);
    expect(find.byKey(const ValueKey('shape-chip-star')), findsNothing);

    double x(String key) => tester.getCenter(find.byKey(ValueKey(key))).dx;
    // Les 4 opérations booléennes, en icônes 40 × 40.
    for (final action in const ['union', 'subtract', 'intersect', 'exclude']) {
      final button = find.byKey(ValueKey('vector-boolean-$action'));
      expect(button, findsOneWidget, reason: action);
      expect(tester.getSize(button), const Size(40, 40), reason: action);
    }
    final booleanX = [
      for (final action in const ['union', 'subtract', 'intersect', 'exclude'])
        x('vector-boolean-$action'),
    ];
    for (var i = 1; i < booleanX.length; i++) {
      expect(booleanX[i - 1], lessThan(booleanX[i]));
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
  });

  testWidgets(
    'les pilules Forme et Sélection de calque suivent l\'ordre demandé',
    (tester) async {
      final session = await _pumpShapeEditor(tester);

      // Les pilules sont empilées verticalement dans l'ordre demandé :
      // couleurs, valeurs puis formes.
      double y(String key) => tester.getCenter(find.byKey(ValueKey(key))).dy;
      expect(y('bottom-pill-colors'), lessThan(y('bottom-pill-values')));
      expect(y('bottom-pill-values'), lessThan(y('bottom-pill-shapes')));
      double x(String key) => tester.getCenter(find.byKey(ValueKey(key))).dx;
      expect(
        x('control-color-tool:shape-fill'),
        lessThan(x('control-color-tool:shape-stroke')),
      );
      expect(
        x('control-slider-tool:shape-strokeWidth'),
        lessThan(x('control-slider-tool:shape-cornerRadius')),
      );
      final shapeX = [
        for (final spec in vectorShapeLibrary) x('shape-chip-${spec.kind}'),
      ];
      for (var i = 1; i < shapeX.length; i++) {
        expect(shapeX[i - 1], lessThan(shapeX[i]));
      }

      session.selectTool('boolean');
      await tester.pumpAndSettle();
      double booleanX(String key) =>
          tester.getCenter(find.byKey(ValueKey(key))).dx;
      final bools = [
        for (final action in const [
          'union',
          'subtract',
          'intersect',
          'exclude',
        ])
          booleanX('vector-boolean-$action'),
      ];
      for (var i = 1; i < bools.length; i++) {
        expect(bools[i - 1], lessThan(bools[i]));
      }
    },
  );

  testWidgets(
    'la colonne d\'actions défile verticalement et les pilules larges restent accessibles',
    (tester) async {
      final session = await _pumpShapeEditor(
        tester,
        size: const Size(390, 844),
      );

      expect(find.byType(BottomToolPill), findsOneWidget);
      final scroll = find.byKey(const ValueKey('bottom-tool-pill-scroll'));
      expect(scroll, findsOneWidget);
      final outer = tester.widget<SingleChildScrollView>(scroll);
      expect(outer.scrollDirection, Axis.vertical);
      expect(outer.physics, isA<ClampingScrollPhysics>());
      final scrollable = find.descendant(
        of: find.byType(BottomToolPill),
        matching: find.byType(Scrollable),
      );
      final axes = [
        for (final element in scrollable.evaluate())
          (element.widget as Scrollable).axisDirection,
      ];
      expect(
        axes.where(
          (axis) => axis == AxisDirection.down || axis == AxisDirection.up,
        ),
        hasLength(1),
      );
      for (final key in const [
        'bottom-pill-colors',
        'bottom-pill-values',
        'bottom-pill-shapes',
      ]) {
        final pill = find.byKey(ValueKey(key));
        expect(pill, findsOneWidget, reason: key);
        final inner = find.descendant(
          of: pill,
          matching: find.byType(Scrollable),
        );
        expect(inner, findsOneWidget, reason: '$key : contenu horizontal');
        final innerScroll = tester.widget<Scrollable>(inner);
        expect(
          innerScroll.axisDirection == AxisDirection.right ||
              innerScroll.axisDirection == AxisDirection.left,
          isTrue,
          reason: key,
        );
      }
      // Sur téléphone la rangée des 10 formes dépasse la largeur disponible
      // et se parcourt horizontalement sans élargir la colonne.
      final shapesScroll = find.descendant(
        of: find.byKey(const ValueKey('bottom-pill-shapes')),
        matching: find.byType(Scrollable),
      );
      expect(
        tester.state<ScrollableState>(shapesScroll).position.maxScrollExtent,
        greaterThan(0),
      );

      // Même sur téléphone, le bouton ouvre le curseur sous lui et reste
      // manipulable.
      final valueButton = find.byKey(
        const ValueKey('control-slider-tool:shape-strokeWidth'),
      );
      await tester.ensureVisible(valueButton);
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);
      await tester.tap(valueButton);
      await tester.pumpAndSettle();
      final sliderPill = find.byKey(
        const ValueKey('shape-value-slider-pill'),
      );
      expect(sliderPill, findsOneWidget);
      final slider = find.descendant(
        of: sliderPill,
        matching: find.byType(Slider),
      );
      expect(slider, findsOneWidget);
      expect(tester.getRect(sliderPill).left, greaterThanOrEqualTo(8 - 0.5));
      expect(
        tester.getRect(sliderPill).right,
        lessThanOrEqualTo(390 - 8 + 0.5),
      );
      await tester.drag(slider, const Offset(30, 0));
      await tester.pumpAndSettle();
      expect(
        session.numberValue(
          'tool:shape',
          catalog
              .toolById('shape')!
              .options
              .firstWhere((o) => o.id == 'strokeWidth'),
        ),
        greaterThan(0),
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'la colonne d\'actions est à gauche, à droite des outils principaux',
    (tester) async {
      await _pumpShapeEditor(tester, size: const Size(1200, 900));

      final layers = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );
      final rail = tester.getRect(find.byKey(const ValueKey('editor-rail')));
      final primary = tester.getRect(
        find.byKey(const ValueKey('rail-pill-primary-tools')),
      );
      final zone = tester.getRect(
        find.byKey(const ValueKey('bottom-tool-pill-scroll')),
      );
      final first = tester.getRect(
        find.byKey(const ValueKey('bottom-pill-colors')),
      );
      final second = tester.getRect(
        find.byKey(const ValueKey('bottom-pill-values')),
      );
      final third = tester.getRect(
        find.byKey(const ValueKey('bottom-pill-shapes')),
      );
      expect(zone.left, closeTo(primary.right + 8, 1));
      expect(zone.top, closeTo(62, 1));
      expect(zone.left, greaterThan(rail.right));
      expect(zone.right, lessThanOrEqualTo(layers.left - 8 + 0.5));
      expect(first.top, lessThan(second.top));
      expect(second.top, lessThan(third.top));
      expect(first.left, closeTo(second.left, 0.5));
      expect(second.left, closeTo(third.left, 0.5));
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Slider),
        ),
        findsNothing,
      );
      expect(tester.takeException(), isNull);
    },
  );
}
