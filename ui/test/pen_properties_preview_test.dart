import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/elastic_slider.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:pixelity/features/editor/panels/pen_properties_panel.dart';
import 'package:material_ui/material_ui.dart';

import 'support/mock_session.dart';

void main() {
  testWidgets(
    'l’aperçu d’épaisseur apparaît en superposition pendant le réglage et suit le zoom',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      session.selectTool('pen');
      session.setNumber('tool:pen', 'strokeWidth', 10);
      final strokeWidthSpec = catalog
          .toolById('pen')!
          .options
          .firstWhere((option) => option.id == 'strokeWidth');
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
                child: PenPropertiesPanel(session: session, zoom: zoom),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final slider = find.byType(ElasticSlider);
      expect(slider, findsOneWidget);
      expect(tester.widget<ElasticSlider>(slider).max, 500);
      expect(
        find.byKey(const ValueKey('pen-stroke-width-preview')),
        findsNothing,
        reason: 'aucun aperçu au repos',
      );
      expect(find.text('10 px'), findsOneWidget);

      StrokeSizePreviewPainter painter(Finder preview) =>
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

      final travel = tester.getSize(slider).width - 16;
      final center = tester.getCenter(slider);
      final gesture = await tester.startGesture(center);
      await gesture.moveBy(Offset(travel * (10 / 500), 0));
      await tester.pump();

      expect(
        session.numberValue('tool:pen', strokeWidthSpec),
        closeTo(20, 1e-9),
      );
      final preview = find.byKey(const ValueKey('pen-stroke-width-preview'));
      expect(preview, findsOneWidget);
      // L'aperçu est superposé au-dessus du curseur, centré sur lui.
      expect(
        tester.getCenter(preview).dx,
        closeTo(tester.getCenter(slider).dx, 0.5),
      );
      expect(
        tester.getRect(preview).bottom,
        lessThanOrEqualTo(tester.getRect(slider).top + 0.5),
      );
      expect(
        find.descendant(of: preview, matching: find.text('20 px')),
        findsOneWidget,
      );

      // Zoom 200 % : le diamètre affiché est 20 px × 2 = 40 px.
      expect(painter(preview).value, 20);
      expect(painter(preview).displayScale, closeTo(2, 1e-9));
      expect(painter(preview).diameter, closeTo(40, 0.01));

      // Zoom 50 % : le diamètre suit immédiatement le nouveau zoom.
      zoom.setFactor(0.5);
      await tester.pump();
      expect(painter(preview).displayScale, closeTo(0.5, 1e-9));
      expect(painter(preview).diameter, closeTo(10, 0.01));

      // Relâcher masque l'aperçu superposé ; la valeur reste dans la ligne.
      await gesture.up();
      await tester.pumpAndSettle();
      expect(preview, findsNothing);
      expect(find.text('20 px'), findsOneWidget);

      // L'outil Forme utilise le même aperçu superposé et sa propre clé.
      session.setNumber('tool:shape', 'strokeWidth', 4);
      zoom.setFactor(1);
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Center(
              child: SizedBox(
                width: 320,
                child: ShapePropertiesPanel(session: session, zoom: zoom),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('shape-stroke-width-preview')),
        findsNothing,
      );
      final shapeSlider = find.byType(ElasticSlider);
      final shapeTravel = tester.getSize(shapeSlider).width - 16;
      final shapeGesture = await tester.startGesture(
        tester.getCenter(shapeSlider),
      );
      await shapeGesture.moveBy(Offset(shapeTravel * (4 / 500), 0));
      await tester.pump();
      expect(
        session.numberValue('tool:shape', strokeWidthSpec),
        closeTo(8, 1e-9),
      );
      final shapePreview = find.byKey(
        const ValueKey('shape-stroke-width-preview'),
      );
      expect(shapePreview, findsOneWidget);
      expect(
        tester.getCenter(shapePreview).dx,
        closeTo(tester.getCenter(shapeSlider).dx, 0.5),
      );
      expect(
        tester.getRect(shapePreview).bottom,
        lessThanOrEqualTo(tester.getRect(shapeSlider).top + 0.5),
      );
      expect(painter(shapePreview).value, 8);
      expect(painter(shapePreview).displayScale, closeTo(1, 1e-9));
      expect(painter(shapePreview).diameter, closeTo(8, 0.01));
      await shapeGesture.up();
      await tester.pumpAndSettle();
      expect(shapePreview, findsNothing);
    },
  );
}
