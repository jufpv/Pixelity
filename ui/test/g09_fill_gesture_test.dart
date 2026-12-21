import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

class _FillRecordingSession extends MockSession {
  final List<String> calls = [];

  @override
  bool get usesRustCore => true;

  @override
  void floodFill({
    required double x,
    required double y,
    double tolerance = 12,
    bool contiguous = true,
    bool sampleAll = false,
  }) {
    calls.add(
      'flood:${x.toStringAsFixed(1)},${y.toStringAsFixed(1)}:'
      '${tolerance.round()}:${contiguous ? 1 : 0}:${sampleAll ? 1 : 0}',
    );
    super.floodFill(
      x: x,
      y: y,
      tolerance: tolerance,
      contiguous: contiguous,
      sampleAll: sampleAll,
    );
  }

  @override
  void beginFloodFill({
    required double x,
    required double y,
    double tolerance = 0,
    bool contiguous = true,
    bool sampleAll = false,
  }) {
    calls.add(
      'begin:${x.toStringAsFixed(1)},${y.toStringAsFixed(1)}:'
      '${tolerance.round()}:${contiguous ? 1 : 0}:${sampleAll ? 1 : 0}',
    );
    super.beginFloodFill(
      x: x,
      y: y,
      tolerance: tolerance,
      contiguous: contiguous,
      sampleAll: sampleAll,
    );
  }

  @override
  void updateFloodFill(double tolerance) {
    calls.add('update:${tolerance.round()}');
    super.updateFloodFill(tolerance);
  }

  @override
  void endFloodFill(double tolerance) {
    calls.add('end:${tolerance.round()}');
    super.endFloodFill(tolerance);
  }

  @override
  void cancelFloodFill() {
    calls.add('cancel');
    super.cancelFloodFill();
  }
}

