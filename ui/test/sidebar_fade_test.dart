import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/pill.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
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
}
