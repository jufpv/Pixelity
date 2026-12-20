import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/core/widgets.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/domain/models.dart';
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/canvas_zoom.dart';
import 'package:imagin/features/editor/canvas_view.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/tool_bottom_router.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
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
  effective.selectTool('warp');
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: effective),
    ),
  );
  await tester.pumpAndSettle();
  await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-arrange')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('rail-tool-arrange')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('arrange-mode-Déformation')));
  await tester.pumpAndSettle();
  return effective;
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
  test('la Déformation vit dans la pilule du bas de Disposition', () {
    expect(usesBottomToolPill('arrange'), isTrue);
    expect(kMigratedBottomPillTools.contains('warp'), isTrue);
    expect(catalog.hiddenRailToolIds.contains('warp'), isTrue);
  });

  testWidgets(
    'Disposition expose Classique par défaut puis Déformation en pilules',
    (tester) async {
      final session = await _pumpWarp(tester);

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsNWidgets(3));
      final modeSwitch = find.byKey(const ValueKey('bottom-pill-arrange-mode'));
      final actions = find.byKey(const ValueKey('bottom-pill-warp-actions'));
      final options = find.byKey(const ValueKey('bottom-pill-warp'));
      expect(modeSwitch, findsOneWidget);
      expect(actions, findsOneWidget);
      expect(options, findsOneWidget);
      expect(tester.getSize(modeSwitch).width, 46);
      expect(tester.getSize(actions).width, 46);
      expect(tester.getSize(options).width, 46);
      expect(tester.getSize(modeSwitch).height, 2 * 40 + 6);
      expect(tester.getSize(actions).height, 4 * 40 + 6);
      expect(tester.getSize(options).height, 7 * 40 + 6);
      // L'interrupteur de mode est la première pilule, en haut.
      expect(
        tester.getTopLeft(modeSwitch).dy,
        lessThan(tester.getTopLeft(actions).dy),
      );
      expect(
        tester.getTopLeft(actions).dy,
        lessThan(tester.getTopLeft(options).dy),
      );
      expect(find.byKey(const ValueKey('warp-mode-grid')), findsOneWidget);
      expect(find.byKey(const ValueKey('warp-mode-brush')), findsOneWidget);
      expect(find.byKey(const ValueKey('warp-reset-button')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('warp-validate-button')),
        findsOneWidget,
      );

      final tool = catalog.toolById('arrange')!;
      final sizeSpec = tool.options.firstWhere((o) => o.id == 'size');
      final strengthSpec = tool.options.firstWhere((o) => o.id == 'strength');
      final modeSpec = tool.options.firstWhere((o) => o.id == 'mode');
      final warpModeSpec = tool.options.firstWhere((o) => o.id == 'warpMode');

      for (final key in const [
        'control-choice-tool:arrange-warpMode',
        'control-slider-tool:arrange-size',
        'control-slider-tool:arrange-strength',
      ]) {
        final finder = find.byKey(ValueKey(key));
        expect(finder, findsOneWidget, reason: key);
      }
      for (final option in warpModeSpec.options) {
        final button = find.byKey(
          ValueKey('control-option-tool:arrange-warpMode-$option'),
        );
        expect(button, findsOneWidget, reason: option);
        expect(tester.getSize(button), const Size(40, 40), reason: option);
      }
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Text),
        ),
        findsNothing,
      );

      await tester.tap(
        find.byKey(
          const ValueKey('control-option-tool:arrange-warpMode-Tourner'),
        ),
      );
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:arrange', warpModeSpec), 'Tourner');
      expect(session.choiceValue('tool:arrange', modeSpec), 'Déformation');

      // Curseur de taille dans la pilule flottante à droite du bouton.
      final sizeTrigger = find.byKey(
        const ValueKey('control-slider-tool:arrange-size'),
      );
      await tester.tap(sizeTrigger);
      await tester.pumpAndSettle();
      final sliderPill = find.byKey(const ValueKey('warp-value-slider-pill'));
      expect(sliderPill, findsOneWidget);
      expect(
        find.byKey(const ValueKey('warp-value-slider-size')),
        findsOneWidget,
      );
      final sliderRect = tester.getRect(sliderPill);
      expect(sliderRect.left, greaterThanOrEqualTo(0));
      expect(sliderRect.right, lessThanOrEqualTo(1200));
      tester
          .widget<Slider>(
            find.descendant(of: sliderPill, matching: find.byType(Slider)),
          )
          .onChanged!(222);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:arrange', sizeSpec), closeTo(222, 1e-9));
      await tester.tap(sizeTrigger);
      await tester.pumpAndSettle();

      final strengthTrigger = find.byKey(
        const ValueKey('control-slider-tool:arrange-strength'),
      );
      await tester.tap(strengthTrigger);
      await tester.pumpAndSettle();
      final strengthPill = find.byKey(
        const ValueKey('warp-value-slider-strength'),
      );
      expect(strengthPill, findsOneWidget);
      tester
          .widget<Slider>(
            find.descendant(of: strengthPill, matching: find.byType(Slider)),
          )
          .onChanged!(0.8);
      await tester.pumpAndSettle();
      expect(
        session.numberValue('tool:arrange', strengthSpec),
        closeTo(0.8, 1e-9),
      );

      // Retour mode Classique : la pilule des actions remplace la Déformation.
      await tester.tap(find.byKey(const ValueKey('arrange-mode-Classique')));
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:arrange', modeSpec), 'Classique');
      expect(find.byKey(const ValueKey('bottom-pill-arrange')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('bottom-pill-warp-actions')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('bottom-pill-warp')), findsNothing);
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

      // Réinitialisation : annule la déformation active.
      session.calls.clear();
      final reset = find.byKey(const ValueKey('warp-reset-button'));
      await tester.ensureVisible(reset);
      await tester.tap(reset);
      await tester.pumpAndSettle();
      expect(session.calls, contains('cancel'));

      // Coin bas-gauche : on remonte d'abord la vue au-dessus de la barre
      // d'outils horizontale, puis les points internes suivent la déformation
      // du quadrilatère (les autres coins restent fixes).
      session.calls.clear();
      await tester.dragFrom(const Offset(400, 620), const Offset(0, -200));
      await tester.pumpAndSettle();
      final cornerGesture = await tester.startGesture(
        _docToScreen(const Offset(0, 900)) + const Offset(0, -200),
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

      // Validation : une entrée d'historique et grille réinitialisée.
      session.calls.clear();
      final validate = find.byKey(const ValueKey('warp-validate-button'));
      await tester.ensureVisible(validate);
      await tester.tap(validate);
      await tester.pumpAndSettle();
      expect(session.calls, contains('commit'));
      expect(session.history.last.label, 'Déformation — Calque 1');
    },
  );

  testWidgets(
    'bascule Grille / Pinceau : la grille disparaît en mode pinceau',
    (tester) async {
      final session = _RecordingWarpSession();
      await _pumpWarp(tester, session: session);
      expect(find.byKey(const ValueKey('canvas-overlay')), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('warp-mode-brush')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('canvas-overlay')), findsNothing);

      // En mode pinceau, le trait de Disposition passe par le pinceau warp.
      final gesture = await tester.startGesture(
        _docToScreen(const Offset(450, 450)),
      );
      await gesture.moveBy(const Offset(40, 0));
      await tester.pump();
      await gesture.up();
      await tester.pumpAndSettle();
      expect(session.history.last.label, 'Déformation');

      await tester.tap(find.byKey(const ValueKey('warp-mode-grid')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('canvas-overlay')), findsOneWidget);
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
    'une session isolée sans contrôleur affiche la grille et les actions',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      final session = _RecordingWarpSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Warp', width: 900, height: 900),
      );
      session.selectTool('arrange');
      session.setChoice('tool:arrange', 'mode', 'Déformation');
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
