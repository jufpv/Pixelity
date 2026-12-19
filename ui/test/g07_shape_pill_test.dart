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
      // petite pilule au-dessus du bouton.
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
      expect(popupRect.bottom, lessThanOrEqualTo(triggerRect.top - 4));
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

      double x(String key) => tester.getCenter(find.byKey(ValueKey(key))).dx;
      expect(x('bottom-pill-colors'), lessThan(x('bottom-pill-values')));
      expect(x('bottom-pill-values'), lessThan(x('bottom-pill-shapes')));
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
      final booleanX = [
        for (final action in const [
          'union',
          'subtract',
          'intersect',
          'exclude',
        ])
          x('vector-boolean-$action'),
      ];
      for (var i = 1; i < booleanX.length; i++) {
        expect(booleanX[i - 1], lessThan(booleanX[i]));
      }
    },
  );

  testWidgets(
    'la zone d\'actions du bas défile horizontalement sans scroll dans les pilules',
    (tester) async {
      final session = await _pumpShapeEditor(
        tester,
        size: const Size(390, 844),
      );

      expect(find.byType(BottomToolPill), findsOneWidget);
      final scroll = find.byKey(const ValueKey('bottom-tool-pill-scroll'));
      expect(scroll, findsOneWidget);
      final scrollable = find.descendant(
        of: find.byType(BottomToolPill),
        matching: find.byType(Scrollable),
      );
      expect(scrollable, findsOneWidget);
      final axis = tester.widget<Scrollable>(scrollable).axisDirection;
      expect(axis == AxisDirection.right || axis == AxisDirection.left, isTrue);
      final position = tester.state<ScrollableState>(scrollable).position;
      expect(position.maxScrollExtent, greaterThan(0));
      for (final pill in tester.widgetList<BottomPill>(
        find.byType(BottomPill),
      )) {
        expect(pill, isNotNull);
      }
      for (final key in const [
        'bottom-pill-colors',
        'bottom-pill-values',
        'bottom-pill-shapes',
      ]) {
        expect(
          find.descendant(
            of: find.byKey(ValueKey(key)),
            matching: find.byType(Scrollable),
          ),
          findsNothing,
          reason: key,
        );
      }

      // Aucune pilule ne possède son propre défilement.
      for (final key in const ['bottom-pill-colors', 'bottom-pill-values']) {
        expect(
          find.descendant(
            of: find.byKey(ValueKey(key)),
            matching: find.byType(Scrollable),
          ),
          findsNothing,
          reason: key,
        );
      }
      // Même sur téléphone, le bouton ouvre le curseur au-dessus et reste
      // manipulable.
      final valueButton = find.byKey(
        const ValueKey('control-slider-tool:shape-strokeWidth'),
      );
      await tester.ensureVisible(valueButton);
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);
      await tester.tap(valueButton);
      await tester.pumpAndSettle();
      final slider = find.descendant(
        of: find.byKey(const ValueKey('shape-value-slider-pill')),
        matching: find.byType(Slider),
      );
      expect(slider, findsOneWidget);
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
    'la zone de scroll reste centrée entre les calques et le rail d\'outils',
    (tester) async {
      await _pumpShapeEditor(tester, size: const Size(1200, 900));

      final layers = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );
      final rail = tester.getRect(find.byKey(const ValueKey('editor-rail')));
      final zone = tester.getRect(
        find.byKey(const ValueKey('bottom-tool-pill-scroll')),
      );
      expect(zone.left, greaterThanOrEqualTo(rail.right + 12 - 0.5));
      expect(zone.right, lessThanOrEqualTo(layers.left - 12 + 0.5));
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
