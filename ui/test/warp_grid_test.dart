import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/bottom_warp_controls.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/tool_bottom_router.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

class _RecordingWarpSession extends MockSession {
  final List<String> calls = [];
  List<Offset>? lastPoints;

  @override
  bool get usesRustCore => true;

  @override
  void beginLayerWarp(String layerId) {
    calls.add('begin:$layerId');
    super.beginLayerWarp(layerId);
  }

  @override
  void updateLayerWarp(String layerId, List<Offset> points) {
    calls.add('update:$layerId:${points.length}');
    lastPoints = List<Offset>.of(points);
    super.updateLayerWarp(layerId, points);
  }

  @override
  void endLayerWarpDrag() {
    calls.add('endDrag');
    super.endLayerWarpDrag();
  }

  @override
  void commitLayerWarp() {
    calls.add('commit');
    super.commitLayerWarp();
  }

  @override
  void cancelLayerWarp() {
    calls.add('cancel');
    super.cancelLayerWarp();
  }
}

Future<MockSession> _pumpWarp(
  WidgetTester tester, {
  Size size = const Size(1200, 900),
  MockSession? session,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
  final effective = session ?? MockSession();
  addTearDown(effective.dispose);
  effective.createDocument(
    const NewDocumentSpec(name: 'Warp', width: 900, height: 900),
  );
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: effective),
    ),
  );
  await tester.pumpAndSettle();
  await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-warp')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('rail-tool-warp')));
  await tester.pumpAndSettle();
  return effective;
}

Future<void> _tapWarpControl(WidgetTester tester, String key) async {
  final finder = find.byKey(ValueKey(key));
  await tester.ensureVisible(finder);
  await tester.pumpAndSettle();
  await tester.tap(finder);
  await tester.pumpAndSettle();
}

Offset _docToScreen(Offset doc, {Size size = const Size(1200, 900)}) {
  const docSide = 900.0;
  final fit = [
    (size.width - 56) / docSide,
    (size.height - 56) / docSide,
  ].reduce((a, b) => a < b ? a : b);
  final canvas = docSide * fit;
  final origin = Offset((size.width - canvas) / 2, (size.height - canvas) / 2);
  return origin + doc * fit;
}

