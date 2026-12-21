import 'package:flutter_test/flutter_test.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:pixelity/features/editor/vector_tools.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets(
    'les painters d\'overlay ne se repeignent pas pour les mêmes données',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Overlay', width: 100, height: 100),
      );
      session.addVectorLayer(
        const VectorData(
          path: VectorPathData([
            SubpathData(
              nodes: [
                PathNodeData(point: VectorPointData(10, 10)),
                PathNodeData(point: VectorPointData(60, 10)),
                PathNodeData(point: VectorPointData(60, 60)),
                PathNodeData(point: VectorPointData(10, 60)),
              ],
              closed: true,
            ),
          ]),
          fill: FillData.linear(
            start: VectorPointData(10, 30),
            end: VectorPointData(60, 30),
            stops: [
              GradientStopData(0, 0xFFFF0000),
              GradientStopData(1, 0xFF0000FF),
            ],
          ),
        ),
        name: 'Dégradé',
      );
      penShapeMode.value = true;
      addTearDown(() => penShapeMode.value = false);
      session.selectTool('pen');
      session.setShapeGradientOverlayVisible(true);
      session.toggleGrid();

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: ListenableBuilder(
              listenable: session,
              builder: (_, _) =>
                  CanvasPane(session: session, zoom: CanvasZoom()),
            ),
          ),
        ),
      );
      await tester.pump();

      dynamic overlayPainter(String key) =>
          tester.widget<CustomPaint>(find.byKey(ValueKey(key))).painter;

      final overlay1 = overlayPainter('canvas-overlay');
      final gradient1 = overlayPainter('canvas-gradient-overlay');

      // Un tick étranger reconstruit le canevas sans changer son overlay.
      session.setLanguage('English');
      await tester.pump();
      final overlay2 = overlayPainter('canvas-overlay');
      final gradient2 = overlayPainter('canvas-gradient-overlay');
      expect(identical(overlay1, overlay2), isFalse);
      expect(overlay2.shouldRepaint(overlay1), isFalse);
      expect(gradient2.shouldRepaint(gradient1), isFalse);

      // Un vrai changement de contenu d'overlay déclenche le repaint.
      session.toggleGuides();
      await tester.pump();
      final overlay3 = overlayPainter('canvas-overlay');
      expect(overlay3.shouldRepaint(overlay2), isTrue);
    },
  );
}
