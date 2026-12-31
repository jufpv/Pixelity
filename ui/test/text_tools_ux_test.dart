import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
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
      expect(find.byType(BottomToolPill), findsNothing);
      expect(find.byType(BottomPill), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-text')), findsNothing);
      expect(
        find.byKey(const ValueKey('text-properties-panel')),
        findsOneWidget,
      );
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

      // Toutes les options texte sont dans la pilule : plus de bouton
      // « Plus d'options » ni de panneau dédié.
      expect(find.byKey(const ValueKey('text-edit-button')), findsNothing);
      expect(find.byTooltip('Plus d\'options'), findsNothing);
      expect(find.byKey(const ValueKey('text-ligatures')), findsOneWidget);
      expect(find.byKey(const ValueKey('text-convert-outline')), findsNothing);
      expect(find.byKey(const ValueKey('bottom-pill-text')), findsNothing);
      expect(
        find.byKey(const ValueKey('text-properties-panel')),
        findsOneWidget,
      );
    },
  );

  testWidgets('les pilules Texte pilotent le calque texte sélectionné', (
    tester,
  ) async {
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

    // Toutes les propriétés sont dans le panneau Propriétés ; les 4 options
    // d'alignement ne s'affichent qu'après appui sur le bouton dédié. La
    // conversion en contour vit dans Sélection de calque.
    expect(find.byType(BottomPill), findsNothing);
    expect(find.byKey(const ValueKey('bottom-pill-text')), findsNothing);
    final properties = find.byKey(const ValueKey('text-properties-panel'));
    expect(properties, findsOneWidget);
    expect(find.byKey(const ValueKey('text-align-button')), findsOneWidget);
    expect(find.byKey(const ValueKey('text-edit-button')), findsNothing);
    expect(find.byKey(const ValueKey('text-ligatures')), findsOneWidget);
    expect(find.byKey(const ValueKey('text-convert-outline')), findsNothing);
    for (final key in const [
      'text-align-left',
      'text-align-center',
      'text-align-right',
      'text-align-justify',
    ]) {
      expect(find.byKey(ValueKey(key)), findsNothing, reason: key);
    }

    // Corps est placé juste sous la couleur, avant police/graisse.
    final colorButton = find.descendant(
      of: properties,
      matching: find.byKey(const ValueKey('control-color-tool:text-color')),
    );
    final sizeRow = find.descendant(
      of: properties,
      matching: find.byKey(const ValueKey('control-slider-tool:text-size')),
    );
    final fontButton = find.descendant(
      of: properties,
      matching: find.byKey(const ValueKey('text-font-button')),
    );
    expect(colorButton, findsOneWidget);
    expect(sizeRow, findsOneWidget);
    expect(
      tester.getCenter(colorButton).dy,
      lessThan(tester.getCenter(sizeRow).dy),
    );
    expect(
      tester.getCenter(sizeRow).dy,
      lessThan(tester.getCenter(fontButton).dy),
    );
    final slider = find.descendant(of: sizeRow, matching: find.byType(Slider));
    tester.widget<Slider>(slider).onChanged!(96);
    await tester.pumpAndSettle();
    expect(session.selectedLayer!.text!.fontSize, 96);
    expect(
      session.numberValue(
        'tool:text',
        controlById(catalog.toolById('text')!.options, 'size')!,
      ),
      96,
    );

    // Le panneau « Plus d'options » n'existe plus.
    expect(find.byKey(const ValueKey('photo-panel-sheet-Texte')), findsNothing);
    expect(find.byKey(const ValueKey('text-edit-button')), findsNothing);
    expect(find.byKey(const ValueKey('bottom-pill-text')), findsNothing);
    expect(properties, findsOneWidget);
  });

  testWidgets(
    'pilule Texte : police et graisse en fenêtres flottantes directes, alignement en 4 icônes',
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
      final beforeAlign = session.selectedLayer!.text!;
      final beforeWidth = session.selectedLayer!.width;
      await tester.tap(centerButton);
      await tester.pumpAndSettle();
      expect(session.selectedLayer!.text!.align, 'center');
      // L'alignement s'applique à l'intérieur de la boîte : la zone reste fixe.
      expect(session.selectedLayer!.text!.x, closeTo(beforeAlign.x, 1e-9));
      expect(session.selectedLayer!.text!.y, closeTo(beforeAlign.y, 1e-9));
      expect(
        session.selectedLayer!.text!.boxWidth,
        closeTo(beforeAlign.boxWidth, 1e-9),
      );
      expect(session.selectedLayer!.width, beforeWidth);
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

      // Police : fenêtre flottante basse, options directement dans la liste
      // (pas de menu déroulant).
      final fontButton = find.byKey(const ValueKey('text-font-button'));
      await tester.tap(fontButton);
      await tester.pumpAndSettle();
      final fontWindow = find.byKey(const ValueKey('text-font-window'));
      expect(fontWindow, findsOneWidget);
      expect(
        tester.getSize(fontWindow).height,
        lessThanOrEqualTo(900 * 0.5 + 0.5),
      );
      expect(find.byType(DropdownButton<String>), findsNothing);
      expect(find.byKey(const ValueKey('text-font-dropdown')), findsNothing);
      // Chaque nom de police est prévisualisé avec sa propre police.
      final robotoOption = find.byKey(
        const ValueKey('text-font-option-Roboto'),
      );
      expect(
        tester
            .widget<Text>(
              find.descendant(of: robotoOption, matching: find.text('Roboto')),
            )
            .style
            ?.fontFamily,
        'Roboto',
      );
      await tester.ensureVisible(robotoOption);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('text-font-option-Roboto')));
      await tester.pumpAndSettle();
      expect(session.selectedLayer!.text!.fontFamily, 'Roboto');
      expect(fontWindow, findsNothing);

      // Graisse : fenêtre flottante basse, options directement dans la liste.
      final weightButton = find.byKey(const ValueKey('text-weight-button'));
      await tester.tap(weightButton);
      await tester.pumpAndSettle();
      final weightWindow = find.byKey(const ValueKey('text-weight-window'));
      expect(weightWindow, findsOneWidget);
      expect(
        tester.getSize(weightWindow).height,
        lessThanOrEqualTo(900 * 0.5 + 0.5),
      );
      expect(find.byType(DropdownButton<String>), findsNothing);
      expect(find.byKey(const ValueKey('text-weight-dropdown')), findsNothing);
      await tester.tap(
        find.byKey(const ValueKey('text-weight-option-Bold 700')),
      );
      await tester.pumpAndSettle();
      expect(session.selectedLayer!.text!.fontWeight, 700);
      expect(weightWindow, findsNothing);
    },
  );
}
