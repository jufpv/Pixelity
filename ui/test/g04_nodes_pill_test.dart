import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/bottom_nodes_controls.dart';
import 'package:pixelity/features/editor/bottom_pill_layout.dart';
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
      'expose Ajouter, Supprimer, Changer le type puis Arrondir le coin',
      (tester) async {
        _useSurface(tester, const Size(1600, 400));
        final session = _RecordingSession();
        addTearDown(session.dispose);
        session.selectTool('pen');

        await _pumpBottomNodesControls(tester, session);

        final add = find.byKey(const ValueKey('vector-node-add'));
        final delete = find.byKey(const ValueKey('vector-node-delete'));
        final type = find.byKey(const ValueKey('vector-node-type'));
        final position = find.byKey(const ValueKey('vector-node-position'));
        final round = find.byKey(const ValueKey('vector-node-round'));
        expect(add, findsOneWidget);
        expect(delete, findsOneWidget);
        expect(type, findsOneWidget);
        expect(position, findsOneWidget);
        expect(round, findsOneWidget);
        expect(
          find.byKey(const ValueKey('vector-node-smooth')),
          findsOneWidget,
        );
        final buttons = find.descendant(
          of: find.byType(BottomNodesControls),
          matching: find.byType(PillButton),
        );
        expect(buttons, findsNWidgets(5));
        expect(tester.getSize(add), const Size(40, 40));
        expect(tester.getSize(delete), const Size(40, 40));
        expect(tester.getSize(type), const Size(40, 40));
        expect(tester.getSize(position), const Size(40, 40));
        expect(tester.getSize(round), const Size(40, 40));
        expect(tester.getCenter(add).dx, lessThan(tester.getCenter(delete).dx));
        expect(
          tester.getCenter(delete).dx,
          lessThan(tester.getCenter(type).dx),
        );
        expect(
          tester.getCenter(type).dx,
          lessThan(tester.getCenter(position).dx),
        );
        expect(
          tester.getCenter(position).dx,
          lessThan(tester.getCenter(round).dx),
        );
        expect(find.byTooltip('Ajouter un nœud'), findsOneWidget);
        expect(find.byTooltip('Supprimer le nœud'), findsOneWidget);
        expect(find.byTooltip('Changer le type de nœud'), findsOneWidget);
        expect(find.byTooltip('Position du nœud'), findsOneWidget);
        expect(find.byTooltip('Arrondir le coin'), findsOneWidget);
        expect(find.text('Ajouter un nœud'), findsNothing);
        expect(find.text('Supprimer le nœud'), findsNothing);
        expect(find.text('Changer le type de nœud'), findsNothing);
        expect(find.text('Position du nœud'), findsNothing);
        expect(find.text('Arrondir le coin'), findsNothing);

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
      'fait tourner le type du nœud : coin, lisse, indépendant puis coin',
      (tester) async {
        _useSurface(tester, const Size(1600, 400));
        final session = _RecordingSession();
        addTearDown(session.dispose);
        session.selectTool('pen');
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
        PathNodeData nodeAt(int index) => session.layers
            .firstWhere((l) => l.id == layerId)
            .vector!
            .path
            .subpaths
            .single
            .nodes[index];

        // 1. Coin → lisse symétrique.
        await _tapControl(tester, typeKey);
        var node = nodeAt(1);
        expect(node.smooth, isTrue);
        expect(node.inHandle, isNotNull);
        expect(node.outHandle, isNotNull);

        // 2. Lisse → poignées indépendantes (courbe conservée).
        await _tapControl(tester, typeKey);
        node = nodeAt(1);
        expect(node.smooth, isFalse);
        expect(node.inHandle, isNotNull);
        expect(node.outHandle, isNotNull);

        // 3. Indépendant → coin net sans poignées.
        await _tapControl(tester, typeKey);
        node = nodeAt(1);
        expect(node.smooth, isFalse);
        expect(node.inHandle, isNull);
        expect(node.outHandle, isNull);

        // 4. Coin → lisse symétrique.
        await _tapControl(tester, typeKey);
        node = nodeAt(1);
        expect(node.smooth, isTrue);
        expect(node.inHandle, isNotNull);
        expect(node.outHandle, isNotNull);
      },
    );

    testWidgets('arrondit un coin droit en deux nœuds tangents avec poignées', (
      tester,
    ) async {
      _useSurface(tester, const Size(1600, 400));
      final session = _RecordingSession();
      addTearDown(session.dispose);
      session.selectTool('pen');
      session.addVectorLayer(
        _pathVector(const [
          VectorPointData(20, 20),
          VectorPointData(50, 20),
          VectorPointData(50, 50),
        ]),
      );
      final layerId = session.selectedLayer!.id;

      await _pumpBottomNodesControls(tester, session);
      final roundKey = const ValueKey('vector-node-round');

      // Extrémité ouverte ou absence de sélection : action inactive.
      selectedNodeRef.value = const NodeRef(0, 0);
      await tester.pump();
      expect(tester.widget<PillButton>(find.byKey(roundKey)).onTap, isNull);
      selectedNodeRef.value = null;
      await tester.pump();
      expect(tester.widget<PillButton>(find.byKey(roundKey)).onTap, isNull);

      selectedNodeRef.value = const NodeRef(0, 1);
      await tester.pump();
      expect(tester.widget<PillButton>(find.byKey(roundKey)).onTap, isNotNull);
      final windowKey = const ValueKey('corner-radius-window');
      final fieldKey = const ValueKey('corner-radius-field');
      final applyKey = const ValueKey('corner-radius-apply');
      final cancelKey = const ValueKey('corner-radius-cancel');
      List<PathNodeData> nodesAt() => session.layers
          .firstWhere((l) => l.id == layerId)
          .vector!
          .path
          .subpaths
          .single
          .nodes;

      // Le bouton ouvre une fenêtre flottante avec le rayon par défaut (25 %).
      await _tapControl(tester, roundKey);
      expect(find.byKey(windowKey), findsOneWidget);
      expect(
        tester.widget<TextField>(find.byKey(fieldKey)).controller!.text,
        '7.5',
      );
      expect(nodesAt(), hasLength(3));
      // Saisie invalide : bouton Appliquer désactivé.
      await tester.enterText(find.byKey(fieldKey), 'abc');
      await tester.pump();
      expect(find.byKey(const ValueKey('corner-radius-error')), findsOneWidget);
      expect(
        tester.widget<FilledButton>(find.byKey(applyKey)).onPressed,
        isNull,
      );
      await tester.tap(find.byKey(cancelKey));
      await tester.pumpAndSettle();
      expect(find.byKey(windowKey), findsNothing);
      expect(nodesAt(), hasLength(3));

      // Application du rayon par défaut : deux nœuds tangents.
      await _tapControl(tester, roundKey);
      await tester.tap(find.byKey(applyKey));
      await tester.pumpAndSettle();
      var nodes = nodesAt();
      expect(nodes, hasLength(4));
      expect(nodes[1].point.x, closeTo(42.5, 1e-6));
      expect(nodes[1].point.y, closeTo(20, 1e-6));
      expect(nodes[2].point.x, closeTo(50, 1e-6));
      expect(nodes[2].point.y, closeTo(27.5, 1e-6));
      expect(nodes[1].inHandle, isNull);
      expect(nodes[1].outHandle, isNotNull);
      expect(nodes[2].inHandle, isNotNull);
      expect(nodes[2].outHandle, isNull);
      expect(session.history.last.label, 'Arrondir le coin — Tracé');

      // Réouverture sur le même nœud tangent : le rayon courant est
      // proposé et peut être ajusté.
      expect(tester.widget<PillButton>(find.byKey(roundKey)).onTap, isNotNull);
      await _tapControl(tester, roundKey);
      expect(find.byKey(windowKey), findsOneWidget);
      expect(
        tester.widget<TextField>(find.byKey(fieldKey)).controller!.text,
        '7.5',
      );
      await tester.enterText(find.byKey(fieldKey), '12');
      await tester.tap(find.byKey(applyKey));
      await tester.pumpAndSettle();
      nodes = nodesAt();
      expect(nodes, hasLength(4));
      expect(nodes[1].point.x, closeTo(38, 1e-5));
      expect(nodes[1].point.y, closeTo(20, 1e-5));
      expect(nodes[2].point.x, closeTo(50, 1e-5));
      expect(nodes[2].point.y, closeTo(32, 1e-5));
      final handle12 = 12 * 0.5522848;
      expect(nodes[1].outHandle!.x, closeTo(handle12, 1e-4));
      expect(nodes[2].inHandle!.y, closeTo(-handle12, 1e-4));

      // Un rayon de 0 restaure le coin angulaire d'origine.
      await _tapControl(tester, roundKey);
      await tester.enterText(find.byKey(fieldKey), '0');
      await tester.tap(find.byKey(applyKey));
      await tester.pumpAndSettle();
      nodes = nodesAt();
      expect(nodes, hasLength(3));
      expect(nodes[1].point.x, closeTo(50, 1e-5));
      expect(nodes[1].point.y, closeTo(20, 1e-5));
      expect(nodes[1].inHandle, isNull);
      expect(nodes[1].outHandle, isNull);
      expect(selectedNodeRef.value, const NodeRef(0, 1));
      // Le coin redevient éligible pour un nouvel arrondi.
      expect(tester.widget<PillButton>(find.byKey(roundKey)).onTap, isNotNull);
    });

    testWidgets(
      'en colonne, Position du nœud se place sous Changer le type de nœud',
      (tester) async {
        _useSurface(tester, const Size(400, 800));
        final session = _RecordingSession();
        addTearDown(session.dispose);
        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: Scaffold(
              body: Center(
                child: BottomPillAxisScope(
                  axis: Axis.vertical,
                  child: BottomNodesControls(session: session),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        final type = tester.getRect(
          find.byKey(const ValueKey('vector-node-type')),
        );
        final position = tester.getRect(
          find.byKey(const ValueKey('vector-node-position')),
        );
        final round = tester.getRect(
          find.byKey(const ValueKey('vector-node-round')),
        );
        expect(position.top, greaterThan(type.top));
        expect(position.top, closeTo(type.bottom, 0.5));
        expect(round.top, closeTo(position.bottom, 0.5));
      },
    );

    testWidgets(
      'ouvre une fenêtre flottante X/Y pour positionner précisément le nœud sélectionné',
      (tester) async {
        _useSurface(tester, const Size(1600, 600));
        final session = _RecordingSession();
        addTearDown(session.dispose);
        session.selectTool('pen');
        session.addVectorLayer(
          VectorData(
            path: VectorPathData([
              SubpathData(
                nodes: const [
                  PathNodeData(point: VectorPointData(20, 20)),
                  PathNodeData(
                    point: VectorPointData(50, 20),
                    outHandle: VectorPointData(4, 0),
                    smooth: true,
                  ),
                  PathNodeData(point: VectorPointData(50, 50)),
                ],
                closed: false,
              ),
            ]),
            fill: const FillData.solid(0xFFFFFFFF),
          ),
          name: 'Tracé',
        );
        final layerId = session.selectedLayer!.id;

        await _pumpBottomNodesControls(tester, session);
        final buttonKey = const ValueKey('vector-node-position');
        final windowKey = const ValueKey('node-position-window');
        final cardKey = const ValueKey('node-position-card');
        final xKey = const ValueKey('node-position-x');
        final yKey = const ValueKey('node-position-y');
        final applyKey = const ValueKey('node-position-apply');
        final cancelKey = const ValueKey('node-position-cancel');
        final closeKey = const ValueKey('node-position-close');
        final errorKey = const ValueKey('node-position-error');
        PathNodeData nodeAt(int index) => session.layers
            .firstWhere((l) => l.id == layerId)
            .vector!
            .path
            .subpaths
            .single
            .nodes[index];

        // Sans sélection, le bouton est inactif et aucune fenêtre n'est ouverte.
        expect(tester.widget<PillButton>(find.byKey(buttonKey)).onTap, isNull);
        expect(find.byKey(windowKey), findsNothing);

        selectedNodeRef.value = const NodeRef(0, 1);
        await tester.pump();
        expect(
          tester.widget<PillButton>(find.byKey(buttonKey)).onTap,
          isNotNull,
        );
        await _tapControl(tester, buttonKey);

        expect(find.byKey(windowKey), findsOneWidget);
        expect(find.byKey(cardKey), findsOneWidget);
        expect(find.byType(TextField), findsNWidgets(2));
        expect(
          tester.widget<TextField>(find.byKey(xKey)).controller!.text,
          '50',
        );
        expect(
          tester.widget<TextField>(find.byKey(yKey)).controller!.text,
          '20',
        );
        expect(tester.widget<PillButton>(find.byKey(buttonKey)).active, isTrue);

        // Saisie invalide : message d'erreur et bouton Appliquer désactivé.
        await tester.enterText(find.byKey(xKey), 'abc');
        await tester.pump();
        expect(find.byKey(errorKey), findsOneWidget);
        expect(
          tester.widget<FilledButton>(find.byKey(applyKey)).onPressed,
          isNull,
        );

        // Annuler ferme la fenêtre sans modifier le nœud.
        await tester.tap(find.byKey(cancelKey));
        await tester.pumpAndSettle();
        expect(find.byKey(windowKey), findsNothing);
        expect(nodeAt(1).point.x, closeTo(50, 1e-6));
        expect(nodeAt(1).point.y, closeTo(20, 1e-6));
        expect(
          tester.widget<PillButton>(find.byKey(buttonKey)).active,
          isFalse,
        );

        // Saisie d'un X décimal avec virgule puis validation.
        await _tapControl(tester, buttonKey);
        await tester.enterText(find.byKey(xKey), '75,5');
        await tester.pump();
        expect(find.byKey(errorKey), findsNothing);
        await tester.tap(find.byKey(applyKey));
        await tester.pumpAndSettle();
        expect(find.byKey(windowKey), findsNothing);
        expect(nodeAt(1).point.x, closeTo(75.5, 1e-6));
        expect(nodeAt(1).point.y, closeTo(20, 1e-6));
        // Les poignées et l'état lisse sont conservés.
        expect(nodeAt(1).outHandle, const VectorPointData(4, 0));
        expect(nodeAt(1).smooth, isTrue);
        expect(session.history.last.label, 'Déplacer le nœud — Tracé');

        // Saisie de l'ordonnée puis validation clavier (Entrée).
        await _tapControl(tester, buttonKey);
        await tester.enterText(find.byKey(yKey), '-12.25');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pumpAndSettle();
        expect(find.byKey(windowKey), findsNothing);
        expect(nodeAt(1).point.x, closeTo(75.5, 1e-6));
        expect(nodeAt(1).point.y, closeTo(-12.25, 1e-6));

        // La croix de fermeture abandonne la saisie en cours.
        await _tapControl(tester, buttonKey);
        await tester.enterText(find.byKey(xKey), '999');
        await tester.tap(find.byKey(closeKey));
        await tester.pumpAndSettle();
        expect(find.byKey(windowKey), findsNothing);
        expect(nodeAt(1).point.x, closeTo(75.5, 1e-6));
      },
    );

    testWidgets(
      'supprime le nœud sélectionné uniquement si une sélection valide existe',
      (tester) async {
        _useSurface(tester, const Size(1600, 400));
        final session = _RecordingSession();
        addTearDown(session.dispose);
        session.selectTool('pen');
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
      session.selectTool('pen');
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
      'fusionne l\'édition de nœuds dans le panneau Propriétés de la Plume',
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

        // L'édition de nœuds est intégrée à l'outil Plume.
        session.selectTool('pen');
        await tester.pumpAndSettle();

        expect(session.activeToolId, 'pen');
        expect(find.byType(BottomToolPill), findsNothing);
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
        expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
        expect(
          find.byKey(const ValueKey('pen-properties-panel')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('pen-terminate-path')),
          findsOneWidget,
        );
        expect(find.text('Terminer tracé'), findsOneWidget);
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
          find.byKey(const ValueKey('vector-node-position')),
          findsOneWidget,
        );
        expect(find.byKey(const ValueKey('vector-node-round')), findsOneWidget);
        expect(
          find.byKey(const ValueKey('control-color-tool:pen-fill')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('vector-boolean-union')),
          findsNothing,
        );
        expect(tester.takeException(), isNull);
      },
    );
  });
}
