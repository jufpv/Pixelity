import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/core/widgets.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/models.dart';
import 'package:imagin/features/editor/canvas_view.dart';
import 'package:imagin/features/editor/canvas_zoom.dart';
import 'package:imagin/features/editor/panels/layers_panel.dart';
import 'package:material_ui/material_ui.dart';

class _InteractiveSession extends MockSession {
  @override
  bool get usesRustCore => true;
}

Future<_InteractiveSession> _pumpCanvas(WidgetTester tester) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(400, 400);
  addTearDown(tester.view.reset);
  final session = _InteractiveSession();
  addTearDown(session.dispose);
  session.selectTool('layerSelect');
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: Scaffold(
        body: CanvasPane(session: session, zoom: CanvasZoom()),
      ),
    ),
  );
  await tester.pump();
  return session;
}

void main() {
  testWidgets(
    'Sélection de calque sélectionne un calque au clic comme Disposition',
    (tester) async {
      final session = await _pumpCanvas(tester);
      expect(session.selectedLayer?.id, 'l-title');
      await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
      await tester.pump(const Duration(milliseconds: 50));
      expect(session.selectedLayer?.id, 'l-bg');
      expect(session.selectedLayerIds, {'l-bg'});
      expect(session.selectedLayerCount, 1);
      expect(session.layers.firstWhere((l) => l.id == 'l-bg').transform.e, 0);
    },
  );

  testWidgets(
    'un glissement dessine un lasso bleu et sélectionne plusieurs calques',
    (tester) async {
      final session = await _pumpCanvas(tester);
      final center = tester.getCenter(find.byType(CanvasPane));
      final gesture = await tester.startGesture(center - const Offset(80, 120));
      await gesture.moveBy(const Offset(160, 240));
      await tester.pump();
      // Le rectangle de lasso est en cours de tracé.
      expect(find.byKey(const ValueKey('canvas-overlay')), findsOneWidget);
      await gesture.up();
      await tester.pumpAndSettle();

      expect(session.selectedLayerCount, 2);
      expect(session.selectedLayerIds, {'l-bg', 'l-cutout'});

      // Un clic simple revient à une sélection unique.
      await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
      await tester.pumpAndSettle();
      expect(session.selectedLayerCount, 1);
      expect(session.selectedLayerIds, {'l-bg'});
    },
  );

  testWidgets(
    'un clic dans le vide avec Sélection de calque désélectionne tous les calques',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);
      final session = _InteractiveSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Vide', width: 100, height: 100),
      );
      final layerId = session.layers.first.id;
      session.toggleLayerLock(layerId);
      session.selectTool('layerSelect');
      expect(session.selectedLayerIds, {layerId});

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      );
      await tester.pump();

      await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
      await tester.pumpAndSettle();
      expect(session.selectedLayerIds, isEmpty);
      expect(session.selectedLayerCount, 0);
      expect(session.selectedLayer, isNull);

      // Un clic ultérieur sur un calque sélectionne à nouveau normalement.
      session.toggleLayerLock(layerId);
      await tester.pump();
      await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
      await tester.pumpAndSettle();
      expect(session.selectedLayerIds, {layerId});
      expect(session.selectedLayer?.id, layerId);
    },
  );

  testWidgets(
    'un clic hors du document avec Sélection de calque désélectionne tout',
    (tester) async {
      final session = await _pumpCanvas(tester);
      expect(session.selectedLayerIds, isNotEmpty);
      final origin = tester.getTopLeft(find.byType(CanvasPane));
      await tester.tapAt(origin + const Offset(5, 5));
      await tester.pumpAndSettle();
      expect(session.selectedLayerIds, isEmpty);
      expect(session.selectedLayer, isNull);
    },
  );

  testWidgets(
    'le lasso de sélection de calque reste visible et fonctionnel hors du canevas',
    (tester) async {
      final session = await _pumpCanvas(tester);
      final origin = tester.getTopLeft(find.byType(CanvasPane));
      // Départ dans la marge sombre hors du document, puis glissement vers
      // l'intérieur du canevas.
      final gesture = await tester.startGesture(origin + const Offset(4, 4));
      await gesture.moveBy(const Offset(320, 320));
      await tester.pump();
      expect(find.byKey(const ValueKey('canvas-overlay')), findsOneWidget);

      await gesture.up();
      await tester.pumpAndSettle();
      expect(session.selectedLayerIds, contains('l-bg'));
    },
  );

  testWidgets(
    'le panneau des calques met en surbrillance la sélection multiple',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(360, 700);
      addTearDown(tester.view.reset);
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayers({'l-bg', 'l-cutout'});
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: SizedBox(
              width: 320,
              child: ListenableBuilder(
                listenable: session,
                builder: (_, _) => LayersPanel(session: session),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      for (final id in const ['l-bg', 'l-cutout']) {
        final glass = tester.widget<GlassPanel>(
          find.byKey(ValueKey('layer-tile-$id')),
        );
        expect(glass.tint, isNotNull, reason: '$id doit être sélectionné');
      }
      final normal = tester.widget<GlassPanel>(
        find.byKey(const ValueKey('layer-tile-l-title')),
      );
      expect(normal.tint, isNull);
    },
  );
}
