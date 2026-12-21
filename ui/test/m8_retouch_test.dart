import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

/// Session de test adossée au « cœur » : active les gestes M4/M8 et enregistre
/// les commandes de trait envoyées par le canevas.
class _RecordingSession extends MockSession {
  final List<String> calls = [];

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
}

/// Session qui conserve le comportement réel de `MockSession` (historique,
/// validation du calque cible) tout en activant le chemin gestuel du cœur.
class _PlainCoreSession extends MockSession {
  @override
  bool get usesRustCore => true;
}

const Size _canvasSize = Size(400, 400);

const List<({String tool, String? mode, String label})> _retouchCases = [
  (tool: 'patch', mode: 'Clonage', label: 'Clonage'),
  (tool: 'patch', mode: 'Réparation', label: 'Réparation'),
  (tool: 'draw', mode: 'Estompe', label: 'Estompe'),
  (tool: 'draw', mode: 'Netteté', label: 'Netteté'),
  (tool: 'draw', mode: 'Adoucir', label: 'Adoucir'),
  (tool: 'draw', mode: 'Exposition', label: 'Exposition'),
  (tool: 'draw', mode: 'Saturer', label: 'Saturer'),
  (tool: 'draw', mode: 'Clonage', label: 'Clonage'),
  (tool: 'draw', mode: 'Réparation', label: 'Réparation'),
  (tool: 'detailBrush', mode: null, label: 'Saturer'),
];

const List<String> _allRetouchTools = ['patch', 'detailBrush', 'warp'];

void _selectRetouch(
  MockSession session,
  ({String tool, String? mode, String label}) entry,
) {
  session.selectTool(entry.tool);
  if (entry.mode != null) {
    session.setChoice('tool:${entry.tool}', 'mode', entry.mode!);
  }
}

Future<void> _pumpCanvasWith(WidgetTester tester, MockSession session) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = _canvasSize;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: CanvasPane(session: session, zoom: CanvasZoom()),
      ),
    ),
  );
  await tester.pump();
}

