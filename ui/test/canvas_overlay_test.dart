import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/models.dart';
import 'package:imagin/features/editor/canvas_view.dart';
import 'package:imagin/features/editor/canvas_zoom.dart';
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
}
