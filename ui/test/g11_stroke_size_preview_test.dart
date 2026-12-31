import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:pixelity/features/editor/panels/draw_properties_panel.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

Future<MockSession> _pumpDraw(
  WidgetTester tester, {
  String mode = 'Peinture',
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
  addTearDown(tester.view.reset);
  final session = MockSession();
  addTearDown(session.dispose);
  session.selectLayer('l-bg');
  session.selectTool('hand');
  session.setChoice('tool:draw', 'mode', mode);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await tester.pumpAndSettle();
  await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-draw')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('layers-bottom-header')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-properties')));
  await tester.pumpAndSettle();
  return session;
}

void main() {
  testWidgets(
    'le mode Peinture expose un curseur de taille en ligne dans Propriétés',
    (tester) async {
      final session = await _pumpDraw(tester);
      final sizeSpec = catalog
          .toolById('draw')!
          .options
          .firstWhere((option) => option.id == 'size');

      final row = find.byKey(const ValueKey('control-slider-tool:draw-size'));
      expect(row, findsOneWidget);
      expect(
        find.byKey(const ValueKey('draw-size-preview')),
        findsNothing,
        reason: 'aucun aperçu au repos',
      );
      final slider = find.descendant(of: row, matching: find.byType(Slider));
      expect(slider, findsOneWidget);
      expect(
        find.byKey(const ValueKey('draw-value-slider-pill')),
        findsNothing,
      );
      expect(
        find.descendant(of: row, matching: find.text('40 px')),
        findsOneWidget,
      );

      // La valeur se met à jour en ligne et reste synchronisée avec la session.
      final sliderWidth = tester.getSize(slider).width;
      await tester.drag(slider, Offset(sliderWidth * 0.25, 0));
      await tester.pumpAndSettle();
      final updated = session.numberValue('tool:draw', sizeSpec);
      expect(updated, greaterThan(40));
      expect(
        find.descendant(of: row, matching: find.text('${updated.round()} px')),
        findsOneWidget,
      );
      expect(tester.widget<Slider>(slider).value, closeTo(updated, 1e-9));
    },
  );

  testWidgets(
    'le mode Gomme partage le même curseur de taille en ligne dans Propriétés',
    (tester) async {
      final session = await _pumpDraw(tester, mode: 'Gomme');
      final sizeSpec = catalog
          .toolById('draw')!
          .options
          .firstWhere((option) => option.id == 'size');

      final row = find.byKey(const ValueKey('control-slider-tool:draw-size'));
      expect(row, findsOneWidget);
      final slider = find.descendant(of: row, matching: find.byType(Slider));
      expect(slider, findsOneWidget);
      expect(
        find.descendant(of: row, matching: find.text('40 px')),
        findsOneWidget,
      );

      tester.widget<Slider>(slider).onChanged!(120);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', sizeSpec), closeTo(120, 1e-9));
      expect(
        find.descendant(of: row, matching: find.text('120 px')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('draw-value-slider-pill')),
        findsNothing,
      );
    },
  );

  testWidgets(
    'le curseur de taille reste en ligne et modifiable sans fenêtre flottante',
    (tester) async {
      await _pumpDraw(tester);
      final slider = find.descendant(
        of: find.byKey(const ValueKey('control-slider-tool:draw-size')),
        matching: find.byType(Slider),
      );
      expect(slider, findsOneWidget);
      await tester.tap(slider);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('draw-value-slider-pill')),
        findsNothing,
      );
      expect(slider, findsOneWidget);
    },
  );

  testWidgets(
    'l’aperçu de taille Dessin apparaît en superposition pendant le réglage et suit le zoom',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('draw');
      final sizeSpec = catalog
          .toolById('draw')!
          .options
          .firstWhere((option) => option.id == 'size');
      final zoom = CanvasZoom();
      addTearDown(zoom.dispose);
      zoom.setFit(1);
      zoom.setFactor(2);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Center(
              child: SizedBox(
                width: 320,
                child: DrawPropertiesPanel(session: session, zoom: zoom),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final row = find.byKey(const ValueKey('control-slider-tool:draw-size'));
      final slider = find.descendant(of: row, matching: find.byType(Slider));
      expect(
        find.byKey(const ValueKey('draw-size-preview')),
        findsNothing,
        reason: 'aucun aperçu au repos',
      );

      final travel = tester.getSize(slider).width;
      final gesture = await tester.startGesture(tester.getCenter(slider));
      await gesture.moveBy(Offset(travel * 0.15, 0));
      await tester.pump();

      final value = session.numberValue('tool:draw', sizeSpec).toDouble();
      expect(value, greaterThan(40));
      final preview = find.byKey(const ValueKey('draw-size-preview'));
      expect(preview, findsOneWidget);
      expect(
        tester.getCenter(preview).dx,
        closeTo(tester.getCenter(slider).dx, 0.5),
      );
      expect(
        tester.getRect(preview).bottom,
        lessThanOrEqualTo(tester.getRect(slider).top + 0.5),
      );
      StrokeSizePreviewPainter painter() =>
          tester
                  .widget<CustomPaint>(
                    find.descendant(
                      of: preview,
                      matching: find.byKey(
                        const ValueKey('stroke-size-preview-circle'),
                      ),
                    ),
                  )
                  .painter!
              as StrokeSizePreviewPainter;
      expect(painter().value, closeTo(value, 1e-9));
      expect(painter().displayScale, closeTo(2, 1e-9));
      expect(painter().diameter, closeTo((value * 2).clamp(4.0, 64.0), 0.01));

      zoom.setFactor(0.5);
      await tester.pump();
      expect(find.byKey(const ValueKey('draw-size-preview')), findsOneWidget);
      expect(painter().displayScale, closeTo(0.5, 1e-9));
      expect(painter().diameter, closeTo((value * 0.5).clamp(4.0, 64.0), 0.01));

      // Relâcher masque l'aperçu superposé sans déplacer la mise en page.
      await gesture.up();
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('draw-size-preview')), findsNothing);
      expect(tester.getSize(row).height, closeTo(40, 0.5));
    },
  );
}
