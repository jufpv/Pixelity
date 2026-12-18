import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/domain/models.dart';
import 'package:imagin/features/editor/canvas_view.dart';
import 'package:imagin/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

class _FillCall {
  const _FillCall({
    required this.x,
    required this.y,
    required this.tolerance,
    required this.contiguous,
    required this.sampleAll,
  });

  final double x;
  final double y;
  final double tolerance;
  final bool contiguous;
  final bool sampleAll;
}

class _FillRecordingSession extends MockSession {
  final List<_FillCall> fills = [];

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
    fills.add(
      _FillCall(
        x: x,
        y: y,
        tolerance: tolerance,
        contiguous: contiguous,
        sampleAll: sampleAll,
      ),
    );
    super.floodFill(
      x: x,
      y: y,
      tolerance: tolerance,
      contiguous: contiguous,
      sampleAll: sampleAll,
    );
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
    session.selectTool('fill');
    session.setNumber('tool:fill', 'tolerance', 12);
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
        .toolById('fill')!
        .options
        .firstWhere((option) => option.id == 'tolerance');

    await tester.tapAt(screenOf(tester, const Offset(30, 30)));
    await tester.pump();

    expect(session.fills, hasLength(1));
    final call = session.fills.single;
    expect(call.x, closeTo(30, 1));
    expect(call.y, closeTo(30, 1));
    expect(call.tolerance, 100);
    // Le clic ponctuel n'altère pas la tolérance enregistrée dans la pilule.
    expect(session.numberValue('tool:fill', toleranceOption), 12);
    expect(session.history.last.label, 'Remplissage — Calque 1');
    await tester.pump(const Duration(milliseconds: 400));
  });

  testWidgets(
    'un glissement fait varier la tolérance en direct et remplit au relevé',
    (tester) async {
      final session = await pumpFill(tester);
      final toleranceOption = catalog
          .toolById('fill')!
          .options
          .firstWhere((option) => option.id == 'tolerance');
      session.setNumber('tool:fill', 'contiguous', 0);
      session.setNumber('tool:fill', 'sampleAll', 1);
      await tester.pump();

      final gesture = await tester.startGesture(
        screenOf(tester, const Offset(20, 20)),
      );
      await tester.pump();
      // 100 px écran = +50 % de tolérance (12 → 62).
      await gesture.moveBy(const Offset(100, 0));
      await tester.pump();

      expect(session.fills, isEmpty);
      expect(session.numberValue('tool:fill', toleranceOption), 62);
      expect(find.byKey(const ValueKey('fill-tolerance-hud')), findsOneWidget);
      expect(find.text('Tolérance 62 %'), findsOneWidget);

      await gesture.moveBy(const Offset(-300, 0));
      await tester.pump();
      expect(session.numberValue('tool:fill', toleranceOption), 0);
      expect(find.text('Tolérance 0 %'), findsOneWidget);

      await gesture.moveBy(const Offset(300, 0));
      await tester.pump();
      expect(session.numberValue('tool:fill', toleranceOption), 62);

      await gesture.up();
      await tester.pump();

      expect(session.fills, hasLength(1));
      final call = session.fills.single;
      // Le remplissage part du point d'appui, pas du point de relevé.
      expect(call.x, closeTo(20, 1));
      expect(call.y, closeTo(20, 1));
      expect(call.tolerance, 62);
      expect(call.contiguous, isFalse);
      expect(call.sampleAll, isTrue);
      expect(find.byKey(const ValueKey('fill-tolerance-hud')), findsNothing);
      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  testWidgets(
    'un second doigt annule le glissement sans remplir et restaure la tolérance',
    (tester) async {
      final session = await pumpFill(tester);
      final toleranceOption = catalog
          .toolById('fill')!
          .options
          .firstWhere((option) => option.id == 'tolerance');

      final first = await tester.startGesture(
        screenOf(tester, const Offset(20, 20)),
        pointer: 1,
      );
      await tester.pump();
      await first.moveBy(const Offset(100, 0));
      await tester.pump();
      expect(session.numberValue('tool:fill', toleranceOption), 62);

      final second = await tester.startGesture(
        screenOf(tester, const Offset(70, 70)),
        pointer: 2,
      );
      await tester.pump();
      expect(session.fills, isEmpty);
      expect(session.numberValue('tool:fill', toleranceOption), 12);
      expect(find.byKey(const ValueKey('fill-tolerance-hud')), findsNothing);

      await first.up();
      await second.up();
      await tester.pump();
      expect(session.fills, isEmpty);
      expect(session.numberValue('tool:fill', toleranceOption), 12);
      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  testWidgets(
    'un pointer cancel abandonne le glissement et restaure la tolérance',
    (tester) async {
      final session = await pumpFill(tester);
      final toleranceOption = catalog
          .toolById('fill')!
          .options
          .firstWhere((option) => option.id == 'tolerance');

      final gesture = await tester.startGesture(
        screenOf(tester, const Offset(20, 20)),
      );
      await tester.pump();
      await gesture.moveBy(const Offset(100, 0));
      await tester.pump();
      expect(session.numberValue('tool:fill', toleranceOption), 62);

      await gesture.cancel();
      await tester.pump();
      expect(session.fills, isEmpty);
      expect(session.numberValue('tool:fill', toleranceOption), 12);
      expect(find.byKey(const ValueKey('fill-tolerance-hud')), findsNothing);
      await tester.pump(const Duration(milliseconds: 400));
    },
  );
}
