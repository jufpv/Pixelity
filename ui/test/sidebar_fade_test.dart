import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/widgets.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets(
    'la barre d\'outils horizontale du bas défile en bloc sans liste interne',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(500, 500);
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

      final rail = find.byKey(const ValueKey('editor-rail'));
      final railRect = tester.getRect(rail);
      expect(railRect.bottom, closeTo(500 - 8, 0.5));
      expect(railRect.height, closeTo(46, 0.5));

      final scrollable = find.descendant(
        of: rail,
        matching: find.byType(Scrollable),
      );
      expect(scrollable, findsOneWidget);
      final scrollableState = tester.state<ScrollableState>(scrollable);
      expect(
        scrollableState.axisDirection == AxisDirection.right ||
            scrollableState.axisDirection == AxisDirection.left,
        isTrue,
      );
      expect(scrollableState.position.maxScrollExtent, greaterThan(50));
      for (final key in const [
        'rail-pill-primary-tools',
        'rail-pill-selection-tools',
        'rail-pill-crop-tools',
        'rail-pill-drawing-tools',
        'rail-pill-warp-tools',
        'rail-pill-photo-tools',
      ]) {
        expect(
          tester.getSize(find.byKey(ValueKey(key))).height,
          closeTo(46, 0.5),
          reason: key,
        );
      }
      expect(
        find.descendant(
          of: rail,
          matching: find.byType(StretchingOverscrollIndicator),
        ),
        findsNothing,
      );
      expect(
        find.descendant(
          of: rail,
          matching: find.byType(GlowingOverscrollIndicator),
        ),
        findsNothing,
      );
    },
  );

  testWidgets(
    'la rangée d\'options est horizontale au-dessus des outils et défile en bloc',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(500, 500);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('shape');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final row = tester.getRect(
        find.byKey(const ValueKey('editor-options-row')),
      );
      final rail = tester.getRect(find.byKey(const ValueKey('editor-rail')));
      expect(row.bottom, closeTo(rail.top - 8, 1));
      expect(row.height, closeTo(46, 0.5));
      expect(row.left, closeTo(8, 0.5));
      expect(row.right, closeTo(500 - 8, 0.5));

      final scroll = find.byKey(const ValueKey('bottom-tool-pill-scroll'));
      final scrollView = tester.widget<SingleChildScrollView>(scroll);
      expect(scrollView.scrollDirection, Axis.horizontal);
      expect(scrollView.physics, isA<ClampingScrollPhysics>());
      final scrollable = find.descendant(
        of: scroll,
        matching: find.byType(Scrollable),
      );
      final position = tester.state<ScrollableState>(scrollable).position;
      expect(position.maxScrollExtent, greaterThan(0));
      for (final key in const [
        'bottom-pill-colors',
        'bottom-pill-values',
        'bottom-pill-shapes',
      ]) {
        final pill = find.byKey(ValueKey(key));
        expect(pill, findsOneWidget, reason: key);
        expect(tester.getSize(pill).height, 46, reason: key);
        expect(
          find.descendant(of: pill, matching: find.byType(Scrollable)),
          findsNothing,
          reason: key,
        );
      }
      final glass = tester.widget<GlassPanel>(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-pill-colors')),
          matching: find.byType(GlassPanel),
        ),
      );
      expect(glass.grouped, isTrue);
      expect(glass.tint, Pal.pillTint);
      expect(glass.blur, Pal.pillBlur);
    },
  );
}
