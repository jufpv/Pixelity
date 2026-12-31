import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill.dart';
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
  session.selectTool('hand');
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
  await tester.tap(find.byKey(const ValueKey('layers-bottom-header')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-properties')));
  await tester.pumpAndSettle();
  return session;
}

Future<void> _selectDrawMode(WidgetTester tester, String mode) async {
  final option = find.byKey(ValueKey('draw-mode-$mode'));
  expect(option, findsOneWidget, reason: mode);
  await tester.ensureVisible(option);
  await tester.pumpAndSettle();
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
      final remplissage = find.byKey(const ValueKey('draw-mode-Remplissage'));
      await tester.ensureVisible(remplissage);
      await tester.pumpAndSettle();
      await tester.tap(remplissage);
      await tester.pumpAndSettle();

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byType(BottomPill), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-fill')), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-draw-mode')), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-draw')), findsNothing);
      expect(
        find.byKey(const ValueKey('draw-properties-panel')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('draw-mode-carousel')), findsOneWidget);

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

      final properties = find.byKey(const ValueKey('draw-properties-panel'));
      expect(properties, findsOneWidget);
      expect(
        find.descendant(of: properties, matching: find.text('Remplissage')),
        findsNothing,
        reason: 'le panneau compact n’affiche pas le mode en texte',
      );
      const keys = [
        'control-color-tool:draw-color',
        'control-slider-tool:draw-opacity',
      ];
      for (final key in keys) {
        final finder = find.byKey(ValueKey(key));
        expect(finder, findsOneWidget, reason: key);
        expect(
          find.descendant(of: properties, matching: finder),
          findsOneWidget,
          reason: '$key dans le panneau Propriétés',
        );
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

      // Opacité : curseur en ligne dans le panneau Propriétés.
      final opacity = draw.options.firstWhere(
        (option) => option.id == 'opacity',
      );
      final opacitySlider = find.descendant(
        of: find.byKey(const ValueKey('control-slider-tool:draw-opacity')),
        matching: find.byType(Slider),
      );
      expect(opacitySlider, findsOneWidget);
      tester.widget<Slider>(opacitySlider).onChanged!(0.5);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', opacity), closeTo(0.5, 1e-9));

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
    'Dessin expose tous les modes dans la pilule et ses réglages dans Propriétés',
    (tester) async {
      final session = await _pumpTool(tester, 'draw');

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byType(BottomPill), findsNothing);
      final properties = find.byKey(const ValueKey('draw-properties-panel'));
      expect(properties, findsOneWidget);
      final carousel = find.byKey(const ValueKey('draw-mode-carousel'));
      expect(carousel, findsOneWidget);
      final carouselScroll = find.descendant(
        of: carousel,
        matching: find.byType(SingleChildScrollView),
      );
      expect(carouselScroll, findsOneWidget);
      expect(
        tester.widget<SingleChildScrollView>(carouselScroll).scrollDirection,
        Axis.horizontal,
      );
      final carouselScrollable = find.descendant(
        of: carousel,
        matching: find.byType(Scrollable),
      );
      expect(
        tester
            .state<ScrollableState>(carouselScrollable)
            .position
            .maxScrollExtent,
        greaterThan(0),
      );
      // Un fondu à droite signale que le carrousel peut défiler.
      final fade = find.byKey(const ValueKey('draw-mode-carousel-fade'));
      expect(fade, findsOneWidget);
      expect(tester.widget<ShaderMask>(fade).blendMode, BlendMode.dstIn);
      await tester.drag(carouselScrollable, const Offset(-600, 0));
      await tester.pumpAndSettle();
      final endPosition = tester
          .state<ScrollableState>(carouselScrollable)
          .position;
      expect(endPosition.pixels, closeTo(endPosition.maxScrollExtent, 1));
      expect(
        find.descendant(
          of: properties,
          matching: find.byKey(const ValueKey('draw-mode-switch')),
        ),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('draw-more-button')), findsNothing);
      expect(find.byKey(const ValueKey('draw-more-window')), findsNothing);

      final tool = catalog.toolById('draw')!;
      final modeSpec = tool.options.firstWhere((o) => o.id == 'mode');
      expect(session.choiceValue('tool:draw', modeSpec), 'Peinture');

      const allModes = [
        'Gomme',
        'Peinture',
        'Remplissage',
        'Réparation',
        'Clonage',
        'Estompe',
        'Netteté',
        'Adoucir',
        'Exposition',
        'Saturer',
      ];
      final modeTops = <double>[];
      final modeLefts = <double>[];
      for (final mode in allModes) {
        final option = find.byKey(ValueKey('draw-mode-$mode'));
        expect(option, findsOneWidget, reason: mode);
        expect(
          find.descendant(of: carousel, matching: option),
          findsOneWidget,
          reason: '$mode dans le carrousel',
        );
        expect(tester.getSize(option), const Size(40, 40), reason: mode);
        modeTops.add(tester.getTopLeft(option).dy);
        modeLefts.add(tester.getTopLeft(option).dx);
      }
      for (var i = 1; i < modeLefts.length; i++) {
        expect(
          modeLefts[i - 1],
          lessThan(modeLefts[i]),
          reason: 'ordre horizontal des modes',
        );
        expect(modeTops[i], closeTo(modeTops.first, 0.5));
      }
      final eraserOption = find.byKey(const ValueKey('draw-mode-Gomme'));
      expect(
        find.descendant(
          of: eraserOption,
          matching: find.byKey(const ValueKey('draw-mode-eraser-icon')),
        ),
        findsOneWidget,
      );
      for (final (mode, icon) in const [
        ('Peinture', Icons.brush),
        ('Netteté', Icons.details),
        ('Adoucir', Icons.blur_circular),
        ('Exposition', Icons.brightness_high),
        ('Saturer', Icons.palette),
        ('Clonage', Icons.content_copy),
        ('Réparation', Icons.healing),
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
      final ordered = [
        find.byKey(const ValueKey('brush-type-selector')),
        find.byKey(const ValueKey('control-color-tool:draw-color')),
        find.byKey(const ValueKey('control-slider-tool:draw-size')),
        find.byKey(const ValueKey('control-slider-tool:draw-opacity')),
        find.byKey(const ValueKey('control-slider-tool:draw-hardness')),
      ];
      for (final finder in ordered) {
        expect(
          find.descendant(of: properties, matching: finder),
          findsOneWidget,
          reason: '$finder dans le panneau Propriétés',
        );
      }
      for (var i = 1; i < ordered.length; i++) {
        expect(
          tester.getCenter(ordered[i - 1]).dy,
          lessThan(tester.getCenter(ordered[i]).dy),
          reason: 'ordre des réglages dans Propriétés',
        );
      }
      // Flux, stabilisation et espacement restent portés par le type de pinceau.
      const hiddenKeys = [
        'control-slider-tool:draw-flow',
        'control-slider-tool:draw-smoothing',
        'control-slider-tool:draw-spacing',
      ];
      for (final hidden in hiddenKeys) {
        expect(find.byKey(ValueKey(hidden)), findsNothing, reason: hidden);
      }
      for (final absent in const [
        'control-choice-tool:draw-blend',
        'control-slider-tool:draw-pressure',
        'control-slider-tool:draw-strength',
        'control-toggle-tool:draw-restore',
      ]) {
        expect(find.byKey(ValueKey(absent)), findsNothing, reason: absent);
      }

      // Taille : curseur en ligne dans Propriétés.
      final size = tool.options.firstWhere((option) => option.id == 'size');
      final sizeSlider = find.descendant(
        of: find.byKey(const ValueKey('control-slider-tool:draw-size')),
        matching: find.byType(Slider),
      );
      expect(sizeSlider, findsOneWidget);
      tester.widget<Slider>(sizeSlider).onChanged!(120);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', size), closeTo(120, 1e-9));

      // Bascule Gomme puis Estompe : mêmes réglages communs.
      await _selectDrawMode(tester, 'Gomme');
      expect(session.choiceValue('tool:draw', modeSpec), 'Gomme');
      expect(find.byType(BottomPill), findsNothing);
      expect(
        tester.widget<PillButton>(eraserOption).active,
        isTrue,
        reason: 'la pilule Gomme est active en mode Gomme',
      );
      expect(
        find.descendant(of: properties, matching: ordered[0]),
        findsOneWidget,
      );
      expect(tester.widget<Slider>(sizeSlider).value, closeTo(120, 1e-9));

      await _selectDrawMode(tester, 'Estompe');
      expect(session.choiceValue('tool:draw', modeSpec), 'Estompe');
      expect(find.byType(BottomPill), findsNothing);
      expect(tester.widget<PillButton>(eraserOption).active, isFalse);
      for (final hidden in hiddenKeys) {
        expect(find.byKey(ValueKey(hidden)), findsNothing, reason: hidden);
      }
      expect(find.byKey(const ValueKey('draw-properties-mode')), findsNothing);
      expect(
        find.descendant(of: properties, matching: find.text('Estompe')),
        findsNothing,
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

      final properties = find.byKey(const ValueKey('draw-properties-panel'));
      for (final mode in const [
        'Netteté',
        'Adoucir',
        'Exposition',
        'Saturer',
      ]) {
        await _selectDrawMode(tester, mode);
        expect(session.choiceValue('tool:draw', modeSpec), mode);
        expect(find.byType(BottomPill), findsNothing);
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
            find.descendant(
              of: properties,
              matching: find.byKey(ValueKey(key)),
            ),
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
