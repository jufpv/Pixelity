import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/blender_select_icons.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/models.dart';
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
      expect(normal.tint, Pal.pillTint);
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
      expect(
        find.byKey(const ValueKey('bottom-pill-layer-select')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('bottom-pill-booleans')),
        findsOneWidget,
      );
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
    'Sélection de calque regroupe Masquer/Grouper/Dupliquer/Supprimer et ajoute la conversion tout en bas',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('layerSelect');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
      await tester.pumpAndSettle();

      final modes = find.byKey(const ValueKey('bottom-pill-layer-select'));
      final actions = find.byKey(
        const ValueKey('bottom-pill-layer-select-actions'),
      );
      final booleans = find.byKey(const ValueKey('bottom-pill-booleans'));
      final convert = find.byKey(const ValueKey('bottom-pill-layer-convert'));
      expect(modes, findsOneWidget);
      expect(actions, findsOneWidget);
      expect(booleans, findsOneWidget);
      expect(convert, findsOneWidget);
      expect(
        find.byKey(const ValueKey('bottom-pill-layer-select-edit')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('bottom-pill-layer-edit')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('bottom-pill-layer-actions')),
        findsOneWidget,
      );

      // Ordre vertical des pilules : modes, actions fusionnées, booléens,
      // conversion tout en bas.
      final modesY = tester.getCenter(modes).dy;
      final actionsY = tester.getCenter(actions).dy;
      final booleansY = tester.getCenter(booleans).dy;
      final convertY = tester.getCenter(convert).dy;
      expect(modesY, lessThan(actionsY));
      expect(actionsY, lessThan(booleansY));
      expect(booleansY, lessThan(convertY));

      // La pilule fusionnée contient Masquer, Grouper puis Dupliquer,
      // Supprimer.
      for (final label in const [
        'Masquer',
        'Grouper',
        'Dupliquer',
        'Supprimer',
      ]) {
        final button = find.descendant(
          of: actions,
          matching: find.byTooltip(label),
        );
        expect(button, findsOneWidget, reason: label);
        expect(
          tester.getSize(
            find.ancestor(of: button, matching: find.byType(PillButton)),
          ),
          const Size(40, 40),
          reason: '$label doit être un bouton standard 40 × 40',
        );
        expect(
          find.descendant(of: actions, matching: find.text(label)),
          findsNothing,
        );
      }
      final actionTops = [
        for (final label in const [
          'Masquer',
          'Grouper',
          'Dupliquer',
          'Supprimer',
        ])
          tester.getTopLeft(find.byTooltip(label)).dy,
      ];
      for (var i = 1; i < actionTops.length; i++) {
        expect(actionTops[i - 1], lessThan(actionTops[i]));
      }

      // La dernière pilule expose Convertir en contour puis Tramer dessous.
      final convertButton = find.byKey(const ValueKey('text-convert-outline'));
      final tramerButton = find.byKey(const ValueKey('layer-tramer'));
      expect(
        find.descendant(of: convert, matching: convertButton),
        findsOneWidget,
      );
      expect(
        find.descendant(of: convert, matching: tramerButton),
        findsOneWidget,
      );
      expect(find.byTooltip('Convertir en contour'), findsOneWidget);
      expect(find.byTooltip('Tramer'), findsOneWidget);
      expect(
        tester.getTopLeft(convertButton).dy,
        lessThan(tester.getTopLeft(tramerButton).dy),
      );
    },
  );

  testWidgets(
    'Convertir en contour vit dans Sélection de calque et n\'est actif que pour les calques texte',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-title');
      session.selectTool('layerSelect');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
      await tester.pumpAndSettle();

      final convertButton = find.byKey(const ValueKey('text-convert-outline'));
      expect(tester.widget<PillButton>(convertButton).onTap, isNotNull);

      // Un calque non texte désactive la conversion en contour.
      session.selectLayer('l-bg');
      await tester.pump();
      expect(tester.widget<PillButton>(convertButton).onTap, isNull);

      // Sur un calque texte, la conversion crée bien un contour vectoriel.
      session.selectLayer('l-title');
      await tester.pump();
      expect(tester.widget<PillButton>(convertButton).onTap, isNotNull);
      await tester.tap(convertButton);
      await tester.pumpAndSettle();
      final converted = session.layers.firstWhere((l) => l.id == 'l-title');
      expect(converted.kind, LayerKind.vector);
      expect(converted.vector, isNotNull);
      expect(find.text('Texte converti en contour vectoriel'), findsOneWidget);
      expect(tester.widget<PillButton>(convertButton).onTap, isNull);
    },
  );

  testWidgets(
    'Tramer convertit en Pixel tout calque non Pixel et reste inactif pour un Pixel',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('layerSelect');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
      await tester.pumpAndSettle();

      final tramerButton = find.byKey(const ValueKey('layer-tramer'));
      // Pixel : bouton inactif.
      expect(tester.widget<PillButton>(tramerButton).onTap, isNull);

      // Texte -> Pixel.
      session.selectLayer('l-title');
      await tester.pump();
      expect(tester.widget<PillButton>(tramerButton).onTap, isNotNull);
      await tester.tap(tramerButton);
      await tester.pumpAndSettle();
      expect(
        session.layers.firstWhere((l) => l.id == 'l-title').kind,
        LayerKind.raster,
      );
      expect(tester.widget<PillButton>(tramerButton).onTap, isNull);

      // Réglage -> Pixel.
      session.selectLayer('l-adjust');
      await tester.pump();
      expect(tester.widget<PillButton>(tramerButton).onTap, isNotNull);
      await tester.tap(tramerButton);
      await tester.pumpAndSettle();
      expect(
        session.layers.firstWhere((l) => l.id == 'l-adjust').kind,
        LayerKind.raster,
      );

      // Groupe -> Pixel, ses enfants sont fusionnés dans le calque Pixel.
      session.selectLayer('l-group');
      await tester.pump();
      expect(tester.widget<PillButton>(tramerButton).onTap, isNotNull);
      await tester.tap(tramerButton);
      await tester.pumpAndSettle();
      expect(
        session.layers.firstWhere((l) => l.id == 'l-group').kind,
        LayerKind.raster,
      );
      expect(session.layers.any((l) => l.id == 'l-cutout'), isFalse);

      // Vecteur -> Pixel.
      session.addVectorLayer(const VectorData(), name: 'Vecteur');
      final vectorId = session.selectedLayer!.id;
      await tester.pump();
      expect(tester.widget<PillButton>(tramerButton).onTap, isNotNull);
      await tester.tap(tramerButton);
      await tester.pumpAndSettle();
      expect(
        session.layers.firstWhere((l) => l.id == vectorId).kind,
        LayerKind.raster,
      );
      expect(tester.widget<PillButton>(tramerButton).onTap, isNull);
    },
  );

  testWidgets('les actions de calque fonctionnent sur un calque unique', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-bg');
    session.selectTool('layerSelect');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
    await tester.pumpAndSettle();

    // Masquer : le calque masqué reste sélectionné.
    await tester.tap(find.byTooltip('Masquer'));
    await tester.pumpAndSettle();
    expect(
      session.layers.firstWhere((layer) => layer.id == 'l-bg').visible,
      isFalse,
    );
    expect(session.selectedLayerIds, {'l-bg'});
    expect(session.selectedLayer?.id, 'l-bg');

    // Dupliquer.
    final beforeDuplicate = session.layers.length;
    await tester.tap(find.byTooltip('Dupliquer'));
    await tester.pumpAndSettle();
    expect(session.layers.length, beforeDuplicate + 1);
    expect(
      session.layers.any(
        (layer) => layer.id != 'l-bg' && layer.name == 'Arrière-plan copie',
      ),
      isTrue,
    );

    // Grouper le calque sélectionné.
    session.selectLayer('l-bg');
    await tester.pump();
    await tester.tap(find.byTooltip('Grouper'));
    await tester.pumpAndSettle();
    final group = session.layers.firstWhere((layer) => layer.name == 'Groupe');
    expect(group.isGroup, isTrue);
    expect(
      session.layers.any(
        (layer) => layer.id == 'l-bg' && layer.depth == group.depth + 1,
      ),
      isTrue,
    );

    // Supprimer le calque sélectionné.
    session.selectLayer('l-cutout');
    await tester.pump();
    final beforeDelete = session.layers.length;
    await tester.tap(find.byTooltip('Supprimer'));
    await tester.pumpAndSettle();
    expect(session.layers.length, beforeDelete - 1);
    expect(session.layers.any((layer) => layer.id == 'l-cutout'), isFalse);
    expect(session.selectedLayerIds, isEmpty);
    expect(session.selectedLayer, isNull);
  });

  testWidgets('les actions de calque fonctionnent sur une sélection multiple', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayers({'l-bg', 'l-cutout'});
    session.selectTool('layerSelect');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
    await tester.pumpAndSettle();

    // Masquer les deux calques sélectionnés : ils restent sélectionnés.
    await tester.tap(find.byTooltip('Masquer'));
    await tester.pumpAndSettle();
    for (final id in const ['l-bg', 'l-cutout']) {
      expect(
        session.layers.firstWhere((layer) => layer.id == id).visible,
        isFalse,
        reason: id,
      );
    }
    expect(session.selectedLayerIds, {'l-bg', 'l-cutout'});

    // Afficher à nouveau, puis dupliquer les deux calques d'origine.
    session.setLayersVisibility(const ['l-bg', 'l-cutout'], true);
    await tester.pump();
    final beforeDuplicate = session.layers.length;
    await tester.tap(find.byTooltip('Dupliquer'));
    await tester.pumpAndSettle();
    expect(session.layers.length, beforeDuplicate + 2);
    expect(
      session.layers.where((l) => l.name == 'Arrière-plan copie').length,
      1,
    );
    expect(session.layers.where((l) => l.name == 'Détourage copie').length, 1);

    // Grouper les deux calques dans un même groupe.
    session.selectLayers({'l-bg', 'l-cutout'});
    await tester.pump();
    await tester.tap(find.byTooltip('Grouper'));
    await tester.pumpAndSettle();
    final group = session.layers.firstWhere(
      (layer) => layer.name == 'Groupe' && layer.kind == LayerKind.group,
    );
    expect(group.depth, 0);
    final groupIndex = session.layers.indexOf(group);
    final nextGroupIndex = session.layers.indexWhere(
      (layer) => layer.depth <= group.depth && layer.id != group.id,
      groupIndex + 1,
    );
    final groupChildIds = session.layers
        .sublist(
          groupIndex + 1,
          nextGroupIndex < 0 ? session.layers.length : nextGroupIndex,
        )
        .where((layer) => layer.depth == group.depth + 1)
        .map((layer) => layer.id)
        .toSet();
    expect(groupChildIds, containsAll(['l-bg', 'l-cutout']));

    // Supprimer les deux calques sélectionnés.
    session.selectLayers({'l-bg', 'l-cutout'});
    await tester.pump();
    final beforeDelete = session.layers.length;
    await tester.tap(find.byTooltip('Supprimer'));
    await tester.pumpAndSettle();
    expect(session.layers.length, beforeDelete - 2);
    expect(session.layers.any((layer) => layer.id == 'l-bg'), isFalse);
    expect(session.layers.any((layer) => layer.id == 'l-cutout'), isFalse);
    // Aucun calque voisin n'est sélectionné après suppression.
    expect(session.selectedLayerIds, isEmpty);
    expect(session.selectedLayer, isNull);
  });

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
    'Sélection de calque applique une opération booléenne entre deux calques pixel',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      final session = MockSession();
      addTearDown(session.dispose);
      session.addLayer(kind: LayerKind.raster, name: 'Bas');
      final baseId = session.selectedLayer!.id;
      final baseName = session.selectedLayer!.name;
      session.addLayer(kind: LayerKind.raster, name: 'Haut');
      final topId = session.selectedLayer!.id;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-layerSelect')));
      await tester.pumpAndSettle();

      final union = find.byKey(const ValueKey('vector-boolean-union'));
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
