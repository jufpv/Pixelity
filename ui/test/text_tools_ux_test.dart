import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/text_panel.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

import 'support/mock_session.dart';

Future<MockSession> _pumpEditor(WidgetTester tester) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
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
  return session;
}

void main() {
  testWidgets(
    'outil Texte : le tap crée le texte et l\'édition se fait directement dans le canvas',
    (tester) async {
      final session = await _pumpEditor(tester);
      expect(find.byKey(const ValueKey('rail-tool-text')), findsOneWidget);
      expect(find.byKey(const ValueKey('rail-tool-pathText')), findsNothing);
      expect(catalog.toolById('pathText'), isNull);

      await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
      await tester.pumpAndSettle();
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(find.byType(BottomPill), findsOneWidget);
      expect(find.byKey(const ValueKey('bottom-pill-text')), findsOneWidget);
      expect(find.byKey(const ValueKey('text-align-button')), findsOneWidget);
      expect(find.byKey(const ValueKey('text-align-left')), findsNothing);
      expect(
        find.byKey(const ValueKey('bottom-pill-text-actions')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('bottom-pill-text-values')),
        findsNothing,
      );

      final layersBefore = session.layers.length;
      await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
      await tester.pumpAndSettle();

      expect(session.layers.length, layersBefore + 1);
      final created = session.selectedLayer!;
      expect(created.kind, LayerKind.text);
      expect(created.text!.content, 'Texte');

      // L'édition s'ouvre directement dans le canevas, sans panneau.
      expect(find.byType(TextPanel), findsNothing);
      expect(find.byKey(const ValueKey('canvas-text-editor')), findsOneWidget);
      final inline = find.byKey(const ValueKey('text-inline-field'));
      expect(inline, findsOneWidget);
      final editable = tester.widget<EditableText>(
        find.descendant(of: inline, matching: find.byType(EditableText)),
      );
      expect(editable.focusNode.hasFocus, isTrue);
      expect(editable.controller.selection.baseOffset, 0);
      expect(editable.controller.selection.extentOffset, 'Texte'.length);

      await tester.enterText(inline, 'Bonjour');
      await tester.pumpAndSettle();
      expect(session.selectedLayer!.text!.content, 'Bonjour');
      expect(find.byType(TextPanel), findsNothing);
      expect(find.byKey(const ValueKey('canvas-text-editor')), findsOneWidget);

      // Un tap dans une zone vide du canevas termine l'édition sans créer de
      // nouveau calque.
      final textCenter = tester.getCenter(inline);
      final textLayersBefore = session.layers
          .where((layer) => layer.kind == LayerKind.text)
          .length;
      final id = session.selectedLayer!.id;
      await tester.tapAt(const Offset(150, 300));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('canvas-text-editor')), findsNothing);
      expect(
        session.layers.where((layer) => layer.kind == LayerKind.text).length,
        textLayersBefore,
      );

      // Un tap sur le texte existant rouvre l'édition dans le canevas, sans
      // doublon ni panneau.
      await tester.tapAt(textCenter);
      await tester.pumpAndSettle();
      expect(
        session.layers.where((layer) => layer.kind == LayerKind.text).length,
        textLayersBefore,
      );
      expect(session.selectedLayer!.id, id);
      expect(find.byType(TextPanel), findsNothing);
      final reopened = find.byKey(const ValueKey('text-inline-field'));
      expect(reopened, findsOneWidget);
      expect(
        tester
            .widget<EditableText>(
              find.descendant(
                of: reopened,
                matching: find.byType(EditableText),
              ),
            )
            .controller
            .text,
        'Bonjour',
      );

      // Le bouton « … » ouvre les options avancées dans le panneau dédié.
      expect(find.byTooltip('Plus d\'options'), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('text-edit-button')));
      await tester.pumpAndSettle();
      expect(find.byType(TextPanel), findsOneWidget);
      expect(
        find.byKey(const ValueKey('photo-panel-sheet-Texte')),
        findsOneWidget,
      );
      expect(find.text('Plus d\'options'), findsOneWidget);
      expect(find.byKey(const ValueKey('text-content-field')), findsNothing);
      expect(find.byKey(const ValueKey('text-font-dropdown')), findsNothing);
      expect(find.byKey(const ValueKey('text-weight-dropdown')), findsNothing);
      expect(find.byKey(const ValueKey('text-align-choice')), findsNothing);
      expect(find.byKey(const ValueKey('text-font-button')), findsOneWidget);
      expect(find.byKey(const ValueKey('text-weight-button')), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('photo-panel-close-Texte')));
      await tester.pumpAndSettle();
      expect(find.byType(TextPanel), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-text')), findsOneWidget);
    },
  );

  testWidgets(
    'les pilules Texte pilotent le calque texte sélectionné et ouvrent le panneau',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      session.addTextLayer(
        const TextData(
          content: 'Titre',
          fontSize: 48,
          tracking: 0,
          lineHeight: 1.2,
        ),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
      await tester.pumpAndSettle();

      // Une seule pilule regroupe couleur, police, graisse, alignement,
      // réglages typographiques puis le bouton Plus d'options ; les 4 options
      // d'alignement ne s'affichent qu'après appui sur le bouton dédié.
      expect(find.byType(BottomPill), findsOneWidget);
      final textPill = find.byKey(const ValueKey('bottom-pill-text'));
      expect(textPill, findsOneWidget);
      expect(tester.getSize(textPill).width, 46);
      expect(tester.getSize(textPill).height, 8 * 40 + 6);
      expect(find.byKey(const ValueKey('text-align-button')), findsOneWidget);
      for (final key in const [
        'text-align-left',
        'text-align-center',
        'text-align-right',
        'text-align-justify',
      ]) {
        expect(find.byKey(ValueKey(key)), findsNothing, reason: key);
      }
      final editButton = find.byKey(const ValueKey('text-edit-button'));
      expect(
        find.descendant(
          of: editButton,
          matching: find.byIcon(Icons.more_horiz),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(of: editButton, matching: find.byIcon(Icons.edit_note)),
        findsNothing,
      );
      final editCenter = tester.getCenter(editButton);
      for (final key in const [
        'control-color-tool:text-color',
        'text-font-button',
        'text-weight-button',
        'text-align-button',
        'control-slider-tool:text-size',
        'control-slider-tool:text-tracking',
        'control-slider-tool:text-lineHeight',
      ]) {
        expect(
          editCenter.dy,
          greaterThan(tester.getCenter(find.byKey(ValueKey(key))).dy),
          reason: 'Plus d\'options doit être sous $key',
        );
      }

      final sizeTrigger = find.byKey(
        const ValueKey('control-slider-tool:text-size'),
      );
      await tester.tap(sizeTrigger);
      await tester.pumpAndSettle();
      final sliderPill = find.byKey(const ValueKey('text-value-slider-pill'));
      expect(sliderPill, findsOneWidget);
      final slider = find.descendant(
        of: sliderPill,
        matching: find.byType(Slider),
      );
      tester.widget<Slider>(slider).onChanged!(96);
      await tester.pump();
      expect(session.selectedLayer!.text!.fontSize, 96);
      expect(
        session.numberValue(
          'tool:text',
          controlById(catalog.toolById('text')!.options, 'size')!,
        ),
        96,
      );

      // Le bouton « … » (Plus d'options) ouvre le panneau des options
      // avancées, sans focaliser le contenu qui s'édite dans le canevas.
      expect(find.byTooltip('Plus d\'options'), findsOneWidget);
      await tester.tap(editButton);
      await tester.pumpAndSettle();
      expect(find.byType(TextPanel), findsOneWidget);
      expect(find.text('Plus d\'options'), findsOneWidget);
      expect(find.byKey(const ValueKey('text-content-field')), findsNothing);
      expect(find.byKey(const ValueKey('text-font-dropdown')), findsNothing);
      expect(find.byKey(const ValueKey('text-weight-dropdown')), findsNothing);
      expect(find.byKey(const ValueKey('text-align-choice')), findsNothing);
    },
  );

  testWidgets(
    'pilule Texte : police et graisse en fenêtres flottantes, alignement en 4 icônes',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      session.addTextLayer(
        const TextData(
          content: 'Titre',
          fontFamily: 'Inter',
          fontWeight: 400,
          align: 'left',
        ),
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
      await tester.pumpAndSettle();

      // Alignement : un seul bouton ouvre la pilule des 4 options.
      final alignButton = find.byKey(const ValueKey('text-align-button'));
      expect(alignButton, findsOneWidget);
      expect(find.byKey(const ValueKey('text-align-left')), findsNothing);
      await tester.tap(alignButton);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('bottom-pill-text-align')),
        findsOneWidget,
      );
      final leftButton = find.byKey(const ValueKey('text-align-left'));
      final centerButton = find.byKey(const ValueKey('text-align-center'));
      expect(leftButton, findsOneWidget);
      expect(centerButton, findsOneWidget);
      expect(tester.widget<PillButton>(leftButton).active, isTrue);
      await tester.tap(centerButton);
      await tester.pumpAndSettle();
      expect(session.selectedLayer!.text!.align, 'center');
      expect(find.byKey(const ValueKey('text-align-center')), findsNothing);
      expect(
        find.descendant(
          of: alignButton,
          matching: find.byIcon(Icons.format_align_center),
        ),
        findsOneWidget,
      );
      await tester.tap(alignButton);
      await tester.pumpAndSettle();
      expect(
        tester
            .widget<PillButton>(find.byKey(const ValueKey('text-align-center')))
            .active,
        isTrue,
      );
      await tester.tap(alignButton);
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('text-align-center')), findsNothing);

      // Police : fenêtre flottante avec menu déroulant.
      final fontButton = find.byKey(const ValueKey('text-font-button'));
      await tester.tap(fontButton);
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('text-font-window')), findsOneWidget);
      expect(find.byType(TextPanel), findsNothing);
      final fontDropdown = find.byKey(const ValueKey('text-font-dropdown'));
      expect(fontDropdown, findsOneWidget);
      await tester.tap(fontDropdown);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Roboto').last);
      await tester.pumpAndSettle();
      expect(session.selectedLayer!.text!.fontFamily, 'Roboto');
      await tester.tap(find.byKey(const ValueKey('text-font-window-close')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('text-font-window')), findsNothing);

      // Graisse : fenêtre flottante avec menu déroulant.
      final weightButton = find.byKey(const ValueKey('text-weight-button'));
      await tester.tap(weightButton);
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('text-weight-window')), findsOneWidget);
      expect(find.byType(TextPanel), findsNothing);
      final weightDropdown = find.byKey(const ValueKey('text-weight-dropdown'));
      expect(weightDropdown, findsOneWidget);
      await tester.tap(weightDropdown);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Bold 700').last);
      await tester.pumpAndSettle();
      expect(session.selectedLayer!.text!.fontWeight, 700);
      await tester.tap(find.byKey(const ValueKey('text-weight-window-close')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('text-weight-window')), findsNothing);
    },
  );
}