void main() {
  test('la Déformation est un outil racine migré vers la pilule du bas', () {
    expect(usesBottomToolPill('warp'), isTrue);
    expect(kMigratedBottomPillTools.contains('warp'), isTrue);
    expect(catalog.hiddenRailToolIds.contains('warp'), isFalse);
    expect(catalog.toolById('warp'), isNotNull);
    expect(
      catalog.toolById('arrange')!.options.any((o) => o.id == 'mode'),
      isFalse,
      reason: 'Disposition ne porte plus le mode Déformation',
    );
  });

  testWidgets(
    'Déformation racine expose ses actions, ses réglages et sa grille',
    (tester) async {
      final session = await _pumpWarp(tester);

      expect(session.activeToolId, 'warp');
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
      expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('warp-properties-panel')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('bottom-pill-arrange-mode')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('arrange-mode-switch')), findsNothing);
      expect(
        find.byKey(const ValueKey('arrange-mode-Déformation')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('arrange-mode-Classique')),
        findsNothing,
      );
      for (final key in const [
        'warp-mode-grid',
        'warp-mode-brush',
        'warp-reset-button',
        'warp-validate-button',
      ]) {
        expect(find.byKey(ValueKey(key)), findsOneWidget, reason: key);
      }
      // En mode grille, les réglages propres au pinceau sont masqués.
      for (final key in const [
        'warp-options-carousel',
        'warp-options-switch',
        'control-choice-tool:warp-mode',
        'control-slider-tool:warp-size',
        'control-slider-tool:warp-strength',
      ]) {
        expect(find.byKey(ValueKey(key)), findsNothing, reason: key);
      }
      expect(
        find.byKey(const ValueKey('control-choice-tool:arrange-warpMode')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:arrange-size')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:arrange-strength')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('canvas-overlay')), findsOneWidget);
      // Réinitialiser (rouge) et Valider (vert) occupent une ligne dédiée en
      // bas du panneau, côte à côte, avec leur libellé à droite de l'icône.
      final resetButton = find.byKey(const ValueKey('warp-reset-button'));
      final validateButton = find.byKey(const ValueKey('warp-validate-button'));
      final gridButton = find.byKey(const ValueKey('warp-mode-grid'));
      expect(tester.widget(resetButton), isA<FilledButton>());
      expect(tester.widget(validateButton), isA<FilledButton>());
      expect(
        tester.getCenter(resetButton).dy,
        closeTo(tester.getCenter(validateButton).dy, 0.5),
      );
      expect(
        tester.getCenter(resetButton).dx,
        lessThan(tester.getCenter(validateButton).dx),
      );
      expect(
        tester.getTopLeft(resetButton).dy,
        greaterThan(tester.getBottomLeft(gridButton).dy),
      );
      expect(
        tester
            .widget<FilledButton>(resetButton)
            .style!
            .backgroundColor!
            .resolve({}),
        warpResetButtonColor,
      );
      expect(
        tester
            .widget<FilledButton>(validateButton)
            .style!
            .backgroundColor!
            .resolve({}),
        warpValidateButtonColor,
      );
      expect(warpResetButtonColor, const Color(0xFFE5484D));
      expect(warpValidateButtonColor, const Color(0xFF2ECC71));
      for (final (button, icon, label) in [
        (resetButton, Icons.restart_alt, 'Réinitialiser'),
        (validateButton, Icons.check, 'Valider'),
      ]) {
        final iconFinder = find.descendant(
          of: button,
          matching: find.byIcon(icon),
        );
        final labelFinder = find.descendant(
          of: button,
          matching: find.text(label),
        );
        expect(iconFinder, findsOneWidget, reason: label);
        expect(labelFinder, findsOneWidget, reason: label);
        expect(
          tester.getCenter(iconFinder).dx,
          lessThan(tester.getCenter(labelFinder).dx),
          reason: 'texte à droite de l\'icône pour $label',
        );
      }

      expect(
        tester
            .widget<PillButton>(find.byKey(const ValueKey('warp-mode-grid')))
            .active,
        isTrue,
      );
      expect(
        tester
            .widget<PillButton>(find.byKey(const ValueKey('warp-mode-brush')))
            .active,
        isFalse,
      );

      // Le mode pinceau reste accessible depuis la bascule en haut et révèle
      // ses réglages spécifiques (sens, taille, force).
      await _tapWarpControl(tester, 'warp-mode-brush');
      expect(
        tester
            .widget<PillButton>(find.byKey(const ValueKey('warp-mode-brush')))
            .active,
        isTrue,
      );
      expect(
        tester
            .widget<PillButton>(find.byKey(const ValueKey('warp-mode-grid')))
            .active,
        isFalse,
      );
      for (final key in const [
        'warp-options-carousel',
        'warp-options-switch',
        'control-choice-tool:warp-mode',
        'control-slider-tool:warp-size',
        'control-slider-tool:warp-strength',
      ]) {
        expect(find.byKey(ValueKey(key)), findsOneWidget, reason: key);
      }
      // Ordre vertical : bascule en haut, réglages du pinceau, actions en bas.
      final gridTop = tester.getTopLeft(
        find.byKey(const ValueKey('warp-mode-grid')),
      );
      final carouselTop = tester.getTopLeft(
        find.byKey(const ValueKey('warp-options-carousel')),
      );
      final resetTop = tester.getTopLeft(
        find.byKey(const ValueKey('warp-reset-button')),
      );
      expect(gridTop.dy, lessThan(carouselTop.dy));
      expect(carouselTop.dy, lessThan(resetTop.dy));

      await _tapWarpControl(tester, 'warp-mode-grid');
      expect(
        tester
            .widget<PillButton>(find.byKey(const ValueKey('warp-mode-grid')))
            .active,
        isTrue,
      );
      expect(find.byKey(const ValueKey('warp-options-carousel')), findsNothing);
      expect(
        find.byKey(const ValueKey('control-choice-tool:warp-mode')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:warp-size')),
        findsNothing,
      );

      final tool = catalog.toolById('warp')!;
      expect(tool.options.map((o) => o.id), ['size', 'strength', 'mode']);
      final modeSpec = tool.options.firstWhere((o) => o.id == 'mode');
      expect(session.choiceValue('tool:warp', modeSpec), 'Pousser');
      expect(catalog.toolById('arrange')!.options.map((o) => o.id), [
        'align',
        'distribute',
        'flipH',
        'flipV',
        'rotate90',
        'resetTransform',
      ]);
    },
  );

  testWidgets(
    'la grille affiche 4 coins + centre et déforme l’aperçu en direct',
    (tester) async {
      final session = _RecordingWarpSession();
      await _pumpWarp(tester, session: session);

      expect(find.byKey(const ValueKey('canvas-overlay')), findsOneWidget);

      // Centre de la grille : glissement du point central.
      final center = _docToScreen(const Offset(450, 450));
      final centerGesture = await tester.startGesture(center);
      await centerGesture.moveBy(const Offset(50, 20));
      await tester.pump();
      await centerGesture.up();
      await tester.pumpAndSettle();

      expect(session.calls.first, 'begin:l-1');
      expect(session.calls, contains('update:l-1:9'));
      expect(session.calls, contains('endDrag'));
      final points = session.lastPoints!;
      expect(points, hasLength(9));
      expect(points[0], const Offset(0, 0));
      expect(points[8], const Offset(900, 900));
      expect(points[4].dx, greaterThan(470));
      expect(points[4].dy, greaterThan(460));
      // Seul le centre a bougé.
      expect(points[1], const Offset(450, 0));
      expect(points[3], const Offset(0, 450));

      // Valider la déformation depuis la pilule d'actions l'enregistre en une
      // seule entrée d'historique et réinitialise la grille.
      session.calls.clear();
      await _tapWarpControl(tester, 'warp-validate-button');
      expect(session.calls, contains('commit'));
      expect(session.history.last.label, 'Déformation — Calque 1');

      // La grille repart du contenu mis à jour et les points internes suivent
      // la déformation du quadrilatère.
      session.calls.clear();
      final cornerGesture = await tester.startGesture(
        _docToScreen(const Offset(0, 900)),
      );
      await cornerGesture.moveBy(const Offset(45, -45));
      await tester.pump();
      await cornerGesture.up();
      await tester.pumpAndSettle();
      expect(session.calls.first, 'begin:l-1');
      final cornerPoints = session.lastPoints!;
      expect(cornerPoints[6].dx, greaterThan(20));
      expect(cornerPoints[6].dy, lessThan(880));
      expect(cornerPoints[0], const Offset(0, 0));
      expect(cornerPoints[2], const Offset(900, 0));
      expect(cornerPoints[8], const Offset(900, 900));
      expect(
        cornerPoints[4].dx,
        greaterThan(450),
        reason: 'le centre suit partiellement le coin déplacé',
      );

      // La seconde déformation est validée de la même manière.
      session.calls.clear();
      await _tapWarpControl(tester, 'warp-validate-button');
      expect(session.calls, contains('commit'));
      expect(session.history.last.label, 'Déformation — Calque 1');
    },
  );

  testWidgets('les poignées hors grille laissent le pan de la vue intact', (
    tester,
  ) async {
    final session = _RecordingWarpSession();
    await _pumpWarp(tester, session: session);
    final outside = await tester.startGesture(const Offset(300, 850));
    await outside.moveBy(const Offset(20, 0));
    await outside.up();
    await tester.pumpAndSettle();
    expect(session.calls, isEmpty);
  });

  testWidgets(
    'une session isolée sans contrôleur affiche la grille sans options',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      final session = _RecordingWarpSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Warp', width: 900, height: 900),
      );
      session.selectTool('warp');
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('canvas-overlay')), findsOneWidget);
      expect(find.byType(GlassPanel), findsNothing);
    },
  );
}
