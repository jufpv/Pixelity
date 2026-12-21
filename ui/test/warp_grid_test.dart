import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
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
    'Disposition expose Classique par défaut puis Déformation sans options',
    (tester) async {
      final session = await _pumpWarp(tester);

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      // En Déformation, seule la pilule switch reste : la grille se manipule
      // directement sur le canevas.
      expect(find.byType(BottomPill), findsOneWidget);
      final modeSwitch = find.byKey(const ValueKey('bottom-pill-arrange-mode'));
      expect(modeSwitch, findsOneWidget);
      expect(tester.getSize(modeSwitch).width, 46);
      expect(tester.getSize(modeSwitch).height, 2 * 40 + 6);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('arrange-mode-Déformation')),
          matching: find.byIcon(Icons.grid_on),
        ),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('bottom-pill-warp-actions')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('bottom-pill-warp')), findsNothing);
      for (final key in const [
        'warp-mode-grid',
        'warp-mode-brush',
        'warp-reset-button',
        'warp-validate-button',
        'control-choice-tool:arrange-warpMode',
        'control-slider-tool:arrange-size',
        'control-slider-tool:arrange-strength',
      ]) {
        expect(find.byKey(ValueKey(key)), findsNothing, reason: key);
      }
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Text),
        ),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('canvas-overlay')), findsOneWidget);

      final tool = catalog.toolById('arrange')!;
      final modeSpec = tool.options.firstWhere((o) => o.id == 'mode');
      expect(session.choiceValue('tool:arrange', modeSpec), 'Déformation');
      expect(tool.options.map((o) => o.id), [
        'mode',
        'align',
        'distribute',
        'flipH',
        'flipV',
        'rotate90',
        'resetTransform',
      ]);

      // Retour mode Classique : la pilule des actions remplace la Déformation.
      await tester.tap(find.byKey(const ValueKey('arrange-mode-Classique')));
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:arrange', modeSpec), 'Classique');
      expect(find.byType(BottomPill), findsNWidgets(2));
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

      // Retour en mode Classique : la déformation est validée en une entrée.
      session.calls.clear();
      await tester.tap(find.byKey(const ValueKey('arrange-mode-Classique')));
      await tester.pumpAndSettle();
      expect(session.calls, contains('commit'));
      expect(session.history.last.label, 'Déformation — Calque 1');

      // Retour en Déformation : la grille repart du contenu mis à jour et les
      // points internes suivent la déformation du quadrilatère.
      await tester.tap(find.byKey(const ValueKey('arrange-mode-Déformation')));
      await tester.pumpAndSettle();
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

      // Le changement de mode valide aussi la seconde déformation.
      session.calls.clear();
      await tester.tap(find.byKey(const ValueKey('arrange-mode-Classique')));
      await tester.pumpAndSettle();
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
