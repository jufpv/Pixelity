import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

class _ColorSelectionRecordingSession extends MockSession {
  final List<String> calls = [];

  @override
  bool get usesRustCore => true;

  @override
  void beginColorSelection({
    required double x,
    required double y,
    double tolerance = 0,
    String mode = 'Nouveau',
  }) {
    calls.add(
      'begin:${x.toStringAsFixed(1)},${y.toStringAsFixed(1)}:'
      '${tolerance.round()}:$mode',
    );
    super.beginColorSelection(x: x, y: y, tolerance: tolerance, mode: mode);
  }

  @override
  void updateColorSelection(double tolerance) {
    calls.add('update:${tolerance.round()}');
    super.updateColorSelection(tolerance);
  }

  @override
  void endColorSelection(double tolerance) {
    calls.add('end:${tolerance.round()}');
    super.endColorSelection(tolerance);
  }

  @override
  void cancelColorSelection() {
    calls.add('cancel');
    super.cancelColorSelection();
  }

  @override
  void magicWand({
    required double x,
    required double y,
    double tolerance = 15,
    bool contiguous = true,
    bool sampleAll = false,
    double feather = 0,
    String mode = 'Nouveau',
  }) {
    calls.add(
      'wand:${x.round()},${y.round()}:${tolerance.round()}:'
      '${contiguous ? 1 : 0}:${sampleAll ? 1 : 0}:$mode',
    );
    super.magicWand(
      x: x,
      y: y,
      tolerance: tolerance,
      contiguous: contiguous,
      sampleAll: sampleAll,
      feather: feather,
      mode: mode,
    );
  }
}

void main() {
  const canvasSize = Size(400, 400);

  Offset screenOf(WidgetTester tester, Offset doc) {
    final origin = tester.getTopLeft(find.byType(CanvasPane));
    return origin + Offset(28 + doc.dx * 3.44, 28 + doc.dy * 3.44);
  }

  Future<_ColorSelectionRecordingSession> pumpColorSelection(
    WidgetTester tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = canvasSize;
    addTearDown(tester.view.reset);
    final session = _ColorSelectionRecordingSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Sélection couleur', width: 100, height: 100),
    );
    session.selectTool('select');
    session.setChoice('tool:select', 'shape', 'Couleur');
    session.setChoice('tool:select', 'mode', 'Ajouter');
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: CanvasPane(session: session, zoom: CanvasZoom()),
        ),
      ),
    );
    await tester.pump();
    return session;
  }

  testWidgets(
    'un clic en forme Couleur sélectionne avec une tolérance de 100 %',
    (tester) async {
      final session = await pumpColorSelection(tester);
      final historyBefore = session.history.length;

      await tester.tapAt(screenOf(tester, const Offset(30, 30)));
      await tester.pump();

      expect(session.calls, ['wand:30,30:100:1:0:Ajouter']);
      expect(session.history.length, historyBefore + 1);
      expect(session.history.last.label, 'Sélection — Baguette magique');
      expect(
        find.byKey(const ValueKey('color-selection-tolerance-indicator')),
        findsNothing,
      );
      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  testWidgets(
    'un appui-glissement prévisualise la sélection couleur en direct puis la valide au relâchement',
    (tester) async {
      final session = await pumpColorSelection(tester);
      final historyBefore = session.history.length;

      final gesture = await tester.startGesture(
        screenOf(tester, const Offset(20, 20)),
      );
      await tester.pump();
      expect(session.calls, isEmpty);

      // 100 px du point d'appui = 50 % de tolérance, aperçu live sans historique.
      await gesture.moveBy(const Offset(100, 0));
      await tester.pump();
      expect(session.calls, ['begin:20.0,20.0:50:Ajouter']);
      expect(session.history.length, historyBefore);
      expect(
        find.byKey(const ValueKey('color-selection-tolerance-indicator')),
        findsOneWidget,
      );
      expect(find.text('Tolérance 50 %'), findsOneWidget);

      // Distance √(100² + 50²) ≈ 111,8 px → 56 %.
      await gesture.moveBy(const Offset(0, 50));
      await tester.pump();
      expect(session.calls.last, 'update:56');
      expect(find.text('Tolérance 56 %'), findsOneWidget);
      expect(session.history.length, historyBefore);

      // Retour à 50 px du point d'appui : tolérance 25 %.
      await gesture.moveBy(const Offset(-100, 0));
      await tester.pump();
      expect(session.calls.last, 'update:25');
      expect(find.text('Tolérance 25 %'), findsOneWidget);

      await gesture.up();
      await tester.pump();

      expect(session.calls, [
        'begin:20.0,20.0:50:Ajouter',
        'update:56',
        'update:25',
        'end:25',
        'wand:20,20:25:1:0:Ajouter',
      ]);
      expect(session.history.length, historyBefore + 1);
      expect(session.history.last.label, 'Sélection — Baguette magique');
      expect(
        find.byKey(const ValueKey('color-selection-tolerance-indicator')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('color-selection-tolerance-hud')),
        findsNothing,
      );
      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  testWidgets(
    'un second doigt annule l’aperçu de sélection couleur sans historique',
    (tester) async {
      final session = await pumpColorSelection(tester);
      final historyBefore = session.history.length;

      final first = await tester.startGesture(
        screenOf(tester, const Offset(20, 20)),
        pointer: 1,
      );
      await tester.pump();
      await first.moveBy(const Offset(100, 0));
      await tester.pump();
      expect(session.calls, ['begin:20.0,20.0:50:Ajouter']);
      expect(
        find.byKey(const ValueKey('color-selection-tolerance-indicator')),
        findsOneWidget,
      );

      final second = await tester.startGesture(
        screenOf(tester, const Offset(70, 70)),
        pointer: 2,
      );
      await tester.pump();
      expect(session.calls.last, 'cancel');
      expect(session.calls.any((call) => call.startsWith('end:')), isFalse);
      expect(session.calls.any((call) => call.startsWith('wand:')), isFalse);
      expect(session.history.length, historyBefore);
      expect(
        find.byKey(const ValueKey('color-selection-tolerance-indicator')),
        findsNothing,
      );

      final callsAfterCancel = List<String>.of(session.calls);
      await first.up();
      await second.up();
      await tester.pump();
      expect(session.calls, callsAfterCancel);
      expect(session.history.length, historyBefore);
      await tester.pump(const Duration(milliseconds: 400));
    },
  );
}
