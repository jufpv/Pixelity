import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('HeaderZone est transparente et laisse passer les interactions', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    var backgroundTaps = 0;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Stack(
          children: [
            Positioned.fill(
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                onTap: () => backgroundTaps++,
                child: const SizedBox.expand(),
              ),
            ),
            const Align(
              alignment: Alignment.topCenter,
              child: HeaderZone(child: SizedBox(width: 430, height: 60)),
            ),
          ],
        ),
      ),
    );

    expect(
      find.descendant(
        of: find.byType(HeaderZone),
        matching: find.byType(BackdropFilter),
      ),
      findsNothing,
    );
    expect(
      find.descendant(
        of: find.byType(HeaderZone),
        matching: find.byType(DecoratedBox),
      ),
      findsNothing,
    );
    expect(
      find.descendant(
        of: find.byType(HeaderZone),
        matching: find.byType(ClipRect),
      ),
      findsNothing,
    );

    await tester.tapAt(const Offset(215, 30));
    await tester.pump();
    expect(backgroundTaps, 1);
  });

  testWidgets('les pastilles placées dans HeaderZone restent cliquables', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    var backgroundTaps = 0;
    var pillTaps = 0;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Stack(
          children: [
            Positioned.fill(
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                onTap: () => backgroundTaps++,
                child: const SizedBox.expand(),
              ),
            ),
            Align(
              alignment: Alignment.topCenter,
              child: HeaderZone(
                child: SizedBox(
                  width: 430,
                  height: 60,
                  child: Stack(
                    children: [
                      Positioned(
                        left: 8,
                        top: 8,
                        width: 46,
                        child: Pill(
                          child: PillButton(
                            key: const ValueKey('header-pill-test'),
                            icon: Icons.layers_outlined,
                            tooltip: 'Calques',
                            active: false,
                            onTap: () => pillTaps++,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );

    await tester.tap(find.byKey(const ValueKey('header-pill-test')));
    await tester.pump();
    expect(pillTaps, 1);
    expect(backgroundTaps, 0);

    await tester.tapAt(const Offset(300, 30));
    await tester.pump();
    expect(backgroundTaps, 1);
  });

  testWidgets('les pilules conservent le flou d\'arrière-plan', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: const Center(child: Pill(child: SizedBox(width: 38, height: 38))),
      ),
    );

    expect(
      find.descendant(
        of: find.byType(Pill),
        matching: find.byType(BackdropFilter),
      ),
      findsOneWidget,
    );
    final glass = tester.widget<GlassPanel>(
      find.descendant(of: find.byType(Pill), matching: find.byType(GlassPanel)),
    );
    expect(glass.tint, Pal.pillTint);
    expect(glass.tint!.withValues(alpha: 1), Pal.surfaceAlt);
    expect(glass.tint!.a, lessThan(1));
    expect(glass.blur, Pal.pillBlur);
  });
}
