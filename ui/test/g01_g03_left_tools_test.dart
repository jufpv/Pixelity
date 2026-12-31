import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/mirror_icons.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/features/editor/panels/crop_properties_panel.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/adjustments_panel.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void _useSurface(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

Future<void> _tapKey(WidgetTester tester, Key key) async {
  final target = find.byKey(key);
  expect(target, findsOneWidget);
  await tester.ensureVisible(target);
  await tester.pumpAndSettle();
  await tester.tap(target);
  await tester.pumpAndSettle();
}

class _NoSelectedLayerSession extends MockSession {
  @override
  int get selectedLayerCount => 0;
}

class _MultiSelectedLayerSession extends MockSession {
  @override
  int get selectedLayerCount => 2;
}

void main() {
  group('G-01 Main dans la pilule du bas', () {
    testWidgets(
      'sélectionne la Main sans pilule ni panneau et referme un panneau ouvert',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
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

        // Un panneau non-outil s'ouvre depuis les options de Photo, puis la
        // Main le referme et la barre d'outils reste visible.
        await _tapKey(tester, const ValueKey('rail-tool-photo'));
        await _tapKey(tester, const ValueKey('rail-panel-Réglages'));
        expect(find.byType(AdjustmentsPanel), findsOneWidget);

        // Fermer les options sélectionne la Main et referme le panneau.
        await _tapKey(tester, const ValueKey('bottom-options-close-button'));
        expect(session.activeToolId, 'hand');
        expect(find.byType(AdjustmentsPanel), findsNothing);
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(find.byType(BottomToolPill), findsNothing);
        expect(
          find.byKey(const ValueKey('rail-pill-layer-select-tools')),
          findsOneWidget,
        );
        expect(find.byKey(const ValueKey('rail-tool-hand')), findsNothing);
        expect(
          find.byKey(const ValueKey('rail-pill-drawing-tools')),
          findsOneWidget,
        );
      },
    );
  });

  group('G-02 Rognage dans le panneau Propriétés', () {
    testWidgets(
      'expose les formats dans le carrousel et le bouton vert de validation',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
        final session = MockSession();
        addTearDown(session.dispose);
        session.selectLayer('l-bg');
        final crop = catalog.toolById('crop')!;
        ControlSpec option(String id) =>
            crop.options.firstWhere((o) => o.id == id);

        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: EditorScreen(session: session),
          ),
        );
        await tester.pumpAndSettle();

        await _tapKey(tester, const ValueKey('rail-tool-crop'));
        expect(session.activeToolId, 'crop');
        expect(catalog.toolById('crop')!.name, 'Rognage');
        expect(find.byType(BottomToolPill), findsNothing);
        expect(find.byKey(const ValueKey('editor-options-row')), findsNothing);
        expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(
          find.byKey(const ValueKey('crop-properties-panel')),
          findsOneWidget,
        );

        final ratioKey = const ValueKey('control-choice-tool:crop-ratio');
        expect(find.byKey(ratioKey), findsOneWidget);
        final carousel = find.byKey(const ValueKey('crop-options-carousel'));
        expect(carousel, findsOneWidget);
        expect(
          find.byKey(const ValueKey('crop-options-carousel-fade')),
          findsOneWidget,
        );
        final carouselScroll = find.descendant(
          of: carousel,
          matching: find.byType(SingleChildScrollView),
        );
        expect(carouselScroll, findsOneWidget);
        expect(
          tester.widget<SingleChildScrollView>(carouselScroll).scrollDirection,
          Axis.horizontal,
        );
        for (final option in const ['1:1', '4:3', '3:2', '16:9', '9:16']) {
          expect(
            find.descendant(
              of: find.byKey(ratioKey),
              matching: find.text(option),
            ),
            findsOneWidget,
          );
        }

        // Les options du carrousel sont des boutons circulaires 40×40.
        const standardSize = Size(40, 40);
        final ratioOptions = const [
          'Original',
          'Libre',
          '1:1',
          '4:3',
          '3:2',
          '16:9',
          '9:16',
        ];
        for (final option in ratioOptions) {
          final button = find.byKey(
            ValueKey('control-option-tool:crop-ratio-$option'),
          );
          expect(button, findsOneWidget, reason: option);
          expect(
            find.descendant(of: carousel, matching: button),
            findsOneWidget,
            reason: option,
          );
          expect(tester.getSize(button), standardSize, reason: option);
          final material = tester.widget<Material>(
            find.descendant(of: button, matching: find.byType(Material)).first,
          );
          expect(material.shape, const CircleBorder(), reason: option);
          expect(
            material.color,
            option == 'Libre' ? Colors.white : Colors.transparent,
            reason: option,
          );
        }
        // Libre et Original n'affichent que leur icône.
        for (final hidden in const ['Libre', 'Original']) {
          expect(
            find.descendant(
              of: find.byKey(ratioKey),
              matching: find.text(hidden),
            ),
            findsNothing,
          );
          expect(find.byTooltip(hidden), findsOneWidget);
        }
        final originalIcon = find.descendant(
          of: find.byKey(ratioKey),
          matching: find.byIcon(Icons.crop_original),
        );
        final libreIcon = find.descendant(
          of: find.byKey(ratioKey),
          matching: find.byIcon(Icons.crop_free),
        );
        expect(originalIcon, findsOneWidget);
        expect(libreIcon, findsOneWidget);
        // Original précède Libre dans le carrousel.
        expect(
          tester.getCenter(originalIcon).dx,
          lessThan(tester.getCenter(libreIcon).dx),
        );

        // Bouton rouge d'annulation à gauche du bouton vert de validation.
        final cancelButton = find.byKey(const ValueKey('crop-cancel-button'));
        final validateButton = find.byKey(
          const ValueKey('crop-validate-button'),
        );
        expect(cancelButton, findsOneWidget);
        expect(validateButton, findsOneWidget);
        expect(
          find.descendant(
            of: find.byKey(const ValueKey('crop-cancel-pill')),
            matching: cancelButton,
          ),
          findsOneWidget,
        );
        expect(
          tester.getCenter(cancelButton).dx,
          lessThan(tester.getCenter(validateButton).dx),
        );
        expect(find.text('Annuler le rognage'), findsOneWidget);
        expect(
          find.descendant(of: cancelButton, matching: find.byIcon(Icons.close)),
          findsOneWidget,
        );
        final cancelFilled = tester.widget<FilledButton>(cancelButton);
        expect(cancelFilled.onPressed, isNotNull);
        expect(
          cancelFilled.style?.backgroundColor?.resolve(const {}),
          cropCancelButtonColor,
        );
        expect(
          find.descendant(
            of: find.byKey(const ValueKey('crop-validate-pill')),
            matching: validateButton,
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: validateButton,
            matching: find.byIcon(Icons.check),
          ),
          findsOneWidget,
        );
        expect(find.text('Valider le rognage'), findsOneWidget);
        expect(
          tester.getCenter(validateButton).dy,
          greaterThan(tester.getCenter(carousel).dy),
        );
        final filled = tester.widget<FilledButton>(validateButton);
        expect(filled.onPressed, isNotNull);
        expect(
          filled.style?.backgroundColor?.resolve(const {}),
          cropValidateButtonColor,
        );
        expect(tester.getSize(validateButton).height, 40);

        // Aucun autre réglage de rognage dans le panneau.
        for (final key in const [
          'control-slider-tool:crop-straighten',
          'control-choice-tool:crop-cropOverlay',
          'control-toggle-tool:crop-deleteOutside',
          'control-action-tool:crop-resetCrop',
        ]) {
          expect(find.byKey(ValueKey(key)), findsNothing);
        }
        expect(
          find.descendant(
            of: find.byKey(const ValueKey('crop-properties-panel')),
            matching: find.byType(Slider),
          ),
          findsNothing,
        );

        final ratio = option('ratio');
        expect(session.choiceValue('tool:crop', ratio), 'Libre');
        final option169 = find.byKey(
          const ValueKey('control-option-tool:crop-ratio-16:9'),
        );
        await tester.ensureVisible(option169);
        await tester.pumpAndSettle();
        await tester.tap(option169);
        await tester.pumpAndSettle();
        expect(session.choiceValue('tool:crop', ratio), '16:9');

        await tester.ensureVisible(originalIcon);
        await tester.pumpAndSettle();
        await tester.tap(originalIcon);
        await tester.pumpAndSettle();
        expect(session.choiceValue('tool:crop', ratio), 'Original');
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets('ne déborde pas au format téléphone avec le Rognage actif', (
      tester,
    ) async {
      _useSurface(tester, const Size(390, 844));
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

      await _tapKey(tester, const ValueKey('rail-tool-crop'));
      expect(session.activeToolId, 'crop');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(
        find.byKey(const ValueKey('crop-properties-panel')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('crop-validate-button')),
        findsOneWidget,
      );
      expect(tester.takeException(), isNull);
    });

    testWidgets('un second appui sur le Rognage sélectionné quitte l\'outil', (
      tester,
    ) async {
      _useSurface(tester, const Size(1200, 900));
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

      await _tapKey(tester, const ValueKey('rail-tool-crop'));
      expect(session.activeToolId, 'crop');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(
        find.byKey(const ValueKey('crop-properties-panel')),
        findsOneWidget,
      );

      await _tapKey(tester, const ValueKey('rail-tool-crop'));
      expect(session.activeToolId, 'hand');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byKey(const ValueKey('crop-properties-panel')), findsNothing);
      expect(find.byKey(const ValueKey('rail-tool-crop')), findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets('le bouton vert de validation applique et quitte l\'outil', (
      tester,
    ) async {
      _useSurface(tester, const Size(1200, 900));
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

      await _tapKey(tester, const ValueKey('rail-tool-crop'));
      expect(session.activeToolId, 'crop');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(
        find.byKey(const ValueKey('crop-validate-button')),
        findsOneWidget,
      );

      await _tapKey(tester, const ValueKey('crop-validate-button'));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'hand');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byKey(const ValueKey('crop-properties-panel')), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('le bouton rouge annuler quitte le rognage sans appliquer', (
      tester,
    ) async {
      _useSurface(tester, const Size(1200, 900));
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      final historyBefore = session.history.length;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      await _tapKey(tester, const ValueKey('rail-tool-crop'));
      expect(session.activeToolId, 'crop');
      await _tapKey(tester, const ValueKey('crop-cancel-button'));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'hand');
      expect(session.history.length, historyBefore);
      expect(find.byKey(const ValueKey('crop-properties-panel')), findsNothing);
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byKey(const ValueKey('rail-tool-crop')), findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets(
      'le bouton de validation est inactif sans calque unique sélectionné',
      (tester) async {
        for (final session in <MockSession>[
          _NoSelectedLayerSession(),
          _MultiSelectedLayerSession(),
        ]) {
          addTearDown(session.dispose);
          _useSurface(tester, const Size(1200, 900));
          await tester.pumpWidget(
            MaterialApp(
              theme: buildTheme(),
              home: EditorScreen(session: session),
            ),
          );
          await tester.pumpAndSettle();
          await _tapKey(tester, const ValueKey('rail-tool-crop'));
          expect(find.byType(BottomToolPill), findsNothing);
          final validateButton = find.byKey(
            const ValueKey('crop-validate-button'),
          );
          expect(validateButton, findsOneWidget);
          final filled = tester.widget<FilledButton>(validateButton);
          expect(filled.onPressed, isNull);
          expect(find.text('Valider le rognage'), findsOneWidget);
          expect(
            filled.style?.backgroundColor?.resolve(const {
              WidgetState.disabled,
            }),
            isNot(cropValidateButtonColor),
          );
          expect(tester.takeException(), isNull);
        }
      },
    );
  });

  group('G-03 Disposition dans la pilule du bas', () {
    testWidgets(
      'expose les actions de la Disposition dans le carrousel de Propriétés',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
        final session = MockSession();
        addTearDown(session.dispose);

        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: EditorScreen(session: session),
          ),
        );
        await tester.pumpAndSettle();

        expect(
          find.descendant(
            of: find.byKey(const ValueKey('rail-tool-arrange')),
            matching: find.byIcon(Icons.open_with),
          ),
          findsOneWidget,
        );
        await _tapKey(tester, const ValueKey('rail-tool-arrange'));
        expect(session.activeToolId, 'arrange');
        expect(find.byType(BottomToolPill), findsNothing);
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
        expect(
          find.byKey(const ValueKey('arrange-properties-panel')),
          findsOneWidget,
        );
        final carousel = find.byKey(const ValueKey('arrange-options-carousel'));
        expect(carousel, findsOneWidget);
        expect(
          find.byKey(const ValueKey('arrange-options-switch')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('arrange-options-carousel-fade')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('bottom-options-close')),
          findsNothing,
        );

        const actions = <String, (IconData?, String)>{
          'align': (Icons.format_align_center, 'Aligner'),
          'distribute': (Icons.horizontal_distribute, 'Répartir'),
          'flipH': (null, 'Miroir horizontal'),
          'flipV': (null, 'Miroir vertical'),
          'rotate90': (Icons.rotate_90_degrees_cw, 'Rotation 90°'),
          'resetTransform': (
            Icons.restart_alt,
            'Réinitialiser la transformation',
          ),
        };
        const standardSize = Size(40, 40);
        for (final entry in actions.entries) {
          final button = find.byKey(
            ValueKey('control-action-tool:arrange-${entry.key}'),
          );
          expect(button, findsOneWidget);
          expect(
            find.descendant(of: carousel, matching: button),
            findsOneWidget,
            reason: '${entry.key} dans le carrousel',
          );
          expect(tester.getSize(button), standardSize);
          if (entry.value.$1 case final icon?) {
            expect(
              find.descendant(of: button, matching: find.byIcon(icon)),
              findsOneWidget,
            );
          }
          expect(
            find.descendant(of: button, matching: find.text(entry.value.$2)),
            findsNothing,
          );
          expect(find.byTooltip(entry.value.$2), findsOneWidget);
          final material = tester.widget<Material>(
            find.descendant(of: button, matching: find.byType(Material)).first,
          );
          expect(material.shape, const CircleBorder());
          expect(material.color, Colors.transparent);
        }
        // Deux icônes SVG distinctes sont peintes pour les deux miroirs.
        final flipHButton = find.byKey(
          const ValueKey('control-action-tool:arrange-flipH'),
        );
        expect(
          find.descendant(
            of: flipHButton,
            matching: find.byType(MirrorHorizontalIcon),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(of: flipHButton, matching: find.byType(RotatedBox)),
          findsNothing,
        );
        final flipVButton = find.byKey(
          const ValueKey('control-action-tool:arrange-flipV'),
        );
        expect(
          find.descendant(
            of: flipVButton,
            matching: find.byType(MirrorVerticalIcon),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(of: flipVButton, matching: find.byType(RotatedBox)),
          findsNothing,
        );
        for (final removed in const ['smartGuides', 'scale']) {
          expect(
            find.byKey(ValueKey('control-toggle-tool:arrange-$removed')),
            findsNothing,
          );
        }
        // La Déformation est désormais un outil racine distinct : Disposition
        // n'expose plus de mode ni de pilule Déformation.
        expect(
          find.byKey(const ValueKey('bottom-pill-arrange-mode')),
          findsNothing,
        );
        expect(find.byKey(const ValueKey('arrange-mode-switch')), findsNothing);
        expect(
          find.byKey(const ValueKey('arrange-mode-Classique')),
          findsNothing,
        );
        expect(
          find.byKey(const ValueKey('arrange-mode-Déformation')),
          findsNothing,
        );
        expect(find.byKey(const ValueKey('bottom-pill-arrange')), findsNothing);
        expect(
          find.byKey(const ValueKey('bottom-pill-arrange-reset')),
          findsNothing,
        );
        expect(find.byKey(const ValueKey('bottom-pill-warp')), findsNothing);
        expect(
          find.byKey(const ValueKey('bottom-pill-warp-actions')),
          findsNothing,
        );
        expect(catalog.toolById('arrange')!.options.map((o) => o.id), [
          'align',
          'distribute',
          'flipH',
          'flipV',
          'rotate90',
          'resetTransform',
        ]);

        // Une action sur un calque sélectionné s'exécute sans exception.
        session.selectLayer(session.layers.first.id);
        await tester.pumpAndSettle();
        await _tapKey(
          tester,
          const ValueKey('control-action-tool:arrange-flipH'),
        );
        expect(tester.takeException(), isNull);

        // Laisse le toast éventuel expirer avant la fin du test.
        await tester.pump(const Duration(seconds: 4));
        await tester.pumpAndSettle();
      },
    );
  });

  group('Migration progressive', () {
    testWidgets(
      'le Pinceau est migré vers la pilule du bas avec ses réglages',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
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

        // Quitte l'outil actif initial (Pinceau) via un outil migré, puis
        // revient sur le Pinceau : ses réglages vivent dans les pilules du bas.
        await _tapKey(tester, const ValueKey('rail-tool-crop'));
        expect(
          find.byKey(const ValueKey('crop-properties-panel')),
          findsOneWidget,
        );
        await _tapKey(tester, const ValueKey('rail-tool-draw'));
        expect(session.activeToolId, 'draw');
        expect(find.byType(BottomToolPill), findsNothing);
        expect(
          find.byKey(const ValueKey('bottom-pill-draw-mode')),
          findsNothing,
        );
        expect(find.byKey(const ValueKey('bottom-pill-draw')), findsNothing);
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(
          find.byKey(const ValueKey('draw-properties-panel')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('draw-mode-carousel')),
          findsOneWidget,
        );
      },
    );
  });
}
