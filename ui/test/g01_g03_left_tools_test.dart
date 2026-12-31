import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/mirror_icons.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/features/editor/bottom_crop_controls.dart';
import 'package:pixelity/features/editor/bottom_tool_controls.dart';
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

Future<void> _tapChoiceOption(
  WidgetTester tester,
  Key key,
  String option,
) async {
  final control = find.byKey(key);
  expect(control, findsOneWidget);
  await tester.ensureVisible(control);
  await tester.pumpAndSettle();
  var inControl = find.descendant(of: control, matching: find.text(option));
  if (inControl.evaluate().isEmpty) {
    await tester.tap(control);
    await tester.pumpAndSettle();
    inControl = find.text(option);
  }
  final target = inControl.last;
  await tester.ensureVisible(target);
  await tester.pumpAndSettle();
  await tester.tap(target);
  await tester.pumpAndSettle();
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

  group('G-02 Rognage dans la pilule du bas', () {
    testWidgets(
      'expose les contrôles du Rognage dans la pilule et les pilote',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
        final session = MockSession();
        addTearDown(session.dispose);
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
        expect(find.byType(BottomToolPill), findsOneWidget);
        expect(find.byType(ToolSettingsPanel), findsNothing);

        final ratioKey = const ValueKey('control-choice-tool:crop-ratio');
        expect(find.byKey(ratioKey), findsOneWidget);
        final ratioPill = find.byKey(const ValueKey('bottom-pill-crop'));
        final validatePill = find.byKey(
          const ValueKey('bottom-pill-crop-validate'),
        );
        expect(ratioPill, findsOneWidget);
        expect(validatePill, findsOneWidget);
        expect(
          tester.getTopLeft(validatePill).dy,
          greaterThan(tester.getTopLeft(ratioPill).dy),
        );
        final validateSurface = tester.widget<BottomPill>(validatePill);
        expect(validateSurface.tint, cropValidatePillTint);
        expect(validateSurface.borderColor, cropValidatePillBorder);
        final validateButton = find.byKey(
          const ValueKey('crop-validate-button'),
        );
        expect(
          find.descendant(of: validatePill, matching: validateButton),
          findsOneWidget,
        );
        expect(
          find.descendant(of: ratioPill, matching: validateButton),
          findsNothing,
        );
        expect(validateButton, findsOneWidget);
        expect(
          find.descendant(
            of: validateButton,
            matching: find.byIcon(Icons.check),
          ),
          findsOneWidget,
        );
        final ratioControl = find.byKey(ratioKey);
        for (final option in const ['1:1', '4:3', '3:2', '16:9', '9:16']) {
          expect(
            find.descendant(of: ratioControl, matching: find.text(option)),
            findsOneWidget,
          );
        }
        // La pilule du Rognage utilise les mêmes boutons circulaires 40×40
        // que Disposition, sans séparateur ni pastille personnalisée.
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
          expect(button, findsOneWidget);
          expect(tester.getSize(button), standardSize);
          final material = tester.widget<Material>(
            find.descendant(of: button, matching: find.byType(Material)).first,
          );
          expect(material.shape, const CircleBorder());
          expect(
            material.color,
            option == 'Libre' ? Colors.white : Colors.transparent,
          );
        }
        expect(tester.getSize(validateButton), standardSize);
        final validateMaterial = tester.widget<Material>(
          find
              .descendant(of: validateButton, matching: find.byType(Material))
              .first,
        );
        expect(validateMaterial.shape, const CircleBorder());
        expect(validateMaterial.color, Colors.transparent);
        expect(
          find.descendant(
            of: find.byType(BottomToolPill),
            matching: find.byType(BottomControlDivider),
          ),
          findsNothing,
        );
        // Libre et Original n'affichent que leur icône, avec un libellé
        // accessible en infobulle.
        for (final hidden in const ['Libre', 'Original']) {
          expect(
            find.descendant(of: ratioControl, matching: find.text(hidden)),
            findsNothing,
          );
          expect(find.byTooltip(hidden), findsOneWidget);
        }
        final originalIcon = find.descendant(
          of: ratioControl,
          matching: find.byIcon(Icons.crop_original),
        );
        final libreIcon = find.descendant(
          of: ratioControl,
          matching: find.byIcon(Icons.crop_free),
        );
        expect(originalIcon, findsOneWidget);
        expect(libreIcon, findsOneWidget);
        // Original est placé avant Libre (verticalement).
        expect(
          tester.getCenter(originalIcon).dy,
          lessThan(tester.getCenter(libreIcon).dy),
        );
        // Plus aucun autre réglage de rognage dans la pilule.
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
            of: find.byType(BottomToolPill),
            matching: find.byType(Slider),
          ),
          findsNothing,
        );

        final ratio = option('ratio');
        expect(session.choiceValue('tool:crop', ratio), 'Libre');
        await _tapChoiceOption(tester, ratioKey, '16:9');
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

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      await _tapKey(tester, const ValueKey('rail-tool-crop'));
      expect(session.activeToolId, 'crop');
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('un second appui sur le Rognage sélectionné quitte l\'outil', (
      tester,
    ) async {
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

      await _tapKey(tester, const ValueKey('rail-tool-crop'));
      expect(session.activeToolId, 'crop');
      expect(find.byType(BottomToolPill), findsOneWidget);

      // Fermer les options sélectionne la Main et réaffiche la barre d'outils.
      await _tapKey(tester, const ValueKey('bottom-options-close-button'));
      expect(session.activeToolId, 'hand');
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byKey(const ValueKey('rail-tool-crop')), findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets('le bouton vert de validation applique et quitte l\'outil', (
      tester,
    ) async {
      _useSurface(tester, const Size(1200, 900));
      final session = MockSession();
      addTearDown(session.dispose);
      // Le rognage ne gère pas les calques texte : on sélectionne ici le
      // calque raster pour valider un rognage réel.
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
      expect(
        find.byKey(const ValueKey('crop-validate-button')),
        findsOneWidget,
      );

      await _tapKey(tester, const ValueKey('crop-validate-button'));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'hand');
      expect(find.byType(BottomToolPill), findsNothing);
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
          expect(find.byType(BottomToolPill), findsOneWidget);
          final validateButton = find.byKey(
            const ValueKey('crop-validate-button'),
          );
          final validate = tester.widget<InkWell>(
            find.descendant(of: validateButton, matching: find.byType(InkWell)),
          );
          expect(validate.onTap, isNull);
          expect(find.byTooltip('Valider le rognage'), findsOneWidget);
          final material = tester.widget<Material>(
            find
                .descendant(of: validateButton, matching: find.byType(Material))
                .first,
          );
          expect(material.color, isNot(const Color(0xFF2ECC71)));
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
        final carousel = find.byKey(
          const ValueKey('arrange-options-carousel'),
        );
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
        await _tapKey(tester, const ValueKey('bottom-options-close-button'));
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
