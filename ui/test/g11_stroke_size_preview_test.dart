import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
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

void main() {
  testWidgets(
    'le mode Peinture affiche un aperçu rond au-dessus du curseur de taille',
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
      final before = _painterOf(tester, preview);
      final diameterBefore = before.diameter;
      final centerBefore = before.centerFor(const Size(198, 72));

      final slider = find.descendant(of: pill, matching: find.byType(Slider));
      tester.widget<Slider>(slider).onChanged!(300);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', sizeSpec), 300);
      expect(tester.widget<StrokeSizePreview>(preview).value, 300);
      final after = _painterOf(tester, preview);
      expect(after.diameter, greaterThan(diameterBefore));
      expect(
        after.centerFor(const Size(198, 72)).dx,
        greaterThan(centerBefore.dx),
      );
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
      final centerBefore = before.centerFor(const Size(198, 72));

      final slider = find.descendant(of: pill, matching: find.byType(Slider));
      tester.widget<Slider>(slider).onChanged!(350);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', sizeSpec), 350);
      expect(tester.widget<StrokeSizePreview>(preview).value, 350);
      final after = _painterOf(tester, preview);
      expect(after.diameter, greaterThan(diameterBefore));
      expect(
        after.centerFor(const Size(198, 72)).dx,
        greaterThan(centerBefore.dx),
      );
    },
  );
}
