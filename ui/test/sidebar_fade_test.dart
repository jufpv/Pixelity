import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/widgets.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/flexible_pill_column.dart';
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
        'rail-pill-crop-tools',
        'rail-pill-drawing-tools',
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
    'la colonne d\'options garde le même composant, clipping et fondu',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 500);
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

      final secondaryScroll = find.byKey(
        const ValueKey('bottom-tool-pill-scroll'),
      );
      expect(
        find.ancestor(
          of: secondaryScroll,
          matching: find.byType(FlexiblePillColumn),
        ),
        findsOneWidget,
      );
      final columnClip = find.byWidgetPredicate(
        (widget) =>
            widget is ClipRect && widget.clipper is PillColumnShadowClipper,
      );
      expect(
        find.ancestor(of: secondaryScroll, matching: columnClip),
        findsOneWidget,
      );

      final scrollable = find.descendant(
        of: secondaryScroll,
        matching: find.byType(Scrollable),
      );
      final position = tester.state<ScrollableState>(scrollable).position;
      expect(position.maxScrollExtent, greaterThan(0));

      GlassPanel brushGlass() => tester.widget<GlassPanel>(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-pill-brush')),
          matching: find.byType(GlassPanel),
        ),
      );
      expect(brushGlass().fadeMask, isNull);
      position.jumpTo(60);
      await tester.pumpAndSettle();
      expect(brushGlass().fadeMask, isNotNull);
      expect(brushGlass().blurFactor, lessThan(1.0));
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-pill-brush')),
          matching: find.byType(ShaderMask),
        ),
        findsOneWidget,
      );
    },
  );
}
