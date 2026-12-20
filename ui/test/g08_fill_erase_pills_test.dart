import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/pill_slider.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/tool_bottom_router.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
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

void main() {
  test('Remplissage et Dessin sont migrés vers les pilules du bas', () {
    expect(usesBottomToolPill('fill'), isTrue);
    expect(usesBottomToolPill('draw'), isTrue);
  });

  testWidgets(
    'Remplissage expose une pilule complète avec curseurs et bascules',
    (tester) async {
      final session = await _pumpTool(tester, 'fill');

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsOneWidget);
      expect(find.byKey(const ValueKey('bottom-pill-fill')), findsOneWidget);
      expect(
        find.descendant(
          of: find.byType(BottomToolPill),
          matching: find.byType(Text),
        ),
        findsNothing,
      );

      const keys = [
        'control-color-tool:fill-color',
        'control-slider-tool:fill-tolerance',
        'control-toggle-tool:fill-contiguous',
        'control-toggle-tool:fill-sampleAll',
        'control-slider-tool:fill-opacity',
      ];
      for (final key in keys) {
        final finder = find.byKey(ValueKey(key));
        expect(finder, findsOneWidget, reason: key);
        expect(tester.getSize(finder), const Size(40, 40), reason: key);
      }
      for (var i = 1; i < keys.length; i++) {
        expect(
          tester.getCenter(find.byKey(ValueKey(keys[i - 1]))).dy,
          lessThan(tester.getCenter(find.byKey(ValueKey(keys[i]))).dy),
          reason: '${keys[i - 1]} avant ${keys[i]}',
        );
      }
      expect(find.byType(PillSlider), findsNothing);

      // Tolérance : pilule PillSlider à droite du bouton.
      final toleranceTrigger = find.byKey(
        const ValueKey('control-slider-tool:fill-tolerance'),
      );
      await tester.tap(toleranceTrigger);
      await tester.pumpAndSettle();
      final sliderPill = find.byKey(const ValueKey('fill-value-slider-pill'));
      expect(sliderPill, findsOneWidget);
      expect(find.byType(PillSlider), findsOneWidget);
      expect(
        find.byKey(const ValueKey('fill-value-slider-tolerance')),
        findsOneWidget,
      );
      final sliderRect = tester.getRect(sliderPill);
      expect(sliderRect.left, greaterThanOrEqualTo(0));
      expect(sliderRect.right, lessThanOrEqualTo(1200));
      tester
          .widget<Slider>(
            find.descendant(of: sliderPill, matching: find.byType(Slider)),
          )
          .onChanged!(42);
      await tester.pumpAndSettle();
      final tolerance = catalog
          .toolById('fill')!
          .options
          .firstWhere((option) => option.id == 'tolerance');
      expect(session.numberValue('tool:fill', tolerance), 42);
      await tester.tap(toleranceTrigger);
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);

      // Opacité : autre pilule PillSlider.
      final opacityTrigger = find.byKey(
        const ValueKey('control-slider-tool:fill-opacity'),
      );
      await tester.tap(opacityTrigger);
      await tester.pumpAndSettle();
      final opacityPill = find.byKey(const ValueKey('fill-value-slider-pill'));
      final opacity = catalog
          .toolById('fill')!
          .options
          .firstWhere((option) => option.id == 'opacity');
      tester
          .widget<Slider>(
            find.descendant(of: opacityPill, matching: find.byType(Slider)),
          )
          .onChanged!(0.5);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:fill', opacity), closeTo(0.5, 1e-9));
      await tester.tap(opacityTrigger);
      await tester.pumpAndSettle();

      // Contigu et Tous les calques : bascules actives/inactives.
      final contiguous = catalog
          .toolById('fill')!
          .options
          .firstWhere((option) => option.id == 'contiguous');
      final sampleAll = catalog
          .toolById('fill')!
          .options
          .firstWhere((option) => option.id == 'sampleAll');
      expect(session.numberValue('tool:fill', contiguous), 1);
      expect(session.numberValue('tool:fill', sampleAll), 0);
      await tester.tap(
        find.byKey(const ValueKey('control-toggle-tool:fill-contiguous')),
      );
      await tester.tap(
        find.byKey(const ValueKey('control-toggle-tool:fill-sampleAll')),
      );
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:fill', contiguous), 0);
      expect(session.numberValue('tool:fill', sampleAll), 1);

      // Couleur : sélecteur dédié.
      await tester.tap(
        find.byKey(const ValueKey('control-color-tool:fill-color')),
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
      await tester.tap(
        find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
      );
      await tester.pumpAndSettle();
      final color = catalog
          .toolById('fill')!
          .options
          .firstWhere((option) => option.id == 'color');
      expect(session.numberValue('tool:fill', color).toInt(), 0xFFE4572E);
    },
  );

  testWidgets(
    'Dessin expose le switch séparé, regroupe les réglages et masque les options avancées',
    (tester) async {
      final session = await _pumpTool(tester, 'draw');

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsNWidgets(3));
      for (final key in const [
        'bottom-pill-draw-mode',
        'bottom-pill-draw',
        'bottom-pill-draw-options',
      ]) {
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
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-pill-draw-options')),
          matching: switchFinder,
        ),
        findsNothing,
      );
      for (final mode in const ['Peinture', 'Estompe', 'Gomme']) {
        final option = find.byKey(ValueKey('draw-mode-$mode'));
        expect(option, findsOneWidget, reason: mode);
        expect(tester.getSize(option), const Size(40, 40), reason: mode);
      }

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

      // En Peinture : le mode de fusion vit dans la pilule d'options.
      final optionsPill = find.byKey(
        const ValueKey('bottom-pill-draw-options'),
      );
      expect(
        find.descendant(
          of: optionsPill,
          matching: find.byKey(
            const ValueKey('control-choice-tool:draw-blend'),
          ),
        ),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:draw-pressure')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:draw-strength')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-toggle-tool:draw-restore')),
        findsNothing,
      );
      expect(find.byType(PillSlider), findsNothing);

      // Bascule Gomme : réglages principaux inchangés, pression et restauration.
      await tester.tap(find.byKey(const ValueKey('draw-mode-Gomme')));
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:draw', modeSpec), 'Gomme');
      for (final finder in ordered) {
        expect(find.descendant(of: mainPill, matching: finder), findsOneWidget);
      }
      expect(
        find.descendant(
          of: optionsPill,
          matching: find.byKey(
            const ValueKey('control-choice-tool:draw-blend'),
          ),
        ),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:draw-pressure')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-toggle-tool:draw-restore')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:draw-strength')),
        findsNothing,
      );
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
      tester
          .widget<Slider>(
            find.descendant(of: sliderPill, matching: find.byType(Slider)),
          )
          .onChanged!(123);
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', size), 123);
      await tester.tap(sizeTrigger);
      await tester.pumpAndSettle();
      expect(find.byType(PillSlider), findsNothing);

      // Restaurer les pixels : bascule du mode Gomme.
      final restore = tool.options.firstWhere(
        (option) => option.id == 'restore',
      );
      expect(session.numberValue('tool:draw', restore), 0);
      await tester.tap(
        find.byKey(const ValueKey('control-toggle-tool:draw-restore')),
      );
      await tester.pumpAndSettle();
      expect(session.numberValue('tool:draw', restore), 1);

      // Bascule Estompe : la force apparaît, les réglages principaux restent.
      await tester.tap(find.byKey(const ValueKey('draw-mode-Estompe')));
      await tester.pumpAndSettle();
      expect(session.choiceValue('tool:draw', modeSpec), 'Estompe');
      expect(
        find.descendant(
          of: optionsPill,
          matching: find.byKey(
            const ValueKey('control-slider-tool:draw-strength'),
          ),
        ),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:draw-pressure')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-toggle-tool:draw-restore')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('control-choice-tool:draw-blend')),
        findsNothing,
      );
      for (final hidden in hiddenKeys) {
        expect(find.byKey(ValueKey(hidden)), findsNothing, reason: hidden);
      }
      expect(session.numberValue('tool:draw', size), 123);
      expect(sizeTrigger, findsOneWidget);
      expect(
        find.descendant(of: mainPill, matching: typeSelector),
        findsOneWidget,
      );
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
        123,
      );
    },
  );
}
