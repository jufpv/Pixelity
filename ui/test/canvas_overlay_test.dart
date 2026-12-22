import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('le cadre Disposition reste visible hors du document', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 400);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Cadre', width: 100, height: 100),
    );
    session.addVectorLayer(
      const VectorData(
        path: VectorPathData([
          SubpathData(
            nodes: [
              PathNodeData(point: VectorPointData(10, 10)),
              PathNodeData(point: VectorPointData(30, 10)),
              PathNodeData(point: VectorPointData(30, 30)),
              PathNodeData(point: VectorPointData(10, 30)),
            ],
            closed: true,
          ),
        ]),
      ),
      name: 'Rectangle',
    );
    final layerId = session.selectedLayer!.id;
    session.beginLayerTransform(layerId);
    session.updateLayerTransform(layerId, 75, 0);
    session.endLayerTransform();
    session.selectTool('arrange');

    final boundaryKey = GlobalKey();
    await tester.pumpWidget(
      RepaintBoundary(
        key: boundaryKey,
        child: MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      ),
    );
    await tester.pump();

    await tester.runAsync(() async {
      final boundary =
          boundaryKey.currentContext!.findRenderObject()
              as RenderRepaintBoundary;
      final image = await boundary.toImage(pixelRatio: 1);
      final data = await image.toByteData(
        format: ui.ImageByteFormat.rawStraightRgba,
      );
      final bytes = data!.buffer.asUint8List();
      // Le document affiché occupe x=28..372. Le calque déplacé a son coin
      // haut-droit vers x≈389 : la poignée blanche doit être peinte au-delà de
      // l'espace de travail, dans la marge d'écran.
      var foundHandle = false;
      for (var y = 52; y < 145 && !foundHandle; y++) {
        for (var x = 374; x < 400; x++) {
          final offset = (y * 400 + x) * 4;
          if (bytes[offset] >= 220 &&
              bytes[offset + 1] >= 220 &&
              bytes[offset + 2] >= 220 &&
              bytes[offset + 3] == 255) {
            foundHandle = true;
            break;
          }
        }
      }
      expect(
        foundHandle,
        isTrue,
        reason: 'la poignée Disposition doit dépasser du cadre du document',
      );
      image.dispose();
    });
  });

  testWidgets(
    'le cadre du calque sélectionné reste visible en Main, Texte et Dessin',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Cadre', width: 100, height: 100),
      );
      session.addVectorLayer(
        const VectorData(
          path: VectorPathData([
            SubpathData(
              nodes: [
                PathNodeData(point: VectorPointData(20, 20)),
                PathNodeData(point: VectorPointData(70, 20)),
                PathNodeData(point: VectorPointData(70, 70)),
                PathNodeData(point: VectorPointData(20, 70)),
              ],
              closed: true,
            ),
          ]),
        ),
        name: 'Rectangle',
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      );
      await tester.pump();

      for (final tool in const ['hand', 'text', 'draw']) {
        session.selectTool(tool);
        await tester.pump();
        final overlay = find.byKey(const ValueKey('canvas-overlay'));
        expect(overlay, findsOneWidget, reason: tool);
        final painter = tester.widget<CustomPaint>(overlay).painter as dynamic;
        expect(
          (painter.selectedLayerOutlines as List).length,
          1,
          reason: 'cadre visible pour $tool',
        );
      }
    },
  );

  testWidgets(
    'en Dessin, le cadre bleu du calque actif suit son agrandissement et sa réduction',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Dessin', width: 200, height: 200),
      );
      session.addVectorLayer(
        const VectorData(
          path: VectorPathData([
            SubpathData(
              nodes: [
                PathNodeData(point: VectorPointData(20, 20)),
                PathNodeData(point: VectorPointData(70, 20)),
                PathNodeData(point: VectorPointData(70, 70)),
                PathNodeData(point: VectorPointData(20, 70)),
              ],
              closed: true,
            ),
          ]),
        ),
        name: 'Rectangle',
      );
      final layer = session.selectedLayer!;
      session.selectTool('draw');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      );
      await tester.pump();

      List<Rect> outlines() {
        final overlay = find.byKey(const ValueKey('canvas-overlay'));
        expect(overlay, findsOneWidget);
        final painter = tester.widget<CustomPaint>(overlay).painter as dynamic;
        return (painter.selectedLayerOutlines as List).cast<Rect>();
      }

      expect(outlines(), [const Rect.fromLTRB(20, 20, 70, 70)]);
      // Le calque s'agrandit en cours de dessin : le cadre bleu doit suivre
      // immédiatement sans changer d'outil.
      layer.width = 80;
      layer.height = 60;
      session.selectLayer(layer.id);
      await tester.pump();
      expect(outlines(), [const Rect.fromLTRB(20, 20, 100, 80)]);
      // Après gommage des bords (alpha transparent), les bornes se réduisent
      // et le cadre bleu suit immédiatement.
      layer.boundsX = 30;
      layer.boundsY = 25;
      layer.width = 50;
      layer.height = 30;
      session.selectLayer(layer.id);
      await tester.pump();
      expect(outlines(), [const Rect.fromLTRB(30, 25, 80, 55)]);
    },
  );

  testWidgets(
    'le débordement d\'un tracé vectoriel est masqué hors du document',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Débordement', width: 100, height: 100),
      );
      session.addVectorLayer(
        const VectorData(
          path: VectorPathData([
            SubpathData(
              nodes: [
                PathNodeData(point: VectorPointData(80, 20)),
                PathNodeData(point: VectorPointData(108, 20)),
                PathNodeData(point: VectorPointData(108, 60)),
                PathNodeData(point: VectorPointData(80, 60)),
              ],
              closed: true,
            ),
          ]),
          fill: FillData.solid(0xFFE4572E),
        ),
        name: 'Grand tracé',
      );

      final boundaryKey = GlobalKey();
      await tester.pumpWidget(
        RepaintBoundary(
          key: boundaryKey,
          child: MaterialApp(
            theme: buildTheme(),
            home: Scaffold(
              body: CanvasPane(session: session, zoom: CanvasZoom()),
            ),
          ),
        ),
      );
      await tester.pump();

      await tester.runAsync(() async {
        final boundary =
            boundaryKey.currentContext!.findRenderObject()
                as RenderRepaintBoundary;
        final image = await boundary.toImage(pixelRatio: 1);
        final data = await image.toByteData(
          format: ui.ImageByteFormat.rawStraightRgba,
        );
        final bytes = data!.buffer.asUint8List();
        bool isOrange(int x, int y) {
          final offset = (y * 400 + x) * 4;
          final r = bytes[offset];
          final g = bytes[offset + 1];
          final b = bytes[offset + 2];
          return r > 180 && g < 130 && b < 100 && bytes[offset + 3] == 255;
        }

        // Le document occupe x=28..372 : rien ne doit dépasser du cadre.
        var foundOutside = false;
        for (var y = 90; y < 240 && !foundOutside; y++) {
          for (var x = 374; x < 400; x++) {
            if (isOrange(x, y)) {
              foundOutside = true;
              break;
            }
          }
        }
        expect(
          foundOutside,
          isFalse,
          reason: 'le remplissage vectoriel ne doit pas dépasser du document',
        );
        image.dispose();
      });
    },
  );
}
