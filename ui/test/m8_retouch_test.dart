import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/models.dart';
import 'package:imagin/domain/session.dart';
import 'package:imagin/features/editor/canvas_view.dart';
import 'package:imagin/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

/// Session de test adossée au « cœur » : active les gestes M4/M8 et enregistre
/// les commandes de trait envoyées par le canevas.
class _RecordingSession extends MockSession {
  final List<String> calls = [];
  final List<int> commits = [];

  @override
  bool get usesRustCore => true;

  @override
  void beginStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) => calls.add('begin:${x.toStringAsFixed(1)},${y.toStringAsFixed(1)}');

  @override
  void updateStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) => calls.add('update:${x.toStringAsFixed(1)},${y.toStringAsFixed(1)}');

  @override
  void endStroke() => calls.add('end');

  @override
  void cancelStroke() => calls.add('cancel');

  @override
  Future<void> commitStroke(List<StrokeSample> samples) async {
    commits.add(samples.length);
    await super.commitStroke(samples);
  }
}

const Size _canvasSize = Size(400, 400);

const List<String> _retouchTools = [
  'clone',
  'repair',
  'smudge',
  'dodge',
  'burn',
  'sharpenBrush',
  'softenBrush',
  'saturate',
  'warp',
];

Future<_RecordingSession> _pumpCanvas(WidgetTester tester) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = _canvasSize;
  addTearDown(tester.view.reset);
  final session = _RecordingSession();
  addTearDown(session.dispose);
  session.createDocument(
    const NewDocumentSpec(name: 'Test', width: 100, height: 100),
  );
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

// Le document 100×100 est affiché à 3,44 px par pixel document, centré
// (marge de 28 px) dans un canevas de 400×400.
Offset _screenOf(WidgetTester tester, Offset doc) {
  final origin = tester.getTopLeft(find.byType(CanvasPane));
  return origin + Offset(28 + doc.dx * 3.44, 28 + doc.dy * 3.44);
}

void main() {
  testWidgets(
    'chaque outil de retouche streame begin/update/end sans aperçu local',
    (tester) async {
      final session = await _pumpCanvas(tester);
      for (final tool in _retouchTools) {
        session.calls.clear();
        session.commits.clear();
        session.selectTool(tool);
        await tester.pump();

        final gesture = await tester.startGesture(
          _screenOf(tester, const Offset(20, 20)),
        );
        await gesture.moveBy(const Offset(60, 60));
        await tester.pump();

        expect(
          find.byKey(const ValueKey('canvas-stroke-preview')),
          findsNothing,
          reason: '$tool ne doit pas utiliser l\'aperçu local',
        );
        expect(
          session.calls.any((call) => call.startsWith('begin:')),
          isTrue,
          reason: '$tool doit appeler beginStroke',
        );
        expect(
          session.calls.any((call) => call.startsWith('update:')),
          isTrue,
          reason: '$tool doit appeler updateStroke',
        );
        expect(session.calls.contains('end'), isFalse);
        expect(session.calls.contains('cancel'), isFalse);
        expect(
          session.commits,
          isEmpty,
          reason: '$tool ne doit pas commitStroke',
        );

        await gesture.up();
        await tester.pump();

        expect(session.calls.first, startsWith('begin:'));
        expect(session.calls.last, 'end');
        expect(session.calls.contains('cancel'), isFalse);
      }
      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  testWidgets('un second doigt annule le geste de retouche sans le valider', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    session.selectTool('repair');
    await tester.pump();

    final first = await tester.startGesture(
      _screenOf(tester, const Offset(20, 20)),
      pointer: 1,
    );
    await first.moveBy(const Offset(60, 0));
    await tester.pump();
    expect(session.calls.first, startsWith('begin:'));
    expect(session.calls.last, startsWith('update:'));
    expect(find.byKey(const ValueKey('canvas-stroke-preview')), findsNothing);

    final second = await tester.startGesture(
      _screenOf(tester, const Offset(70, 70)),
      pointer: 2,
    );
    await tester.pump();
    expect(session.calls.last, 'cancel');
    expect(session.calls.contains('end'), isFalse);

    final countAfterCancel = session.calls.length;
    await first.up();
    await second.up();
    await tester.pump(const Duration(milliseconds: 400));
    expect(session.calls.length, countAfterCancel);
    expect(session.calls.contains('end'), isFalse);
  });

  testWidgets('un pointer cancel annule le geste de retouche', (tester) async {
    final session = await _pumpCanvas(tester);
    session.selectTool('dodge');
    await tester.pump();

    final gesture = await tester.startGesture(
      _screenOf(tester, const Offset(20, 20)),
    );
    await gesture.moveBy(const Offset(50, 30));
    await tester.pump();
    expect(session.calls.any((call) => call.startsWith('begin:')), isTrue);
    expect(session.calls.any((call) => call.startsWith('update:')), isTrue);

    await gesture.cancel();
    await tester.pump(const Duration(milliseconds: 400));
    expect(session.calls.last, 'cancel');
    expect(session.calls.contains('end'), isFalse);
  });

  testWidgets(
    'changer d\'outil pendant un geste de retouche annule proprement',
    (tester) async {
      final session = await _pumpCanvas(tester);
      session.selectTool('burn');
      await tester.pump();

      final gesture = await tester.startGesture(
        _screenOf(tester, const Offset(20, 20)),
      );
      await gesture.moveBy(const Offset(50, 30));
      await tester.pump();
      expect(session.calls.first, startsWith('begin:'));
      expect(session.calls.last, startsWith('update:'));

      session.selectTool('smudge');
      await tester.pump();
      expect(session.calls.last, 'cancel');
      expect(session.calls.contains('end'), isFalse);

      final countAfterCancel = session.calls.length;
      await gesture.up();
      await tester.pump(const Duration(milliseconds: 400));
      expect(session.calls.length, countAfterCancel);
      expect(session.calls.contains('end'), isFalse);
    },
  );

  testWidgets('le pinceau conserve l\'aperçu local puis commitStroke', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    session.selectTool('brush');
    await tester.pump();
    session.calls.clear();
    session.commits.clear();

    final gesture = await tester.startGesture(
      _screenOf(tester, const Offset(20, 20)),
    );
    await gesture.moveBy(const Offset(60, 60));
    await tester.pump();

    expect(find.byKey(const ValueKey('canvas-stroke-preview')), findsOneWidget);
    expect(session.calls, isEmpty);
    expect(session.commits, isEmpty);

    await gesture.up();
    await tester.pump(const Duration(milliseconds: 500));
    expect(session.commits, hasLength(1));
    expect(session.calls.first, startsWith('begin:'));
    expect(session.calls.any((call) => call.startsWith('update:')), isTrue);
    expect(session.calls.last, 'end');
    expect(find.byKey(const ValueKey('canvas-stroke-preview')), findsNothing);
  });
}
