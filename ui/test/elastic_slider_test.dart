import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/elastic_slider.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/theme.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets(
    'ElasticSlider : la bille suit le geste et revient au centre à chaque fois',
    (tester) async {
      var value = 50.0;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: StatefulBuilder(
            builder: (context, setState) => Scaffold(
              body: Center(
                child: SizedBox(
                  width: 200,
                  child: ElasticSlider(
                    value: value,
                    min: 0,
                    max: 100,
                    step: 1,
                    onChanged: (next) => setState(() => value = next),
                  ),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final slider = find.byType(ElasticSlider);
      expect(tester.widget<ElasticSlider>(slider).value, 50);
      ElasticSliderPainter painter() =>
          tester
                  .widget<CustomPaint>(
                    find.descendant(
                      of: slider,
                      matching: find.byType(CustomPaint),
                    ),
                  )
                  .painter!
              as ElasticSliderPainter;
      expect(painter().offset, 0);
      expect(painter().active, isFalse);

      final center = tester.getCenter(slider);
      final travel = tester.getSize(slider).width - 16;

      // Glissement vers la droite : la valeur augmente et la bille s'écarte.
      final right = await tester.startGesture(center);
      await right.moveBy(Offset(travel * 0.2, 0));
      await tester.pump();
      final afterRight = value;
      expect(afterRight, greaterThan(50));
      expect(painter().offset, greaterThan(0));
      expect(painter().active, isTrue);

      // Relâcher : la bille revient au centre.
      await right.up();
      await tester.pumpAndSettle();
      expect(painter().offset, closeTo(0, 0.01));
      expect(painter().active, isFalse);

      // Un nouveau geste vers la droite repart du centre et cumule.
      final rightAgain = await tester.startGesture(center);
      await rightAgain.moveBy(Offset(travel * 0.1, 0));
      await tester.pump();
      expect(value, greaterThan(afterRight));
      expect(painter().offset, greaterThan(0));
      await rightAgain.up();
      await tester.pumpAndSettle();
      expect(painter().offset, closeTo(0, 0.01));

      // Glissement vers la gauche : la valeur diminue.
      final beforeLeft = value;
      final left = await tester.startGesture(center);
      await left.moveBy(Offset(-travel * 0.2, 0));
      await tester.pump();
      expect(value, lessThan(beforeLeft));
      expect(painter().offset, lessThan(0));
      await left.up();
      await tester.pumpAndSettle();
      expect(painter().offset, closeTo(0, 0.01));
    },
  );

  testWidgets(
    'ElasticSlider : la bille est bornée aux extrémités de la piste',
    (tester) async {
      var value = 50.0;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: StatefulBuilder(
            builder: (context, setState) => Scaffold(
              body: Center(
                child: SizedBox(
                  width: 200,
                  child: ElasticSlider(
                    value: value,
                    min: 0,
                    max: 100,
                    step: 1,
                    onChanged: (next) => setState(() => value = next),
                  ),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final slider = find.byType(ElasticSlider);
      final travel = tester.getSize(slider).width - 16;
      final gesture = await tester.startGesture(tester.getCenter(slider));
      await gesture.moveBy(Offset(travel, 0));
      await tester.pump();
      expect(value, 100);
      final painter =
          tester
                  .widget<CustomPaint>(
                    find.descendant(
                      of: slider,
                      matching: find.byType(CustomPaint),
                    ),
                  )
                  .painter!
              as ElasticSliderPainter;
      expect(painter.offset, closeTo(travel / 2, 0.01));
      await gesture.up();
      await tester.pumpAndSettle();
    },
  );

  testWidgets('PillSlider centerReturn réutilise le composant élastique', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: PillSlider(
            icon: Icons.line_weight,
            label: 'Épaisseur',
            value: 10,
            min: 0,
            max: 100,
            step: 1,
            centerReturn: true,
            onChanged: (_) {},
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byType(ElasticSlider), findsOneWidget);
  });
}
