import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

/// Session de test adossée au « cœur » : active les gestes M4 et enregistre
/// les commandes envoyées par le canevas.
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

  @override
  void selectRectangle({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) => calls.add(
    'rect:${x.round()},${y.round()},${width.round()},${height.round()}',
  );

  @override
  void selectEllipse({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) => calls.add(
    'ellipse:${x.round()},${y.round()},${width.round()},${height.round()}',
  );

  @override
  void magicWand({
    required double x,
    required double y,
    double tolerance = 15,
    bool contiguous = true,
    bool sampleAll = false,
    double feather = 0,
    String mode = 'Nouveau',
  }) => calls.add('wand:${x.round()},${y.round()}');

  @override
  void applyCrop({
    required double x,
    required double y,
    required double width,
    required double height,
    double angleDegrees = 0,
  }) => calls.add(
    'crop:${x.round()},${y.round()},${width.round()},${height.round()}',
  );
}

void main() {
  const size = Size(400, 400);

  Future<_RecordingSession> pump(WidgetTester tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = size;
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
  Offset screenOf(WidgetTester tester, Offset doc) {
    final origin = tester.getTopLeft(find.byType(CanvasPane));
    return origin + Offset(28 + doc.dx * 3.44, 28 + doc.dy * 3.44);
  }

  testWidgets('le pinceau envoie begin/update/end au cœur', (tester) async {
    final session = await pump(tester);
    session.selectTool('draw');
    await tester.pump();
    await tester.dragFrom(
      screenOf(tester, const Offset(20, 20)),
      const Offset(80, 80),
    );
    await tester.pump(const Duration(milliseconds: 500));
    expect(session.calls.first, startsWith('begin:'));
    expect(session.calls.last, 'end');
    expect(session.calls.any((call) => call.startsWith('update:')), isTrue);
  });

  testWidgets(
    'la sélection rectangle convertit le glissement en coordonnées document',
    (tester) async {
      final session = await pump(tester);
      session.selectTool('select');
      await tester.pump();
      await tester.dragFrom(
        screenOf(tester, const Offset(10, 20)),
        const Offset(100, 50),
      );
      await tester.pump(const Duration(milliseconds: 500));
      expect(session.calls, isNotEmpty);
      final rect = session.calls.last;
      expect(rect, startsWith('rect:'));
      // 100 px écran ≈ 29 px document : largeur/hauteur positives et cohérentes.
      final parts = rect.substring(5).split(',').map(int.parse).toList();
      expect(parts[0], closeTo(10, 2));
      expect(parts[1], closeTo(20, 2));
      expect(parts[2], greaterThan(20));
      expect(parts[3], greaterThan(10));
    },
  );

  testWidgets(
    'la sélection reste un rectangle quelle que soit la configuration',
    (tester) async {
      final session = await pump(tester);
      session.selectTool('select');
      session.setChoice('tool:select', 'mode', 'Ajouter');
      await tester.pump();
      await tester.dragFrom(
        screenOf(tester, const Offset(10, 20)),
        const Offset(100, 50),
      );
      await tester.pump(const Duration(milliseconds: 500));
      expect(session.calls, isNotEmpty);
      expect(session.calls.last, startsWith('rect:'));
    },
  );

  testWidgets('le recadrage n\'applique plus un rectangle tracé en un geste', (
    tester,
  ) async {
    final session = await pump(tester);
    session.selectTool('crop');
    await tester.pump();
    // Le cadre par défaut couvre tout le contenu : glisser dedans ne crée
    // plus une nouvelle zone de recadrage en un seul geste.
    await tester.dragFrom(
      screenOf(tester, const Offset(10, 10)),
      const Offset(120, 80),
    );
    await tester.pump(const Duration(milliseconds: 500));
    expect(session.calls, isEmpty);
  });

  testWidgets('la baguette magique réagit à un toucher', (tester) async {
    final session = await pump(tester);
    session.selectTool('wand');
    await tester.pump();
    await tester.tapAt(screenOf(tester, const Offset(30, 40)));
    await tester.pump(const Duration(milliseconds: 500));
    expect(session.calls, isNotEmpty);
    expect(session.calls.last, startsWith('wand:'));
  });

  testWidgets('un second doigt annule le trait en cours sans le valider', (
    tester,
  ) async {
    final session = await pump(tester);
    session.selectTool('draw');
    await tester.pump();
    final first = await tester.startGesture(
      screenOf(tester, const Offset(20, 20)),
      pointer: 1,
    );
    await first.moveBy(const Offset(60, 0));
    await tester.pump();
    // Le trait streame directement au cœur (pas de tampon local dans la vue).
    expect(session.calls.first, startsWith('begin:'));
    expect(session.calls.any((call) => call.startsWith('update:')), isTrue);
    expect(session.calls.contains('end'), isFalse);

    final second = await tester.startGesture(
      screenOf(tester, const Offset(70, 70)),
      pointer: 2,
    );
    await tester.pump();
    expect(session.calls.last, 'cancel');
    expect(session.calls.contains('end'), isFalse);
    final callsAfterCancel = List<String>.of(session.calls);
    await first.up();
    await second.up();
    await tester.pump(const Duration(milliseconds: 400));
    expect(session.calls, callsAfterCancel);
  });

  testWidgets('la main déplace la vue sans envoyer de commande d\'outil', (
    tester,
  ) async {
    final session = await pump(tester);
    session.selectTool('hand');
    await tester.pump();
    await tester.dragFrom(
      screenOf(tester, const Offset(20, 20)),
      const Offset(60, 30),
    );
    await tester.pump(const Duration(milliseconds: 500));
    expect(session.calls, isEmpty);
  });
}
