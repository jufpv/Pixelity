import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/blender_select_icons.dart';
import 'package:pixelity/core/boolean_icons.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/layers_panel.dart';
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

Future<MockSession> _pumpLayersPanel(
  WidgetTester tester, {
  MockSession? session,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(420, 800);
  addTearDown(tester.view.reset);
  final effective = session ?? MockSession();
  if (session == null) addTearDown(effective.dispose);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: Scaffold(
        body: Align(
          alignment: Alignment.topLeft,
          child: SizedBox(
            width: 360,
            height: 760,
            child: ListenableBuilder(
              listenable: effective,
              builder: (_, _) => LayersPanel(session: effective),
            ),
          ),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
  return effective;
}

Future<void> _openLayerMenu(WidgetTester tester, String layerId) async {
  await tester.tap(find.byKey(ValueKey('layer-menu-button-$layerId')));
  await tester.pumpAndSettle();
}

Future<void> _tapLayerMenuAction(
  WidgetTester tester,
  String layerId,
  String actionKey,
) async {
  await _openLayerMenu(tester, layerId);
  final action = find.byKey(ValueKey(actionKey));
  await tester.ensureVisible(action);
  await tester.pumpAndSettle();
  await tester.tap(action);
  await tester.pumpAndSettle();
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
    'le lasso exclut les enfants d\'un groupe masqué de la sélection',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.toggleLayerVisibility('l-group');
      await tester.pump();
      expect(
        session.layers.firstWhere((l) => l.id == 'l-cutout').visible,
        isTrue,
        reason: 'le calque enfant reste visible individuellement',
      );

      final center = tester.getCenter(find.byType(CanvasPane));
      final gesture = await tester.startGesture(center - const Offset(80, 120));
      await gesture.moveBy(const Offset(160, 240));
      await gesture.up();
      await tester.pumpAndSettle();

      expect(session.selectedLayerIds, {'l-bg'});
    },
  );

  test('la sélection d\'un groupe exclut ses calques masqués', () {
    final session = MockSession();
    addTearDown(session.dispose);
    session.toggleLayerVisibility('l-cutout');
    session.selectGroupChildren('l-group');
    expect(session.selectedLayerIds, {'l-adjust'});
  });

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
      expect(normal.tint, layerRowTint);
    },
  );

  testWidgets(
    'Sélection de calque expose les icônes Blender select_set, select_extend et select_subtract',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
      await tester.pumpAndSettle();

      expect(session.activeToolId, 'layerSelect');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
      expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('layer-select-properties-panel')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('layer-select-options-carousel')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('bottom-pill-booleans')), findsNothing);
      expect(
        find.byKey(const ValueKey('control-choice-tool:layerSelect-mode')),
        findsOneWidget,
      );
      final types = {
        'Nouveau': BlenderSelectIconKind.selectSet,
        'Ajouter': BlenderSelectIconKind.selectExtend,
        'Soustraire': BlenderSelectIconKind.selectSubtract,
      };
      for (final entry in types.entries) {
        final button = find.byKey(
          ValueKey('control-option-tool:layerSelect-mode-${entry.key}'),
        );
        expect(button, findsOneWidget, reason: entry.key);
        expect(tester.getSize(button), const Size(40, 40));
        final icon = tester.widget<BlenderSelectIcon>(
          find.descendant(of: button, matching: find.byType(BlenderSelectIcon)),
        );
        expect(icon.kind, entry.value, reason: entry.key);
      }
      final mode = catalog
          .toolById('layerSelect')!
          .options
          .firstWhere((option) => option.id == 'mode');
      for (final option in types.keys) {
        await tester.tap(
          find.byKey(ValueKey('control-option-tool:layerSelect-mode-$option')),
        );
        await tester.pump();
        expect(
          session.choiceValue('tool:layerSelect', mode),
          option,
          reason: option,
        );
      }
    },
  );

  testWidgets('mode + au clic ajoute le calque touché à la sélection', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    session.selectLayer('l-title');
    session.setChoice('tool:layerSelect', 'mode', 'Ajouter');
    await tester.pump();
    await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
    await tester.pumpAndSettle();
    expect(session.selectedLayerIds, {'l-title', 'l-bg'});
  });

  testWidgets('mode - au clic retire le calque touché de la sélection', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    session.selectLayers({'l-title', 'l-bg', 'l-cutout'});
    session.setChoice('tool:layerSelect', 'mode', 'Soustraire');
    await tester.pump();
    await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
    await tester.pumpAndSettle();
    expect(session.selectedLayerIds, {'l-title', 'l-cutout'});
  });

  testWidgets('modes + et - au glissement multiple ajoutent et retirent', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    session.selectLayer('l-title');
    session.setChoice('tool:layerSelect', 'mode', 'Ajouter');
    await tester.pump();
    final center = tester.getCenter(find.byType(CanvasPane));
    var gesture = await tester.startGesture(center - const Offset(80, 120));
    await gesture.moveBy(const Offset(160, 240));
    await gesture.up();
    await tester.pumpAndSettle();
    expect(session.selectedLayerIds, {'l-title', 'l-bg', 'l-cutout'});

    session.setChoice('tool:layerSelect', 'mode', 'Soustraire');
    await tester.pump();
    gesture = await tester.startGesture(center - const Offset(80, 120));
    await gesture.moveBy(const Offset(160, 240));
    await gesture.up();
    await tester.pumpAndSettle();
    expect(session.selectedLayerIds, {'l-title'});
  });

  testWidgets(
    'Sélection de calque ne montre plus actions, conversions ni booléens dans les pilules',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('hand');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
      await tester.pumpAndSettle();

      expect(find.byType(BottomToolPill), findsNothing);
      expect(
        find.byKey(const ValueKey('layer-select-properties-panel')),
        findsOneWidget,
      );
      for (final key in const [
        'bottom-pill-layer-select',
        'bottom-pill-layer-select-actions',
        'bottom-pill-layer-actions',
        'bottom-pill-booleans',
        'bottom-pill-layer-convert',
        'layer-select-hide',
        'layer-select-group',
        'layer-select-duplicate',
        'layer-select-delete',
        'text-convert-outline',
        'layer-tramer',
        'vector-boolean-union',
        'vector-boolean-subtract',
        'vector-boolean-intersect',
        'vector-boolean-exclude',
      ]) {
        expect(find.byKey(ValueKey(key)), findsNothing, reason: key);
      }
      expect(find.byType(BottomPill), findsNothing);
      expect(find.byTooltip('Masquer'), findsNothing);
      expect(find.byTooltip('Grouper'), findsNothing);
      expect(find.byTooltip('Dupliquer'), findsNothing);
      expect(find.byTooltip('Supprimer'), findsNothing);
      expect(find.byTooltip('Convertir en contour'), findsNothing);
      expect(find.byTooltip('Tramer'), findsNothing);
    },
  );

  testWidgets(
    'Convertir en contour est dans le menu d\'actions du calque texte',
    (tester) async {
      final session = await _pumpLayersPanel(tester);

      await _openLayerMenu(tester, 'l-title');
      expect(
        find.byKey(const ValueKey('layer-menu-action-convert-outline')),
        findsOneWidget,
      );
      expect(find.text('Convertir en contour'), findsOneWidget);
      await tester.tap(
        find.byKey(const ValueKey('layer-menu-action-convert-outline')),
      );
      await tester.pumpAndSettle();
      final converted = session.layers.firstWhere((l) => l.id == 'l-title');
      expect(converted.kind, LayerKind.vector);
      expect(converted.vector, isNotNull);
      expect(find.text('Texte converti en contour vectoriel'), findsOneWidget);

      // Un calque raster n'expose ni conversion ni tramage.
      await _openLayerMenu(tester, 'l-bg');
      expect(
        find.byKey(const ValueKey('layer-menu-action-convert-outline')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('layer-menu-action-tramer')),
        findsNothing,
      );
    },
  );

  testWidgets('Tramer est dans le menu des calques non Pixel', (tester) async {
    final session = await _pumpLayersPanel(tester);
    Future<void> tramer(String id) async {
      await _tapLayerMenuAction(tester, id, 'layer-menu-action-tramer');
    }

    // Pixel : pas d'action Tramer.
    await _openLayerMenu(tester, 'l-bg');
    expect(
      find.byKey(const ValueKey('layer-menu-action-tramer')),
      findsNothing,
    );
    await tester.tapAt(const Offset(5, 5));
    await tester.pumpAndSettle();

    // Texte -> Pixel.
    await tramer('l-title');
    expect(
      session.layers.firstWhere((l) => l.id == 'l-title').kind,
      LayerKind.raster,
    );
    await tester.pump(const Duration(seconds: 4));

    // Réglage -> Pixel.
    await tramer('l-adjust');
    expect(
      session.layers.firstWhere((l) => l.id == 'l-adjust').kind,
      LayerKind.raster,
    );
    await tester.pump(const Duration(seconds: 4));

    // Groupe -> Pixel, ses enfants sont fusionnés dans le calque Pixel.
    await tramer('l-group');
    expect(
      session.layers.firstWhere((l) => l.id == 'l-group').kind,
      LayerKind.raster,
    );
    expect(session.layers.any((l) => l.id == 'l-cutout'), isFalse);
    await tester.pump(const Duration(seconds: 4));

    // Vecteur -> Pixel.
    session.addVectorLayer(const VectorData(), name: 'Vecteur');
    final vectorId = session.selectedLayer!.id;
    await tester.pumpAndSettle();
    await tramer(vectorId);
    expect(
      session.layers.firstWhere((l) => l.id == vectorId).kind,
      LayerKind.raster,
    );
    await tester.pumpAndSettle();
    await _openLayerMenu(tester, vectorId);
    expect(
      find.byKey(const ValueKey('layer-menu-action-tramer')),
      findsNothing,
    );
  });

  testWidgets(
    'les actions de calque du menu fonctionnent sur un calque unique',
    (tester) async {
      final session = await _pumpLayersPanel(tester);
      session.selectLayer('l-bg');
      await tester.pumpAndSettle();

      // Masquer via le menu d'actions.
      await _tapLayerMenuAction(tester, 'l-bg', 'layer-menu-action-visibility');
      expect(
        session.layers.firstWhere((layer) => layer.id == 'l-bg').visible,
        isFalse,
      );

      // Dupliquer.
      final beforeDuplicate = session.layers.length;
      await _tapLayerMenuAction(tester, 'l-bg', 'layer-menu-action-duplicate');
      expect(session.layers.length, beforeDuplicate + 1);
      expect(
        session.layers.any(
          (layer) => layer.id != 'l-bg' && layer.name == 'Arrière-plan copie',
        ),
        isTrue,
      );

      // Grouper le calque.
      await _tapLayerMenuAction(tester, 'l-bg', 'layer-menu-action-group');
      final group = session.layers.firstWhere(
        (layer) => layer.name == 'Groupe',
      );
      expect(group.isGroup, isTrue);
      expect(
        session.layers.any(
          (layer) => layer.id == 'l-bg' && layer.depth == group.depth + 1,
        ),
        isTrue,
      );

      // Supprimer.
      final beforeDelete = session.layers.length;
      await _tapLayerMenuAction(tester, 'l-cutout', 'layer-menu-action-delete');
      expect(session.layers.length, beforeDelete - 1);
      expect(session.layers.any((layer) => layer.id == 'l-cutout'), isFalse);
    },
  );

  test('ouvrir Sélection de calque réinitialise le mode à « = » (Nouveau)', () {
    final session = MockSession();
    addTearDown(session.dispose);
    final mode = catalog
        .toolById('layerSelect')!
        .options
        .firstWhere((option) => option.id == 'mode');
    session.selectTool('layerSelect');
    expect(session.choiceValue('tool:layerSelect', mode), 'Nouveau');
    session.setChoice('tool:layerSelect', 'mode', 'Ajouter');
    expect(session.choiceValue('tool:layerSelect', mode), 'Ajouter');

    // Fermer puis rouvrir l'outil : le mode revient au défaut.
    session.selectTool('hand');
    session.selectTool('layerSelect');
    expect(session.choiceValue('tool:layerSelect', mode), 'Nouveau');

    // Réouvrir l'outil déjà actif réinitialise aussi le mode.
    session.setChoice('tool:layerSelect', 'mode', 'Soustraire');
    expect(session.choiceValue('tool:layerSelect', mode), 'Soustraire');
    session.selectTool('layerSelect');
    expect(session.choiceValue('tool:layerSelect', mode), 'Nouveau');
  });

  testWidgets(
    'le menu d\'actions applique une opération booléenne entre deux calques pixel',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);
      session.addLayer(kind: LayerKind.raster, name: 'Bas');
      final baseId = session.selectedLayer!.id;
      final baseName = session.selectedLayer!.name;
      session.addLayer(kind: LayerKind.raster, name: 'Haut');
      final topId = session.selectedLayer!.id;
      await _pumpLayersPanel(tester, session: session);

      await _openLayerMenu(tester, topId);
      for (final operation in const [
        'union',
        'subtract',
        'intersect',
        'exclude',
      ]) {
        expect(
          find.byKey(ValueKey('layer-menu-action-boolean-$operation')),
          findsOneWidget,
          reason: operation,
        );
        expect(find.byType(BooleanExclusionIcon), findsOneWidget);
      }
      final union = find.byKey(
        const ValueKey('layer-menu-action-boolean-union'),
      );
      await tester.ensureVisible(union);
      await tester.pumpAndSettle();
      await tester.tap(union);
      await tester.pumpAndSettle();

      expect(session.layers.any((l) => l.id == topId), isFalse);
      final base = session.layers.firstWhere((l) => l.id == baseId);
      expect(base.kind, LayerKind.raster);
      expect(session.selectedLayer?.id, baseId);
      expect(session.history.last.label, 'Union — $baseName');
    },
  );
}
