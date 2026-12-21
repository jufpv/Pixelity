import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/gestures.dart' show kLongPressTimeout;

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/floating_panel_transition.dart';
import 'package:pixelity/core/screen_sampler.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/features/editor/panels/color_picker.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('le sélecteur de couleur est un composant réutilisable', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    int? picked;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Builder(
            builder: (context) => Center(
              child: ElevatedButton(
                key: const ValueKey('open-color'),
                onPressed: () => showColorPicker(
                  context,
                  title: 'Couleur du pinceau',
                  initialColor: 0xFFF2E6D8,
                  onChanged: (color) => picked = color,
                ),
                child: const Text('Choisir'),
              ),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.byKey(const ValueKey('open-color')));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
    expect(find.text('Couleur du pinceau'), findsOneWidget);
    expect(find.byTooltip('Pipette'), findsOneWidget);
    // Par défaut le composant est en couleur fixe sans ligne de modes, mais
    // conserve la barre de prévisualisation.
    expect(
      find.byKey(const ValueKey('color-picker-mode-linear')),
      findsNothing,
    );
    expect(
      find.byKey(const ValueKey('color-picker-gradient-bar')),
      findsOneWidget,
    );

    await tester.tap(
      find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
    );
    await tester.pumpAndSettle();
    expect(picked, 0xFFE4572E);

    await tester.tap(find.byTooltip('Fermer'));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('color-picker-sheet')), findsNothing);
  });

  testWidgets(
    'deux ouvertures successives rafraîchissent une seule fenêtre de couleur',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      int? pickedA;
      int? pickedB;
      var firstDone = 0;
      var secondDone = 0;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Builder(
              builder: (context) => Row(
                children: [
                  ElevatedButton(
                    key: const ValueKey('open-color-a'),
                    onPressed: () => showColorPicker(
                      context,
                      title: 'Couleur A',
                      initialColor: 0xFFF2E6D8,
                      onChanged: (color) => pickedA = color,
                    ).whenComplete(() => firstDone++),
                    child: const Text('A'),
                  ),
                  ElevatedButton(
                    key: const ValueKey('open-color-b'),
                    onPressed: () => showColorPicker(
                      context,
                      title: 'Couleur B',
                      initialColor: 0xFF3366CC,
                      onChanged: (color) => pickedB = color,
                    ).whenComplete(() => secondDone++),
                    child: const Text('B'),
                  ),
                ],
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.byKey(const ValueKey('open-color-a')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
      expect(find.text('Couleur A'), findsOneWidget);

      // Un second appel remplace le contenu de la fenêtre ouverte au lieu
      // d'empiler une deuxième feuille.
      await tester.tap(find.byKey(const ValueKey('open-color-b')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
      expect(find.text('Couleur B'), findsOneWidget);
      expect(find.text('Couleur A'), findsNothing);
      expect(firstDone, 1);
      expect(secondDone, 0);

      // Les callbacks sont ceux de la nouvelle session.
      await tester.tap(
        find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
      );
      await tester.pumpAndSettle();
      expect(pickedB, 0xFFE4572E);
      expect(pickedA, isNull);

      // Un nouvel appel sur la même fenêtre ne crée toujours qu'une feuille.
      await tester.tap(find.byKey(const ValueKey('open-color-b')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
      expect(secondDone, 1);

      await tester.tap(find.byTooltip('Fermer'));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsNothing);
      expect(secondDone, 2);
    },
  );

  testWidgets(
    'fenêtre couleur ouverte : les interactions derrière ne sont pas bloquées',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      var backgroundTaps = 0;
      var backgroundMoves = 0;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Stack(
              children: [
                Positioned.fill(
                  child: Listener(
                    key: const ValueKey('canvas-behind-picker'),
                    behavior: HitTestBehavior.opaque,
                    onPointerDown: (_) => backgroundTaps++,
                    onPointerMove: (_) => backgroundMoves++,
                    child: const ColoredBox(color: Color(0xFF15202B)),
                  ),
                ),
                Align(
                  alignment: Alignment.topLeft,
                  child: Padding(
                    padding: const EdgeInsets.all(8),
                    child: ElevatedButton(
                      key: const ValueKey('open-color'),
                      onPressed: () => showColorPicker(
                        tester.element(
                          find.byKey(const ValueKey('open-color')),
                        ),
                        title: 'Couleurs',
                        initialColor: 0xFFF2E6D8,
                        onChanged: (_) {},
                      ),
                      child: const Text('Choisir'),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      );
      await tester.tap(find.byKey(const ValueKey('open-color')));
      await tester.pumpAndSettle();

      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
      final sheet = tester.getRect(
        find.byKey(const ValueKey('color-picker-sheet')),
      );

      // Un toucher hors de la carte atteint bien l'élément situé derrière.
      final outside = const Offset(20, 860);
      expect(sheet.contains(outside), isFalse);
      await tester.tapAt(outside);
      await tester.pump();
      expect(backgroundTaps, 1);
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);

      // Un glissement hors de la carte atteint aussi l'arrière-plan.
      final gesture = await tester.startGesture(const Offset(20, 840));
      await gesture.moveBy(const Offset(0, -30));
      await gesture.up();
      await tester.pump();
      expect(backgroundMoves, greaterThan(0));

      await tester.tap(find.byTooltip('Fermer'));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsNothing);
    },
  );

  testWidgets(
    'ColorField ouvre le sélecteur et conserve les pastilles rapides',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      int? picked;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: ColorField(
              label: 'Couleur',
              prefix: 'champ-couleur',
              colorArgb: 0xFFF2E6D8,
              onChanged: (color) => picked = color,
            ),
          ),
        ),
      );

      await tester.tap(
        find.byKey(const ValueKey('champ-couleur-${0xFFE4572E}')),
      );
      await tester.pump();
      expect(picked, 0xFFE4572E);

      await tester.tap(find.byKey(const ValueKey('champ-couleur-open')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
    },
  );

  testWidgets('le sélecteur s\'ouvre en petit panneau flottant compact', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Builder(
            builder: (context) => Center(
              child: ElevatedButton(
                key: const ValueKey('open-color'),
                onPressed: () => showColorPicker(
                  context,
                  title: 'Couleurs',
                  initialColor: 0xFFF2E6D8,
                  onChanged: (_) {},
                ),
                child: const Text('Choisir'),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.byKey(const ValueKey('open-color')));
    await tester.pumpAndSettle();

    final panel = find.byKey(const ValueKey('color-picker-sheet'));
    expect(panel, findsOneWidget);
    final rect = tester.getRect(panel);
    expect(rect.width, lessThanOrEqualTo(360));
    expect(rect.height, lessThan(520));
    expect(rect.top, greaterThan(0));
    expect(rect.bottom, lessThan(900));
    expect((rect.center.dx - 215).abs(), lessThan(2));
    expect((rect.center.dy - 450).abs(), lessThan(2));
    expect(find.byKey(const ValueKey('color-picker-wheel')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('color-picker-rgba-field')),
      findsOneWidget,
    );
    expect(find.byTooltip('Pipette'), findsOneWidget);
    expect(find.byTooltip('Fermer'), findsOneWidget);
    expect(find.byTooltip('Réinitialiser'), findsOneWidget);
  });

  testWidgets('le champ RGBA et le bouton réinitialiser pilotent la couleur', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    int? picked;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: ColorPicker(
            initialColor: 0xFFF2E6D8,
            onChanged: (color) => picked = color,
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final field = find.byKey(const ValueKey('color-picker-rgba-field'));
    expect(
      tester.widget<TextField>(field).controller!.text,
      'rgba(242,230,216,1.00)',
    );
    await tester.enterText(field, 'rgba(0,128,255,0.50)');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();
    expect(picked, 0x800080FF);
    expect(
      tester.widget<TextField>(field).controller!.text,
      'rgba(0,128,255,0.50)',
    );

    await tester.tap(find.byKey(const ValueKey('color-picker-reset')));
    await tester.pumpAndSettle();
    expect(picked, 0xFFF2E6D8);
    expect(
      tester.widget<TextField>(field).controller!.text,
      'rgba(242,230,216,1.00)',
    );
  });

  testWidgets('le panneau a un fond gris opaque sans flou et 12 pastilles', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: ColorPicker(initialColor: 0xFF123456, onChanged: (_) {}),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byType(BackdropFilter), findsNothing);
    final opaqueSurface = find.byWidgetPredicate(
      (w) =>
          w is DecoratedBox &&
          w.decoration is BoxDecoration &&
          (w.decoration as BoxDecoration).color == Pal.surfaceAlt,
    );
    expect(opaqueSurface, findsOneWidget);
    final swatches = find.byWidgetPredicate(
      (w) =>
          w.key is ValueKey<String> &&
          (w.key! as ValueKey<String>).value.startsWith('color-picker-swatch-'),
    );
    expect(swatches, findsNWidgets(Pal.swatches.length));
  });

  testWidgets('la boîte unique bascule entre RGB et HEX', (tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    int? picked;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: ColorPicker(
            initialColor: 0xFFF2E6D8,
            onChanged: (color) => picked = color,
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final box = find.byKey(const ValueKey('color-picker-value-box'));
    final toggle = find.byKey(const ValueKey('color-picker-format-toggle'));
    final field = find.byKey(const ValueKey('color-picker-rgba-field'));
    expect(find.descendant(of: box, matching: toggle), findsOneWidget);
    expect(find.descendant(of: box, matching: field), findsOneWidget);

    await tester.tap(toggle);
    await tester.pumpAndSettle();
    expect(find.text('HEX'), findsOneWidget);
    expect(tester.widget<TextField>(field).controller!.text, '#F2E6D8');

    await tester.enterText(field, '#112233');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();
    expect(picked, 0xFF112233);
    expect(tester.widget<TextField>(field).controller!.text, '#112233');

    await tester.enterText(field, '#11223380');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();
    expect(picked, 0x80112233);

    await tester.tap(toggle);
    await tester.pumpAndSettle();
    expect(find.text('RGB'), findsOneWidget);
    expect(
      tester.widget<TextField>(field).controller!.text,
      'rgba(17,34,51,0.50)',
    );
  });

  testWidgets('glisser hors du cercle continue de piloter la teinte', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    int? picked;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: ColorPicker(
            initialColor: 0xFF808080,
            onChanged: (color) => picked = color,
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final wheel = find.byKey(const ValueKey('color-picker-wheel'));
    final rect = tester.getRect(wheel);
    final center = rect.center;
    final gesture = await tester.startGesture(center);
    await gesture.moveTo(Offset(rect.right + 20, center.dy));
    await tester.pump();
    await gesture.up();
    await tester.pumpAndSettle();

    expect(picked, isNotNull);
    final hsv = HSVColor.fromColor(Color(picked!));
    expect(hsv.hue, closeTo(90, 2));
    expect(hsv.saturation, greaterThan(0.95));
  });

  testWidgets('la fenêtre est compacte, sans voile sombre et déplaçable', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Builder(
            builder: (context) => Center(
              child: ElevatedButton(
                key: const ValueKey('open-color'),
                onPressed: () => showColorPicker(
                  context,
                  title: 'Couleurs',
                  initialColor: 0xFFF2E6D8,
                  onChanged: (_) {},
                ),
                child: const Text('Choisir'),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.byKey(const ValueKey('open-color')));
    await tester.pumpAndSettle();

    final panel = find.byKey(const ValueKey('color-picker-sheet'));
    final initial = tester.getRect(panel);
    expect(initial.width, lessThanOrEqualTo(324));
    expect(initial.height, lessThan(400));

    final barriers = tester.widgetList<ModalBarrier>(find.byType(ModalBarrier));
    expect(
      barriers.every((b) => b.color == null || b.color == Colors.transparent),
      isTrue,
      reason: 'aucun voile sombre ne doit assombrir l\'éditeur',
    );

    // La roue est à gauche, les boutons Réinitialiser/Pipette à sa droite.
    final wheel = tester.getRect(
      find.byKey(const ValueKey('color-picker-wheel')),
    );
    final reset = tester.getRect(
      find.byKey(const ValueKey('color-picker-reset')),
    );
    final eyedropper = tester.getRect(
      find.byKey(const ValueKey('color-picker-eyedropper')),
    );
    expect(wheel.left, closeTo(initial.left + 12, 1));
    expect(reset.left, greaterThan(wheel.right));
    expect(eyedropper.left, greaterThan(wheel.right));
    expect(reset.top, lessThan(eyedropper.top));
    expect(eyedropper.right, closeTo(initial.right - 12, 1));

    // Les 12 pastilles suggérées tiennent à droite de la roue en 3 colonnes
    // sur 4 rangées compactes, sans dépasser la hauteur de la roue.
    final swatches = find.byWidgetPredicate(
      (w) =>
          w.key is ValueKey<String> &&
          (w.key! as ValueKey<String>).value.startsWith('color-picker-swatch-'),
    );
    expect(swatches, findsNWidgets(Pal.swatches.length));
    final first = tester.getRect(swatches.at(0));
    final second = tester.getRect(swatches.at(1));
    final third = tester.getRect(swatches.at(2));
    final fourth = tester.getRect(swatches.at(3));
    expect(first.size, const Size(32, 32));
    expect(first.left, greaterThan(wheel.right));
    expect(first.top, closeTo(second.top, 0.1));
    expect(third.left, greaterThan(second.right - 0.1));
    expect(fourth.left, closeTo(first.left, 0.1));
    expect(fourth.top, greaterThan(first.bottom - 0.1));
    final last = tester.getRect(swatches.at(Pal.swatches.length - 1));
    expect(last.right, lessThanOrEqualTo(reset.left + 0.1));
    expect(last.bottom, lessThanOrEqualTo(wheel.bottom + 0.1));
    expect(initial.height, lessThan(320));

    final handle = find.byKey(const ValueKey('color-picker-drag-handle'));
    expect(handle, findsOneWidget);
    await tester.drag(handle, const Offset(40, -60));
    await tester.pumpAndSettle();
    final moved = tester.getRect(panel);
    expect(moved.left - initial.left, closeTo(40, 1));
    expect(moved.top - initial.top, closeTo(-60, 1));

    await tester.drag(handle, const Offset(2000, 2000));
    await tester.pumpAndSettle();
    final clamped = tester.getRect(panel);
    expect(clamped.right, lessThanOrEqualTo(430 - 8 + 0.1));
    expect(clamped.bottom, lessThanOrEqualTo(900 - 8 + 0.1));

    await tester.drag(handle, const Offset(-2000, -2000));
    await tester.pumpAndSettle();
    final topLeft = tester.getRect(panel);
    expect(topLeft.left, greaterThanOrEqualTo(8 - 0.1));
    expect(topLeft.top, greaterThanOrEqualTo(8 - 0.1));
  });

  testWidgets(
    'la ligne des modes est au-dessus de la frise et propose 4 modes',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      ColorPickerGradient? gradient;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: ColorPicker(
              initialColor: 0xFF4DB8E8,
              onChanged: (_) {},
              allowGradient: true,
              onGradientChanged: (value) => gradient = value,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      for (final mode in ['solid', 'linear', 'radial', 'conic']) {
        expect(find.byKey(ValueKey('color-picker-mode-$mode')), findsOneWidget);
      }
      expect(find.byTooltip('Couleur fixe'), findsOneWidget);
      expect(find.byTooltip('Dégradé linéaire'), findsOneWidget);
      expect(find.byTooltip('Dégradé radial'), findsOneWidget);
      expect(find.byTooltip('Dégradé angulaire'), findsOneWidget);
      // La frise est toujours visible, mais sans puces en couleur fixe.
      expect(
        find.byKey(const ValueKey('color-picker-gradient-bar')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-0')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-1')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('color-picker-gradient-angle-slider')),
        findsNothing,
      );
      final solidBox = tester.widget<Container>(
        find.byKey(const ValueKey('color-picker-gradient-bar')),
      );
      final solidGradient =
          (solidBox.decoration! as BoxDecoration).gradient! as LinearGradient;
      expect(solidGradient.colors, const [
        Color(0xFF4DB8E8),
        Color(0xFF4DB8E8),
      ]);

      await tester.tap(find.byKey(const ValueKey('color-picker-mode-linear')));
      await tester.pumpAndSettle();
      expect(gradient, isNotNull);
      expect(gradient!.mode, ColorPickerMode.linear);
      expect(gradient!.stops, hasLength(2));
      expect(gradient!.stops.first.colorArgb, 0xFF4DB8E8);
      expect(gradient!.stops.last.colorArgb, isNot(0xFF4DB8E8));

      final modeRow = tester.getRect(
        find.byKey(const ValueKey('color-picker-mode-linear')),
      );
      final bar = tester.getRect(
        find.byKey(const ValueKey('color-picker-gradient-bar')),
      );
      final wheel = tester.getRect(
        find.byKey(const ValueKey('color-picker-wheel')),
      );
      expect(modeRow.bottom, lessThan(bar.top));
      expect(bar.bottom, lessThan(wheel.top));

      final barBox = tester.widget<Container>(
        find.byKey(const ValueKey('color-picker-gradient-bar')),
      );
      expect(
        (barBox.decoration! as BoxDecoration).gradient,
        isA<LinearGradient>(),
      );
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-0')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-1')),
        findsOneWidget,
      );
      final angleSlider = find.byKey(
        const ValueKey('color-picker-gradient-angle-slider'),
      );
      expect(angleSlider, findsOneWidget);
      tester.widget<Slider>(angleSlider).onChanged!(135);
      await tester.pumpAndSettle();
      expect(gradient!.angleDegrees, 135);
      expect(find.text('135°'), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('color-picker-mode-radial')));
      await tester.pumpAndSettle();
      expect(gradient!.mode, ColorPickerMode.radial);
      final radialBox = tester.widget<Container>(
        find.byKey(const ValueKey('color-picker-gradient-bar')),
      );
      expect(
        (radialBox.decoration! as BoxDecoration).gradient,
        isA<RadialGradient>(),
      );

      await tester.tap(find.byKey(const ValueKey('color-picker-mode-conic')));
      await tester.pumpAndSettle();
      expect(gradient!.mode, ColorPickerMode.conic);
      final conicBox = tester.widget<Container>(
        find.byKey(const ValueKey('color-picker-gradient-bar')),
      );
      expect(
        (conicBox.decoration! as BoxDecoration).gradient,
        isA<SweepGradient>(),
      );

      await tester.tap(find.byKey(const ValueKey('color-picker-mode-solid')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('color-picker-gradient-bar')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('color-picker-gradient-angle-slider')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-0')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-1')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('color-picker-wheel')), findsOneWidget);
    },
  );

  testWidgets(
    'les arrêts du dégradé se sélectionnent, se déplacent et s\'inversent',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      ColorPickerGradient? gradient;
      int? pickedColor;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: ColorPicker(
              initialColor: 0xFFF2E6D8,
              onChanged: (color) => pickedColor = color,
              allowGradient: true,
              onGradientChanged: (value) => gradient = value,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const ValueKey('color-picker-mode-linear')));
      await tester.pumpAndSettle();
      final initialStops = gradient!.stops;

      // Sélectionner le second arrêt puis changer sa couleur via le nuancier.
      await tester.tap(
        find.byKey(const ValueKey('color-picker-gradient-stop-1')),
      );
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
      );
      await tester.pumpAndSettle();
      expect(gradient!.stops.last.colorArgb, 0xFFE4572E);
      expect(pickedColor, isNull);

      // En mode dégradé, les puces se déplacent le long de la frise.
      final stopFinder = find.byKey(
        const ValueKey('color-picker-gradient-stop-1'),
      );
      final beforeDrag = tester.getRect(stopFinder);
      await tester.drag(stopFinder, const Offset(-60, 0));
      await tester.pumpAndSettle();
      final movedOffset = gradient!.stops.last.offset;
      expect(movedOffset, lessThan(1));
      expect(movedOffset, greaterThan(0.5));
      expect(tester.getRect(stopFinder).left, lessThan(beforeDrag.left));

      // Le bouton inverse échange les couleurs et retourne les positions.
      final beforeReverse = gradient!.stops;
      await tester.tap(
        find.byKey(const ValueKey('color-picker-reverse-gradient')),
      );
      await tester.pumpAndSettle();
      final afterReverse = gradient!.stops;
      expect(afterReverse.first.colorArgb, beforeReverse.last.colorArgb);
      expect(afterReverse.last.colorArgb, beforeReverse.first.colorArgb);
      expect(
        afterReverse.first.offset,
        closeTo(1 - beforeReverse.last.offset, 0.001),
      );
      expect(
        afterReverse.last.offset,
        closeTo(1 - beforeReverse.first.offset, 0.001),
      );
      expect(initialStops.first.colorArgb, 0xFFF2E6D8);
    },
  );

  testWidgets(
    'les boutons ajouter et supprimer encadrent la frise et gèrent les arrêts',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      ColorPickerGradient? gradient;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: ColorPicker(
              initialColor: 0xFF0000FF,
              onChanged: (_) {},
              allowGradient: true,
              onGradientChanged: (value) => gradient = value,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final remove = find.byKey(
        const ValueKey('color-picker-gradient-remove-stop'),
      );
      final add = find.byKey(const ValueKey('color-picker-gradient-add-stop'));
      expect(remove, findsNothing);
      expect(add, findsNothing);

      await tester.tap(find.byKey(const ValueKey('color-picker-mode-linear')));
      await tester.pumpAndSettle();
      expect(remove, findsOneWidget);
      expect(add, findsOneWidget);

      final bar = tester.getRect(
        find.byKey(const ValueKey('color-picker-gradient-bar')),
      );
      expect(tester.getRect(remove).right, lessThan(bar.left));
      expect(tester.getRect(add).left, greaterThan(bar.right));
      expect(gradient!.stops, hasLength(2));

      // À deux arrêts, la suppression est désactivée.
      expect(
        tester
            .widget<InkWell>(
              find.descendant(of: remove, matching: find.byType(InkWell)),
            )
            .onTap,
        isNull,
      );

      // Ajouter insère un arrêt entre les deux couleurs existantes.
      await tester.tap(add);
      await tester.pumpAndSettle();
      expect(gradient!.stops, hasLength(3));
      final inserted = gradient!.stops[1];
      expect(inserted.offset, closeTo(0.5, 0.001));
      expect(inserted.colorArgb, isNot(0xFF0000FF));
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-2')),
        findsOneWidget,
      );
      expect(
        tester
            .widget<InkWell>(
              find.descendant(of: remove, matching: find.byType(InkWell)),
            )
            .onTap,
        isNotNull,
      );

      // La suppression retire l'arrêt sélectionné (le nouveau).
      await tester.tap(remove);
      await tester.pumpAndSettle();
      expect(gradient!.stops, hasLength(2));
      expect(gradient!.stops.first.colorArgb, 0xFF0000FF);
      expect(gradient!.stops.last.colorArgb, isNot(0xFF0000FF));
    },
  );

  testWidgets('la roue de teinte est alignée sur les couleurs HSV', (
    tester,
  ) async {
    final gradient = colorWheelHueGradient();
    expect(gradient.startAngle, closeTo(-math.pi / 2, 1e-9));
    expect(gradient.endAngle, closeTo(3 * math.pi / 2, 1e-9));
    const steps = 12;
    final colors = gradient.colors;
    expect(colors, hasLength(steps + 1));

    // À gauche (angle pi, fraction 0.75) la teinte doit être 270° (violet),
    // en haut (fraction 0) le rouge (0°), à droite (fraction 0.25) le
    // jaune-vert (90°) et en bas (fraction 0.5) le cyan (180°).
    Color colorAtFraction(double fraction) {
      final index = (fraction * steps).round() % steps;
      return colors[index];
    }

    expect(colorAtFraction(0.0), HSVColor.fromAHSV(1, 0, 1, 1).toColor());
    expect(colorAtFraction(0.25), HSVColor.fromAHSV(1, 90, 1, 1).toColor());
    expect(colorAtFraction(0.5), HSVColor.fromAHSV(1, 180, 1, 1).toColor());
    expect(colorAtFraction(0.75), HSVColor.fromAHSV(1, 270, 1, 1).toColor());
  });

  testWidgets(
    'sans compatibilité dégradé, la ligne de modes disparaît mais la barre reste',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: ColorPicker(initialColor: 0xFF112233, onChanged: (_) {}),
          ),
        ),
      );
      await tester.pumpAndSettle();

      for (final mode in ['solid', 'linear', 'radial', 'conic']) {
        expect(find.byKey(ValueKey('color-picker-mode-$mode')), findsNothing);
      }
      expect(
        find.byKey(const ValueKey('color-picker-reverse-gradient')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('color-picker-gradient-stop-0')),
        findsNothing,
      );
      final bar = find.byKey(const ValueKey('color-picker-gradient-bar'));
      expect(bar, findsOneWidget);
      final box = tester.widget<Container>(bar);
      final gradient =
          (box.decoration! as BoxDecoration).gradient! as LinearGradient;
      expect(gradient.colors, const [Color(0xFF112233), Color(0xFF112233)]);
    },
  );

  ColorPickerScreenSnapshot fakeScreen(int width, int height) {
    final pixels = Uint8List(width * height * 4);
    for (var y = 0; y < height; y++) {
      for (var x = 0; x < width; x++) {
        final i = (y * width + x) * 4;
        final left = x < width ~/ 2;
        pixels[i] = left ? 255 : 0;
        pixels[i + 1] = 0;
        pixels[i + 2] = left ? 0 : 255;
        pixels[i + 3] = 255;
      }
    }
    return ColorPickerScreenSnapshot(
      image: null,
      width: width,
      height: height,
      pixels: pixels,
      pixelRatio: 1,
    );
  }

  testWidgets(
    'la pipette masque le popup, montre une loupe et réapplique la couleur prélevée',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      int? pickedColor;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Builder(
              builder: (context) => Center(
                child: ElevatedButton(
                  key: const ValueKey('open-color'),
                  onPressed: () => showColorPicker(
                    context,
                    title: 'Couleurs',
                    initialColor: 0xFF00FF00,
                    onChanged: (color) => pickedColor = color,
                    screenCapture: () async => fakeScreen(430, 900),
                  ),
                  child: const Text('Choisir'),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.tap(find.byKey(const ValueKey('open-color')));
      await tester.pumpAndSettle();

      final eyedropper = find.byKey(
        const ValueKey('color-picker-eyedropper-button'),
      );
      final start = tester.getCenter(eyedropper);
      final gesture = await tester.startGesture(start);
      await tester.pump(kLongPressTimeout + const Duration(milliseconds: 100));
      await tester.pump();
      await tester.pump();
      await tester.pump();

      // Le popup disparaît et la loupe apparaît au-dessus du doigt.
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsNothing);
      final loupe = find.byKey(const ValueKey('color-picker-eyedropper-loupe'));
      expect(loupe, findsOneWidget);
      final loupeRect = tester.getRect(loupe);
      expect(loupeRect.bottom, lessThan(start.dy));

      // On glisse vers la moitié gauche de l'écran (rouge).
      await gesture.moveTo(const Offset(100, 450));
      await tester.pump();
      expect(loupe, findsOneWidget);
      final movedLoupe = tester.getRect(loupe);
      expect(movedLoupe.center.dx, closeTo(100, 2));
      expect(movedLoupe.bottom, lessThan(450));

      // Relâcher sélectionne la couleur et fait réapparaître le popup.
      await gesture.up();
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
      expect(loupe, findsNothing);
      expect(pickedColor, 0xFFFF0000);
      final field = find.byKey(const ValueKey('color-picker-rgba-field'));
      expect(
        tester.widget<TextField>(field).controller!.text,
        'rgba(255,0,0,1.00)',
      );
    },
  );

  testWidgets('la pipette met à jour l\'arrêt sélectionné en mode dégradé', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    ColorPickerGradient? gradient;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Builder(
            builder: (context) => Center(
              child: ElevatedButton(
                key: const ValueKey('open-color'),
                onPressed: () => showColorPicker(
                  context,
                  title: 'Couleurs',
                  initialColor: 0xFF00FF00,
                  onChanged: (_) {},
                  allowGradient: true,
                  onGradientChanged: (value) => gradient = value,
                  screenCapture: () async => fakeScreen(430, 900),
                ),
                child: const Text('Choisir'),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.byKey(const ValueKey('open-color')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('color-picker-mode-linear')));
    await tester.pumpAndSettle();
    await tester.tap(
      find.byKey(const ValueKey('color-picker-gradient-stop-1')),
    );
    await tester.pumpAndSettle();

    final gesture = await tester.startGesture(
      tester.getCenter(
        find.byKey(const ValueKey('color-picker-eyedropper-button')),
      ),
    );
    await tester.pump(kLongPressTimeout + const Duration(milliseconds: 100));
    await tester.pump();
    await tester.pump();
    await tester.pump();
    expect(
      find.byKey(const ValueKey('color-picker-eyedropper-loupe')),
      findsOneWidget,
    );
    await gesture.moveTo(const Offset(100, 450));
    await tester.pump();
    await gesture.up();
    await tester.pumpAndSettle();

    expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
    expect(gradient, isNotNull);
    expect(gradient!.mode, ColorPickerMode.linear);
    expect(gradient!.stops.last.colorArgb, 0xFFFF0000);
    final field = find.byKey(const ValueKey('color-picker-rgba-field'));
    expect(
      tester.widget<TextField>(field).controller!.text,
      'rgba(255,0,0,1.00)',
    );
  });

  testWidgets(
    'le sélecteur de couleur ouvre et ferme avec la transition flottante commune',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Builder(
              builder: (context) => Center(
                child: ElevatedButton(
                  key: const ValueKey('open-color'),
                  onPressed: () => showColorPicker(
                    context,
                    title: 'Couleurs',
                    initialColor: 0xFFF2E6D8,
                    onChanged: (_) {},
                  ),
                  child: const Text('Choisir'),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.tap(find.byKey(const ValueKey('open-color')));
      await tester.pump();

      final fade = find.byKey(const ValueKey('floating-panel-fade'));
      expect(find.byType(FloatingPanelTransition), findsOneWidget);
      expect(tester.widget<FadeTransition>(fade).opacity.value, 0);

      await tester.pump(const Duration(milliseconds: 80));
      final mid = tester.widget<FadeTransition>(fade).opacity.value;
      expect(mid, greaterThan(0));
      expect(mid, lessThan(1));

      await tester.pumpAndSettle();
      expect(tester.widget<FadeTransition>(fade).opacity.value, 1);

      await tester.tap(find.byTooltip('Fermer'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 80));
      final closing = tester.widget<FadeTransition>(fade).opacity.value;
      expect(closing, greaterThan(0));
      expect(closing, lessThan(1));

      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsNothing);
      expect(find.byType(FloatingPanelTransition), findsNothing);
    },
  );

  test('les couleurs sont définies par outil dans le magasin de contrôles', () {
    final session = MockSession();
    addTearDown(session.dispose);

    expect(catalog.toolById('gradient'), isNull);
    for (final id in ['draw', 'fill', 'pen', 'shape', 'text']) {
      expect(
        catalog.toolById(id)!.options.where((o) => o.kind.name == 'color'),
        isNotEmpty,
        reason: 'l\'outil $id doit exposer au moins une couleur',
      );
    }

    session.setNumber('tool:draw', 'color', 0xFFFF0000);
    session.setNumber('tool:text', 'color', 0xFF00FF00);
    session.setNumber('tool:shape', 'fill', 0xFF0000FF);
    session.setNumber('tool:shape', 'stroke', 0xFFFFFFFF);

    final brushColor = catalog
        .toolById('draw')!
        .options
        .firstWhere((o) => o.id == 'color');
    final textColor = catalog
        .toolById('text')!
        .options
        .firstWhere((o) => o.id == 'color');
    final shapeFill = catalog
        .toolById('shape')!
        .options
        .firstWhere((o) => o.id == 'fill');
    final shapeStroke = catalog
        .toolById('shape')!
        .options
        .firstWhere((o) => o.id == 'stroke');

    expect(session.numberValue('tool:draw', brushColor).toInt(), 0xFFFF0000);
    expect(session.numberValue('tool:text', textColor).toInt(), 0xFF00FF00);
    expect(session.numberValue('tool:shape', shapeFill).toInt(), 0xFF0000FF);
    expect(session.numberValue('tool:shape', shapeStroke).toInt(), 0xFFFFFFFF);
  });
}
