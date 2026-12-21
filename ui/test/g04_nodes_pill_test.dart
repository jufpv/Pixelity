import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/bottom_nodes_controls.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:pixelity/features/editor/vector_tools.dart';
import 'package:material_ui/material_ui.dart';

/// Session de test qui enregistre les commandes vectorielles tout en
/// conservant le comportement de `MockSession` (calques mis à jour).
class _RecordingSession extends MockSession {
  final List<String> calls = <String>[];
  final List<String> updatedVectorIds = <String>[];

  @override
  void deleteNode(String layerId, int subpath, int node) {
    calls.add('deleteNode:$layerId:$subpath:$node');
    updatedVectorIds.add(layerId);
    super.deleteNode(layerId, subpath, node);
  }

  @override
  void insertNode(String layerId, int subpath, int node) {
    calls.add('insertNode:$layerId:$subpath:$node');
    updatedVectorIds.add(layerId);
    super.insertNode(layerId, subpath, node);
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
    testWidgets(
      'expose Ajouter, Supprimer puis Changer le type de nœud',
      (tester) async {
        _useSurface(tester, const Size(1600, 400));
        final session = _RecordingSession();
        addTearDown(session.dispose);
        session.selectTool('nodes');

        await _pumpBottomNodesControls(tester, session);

        final add = find.byKey(const ValueKey('vector-node-add'));
        final delete = find.byKey(const ValueKey('vector-node-delete'));
        final type = find.byKey(const ValueKey('vector-node-type'));
        expect(add, findsOneWidget);
        expect(delete, findsOneWidget);
        expect(type, findsOneWidget);
        expect(find.byKey(const ValueKey('vector-node-smooth')), findsOneWidget);
        final buttons = find.descendant(
          of: find.byType(BottomNodesControls),
          matching: find.byType(PillButton),
        );
        expect(buttons, findsNWidgets(3));
        expect(tester.getSize(add), const Size(40, 40));
        expect(tester.getSize(delete), const Size(40, 40));
        expect(tester.getSize(type), const Size(40, 40));
        expect(tester.getCenter(add).dx, lessThan(tester.getCenter(delete).dx));
        expect(tester.getCenter(delete).dx, lessThan(tester.getCenter(type).dx));
        expect(find.byTooltip('Ajouter un nœud'), findsOneWidget);
        expect(find.byTooltip('Supprimer le nœud'), findsOneWidget);
        expect(find.byTooltip('Changer le type de nœud'), findsOneWidget);
        expect(find.text('Ajouter un nœud'), findsNothing);
        expect(find.text('Supprimer le nœud'), findsNothing);
        expect(find.text('Changer le type de nœud'), findsNothing);

        // Toggles et opérations booléennes retirés de la pilule.
        for (final key in const [
          'control-toggle-tool:nodes-showHandles',
          'control-toggle-tool:nodes-rubberBand',
          'vector-boolean-union',
          'vector-boolean-subtract',
          'vector-boolean-intersect',
          'vector-boolean-exclude',
        ]) {
          expect(find.byKey(ValueKey(key)), findsNothing, reason: key);
        }
      },
    );

    testWidgets(
      'bascule le type du nœud sélectionné entre angulaire et lisse',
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
        final typeKey = const ValueKey('vector-node-type');

        // Sans nœud sélectionné, le bouton est inactif.
        expect(tester.widget<PillButton>(find.byKey(typeKey)).onTap, isNull);

        selectedNodeRef.value = const NodeRef(0, 1);
        await tester.pump();
        expect(tester.widget<PillButton>(find.byKey(typeKey)).onTap, isNotNull);
        await _tapControl(tester, typeKey);

        var node = session.layers
            .firstWhere((l) => l.id == layerId)
            .vector!
            .path
            .subpaths
            .single
            .nodes[1];
        expect(node.smooth, isTrue);
        expect(node.inHandle, isNotNull);
        expect(node.outHandle, isNotNull);

        // Second appui : retour à un nœud angulaire.
        await _tapControl(tester, typeKey);
        node = session.layers
            .firstWhere((l) => l.id == layerId)
            .vector!
            .path
            .subpaths
            .single
            .nodes[1];
        expect(node.smooth, isFalse);
      },
    );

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

        // L'outil Édition de tracé est un outil distinct de la Plume.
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
          findsNothing,
        );
        expect(find.byKey(const ValueKey('vector-node-add')), findsOneWidget);
        expect(
          find.byKey(const ValueKey('vector-node-delete')),
          findsOneWidget,
        );
        expect(find.byKey(const ValueKey('vector-node-type')), findsOneWidget);
        expect(
          find.byKey(const ValueKey('vector-boolean-union')),
          findsNothing,
        );
        expect(tester.takeException(), isNull);
      },
    );
  });
}
