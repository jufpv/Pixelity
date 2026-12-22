import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/features/editor/bottom_option_controls.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

Future<MockSession> _pumpDraw(
  WidgetTester tester, {
  String mode = 'Peinture',
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
  addTearDown(tester.view.reset);
  final session = MockSession();
  addTearDown(session.dispose);
  session.selectLayer('l-bg');
  session.selectTool('draw');
  session.setChoice('tool:draw', 'mode', mode);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await tester.pumpAndSettle();
  await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-draw')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
  await tester.pumpAndSettle();
  return session;
}

StrokeSizePreviewPainter _painterOf(WidgetTester tester, Finder preview) =>
    tester
            .widget<CustomPaint>(
              find.descendant(
                of: preview,
                matching: find.byKey(
                  const ValueKey('stroke-size-preview-circle'),
                ),
              ),
            )
            .painter!
        as StrokeSizePreviewPainter;

CenterReturnSliderPainter _sliderPainterOf(
  WidgetTester tester,
  Finder slider,
) =>
    tester
            .widget<CustomPaint>(
              find.descendant(of: slider, matching: find.byType(CustomPaint)),
            )
            .painter!
        as CenterReturnSliderPainter;

Future<void> _dragSlider(WidgetTester tester, Finder slider, double dx) async {
  final center = tester.getCenter(slider);
  final gesture = await tester.startGesture(center);
  await gesture.moveBy(Offset(dx, 0));
  await tester.pump();
  await gesture.up();
  await tester.pumpAndSettle();
}

void main() {
  testWidgets(
    'le mode Peinture affiche un aperçu rond centré au-dessus du curseur de taille',
    (tester) async {
      final session = await _pumpDraw(tester);
      final sizeSpec = catalog
          .toolById('draw')!
          .options
          .firstWhere((option) => option.id == 'size');
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-size')),
      );
      await tester.pumpAndSettle();

      final pill = find.byKey(const ValueKey('draw-value-slider-pill'));
      final preview = find.byKey(const ValueKey('draw-size-preview'));
      expect(pill, findsOneWidget);
      expect(preview, findsOneWidget);
      expect(find.descendant(of: pill, matching: preview), findsNothing);
      expect(
        tester.getRect(preview).bottom,
        lessThanOrEqualTo(tester.getRect(pill).top),
      );
      expect(tester.widget<StrokeSizePreview>(preview).value, 40);

      // Le cercle est centré au-dessus de la pilule et la valeur est
      // superposée en son centre.
      final previewCenter = tester.getCenter(preview);
      final valueText = find.byKey(const ValueKey('stroke-size-preview-value'));
      expect(find.text('40 px'), findsOneWidget);
      expect(tester.getCenter(valueText).dx, closeTo(previewCenter.dx, 0.5));
      expect(tester.getCenter(valueText).dy, closeTo(previewCenter.dy, 0.5));

      final before = _painterOf(tester, preview);
      final diameterBefore = before.diameter;
      final centerBefore = before.centerFor(const Size(198, 72));
      expect(centerBefore, const Offset(99, 36));
      expect(before.displayScale, greaterThan(0));
      expect(
        before.diameter,
        closeTo((40 * before.displayScale).clamp(4.0, 64.0), 0.01),
      );

      final slider = find.byType(CenterReturnSlider);
      final width = tester.getSize(slider).width;
      final travel = width - 16;
      final dx = travel * 0.25;
      await _dragSlider(tester, slider, dx);
      final expected = (40 + dx / travel * 499).round().clamp(1, 500);
      expect(session.numberValue('tool:draw', sizeSpec), expected);
      expect(tester.widget<StrokeSizePreview>(preview).value, expected);
      expect(find.text('$expected px'), findsOneWidget);
      final after = _painterOf(tester, preview);
      expect(after.diameter, greaterThanOrEqualTo(diameterBefore));
      expect(after.centerFor(const Size(198, 72)), centerBefore);
    },
  );

  testWidgets(
    'le mode Gomme partage le même curseur de taille et son aperçu rond',
    (tester) async {
      final session = await _pumpDraw(tester, mode: 'Gomme');
      final sizeSpec = catalog
          .toolById('draw')!
          .options
          .firstWhere((option) => option.id == 'size');
      await tester.tap(
        find.byKey(const ValueKey('control-slider-tool:draw-size')),
      );
      await tester.pumpAndSettle();

      final pill = find.byKey(const ValueKey('draw-value-slider-pill'));
      final preview = find.byKey(const ValueKey('draw-size-preview'));
      expect(pill, findsOneWidget);
      expect(preview, findsOneWidget);
      expect(find.descendant(of: pill, matching: preview), findsNothing);
      expect(
        tester.getRect(preview).bottom,
        lessThanOrEqualTo(tester.getRect(pill).top),
      );
      expect(tester.widget<StrokeSizePreview>(preview).value, 40);
      final before = _painterOf(tester, preview);
      final diameterBefore = before.diameter;

      final slider = find.byType(CenterReturnSlider);
      await _dragSlider(tester, slider, 30);
      final afterRight = session.numberValue('tool:draw', sizeSpec);
      expect(afterRight, greaterThan(40));
      expect(_painterOf(tester, preview).diameter, greaterThan(diameterBefore));
      expect(
        _painterOf(tester, preview).centerFor(const Size(198, 72)),
        const Offset(99, 36),
      );

      // La bille revient au centre après chaque geste : un second geste vers
      // la droite cumule à nouveau, un geste vers la gauche réduit.
      await _dragSlider(tester, slider, 30);
      final afterSecondRight = session.numberValue('tool:draw', sizeSpec);
      expect(afterSecondRight, greaterThan(afterRight));
      await _dragSlider(tester, slider, -30);
      final afterLeft = session.numberValue('tool:draw', sizeSpec);
      expect(afterLeft, lessThan(afterSecondRight));
      expect(
        _sliderPainterOf(tester, slider).offset,
        0,
        reason: 'la bille doit être revenue au centre',
      );
    },
  );

  testWidgets('le curseur d’épaisseur recentre la bille après chaque geste', (
    tester,
  ) async {
    await _pumpDraw(tester);
    await tester.tap(
      find.byKey(const ValueKey('control-slider-tool:draw-size')),
    );
    await tester.pumpAndSettle();
    final slider = find.byType(CenterReturnSlider);
    final center = tester.getCenter(slider);
    final gesture = await tester.startGesture(center);
    await gesture.moveBy(const Offset(40, 0));
    await tester.pump();
    expect(_sliderPainterOf(tester, slider).offset, greaterThan(0));
    await gesture.up();
    await tester.pumpAndSettle();
    expect(_sliderPainterOf(tester, slider).offset, 0);
  });

  testWidgets('l’aperçu rond utilise la taille réelle selon le zoom d’écran', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(800, 600);
    addTearDown(tester.view.reset);
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectTool('draw');
    final zoom = CanvasZoom()..setFit(0.5);
    addTearDown(zoom.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Center(
            child: BottomStrokeWidthControl(
              session: session,
              ownerId: 'tool:draw',
              controlId: 'size',
              keyPrefix: 'draw',
              previewKey: 'zoom-size-preview',
              zoom: zoom,
            ),
          ),
        ),
      ),
    );
    await tester.tap(
      find.byKey(const ValueKey('control-slider-tool:draw-size')),
    );
    await tester.pumpAndSettle();
    final preview = find.byKey(const ValueKey('zoom-size-preview'));
    expect(_painterOf(tester, preview).displayScale, 0.5);
    expect(_painterOf(tester, preview).diameter, closeTo(20, 0.01));

    zoom.setFactor(2);
    await tester.pumpAndSettle();
    expect(_painterOf(tester, preview).displayScale, 1);
    expect(_painterOf(tester, preview).diameter, closeTo(40, 0.01));

    zoom.setFactor(8);
    await tester.pumpAndSettle();
    expect(
      _painterOf(tester, preview).diameter,
      closeTo(64, 0.01),
      reason: 'le diamètre est borné à la zone d’aperçu',
    );
  });
}
