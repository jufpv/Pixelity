import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/tool_bottom_router.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void _useSurface(WidgetTester tester) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
  addTearDown(tester.view.reset);
}

Future<MockSession> _pumpTool(WidgetTester tester, String toolId) async {
  _useSurface(tester);
  final session = MockSession();
  addTearDown(session.dispose);
  session.selectLayer('l-bg');
  session.selectTool(toolId);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await tester.pumpAndSettle();
  await tester.ensureVisible(find.byKey(ValueKey('rail-tool-$toolId')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(ValueKey('rail-tool-$toolId')));
  await tester.pumpAndSettle();
  return session;
}

Future<void> _selectDrawMode(WidgetTester tester, String mode) async {
  if (const {'Peinture', 'Estompe', 'Remplissage', 'Gomme'}.contains(mode) ==
      false) {
    await tester.tap(find.byKey(const ValueKey('draw-more-button')));
    await tester.pumpAndSettle();
  }
  final option = find.byKey(ValueKey('draw-mode-$mode'));
  expect(option, findsOneWidget, reason: mode);
  await tester.tap(option);
  await tester.pumpAndSettle();
}

void main() {
  test('Remplissage est un mode de Dessin migré vers les pilules du bas', () {
    expect(usesBottomToolPill('draw'), isTrue);
    expect(catalog.hiddenRailToolIds.contains('fill'), isTrue);
  });

  testWidgets(
    'Remplissage est au-dessus de Gomme et réutilise couleur et opacité de Dessin',
    (tester) async {
      final session = await _pumpTool(tester, 'draw');
      await tester.tap(find.byKey(const ValueKey('draw-mode-Remplissage')));
      await tester.pumpAndSettle();

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsNWidgets(2));
      expect(find.byKey(const ValueKey('bottom-pill-fill')), findsNothing);
      expect(
        find.byKey(const ValueKey('bottom-pill-draw-mode')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('bottom-pill-draw')), findsOneWidget);
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Text),
        ),
        findsNothing,
      );

      final draw = catalog.toolById('draw')!;
      final modeSpec = draw.options.firstWhere((o) => o.id == 'mode');
      expect(session.choiceValue('tool:draw', modeSpec), 'Remplissage');
      expect(
        draw.options.any((option) => option.id == 'contiguous'),
        isFalse,
        reason: 'le remplissage est toujours contigu',
      );
      expect(
        draw.options.any((option) => option.id == 'sampleAll'),
        isFalse,
        reason: 'le remplissage cible uniquement le calque actif',
      );
      final fill = catalog.toolById('fill')!;
      expect(fill.options.any((option) => option.id == 'contiguous'), isFalse);
      expect(fill.options.any((option) => option.id == 'sampleAll'), isFalse);

      const keys = [
        'control-color-tool:draw-color',
        'control-slider-tool:draw-opacity',
      ];
      for (final key in keys) {
        final finder = find.byKey(ValueKey(key));
        expect(finder, findsOneWidget, reason: key);
        expect(tester.getSize(finder), const Size(40, 40), reason: key);
      }
      expect(
        tester.getCenter(find.byKey(ValueKey(keys.first))).dy,
        lessThan(tester.getCenter(find.byKey(ValueKey(keys.last))).dy),
      );
      for (final hidden in const [
        'brush-type-selector',
        'control-slider-tool:draw-size',
        'control-slider-tool:draw-hardness',
        'control-slider-tool:draw-tolerance',
        'control-slider-tool:fill-tolerance',
        'control-toggle-tool:fill-contiguous',
        'control-toggle-tool:fill-sampleAll',
      ]) {
        expect(find.byKey(ValueKey(hidden)), findsNothing, reason: hidden);
      }
      expect(find.byType(PillSlider), findsNothing);

      // Opacité : pilule PillSlider à droite du bouton, variable partagée.
      final opacityTrigger = find.byKey(
        const ValueKey('control-slider-tool:draw-opacity'),
      );
      await tester.tap(opacityTrigger);
      await tester.pumpAndSettle();
      final opacityPill = find.byKey(const ValueKey('draw-value-slider-pill'));
      expect(opacityPill, findsOneWidget);
      expect(find.byType(PillSlider), findsOneWidget);
      expect(
        find.byKey(const ValueKey('draw-value-slider-opacity')),
        findsOneWidget,
      );
      final opacity = draw.options.firstWhere(
        (option) => option.id == 'opacity',
      );
      tester
          .widget<Slider>(
            find.descendant(of: opacityPill, matching: find.byType(Slider)),
          )
          .onChanged!(0.5);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', opacity), closeTo(0.5, 1e-9));
      await tester.tap(opacityTrigger);
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);

      // Couleur : sélecteur dédié, même variable que les autres modes.
      await tester.tap(
        find.byKey(const ValueKey('control-color-tool:draw-color')),
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
      await tester.tap(
        find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
      );
      await tester.pumpAndSettle();
      final color = draw.options.firstWhere((option) => option.id == 'color');
      expect(session.numberValue('tool:draw', color).toInt(), 0xFFE4572E);
    },
  );

  testWidgets(
    'Dessin expose le switch séparé, regroupe les réglages et masque les options avancées',
    (tester) async {
      final session = await _pumpTool(tester, 'draw');

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsNWidgets(2));
      for (final key in const ['bottom-pill-draw-mode', 'bottom-pill-draw']) {
        expect(find.byKey(ValueKey(key)), findsOneWidget, reason: key);
      }
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Text),
        ),
        findsNothing,
      );

      final tool = catalog.toolById('draw')!;
      final modeSpec = tool.options.firstWhere((o) => o.id == 'mode');
      expect(session.choiceValue('tool:draw', modeSpec), 'Peinture');

      // Le switch de mode vit dans sa propre pilule.
      final modePill = find.byKey(const ValueKey('bottom-pill-draw-mode'));
      final switchFinder = find.byKey(const ValueKey('draw-mode-switch'));
      expect(
        find.descendant(of: modePill, matching: switchFinder),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-pill-draw')),
          matching: switchFinder,
        ),
        findsNothing,
      );
      const visibleModes = ['Peinture', 'Estompe', 'Remplissage', 'Gomme'];
      const hiddenModes = [
        'Netteté',
        'Adoucir',
        'Exposition',
        'Saturer',
        'Clonage',
        'Réparation',
      ];
      final modeTops = <double>[];
      for (final mode in visibleModes) {
        final option = find.byKey(ValueKey('draw-mode-$mode'));
        expect(option, findsOneWidget, reason: mode);
        expect(tester.getSize(option), const Size(40, 40), reason: mode);
        modeTops.add(tester.getTopLeft(option).dy);
      }
      final moreButton = find.byKey(const ValueKey('draw-more-button'));
      expect(moreButton, findsOneWidget);
      expect(tester.getSize(moreButton), const Size(40, 40));
      modeTops.add(tester.getTopLeft(moreButton).dy);
      for (var i = 1; i < modeTops.length; i++) {
        expect(
          modeTops[i - 1],
          lessThan(modeTops[i]),
          reason: 'ordre des modes du switch puis bouton Plus de modes',
        );
      }
      for (final mode in hiddenModes) {
        expect(
          find.byKey(ValueKey('draw-mode-$mode')),
          findsNothing,
          reason: mode,
        );
      }
      // Chaque mode principal reprend son icône historique.
      for (final (mode, icon) in const [
        ('Peinture', Icons.brush),
        ('Remplissage', Icons.format_color_fill),
      ]) {
        expect(
          find.descendant(
            of: find.byKey(ValueKey('draw-mode-$mode')),
            matching: find.byIcon(icon),
          ),
          findsOneWidget,
          reason: mode,
        );
      }
      // Le bouton « … » ouvre une fenêtre flottante avec les autres modes.
      await tester.tap(moreButton);
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('draw-more-window')), findsOneWidget);
      for (final mode in hiddenModes) {
        final option = find.byKey(ValueKey('draw-mode-$mode'));
        expect(option, findsOneWidget, reason: mode);
      }
      for (final (mode, icon) in const [
        ('Netteté', Icons.details),
        ('Adoucir', Icons.blur_circular),
        ('Exposition', Icons.brightness_high),
        ('Saturer', Icons.palette),
        ('Clonage', Icons.content_copy),
        ('Réparation', Icons.healing),
      ]) {
        expect(
          find.descendant(
            of: find.byKey(ValueKey('draw-mode-$mode')),
            matching: find.byIcon(icon),
          ),
          findsOneWidget,
          reason: mode,
        );
      }
      await tester.tap(find.byKey(const ValueKey('draw-more-window-close')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('draw-more-window')), findsNothing);

      // Réglages regroupés dans l'ordre : type, taille, opacité, dureté, couleur.
      final mainPill = find.byKey(const ValueKey('bottom-pill-draw'));
      final typeSelector = find.byKey(const ValueKey('brush-type-selector'));
      final sizeTrigger = find.byKey(
        const ValueKey('control-slider-tool:draw-size'),
      );
      final opacityTrigger = find.byKey(
        const ValueKey('control-slider-tool:draw-opacity'),
      );
      final hardnessTrigger = find.byKey(
        const ValueKey('control-slider-tool:draw-hardness'),
      );
      final colorTrigger = find.byKey(
        const ValueKey('control-color-tool:draw-color'),
      );
      final ordered = [
        typeSelector,
        sizeTrigger,
        opacityTrigger,
        hardnessTrigger,
        colorTrigger,
      ];
      for (final finder in ordered) {
        expect(
          find.descendant(of: mainPill, matching: finder),
          findsOneWidget,
          reason: '$finder dans la pilule des réglages',
        );
        expect(tester.getSize(finder), const Size(40, 40));
      }
      for (var i = 1; i < ordered.length; i++) {
        expect(
          tester.getCenter(ordered[i - 1]).dy,
          lessThan(tester.getCenter(ordered[i]).dy),
          reason: 'ordre des réglages principaux',
        );
      }

      // Flux, stabilisation et espacement existent dans la session mais sont
      // masqués de l'interface et portés par le type de pinceau.
      const hiddenKeys = [
        'control-slider-tool:draw-flow',
        'control-slider-tool:draw-smoothing',
        'control-slider-tool:draw-spacing',
      ];
      for (final hidden in hiddenKeys) {
        expect(find.byKey(ValueKey(hidden)), findsNothing, reason: hidden);
      }

      // En Peinture : aucune option dédiée (le mode de fusion est toujours
      // Normal et n'est plus géré).
      expect(find.byType(BottomPill), findsNWidgets(2));
      expect(
        find.byKey(const ValueKey('bottom-pill-draw-options')),
        findsNothing,
      );
      for (final absent in const [
        'control-choice-tool:draw-blend',
        'control-slider-tool:draw-pressure',
        'control-slider-tool:draw-strength',
        'control-toggle-tool:draw-restore',
      ]) {
        expect(find.byKey(ValueKey(absent)), findsNothing, reason: absent);
      }
      expect(find.byType(PillSlider), findsNothing);

      // Bascule Gomme : aucune option dédiée (pression et restauration
      // retirées), les réglages principaux restent seuls.
      await tester.tap(find.byKey(const ValueKey('draw-mode-Gomme')));
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:draw', modeSpec), 'Gomme');
      expect(find.byType(BottomPill), findsNWidgets(2));
      expect(
        find.byKey(const ValueKey('bottom-pill-draw-options')),
        findsNothing,
      );
      for (final finder in ordered) {
        expect(find.descendant(of: mainPill, matching: finder), findsOneWidget);
      }
      for (final absent in const [
        'control-choice-tool:draw-blend',
        'control-slider-tool:draw-pressure',
        'control-toggle-tool:draw-restore',
        'control-slider-tool:draw-strength',
      ]) {
        expect(find.byKey(ValueKey(absent)), findsNothing, reason: absent);
      }
      for (final hidden in hiddenKeys) {
        expect(find.byKey(ValueKey(hidden)), findsNothing, reason: hidden);
      }

      // Taille : pilule PillSlider à droite et mise à jour de la session.
      await tester.tap(sizeTrigger);
      await tester.pumpAndSettle();
      final sliderPill = find.byKey(const ValueKey('draw-value-slider-pill'));
      expect(sliderPill, findsOneWidget);
      expect(find.byType(PillSlider), findsOneWidget);
      expect(
        find.byKey(const ValueKey('draw-value-slider-size')),
        findsOneWidget,
      );
      final sliderRect = tester.getRect(sliderPill);
      expect(sliderRect.left, greaterThanOrEqualTo(0));
      expect(sliderRect.right, lessThanOrEqualTo(1200));
      final size = tool.options.firstWhere((option) => option.id == 'size');
      final thicknessTrack = find.descendant(
        of: sliderPill,
        matching: find.byType(CenterReturnSlider),
      );
      final trackWidth = tester.getSize(thicknessTrack).width;
      await tester.drag(thicknessTrack, Offset((trackWidth - 16) * 0.25, 0));
      await tester.pumpAndSettle();
      final newSize = session.numberValue('tool:draw', size);
      expect(newSize, greaterThan(1));
      await tester.tap(sizeTrigger);
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);

      // Bascule Estompe : aucune option propre ni gestion de la force ; les
      // variables communes restent seules dans la pilule des réglages.
      await tester.tap(find.byKey(const ValueKey('draw-mode-Estompe')));
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:draw', modeSpec), 'Estompe');
      expect(find.byType(BottomPill), findsNWidgets(2));
      expect(
        find.byKey(const ValueKey('bottom-pill-draw-options')),
        findsNothing,
      );
      for (final absent in const [
        'control-slider-tool:draw-strength',
        'control-slider-tool:draw-pressure',
        'control-toggle-tool:draw-restore',
        'control-choice-tool:draw-blend',
      ]) {
        expect(find.byKey(ValueKey(absent)), findsNothing, reason: absent);
      }
      for (final hidden in hiddenKeys) {
        expect(find.byKey(ValueKey(hidden)), findsNothing, reason: hidden);
      }
      for (final finder in ordered) {
        expect(find.descendant(of: mainPill, matching: finder), findsOneWidget);
      }
      expect(session.numberValue('tool:draw', size), newSize);
      expect(sizeTrigger, findsOneWidget);
      await tester.tap(sizeTrigger);
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsOneWidget);
      expect(find.byKey(const ValueKey('draw-size-preview')), findsOneWidget);
      expect(
        tester
            .widget<StrokeSizePreview>(
              find.byKey(const ValueKey('draw-size-preview')),
            )
            .value,
        newSize,
      );
    },
  );

  testWidgets(
    'Netteté, Adoucir, Exposition, Saturer, Clonage et Réparation restent sur les variables communes',
    (tester) async {
      final session = await _pumpTool(tester, 'draw');
      final tool = catalog.toolById('draw')!;
      final modeSpec = tool.options.firstWhere((o) => o.id == 'mode');
      final opacitySpec = tool.options.firstWhere((o) => o.id == 'opacity');
      final flowSpec = tool.options.firstWhere((o) => o.id == 'flow');
      session.setNumber('tool:draw', 'opacity', 0.6);
      session.setNumber('tool:draw', 'flow', 0.7);
      await tester.pumpAndSettle();

      final mainPill = find.byKey(const ValueKey('bottom-pill-draw'));
      for (final mode in const [
        'Netteté',
        'Adoucir',
        'Exposition',
        'Saturer',
      ]) {
        await _selectDrawMode(tester, mode);
        expect(session.choiceValue('tool:draw', modeSpec), mode);
        expect(
          tester
              .widget<PillButton>(
                find.byKey(const ValueKey('draw-more-button')),
              )
              .active,
          isTrue,
          reason: mode,
        );
        expect(find.byType(BottomPill), findsNWidgets(2));
        expect(
          find.byKey(const ValueKey('bottom-pill-draw-options')),
          findsNothing,
        );
        for (final key in const [
          'brush-type-selector',
          'control-slider-tool:draw-size',
          'control-slider-tool:draw-opacity',
          'control-slider-tool:draw-hardness',
          'control-color-tool:draw-color',
        ]) {
          expect(
            find.descendant(of: mainPill, matching: find.byKey(ValueKey(key))),
            findsOneWidget,
            reason: '$mode / $key',
          );
        }
        for (final absent in const [
          'control-slider-tool:draw-strength',
          'control-slider-tool:draw-exposure',
          'control-choice-tool:draw-range',
          'control-slider-tool:draw-pressure',
          'control-toggle-tool:draw-restore',
          'control-choice-tool:draw-blend',
        ]) {
          expect(
            find.byKey(ValueKey(absent)),
            findsNothing,
            reason: '$mode / $absent',
          );
        }
        expect(
          session.numberValue('tool:draw', opacitySpec),
          closeTo(0.6, 1e-9),
        );
        expect(session.numberValue('tool:draw', flowSpec), closeTo(0.7, 1e-9));
      }
    },
  );
}