void main() {
  const canvasSize = Size(400, 400);

  // Le document 100×100 est affiché à 3,44 px par pixel document, centré
  // (marge de 28 px) dans un canevas de 400×400.
  Offset screenOf(WidgetTester tester, Offset doc) {
    final origin = tester.getTopLeft(find.byType(CanvasPane));
    return origin + Offset(28 + doc.dx * 3.44, 28 + doc.dy * 3.44);
  }

  Future<_FillRecordingSession> pumpFill(WidgetTester tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = canvasSize;
    addTearDown(tester.view.reset);
    final session = _FillRecordingSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Fill', width: 100, height: 100),
    );
    session.selectTool('draw');
    session.setChoice('tool:draw', 'mode', 'Remplissage');
    session.setNumber('tool:draw', 'tolerance', 12);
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

  testWidgets('un clic applique un remplissage avec tolérance 100 %', (
    tester,
  ) async {
    final session = await pumpFill(tester);
    final toleranceOption = catalog
        .toolById('draw')!
        .options
        .firstWhere((option) => option.id == 'tolerance');

    await tester.tapAt(screenOf(tester, const Offset(30, 30)));
    await tester.pump();

    expect(session.calls, ['flood:30.0,30.0:100:1:0']);
    // Le clic ponctuel n'altère pas la tolérance enregistrée dans la pilule.
    expect(session.numberValue('tool:draw', toleranceOption), 12);
    expect(
      find.byKey(const ValueKey('fill-tolerance-indicator')),
      findsNothing,
    );
    expect(session.history.last.label, 'Remplissage — Calque 1');
    await tester.pump(const Duration(milliseconds: 400));
  });

  testWidgets(
    'la tolérance dépend de la distance radiale au centroïde et le remplissage est live',
    (tester) async {
      final session = await pumpFill(tester);
      final toleranceOption = catalog
          .toolById('draw')!
          .options
          .firstWhere((option) => option.id == 'tolerance');

      final gesture = await tester.startGesture(
        screenOf(tester, const Offset(20, 20)),
      );
      await tester.pump();
      expect(session.calls, isEmpty);
      expect(
        find.byKey(const ValueKey('fill-tolerance-indicator')),
        findsNothing,
      );

      // 100 px du centroïde = 50 % de tolérance.
      await gesture.moveBy(const Offset(100, 0));
      await tester.pump();
      expect(session.calls, ['begin:20.0,20.0:50:1:0']);
      expect(session.numberValue('tool:draw', toleranceOption), 50);
      expect(
        find.byKey(const ValueKey('fill-tolerance-indicator')),
        findsOneWidget,
      );
      expect(find.text('Tolérance 50 %'), findsOneWidget);
      expect(session.history.last.label, 'Nouveau document');

      // Distance √(100² + 50²) ≈ 111,8 px → 56 %.
      await gesture.moveBy(const Offset(0, 50));
      await tester.pump();
      expect(session.calls.last, 'update:56');
      expect(session.numberValue('tool:draw', toleranceOption), 56);
      expect(find.text('Tolérance 56 %'), findsOneWidget);
      expect(session.history.last.label, 'Nouveau document');

      // Retour à x = 0 mais à 50 px du centroïde : la distance radiale donne 25 %.
      await gesture.moveBy(const Offset(-100, 0));
      await tester.pump();
      expect(session.calls.last, 'update:25');
      expect(session.numberValue('tool:draw', toleranceOption), 25);
      expect(find.text('Tolérance 25 %'), findsOneWidget);

      // Retour au centroïde : tolérance nulle.
      await gesture.moveBy(const Offset(0, -50));
      await tester.pump();
      expect(session.calls.last, 'update:0');
      expect(session.numberValue('tool:draw', toleranceOption), 0);
      expect(find.text('Tolérance 0 %'), findsOneWidget);

      // 150 px du centroïde = 75 %.
      await gesture.moveBy(const Offset(150, 0));
      await tester.pump();
      expect(session.calls.last, 'update:75');
      expect(session.numberValue('tool:draw', toleranceOption), 75);

      await gesture.up();
      await tester.pump();

      expect(session.calls.last, 'end:75');
      expect(session.calls.any((call) => call.startsWith('flood:')), isFalse);
      expect(session.history.last.label, 'Remplissage — Calque 1');
      expect(
        find.byKey(const ValueKey('fill-tolerance-indicator')),
        findsNothing,
      );
      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  testWidgets(
    'un second doigt annule le remplissage live et restaure la tolérance',
    (tester) async {
      final session = await pumpFill(tester);
      final toleranceOption = catalog
          .toolById('draw')!
          .options
          .firstWhere((option) => option.id == 'tolerance');

      final first = await tester.startGesture(
        screenOf(tester, const Offset(20, 20)),
        pointer: 1,
      );
      await tester.pump();
      await first.moveBy(const Offset(100, 0));
      await tester.pump();
      expect(session.calls, ['begin:20.0,20.0:50:1:0']);
      expect(session.numberValue('tool:draw', toleranceOption), 50);

      final second = await tester.startGesture(
        screenOf(tester, const Offset(70, 70)),
        pointer: 2,
      );
      await tester.pump();
      expect(session.calls.last, 'cancel');
      expect(session.calls.contains('end:50'), isFalse);
      expect(session.numberValue('tool:draw', toleranceOption), 12);
      expect(
        find.byKey(const ValueKey('fill-tolerance-indicator')),
        findsNothing,
      );
      expect(session.history.last.label, 'Nouveau document');

      final countAfterCancel = session.calls.length;
      await first.up();
      await second.up();
      await tester.pump();
      expect(session.calls.length, countAfterCancel);
      expect(session.numberValue('tool:draw', toleranceOption), 12);
      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  testWidgets(
    'un pointer cancel abandonne le glissement live et restaure la tolérance',
    (tester) async {
      final session = await pumpFill(tester);
      final toleranceOption = catalog
          .toolById('draw')!
          .options
          .firstWhere((option) => option.id == 'tolerance');

      final gesture = await tester.startGesture(
        screenOf(tester, const Offset(20, 20)),
      );
      await tester.pump();
      await gesture.moveBy(const Offset(100, 0));
      await tester.pump();
      expect(session.numberValue('tool:draw', toleranceOption), 50);

      await gesture.cancel();
      await tester.pump();
      expect(session.calls.last, 'cancel');
      expect(session.calls.contains('end:50'), isFalse);
      expect(session.numberValue('tool:draw', toleranceOption), 12);
      expect(
        find.byKey(const ValueKey('fill-tolerance-indicator')),
        findsNothing,
      );
      expect(session.history.last.label, 'Nouveau document');
      await tester.pump(const Duration(milliseconds: 400));
    },
  );
}