Future<_RecordingSession> _pumpCanvas(WidgetTester tester) async {
  final session = _RecordingSession();
  addTearDown(session.dispose);
  session.createDocument(
    const NewDocumentSpec(name: 'Test', width: 100, height: 100),
  );
  await _pumpCanvasWith(tester, session);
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
      for (final entry in _retouchCases) {
        final tool = entry.label;
        session.calls.clear();
        _selectRetouch(session, entry);
        await tester.pump();

        final gesture = await tester.startGesture(
          _screenOf(tester, const Offset(20, 20)),
        );
        await tester.pump();
        expect(session.calls, [
          'begin:20.0,20.0',
        ], reason: '$tool doit démarrer le geste en coordonnées document');

        // 68,8 px écran = 20 px document : on arrive sur (40, 40).
        await gesture.moveBy(const Offset(68.8, 68.8));
        await tester.pump();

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
        expect(
          session.calls,
          contains('update:40.0,40.0'),
          reason: '$tool doit convertir les coordonnées écran en document',
        );
        expect(session.calls.contains('end'), isFalse);
        expect(session.calls.contains('cancel'), isFalse);

        await gesture.up();
        await tester.pump();

        expect(session.calls.first, startsWith('begin:'));
        expect(session.calls.last, 'end');
        expect(session.calls.contains('cancel'), isFalse);
      }
      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  testWidgets(
    'un appui simple avec chaque outil de retouche produit un geste complet',
    (tester) async {
      final session = await _pumpCanvas(tester);
      for (final entry in _retouchCases) {
        final tool = entry.label;
        session.calls.clear();
        _selectRetouch(session, entry);
        await tester.pump();

        final gesture = await tester.startGesture(
          _screenOf(tester, const Offset(30, 30)),
        );
        await tester.pump();
        expect(session.calls, ['begin:30.0,30.0'], reason: tool);

        await gesture.up();
        await tester.pump();
        expect(session.calls.first, 'begin:30.0,30.0', reason: tool);
        expect(session.calls, contains('update:30.0,30.0'), reason: tool);
        expect(session.calls.last, 'end', reason: tool);
        expect(session.calls.contains('cancel'), isFalse, reason: tool);
      }
      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  testWidgets(
    'un second doigt annule le geste de retouche sans le valider',
    (tester) async {
      final session = await _pumpCanvas(tester);
      var pointer = 10;
      for (final entry in _retouchCases) {
        final tool = entry.label;
        session.calls.clear();
        _selectRetouch(session, entry);
        await tester.pump();

        final first = await tester.startGesture(
          _screenOf(tester, const Offset(20, 20)),
          pointer: pointer++,
        );
        await first.moveBy(const Offset(60, 0));
        await tester.pump();
        expect(session.calls.first, startsWith('begin:'), reason: tool);
        expect(session.calls.last, startsWith('update:'), reason: tool);

        final second = await tester.startGesture(
          _screenOf(tester, const Offset(70, 70)),
          pointer: pointer++,
        );
        await tester.pump();
        expect(session.calls.last, 'cancel', reason: tool);
        expect(session.calls.contains('end'), isFalse, reason: tool);

        final countAfterCancel = session.calls.length;
        await first.up();
        await second.up();
        await tester.pump();
        expect(session.calls.length, countAfterCancel, reason: tool);
        expect(session.calls.contains('end'), isFalse, reason: tool);
      }
      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  testWidgets('un pointer cancel annule le geste de retouche', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    var pointer = 30;
    for (final entry in _retouchCases) {
      final tool = entry.label;
      session.calls.clear();
      _selectRetouch(session, entry);
      await tester.pump();

      final gesture = await tester.startGesture(
        _screenOf(tester, const Offset(20, 20)),
        pointer: pointer++,
      );
      await gesture.moveBy(const Offset(50, 30));
      await tester.pump();
      expect(session.calls.any((call) => call.startsWith('begin:')), isTrue);
      expect(session.calls.any((call) => call.startsWith('update:')), isTrue);

      await gesture.cancel();
      await tester.pump();
      expect(session.calls.last, 'cancel', reason: tool);
      expect(session.calls.contains('end'), isFalse, reason: tool);
    }
    await tester.pump(const Duration(milliseconds: 400));
  });

  testWidgets(
    'changer d\'outil pendant un geste de retouche annule proprement',
    (tester) async {
      final session = await _pumpCanvas(tester);
      var pointer = 50;
      for (final entry in _retouchCases) {
        final tool = entry.label;
        session.calls.clear();
        _selectRetouch(session, entry);
        await tester.pump();

        final gesture = await tester.startGesture(
          _screenOf(tester, const Offset(20, 20)),
          pointer: pointer++,
        );
        await gesture.moveBy(const Offset(50, 30));
        await tester.pump();
        expect(session.calls.first, startsWith('begin:'), reason: tool);
        expect(session.calls.last, startsWith('update:'), reason: tool);

        // Bascule vers un autre outil de retouche.
        final target = _retouchCases.firstWhere(
          (other) => other.tool != entry.tool,
        );
        _selectRetouch(session, target);
        await tester.pump();
        expect(session.calls.last, 'cancel', reason: tool);
        expect(session.calls.contains('end'), isFalse, reason: tool);

        final countAfterCancel = session.calls.length;
        await gesture.up();
        await tester.pump();
        expect(session.calls.length, countAfterCancel, reason: tool);
        expect(session.calls.contains('end'), isFalse, reason: tool);
      }
      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  testWidgets('démonter le canevas pendant un geste de retouche annule', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    _selectRetouch(session, _retouchCases.first);
    await tester.pump();

    final gesture = await tester.startGesture(
      _screenOf(tester, const Offset(20, 20)),
    );
    await gesture.moveBy(const Offset(50, 20));
    await tester.pump();
    expect(session.calls.last, startsWith('update:'));

    await tester.pumpWidget(
      const MaterialApp(home: Scaffold(body: SizedBox.shrink())),
    );
    await tester.pump();
    expect(session.calls.last, 'cancel');
    expect(session.calls.contains('end'), isFalse);

    await gesture.up();
    await tester.pump(const Duration(milliseconds: 400));
    expect(session.calls.last, 'cancel');
  });

  testWidgets(
    'MockSession enregistre un geste par retouche sur calque raster et ignore les annulations',
    (tester) async {
      final session = _PlainCoreSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Test', width: 100, height: 100),
      );
      await _pumpCanvasWith(tester, session);

      for (final entry in _retouchCases) {
        final tool = entry.label;
        _selectRetouch(session, entry);
        await tester.pump();
        final before = session.history.length;
        final gesture = await tester.startGesture(
          _screenOf(tester, const Offset(20, 20)),
        );
        await gesture.moveBy(const Offset(50, 20));
        await tester.pump();
        await gesture.up();
        await tester.pump();
        expect(session.history.length, before + 1, reason: tool);
        expect(session.history.last.label, tool, reason: tool);
      }

      final base = session.history.length;
      _selectRetouch(session, _retouchCases.first);
      await tester.pump();

      // Multi-touch : aucun historique, l'annulation n'ajoute pas d'entrée.
      final first = await tester.startGesture(
        _screenOf(tester, const Offset(20, 20)),
        pointer: 70,
      );
      await first.moveBy(const Offset(40, 0));
      await tester.pump();
      final second = await tester.startGesture(
        _screenOf(tester, const Offset(70, 70)),
        pointer: 71,
      );
      await tester.pump();
      await first.up();
      await second.up();
      await tester.pump();
      expect(session.history.length, base);

      // Pointer cancel.
      final cancelled = await tester.startGesture(
        _screenOf(tester, const Offset(20, 20)),
        pointer: 72,
      );
      await cancelled.moveBy(const Offset(40, 0));
      await cancelled.cancel();
      await tester.pump();
      expect(session.history.length, base);

      // Changement d'outil en plein geste.
      final switched = await tester.startGesture(
        _screenOf(tester, const Offset(20, 20)),
        pointer: 73,
      );
      await switched.moveBy(const Offset(40, 0));
      await tester.pump();
      _selectRetouch(
        session,
        _retouchCases.firstWhere((entry) => entry.tool != 'patch'),
      );
      await tester.pump();
      await switched.up();
      await tester.pump();
      expect(session.history.length, base);

      // Calque non raster (texte) : le geste est ignoré silencieusement.
      session.addLayer(kind: LayerKind.text, name: 'Texte');
      await tester.pump();
      final afterAddLayer = session.history.length;
      _selectRetouch(session, _retouchCases[1]);
      await tester.pump();
      var ignored = await tester.startGesture(
        _screenOf(tester, const Offset(20, 20)),
        pointer: 74,
      );
      await ignored.moveBy(const Offset(40, 0));
      await ignored.up();
      await tester.pump();
      expect(session.history.length, afterAddLayer);

      // Calque raster verrouillé : ignoré, puis accepté une fois déverrouillé.
      final raster = session.layers.last;
      session.selectLayer(raster.id);
      session.toggleLayerLock(raster.id);
      await tester.pump();
      ignored = await tester.startGesture(
        _screenOf(tester, const Offset(20, 20)),
        pointer: 75,
      );
      await ignored.moveBy(const Offset(40, 0));
      await ignored.up();
      await tester.pump();
      expect(session.history.length, afterAddLayer);

      session.toggleLayerLock(raster.id);
      await tester.pump();
      final unlocked = await tester.startGesture(
        _screenOf(tester, const Offset(20, 20)),
        pointer: 76,
      );
      await unlocked.moveBy(const Offset(40, 0));
      await unlocked.up();
      await tester.pump();
      expect(session.history.length, afterAddLayer + 1);
      expect(session.history.last.label, 'Réparation');

      await tester.pump(const Duration(milliseconds: 400));
    },
  );

  test('les outils de retouche canoniques du catalogue ont des options valides', () {
    final seen = <String>{};
    for (final id in _allRetouchTools) {
      final tool = catalog.toolById(id);
      expect(tool, isNotNull, reason: '$id absent du catalogue');
      expect(seen.add(tool!.id), isTrue, reason: '$id dupliqué');
      expect(tool.options, isNotEmpty, reason: '$id sans options');
      expect(
        tool.options.any((option) => option.id == 'size'),
        isTrue,
        reason: '$id doit exposer une taille',
      );
      final optionIds = <String>{};
      for (final option in tool.options) {
        expect(optionIds.add(option.id), isTrue, reason: '$id/${option.id}');
        expect(option.label, isNotEmpty);
        switch (option.kind) {
          case ControlKind.slider:
            expect(option.min, lessThan(option.max));
            expect(option.step, greaterThan(0));
            final value = option.defaultValue.toDouble();
            expect(value, inInclusiveRange(option.min, option.max));
          case ControlKind.choice:
            expect(option.options.length, greaterThanOrEqualTo(2));
            expect(option.options.toSet().length, option.options.length);
            if (option.defaultChoice.isNotEmpty) {
              expect(option.options, contains(option.defaultChoice));
            }
          case ControlKind.toggle:
            expect(option.defaultValue, anyOf(0, 1));
          case ControlKind.color:
          case ControlKind.action:
            fail('$id/${option.id} : type inattendu pour la retouche');
        }
      }
    }
  });

  testWidgets('le pinceau streame directement sans mise en tampon locale', (
    tester,
  ) async {
    final session = await _pumpCanvas(tester);
    session.selectTool('draw');
    await tester.pump();
    session.calls.clear();

    final gesture = await tester.startGesture(
      _screenOf(tester, const Offset(20, 20)),
    );
    await gesture.moveBy(const Offset(60, 60));
    await tester.pump();

    expect(session.calls.any((call) => call.startsWith('begin:')), isTrue);
    expect(session.calls.any((call) => call.startsWith('update:')), isTrue);

    await gesture.up();
    await tester.pump(const Duration(milliseconds: 500));
    expect(session.calls.last, 'end');
  });
}
