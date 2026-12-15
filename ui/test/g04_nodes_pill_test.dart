import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/domain/models.dart';
import 'package:imagin/features/editor/bottom_nodes_controls.dart';
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
import 'package:imagin/features/editor/vector_tools.dart';
import 'package:material_ui/material_ui.dart';

/// Session de test qui enregistre les commandes vectorielles tout en
/// conservant le comportement de `MockSession` (calques mis à jour).
class _RecordingSession extends MockSession {
  final List<String> calls = <String>[];
  final List<String> updatedVectorIds = <String>[];

  @override
  void updateVectorLayer(String id, VectorData data) {
    calls.add('updateVector:$id');
    updatedVectorIds.add(id);
    super.updateVectorLayer(id, data);
  }

  @override
  void booleanVectorLayers(String baseId, String otherId, String operation) {
    calls.add('boolean:$baseId,$otherId,$operation');
    super.booleanVectorLayers(baseId, otherId, operation);
  }
}

VectorData _pathVector(List<VectorPointData> points) => VectorData(
  path: VectorPathData([
    SubpathData(
      nodes: [for (final p in points) PathNodeData(point: p)],
      closed: false,
    ),
  ]),
  fill: const FillData.solid(0xFFFFFFFF),
);

void _useSurface(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

Future<void> _pumpBottomNodesControls(
  WidgetTester tester,
  MockSession session,
) async {
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: Scaffold(
        body: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: BottomNodesControls(session: session),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
}

Future<void> _tapControl(WidgetTester tester, Key key) async {
  final finder = find.byKey(key);
  expect(finder, findsOneWidget);
  await tester.ensureVisible(finder);
  await tester.pumpAndSettle();
  await tester.tap(finder);
  await tester.pumpAndSettle();
}

void main() {
  setUp(() {
    selectedNodeRef.value = null;
  });

  tearDown(() {
    selectedNodeRef.value = null;
  });

  group('BottomNodesControls', () {
    testWidgets('expose les bascules et met à jour la session', (tester) async {
      _useSurface(tester, const Size(1600, 400));
      final session = _RecordingSession();
      addTearDown(session.dispose);
      session.selectTool('nodes');

      final nodes = catalog.toolById('nodes')!;
      final showHandles = nodes.options.firstWhere(
        (o) => o.id == 'showHandles',
      );
      final rubberBand = nodes.options.firstWhere((o) => o.id == 'rubberBand');

      await _pumpBottomNodesControls(tester, session);

      final showHandlesKey = const ValueKey(
        'control-toggle-tool:nodes-showHandles',
      );
      final rubberBandKey = const ValueKey(
        'control-toggle-tool:nodes-rubberBand',
      );
      expect(find.byKey(showHandlesKey), findsOneWidget);
      expect(find.byKey(rubberBandKey), findsOneWidget);

      expect(session.numberValue('tool:nodes', showHandles), 1);
      expect(session.numberValue('tool:nodes', rubberBand), 0);

      await _tapControl(tester, showHandlesKey);
      expect(session.numberValue('tool:nodes', showHandles), 0);

      await _tapControl(tester, rubberBandKey);
      expect(session.numberValue('tool:nodes', rubberBand), 1);
    });

    testWidgets(
      'supprime le nœud sélectionné uniquement si une sélection valide existe',
      (tester) async {
        _useSurface(tester, const Size(1600, 400));
        final session = _RecordingSession();
        addTearDown(session.dispose);
        session.selectTool('nodes');
        session.addVectorLayer(
          _pathVector(const [
            VectorPointData(20, 20),
            VectorPointData(50, 20),
            VectorPointData(50, 50),
          ]),
        );
        final layerId = session.selectedLayer!.id;

        await _pumpBottomNodesControls(tester, session);

        final deleteKey = const ValueKey('vector-node-delete');

        // Sans nœud sélectionné, l'action est sans effet.
        selectedNodeRef.value = null;
        await tester.pump();
        await _tapControl(tester, deleteKey);
        var layer = session.layers.firstWhere((l) => l.id == layerId);
        expect(layer.vector!.path.subpaths.single.nodes, hasLength(3));
        expect(session.updatedVectorIds, isEmpty);

        // Avec un nœud valide, le nœud est supprimé et le calque mis à jour.
        selectedNodeRef.value = const NodeRef(0, 1);
        await tester.pump();
        await _tapControl(tester, deleteKey);
        layer = session.layers.firstWhere((l) => l.id == layerId);
        final nodes = layer.vector!.path.subpaths.single.nodes;
        expect(nodes, hasLength(2));
        expect(nodes.first.point.x, closeTo(20, 0.01));
        expect(nodes.last.point.x, closeTo(50, 0.01));
        expect(session.updatedVectorIds, contains(layerId));
      },
    );

    testWidgets('ajoute un nœud au milieu du segment sélectionné', (
      tester,
    ) async {
      _useSurface(tester, const Size(1600, 400));
      final session = _RecordingSession();
      addTearDown(session.dispose);
      session.selectTool('nodes');
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
      );
      final layerId = session.selectedLayer!.id;

      await _pumpBottomNodesControls(tester, session);

      selectedNodeRef.value = const NodeRef(0, 0);
      await tester.pump();
      await _tapControl(tester, const ValueKey('vector-node-add'));

      final layer = session.layers.firstWhere((l) => l.id == layerId);
      final nodes = layer.vector!.path.subpaths.single.nodes;
      expect(nodes, hasLength(4));
      expect(nodes[1].point.x, closeTo(35, 0.1));
      expect(nodes[1].point.y, closeTo(20, 0.1));
      expect(session.updatedVectorIds, contains(layerId));
    });

    testWidgets('union booléenne entre calques vectoriels empilés', (
      tester,
    ) async {
      _useSurface(tester, const Size(1600, 400));
      final session = _RecordingSession();
      addTearDown(session.dispose);
      session.selectTool('nodes');
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(10, 10),
          VectorPointData(40, 10),
          VectorPointData(40, 40),
        ]),
      );
      final belowId = session.selectedLayer!.id;
      final rasterId = session.layers
          .firstWhere((l) => l.kind == LayerKind.raster)
          .id;
      session.selectLayer(rasterId);
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(30, 30),
          VectorPointData(70, 30),
          VectorPointData(70, 70),
        ]),
      );
      final baseId = session.selectedLayer!.id;
      expect(session.layers.indexWhere((l) => l.id == baseId), 0);
      expect(session.layers.indexWhere((l) => l.id == belowId), 1);

      await _pumpBottomNodesControls(tester, session);
      await _tapControl(tester, const ValueKey('vector-boolean-union'));

      expect(session.calls, contains('boolean:$baseId,$belowId,union'));
      expect(session.layers.any((l) => l.id == belowId), isFalse);
      final baseLayer = session.layers.firstWhere((l) => l.id == baseId);
      expect(baseLayer.vector!.path.subpaths.length, 2);
      expect(tester.takeException(), isNull);
    });

    testWidgets('expose les actions booléennes restantes', (tester) async {
      _useSurface(tester, const Size(1600, 400));
      final session = _RecordingSession();
      addTearDown(session.dispose);
      session.selectTool('nodes');

      await _pumpBottomNodesControls(tester, session);

      expect(find.byKey(const ValueKey('vector-node-delete')), findsOneWidget);
      expect(find.byKey(const ValueKey('vector-node-add')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('vector-boolean-union')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('vector-boolean-subtract')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('vector-boolean-intersect')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('vector-boolean-exclude')),
        findsOneWidget,
      );
    });
  });

  group('EditorScreen — G-04 Édition de tracés', () {
    testWidgets(
      'migre nodes par défaut vers la pilule du bas et masque le panneau',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
        final session = MockSession();
        addTearDown(session.dispose);

        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: EditorScreen(session: session),
          ),
        );
        await tester.pumpAndSettle();

        // L'outil Édition de tracés n'est plus dans les pilules : il s'active
        // par le double appui Disposition sur un tracé compatible.
        expect(find.byKey(const ValueKey('rail-tool-nodes')), findsNothing);
        session.selectTool('nodes');
        await tester.pumpAndSettle();

        expect(session.activeToolId, 'nodes');
        expect(find.byType(BottomToolPill), findsOneWidget);
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(
          find.byKey(const ValueKey('bottom-tool-pill-surface')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('control-toggle-tool:nodes-showHandles')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('vector-node-delete')),
          findsOneWidget,
        );

        // Un clic sur une action booléenne sans calque vectoriel affiche un
        // toast ; on laisse expirer le toast pour terminer proprement.
        final union = find.byKey(const ValueKey('vector-boolean-union'));
        expect(union, findsOneWidget);
        await tester.ensureVisible(union);
        await tester.pumpAndSettle();
        await tester.tap(union);
        await tester.pump();
        await tester.pump(const Duration(seconds: 4));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
      },
    );
  });
}
