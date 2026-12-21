import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill_switch.dart';
import 'package:pixelity/core/theme.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets(
    'PillSwitch sélectionne une option unique et expose sa sémantique',
    (tester) async {
      var value = 'main';
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: StatefulBuilder(
              builder: (context, setState) => Center(
                child: PillSwitch<String>(
                  key: const ValueKey('test-switch'),
                  value: value,
                  options: const [
                    PillSwitchOption(
                      value: 'main',
                      icon: Icons.pan_tool_outlined,
                      tooltip: 'Main',
                      key: ValueKey('switch-main'),
                    ),
                    PillSwitchOption(
                      value: 'selection',
                      icon: Icons.ads_click,
                      tooltip: 'Sélection de calque',
                      key: ValueKey('switch-selection'),
                    ),
                  ],
                  onChanged: (next) => setState(() => value = next),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final switchRect = tester.getSize(
        find.byKey(const ValueKey('test-switch')),
      );
      expect(switchRect, const Size(80, 40));
      for (final key in const ['switch-main', 'switch-selection']) {
        expect(
          tester.getSize(find.byKey(ValueKey(key))),
          const Size(40, 40),
          reason: key,
        );
      }

      Color iconColor(String key) => tester
          .widget<Icon>(
            find.descendant(
              of: find.byKey(ValueKey(key)),
              matching: find.byType(Icon),
            ),
          )
          .color!;
      expect(iconColor('switch-main'), Colors.black);
      expect(iconColor('switch-selection'), Colors.white);

      final semantics = tester.ensureSemantics();
      expect(
        tester.getSemantics(find.byKey(const ValueKey('switch-main'))),
        isSemantics(
          label: 'Main',
          isButton: true,
          isSelected: true,
          isEnabled: true,
        ),
      );
      expect(
        tester.getSemantics(find.byKey(const ValueKey('switch-selection'))),
        isSemantics(
          label: 'Sélection de calque',
          isButton: true,
          isSelected: false,
          isEnabled: true,
        ),
      );
      semantics.dispose();

      await tester.tap(find.byKey(const ValueKey('switch-selection')));
      await tester.pumpAndSettle();
      expect(value, 'selection');
      expect(iconColor('switch-main'), Colors.white);
      expect(iconColor('switch-selection'), Colors.black);
    },
  );

  testWidgets('PillSwitch est réutilisable avec trois options verticales', (
    tester,
  ) async {
    var value = 2;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: StatefulBuilder(
            builder: (context, setState) => Center(
              child: PillSwitch<int>(
                key: const ValueKey('vertical-switch'),
                axis: Axis.vertical,
                value: value,
                options: const [
                  PillSwitchOption(
                    value: 1,
                    icon: Icons.looks_one_outlined,
                    tooltip: 'Un',
                    key: ValueKey('vertical-1'),
                  ),
                  PillSwitchOption(
                    value: 2,
                    icon: Icons.looks_two_outlined,
                    tooltip: 'Deux',
                    key: ValueKey('vertical-2'),
                  ),
                  PillSwitchOption(
                    value: 3,
                    icon: Icons.looks_3_outlined,
                    tooltip: 'Trois',
                    key: ValueKey('vertical-3'),
                  ),
                ],
                onChanged: (next) => setState(() => value = next),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(
      tester.getSize(find.byKey(const ValueKey('vertical-switch'))),
      const Size(40, 120),
    );
    final ys = [
      for (final key in const ['vertical-1', 'vertical-2', 'vertical-3'])
        tester.getCenter(find.byKey(ValueKey(key))).dy,
    ];
    expect(ys[0], lessThan(ys[1]));
    expect(ys[1], lessThan(ys[2]));

    await tester.tap(find.byKey(const ValueKey('vertical-3')));
    await tester.pumpAndSettle();
    expect(value, 3);
  });
}
