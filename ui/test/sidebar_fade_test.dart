import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/pill.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/core/widgets.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/flexible_pill_column.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets(
    'les pilules du rail gauche s\'estompent aux bords de la zone scrollable',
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

      final cropPill = find.byKey(const ValueKey('rail-pill-crop-tools'));
      expect(tester.widget<Pill>(cropPill).fadeMask, isNull);

      final railScroll = tester.state<ScrollableState>(
        find.descendant(
          of: find.byKey(const ValueKey('editor-rail')),
          matching: find.byType(Scrollable),
        ),
      );
      expect(railScroll.position.maxScrollExtent, greaterThan(150));
      railScroll.position.jumpTo(205);
      await tester.pumpAndSettle();

      final pill = tester.widget<Pill>(cropPill);
      expect(pill.fadeMask, isNotNull);
      expect(pill.blurFactor, greaterThan(0.0));
      expect(pill.blurFactor, lessThan(1.0));
      expect(pill.fadeMask!.stops.first, 0.0);
      expect(pill.fadeMask!.stops.last, 1.0);
      expect(pill.fadeMask!.colors.any((color) => color.a < 1.0), isTrue);
      expect(
        find.descendant(of: cropPill, matching: find.byType(ShaderMask)),
        findsOneWidget,
      );
      expect(
        find.descendant(of: cropPill, matching: find.byType(BackdropFilter)),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'les deux colonnes de gauche partagent le même composant, clipping et fondu',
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

      final rail = find.byKey(const ValueKey('editor-rail'));
      final secondaryScroll = find.byKey(
        const ValueKey('bottom-tool-pill-scroll'),
      );
      expect(
        find.descendant(
          of: rail,
          matching: find.byType(FlexiblePillColumn),
        ),
        findsOneWidget,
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
        find.descendant(of: rail, matching: columnClip),
        findsOneWidget,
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
