import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/elastic_slider.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:pixelity/features/editor/panels/pen_properties_panel.dart';
import 'package:pixelity/features/editor/vector_tools.dart';
import 'package:material_ui/material_ui.dart';

import 'support/mock_session.dart';

void main() {
  setUp(() {
    penShapeMode.value = false;
  });

  tearDown(() {
    penShapeMode.value = false;
  });

  testWidgets(
    'l’aperçu d’épaisseur est centré au-dessus du slider et suit le zoom',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      session.selectTool('pen');
      session.setNumber('tool:pen', 'strokeWidth', 10);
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

      final preview = find.byKey(const ValueKey('pen-stroke-width-preview'));
      final slider = find.byType(ElasticSlider);
      expect(preview, findsOneWidget);
      expect(slider, findsOneWidget);

      // L'aperçu est centré horizontalement au-dessus du curseur.
      expect(
        tester.getCenter(preview).dx,
        closeTo(tester.getCenter(slider).dx, 0.5),
      );
      expect(
        tester.getRect(preview).bottom,
        lessThanOrEqualTo(tester.getRect(slider).top + 0.5),
      );
      expect(find.text('10 px'), findsOneWidget);

      StrokeSizePreviewPainter painter() =>
          tester
                  .widget<CustomPaint>(
                    find.byKey(const ValueKey('stroke-size-preview-circle')),
                  )
                  .painter!
              as StrokeSizePreviewPainter;

      // Zoom 200 % : le diamètre affiché est 10 px × 2 = 20 px.
      expect(painter().value, 10);
      expect(painter().displayScale, closeTo(2, 1e-9));
      expect(painter().diameter, closeTo(20, 0.01));

      // Zoom 50 % : le diamètre suit immédiatement le nouveau zoom.
      zoom.setFactor(0.5);
      await tester.pump();
      expect(painter().displayScale, closeTo(0.5, 1e-9));
      expect(painter().diameter, closeTo(5, 0.01));

      // La valeur courante met à jour l'aperçu et son libellé central.
      session.setNumber('tool:pen', 'strokeWidth', 20);
      await tester.pump();
      expect(painter().value, 20);
      expect(painter().diameter, closeTo(10, 0.01));
      expect(find.text('20 px'), findsOneWidget);

      // Le mode Formes utilise le même aperçu centré et sa propre clé.
      penShapeMode.value = true;
      zoom.setFactor(1);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('pen-stroke-width-preview')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('shape-stroke-width-preview')),
        findsOneWidget,
      );
      session.setNumber('tool:shape', 'strokeWidth', 8);
      await tester.pump();
      expect(painter().value, 8);
      expect(painter().displayScale, closeTo(1, 1e-9));
      expect(painter().diameter, closeTo(8, 0.01));
      expect(find.text('8 px'), findsOneWidget);
    },
  );
}
