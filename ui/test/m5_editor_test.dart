import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/adjustments_panel.dart';
import 'package:material_ui/material_ui.dart';

CanvasFrame _solidFrame(int r, int g, int b, {int revision = 1}) {
  final pixels = Uint8List(2 * 2 * 4);
  for (var i = 0; i < 4; i++) {
    pixels[i * 4] = r;
    pixels[i * 4 + 1] = g;
    pixels[i * 4 + 2] = b;
    pixels[i * 4 + 3] = 255;
  }
  return CanvasFrame(width: 2, height: 2, pixels: pixels, revision: revision);
}

class _M5FrameSession extends MockSession {
  _M5FrameSession({this.frame});

  CanvasFrame? frame;
  int revision = 0;
  final List<CanvasViewportRequest> requests = [];

  @override
  bool get usesRustCore => true;

  @override
  int get contentRevision => revision;

  @override
  CanvasFrame? get canvasFrame => frame;

  @override
  Future<void> requestViewport(CanvasViewportRequest request) async {
    requests.add(request);
  }

  @override
  void setNumber(String ownerId, String controlId, num value) {
    revision++;
    super.setNumber(ownerId, controlId, value);
  }

  @override
  void applyAdjustmentWithControls(
    AdjustmentSpec spec, {
    Map<String, num> numbers = const {},
    Map<String, String> choices = const {},
  }) {
    revision++;
    super.applyAdjustmentWithControls(spec, numbers: numbers, choices: choices);
  }
}

class _FrameWithPreviewSession extends _M5FrameSession {
  _FrameWithPreviewSession() : super(frame: _solidFrame(0x33, 0x99, 0xE6));

  @override
  CanvasPreview get preview => const CanvasPreview(exposure: 1, contrast: 0.3);
}

class _FallbackPreviewSession extends MockSession {
  @override
  CanvasPreview get preview => const CanvasPreview(exposure: 1, contrast: 0.3);
}

Future<void> _pumpCanvas(WidgetTester tester, PixelitySession session) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(400, 400);
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: CanvasPane(session: session, zoom: CanvasZoom()),
      ),
    ),
  );
}

void main() {
  testWidgets('une modification de réglage demande une frame en ~16 ms', (
    tester,
  ) async {
    final session = _M5FrameSession();
    addTearDown(session.dispose);

    await _pumpCanvas(tester, session);
    await tester.pump();
    expect(session.requests, hasLength(1));

    session.selectTool('hand');
    await tester.pump();

    final spec = catalog.adjustments.firstWhere((a) => a.id == 'exposure');
    session.applyAdjustmentWithControls(spec, numbers: {'exposure': 0.8});

    await tester.pump(const Duration(milliseconds: 10));
    expect(
      session.requests,
      hasLength(1),
      reason: 'anti-rebond court en cours',
    );
    await tester.pump(const Duration(milliseconds: 10));
    expect(session.requests, hasLength(2));
  });

  testWidgets(
    'une frame du cœur n\'est pas filtrée en Dart et le badge Avant s\'affiche',
    (tester) async {
      final session = _FrameWithPreviewSession();
      addTearDown(session.dispose);

      await _pumpCanvas(tester, session);
      await tester.pump();
      await tester.runAsync(() async {
        await Future<void>.delayed(const Duration(milliseconds: 100));
      });
      await tester.pump();

      expect(find.byKey(const ValueKey('canvas-frame-image')), findsOneWidget);
      expect(find.byType(ColorFiltered), findsNothing);
      expect(find.byKey(const ValueKey('canvas-before-badge')), findsNothing);

      session.setPreviewBypass(true);
      await tester.pump();
      expect(find.byKey(const ValueKey('canvas-before-badge')), findsOneWidget);
      expect(find.text('Avant'), findsOneWidget);

      await tester.pump(const Duration(milliseconds: 30));
      session.setPreviewBypass(false);
      await tester.pump();
      expect(find.byKey(const ValueKey('canvas-before-badge')), findsNothing);
      await tester.pump(const Duration(milliseconds: 30));
    },
  );

  testWidgets('sans frame, aucun filtre Dart ni illustration procédurale', (
    tester,
  ) async {
    final session = _FallbackPreviewSession();
    addTearDown(session.dispose);

    await _pumpCanvas(tester, session);
    await tester.pump();

    expect(find.byKey(const ValueKey('canvas-frame-image')), findsNothing);
    expect(find.byType(ColorFiltered), findsNothing);
    expect(find.byKey(const ValueKey('canvas-checkerboard')), findsOneWidget);
  });

  testWidgets(
    'l\'écran éditeur ouvre le panneau Réglages avec histogramme et presets',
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

      await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
      await tester.pumpAndSettle();

      expect(find.byKey(const ValueKey('histogram-chart')), findsOneWidget);
      await tester.scrollUntilVisible(
        find.byKey(const ValueKey('preset-chaud')),
        160,
        scrollable: find
            .descendant(
              of: find.byType(AdjustmentsPanel),
              matching: find.byType(Scrollable),
            )
            .first,
      );
      expect(find.byKey(const ValueKey('preset-chaud')), findsOneWidget);
      expect(find.textContaining('20 disponibles'), findsOneWidget);
    },
  );
}
