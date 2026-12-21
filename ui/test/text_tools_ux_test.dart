import 'package:flutter_test/flutter_test.dart';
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
    'outil Texte : accessible sur un calque pixel, le tap crée le texte et ouvre le panneau focalisé',
    (tester) async {
      final session = await _pumpEditor(tester);
      expect(find.byKey(const ValueKey('rail-tool-text')), findsOneWidget);
      expect(find.byKey(const ValueKey('rail-tool-pathText')), findsNothing);

      await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
      await tester.pumpAndSettle();
      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(
        find.byKey(const ValueKey('bottom-pill-text-actions')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('bottom-pill-text-values')),
        findsOneWidget,
      );

      final layersBefore = session.layers.length;
      await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
      await tester.pumpAndSettle();

      expect(session.layers.length, layersBefore + 1);
      final created = session.selectedLayer!;
      expect(created.kind, LayerKind.text);
      expect(created.text!.content, 'Texte');

      expect(find.byType(TextPanel), findsOneWidget);
      expect(
        find.byKey(const ValueKey('photo-panel-sheet-Texte')),
        findsOneWidget,
      );
      final field = find.byKey(const ValueKey('text-content-field'));
      final editable = tester.widget<EditableText>(
        find.descendant(of: field, matching: find.byType(EditableText)),
      );
      expect(editable.focusNode.hasFocus, isTrue);
      expect(editable.controller.selection.baseOffset, 0);
      expect(editable.controller.selection.extentOffset, 'Texte'.length);

      await tester.enterText(field, 'Bonjour');
      await tester.pump();
      expect(session.selectedLayer!.text!.content, 'Bonjour');

      // Fermer le panneau laisse les pilules texte actives.
      await tester.tap(find.byKey(const ValueKey('photo-panel-close-Texte')));
      await tester.pumpAndSettle();
      expect(find.byType(TextPanel), findsNothing);
      expect(
        find.byKey(const ValueKey('bottom-pill-text-actions')),
        findsOneWidget,
      );

      // Un tap sur le texte existant le sélectionne sans créer de doublon et
      // rouvre le panneau.
      final textLayersBefore = session.layers
          .where((layer) => layer.kind == LayerKind.text)
          .length;
      final id = session.selectedLayer!.id;
      await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
      await tester.pumpAndSettle();
      expect(
        session.layers.where((layer) => layer.kind == LayerKind.text).length,
        textLayersBefore,
      );
      expect(session.selectedLayer!.id, id);
      expect(find.byType(TextPanel), findsOneWidget);
    },
  );

  testWidgets(
    'les pilules Texte sur tracé exposent départ, espacement et inversion',
    (tester) async {
      final session = await _pumpEditor(tester);
      await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('bottom-pill-text-mode')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const ValueKey('text-mode-Texte sur tracé')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'pathText');

      expect(find.byType(ToolSettingsPanel), findsNothing);
      expect(
        find.byKey(const ValueKey('bottom-pill-text-mode')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('bottom-pill-path-text-actions')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('bottom-pill-path-text-values')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:pathText-startOffset')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:pathText-spacing')),
        findsOneWidget,
      );
      final flip = find.byKey(
        const ValueKey('control-toggle-tool:pathText-flip'),
      );
      await tester.tap(flip);
      await tester.pump();
      expect(
        session.numberValue(
          'tool:pathText',
          controlById(catalog.toolById('pathText')!.options, 'flip')!,
        ),
        1,
      );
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

      // Le bouton Modifier ouvre le panneau Texte et focalise le contenu.
      await tester.tap(find.byKey(const ValueKey('text-edit-button')));
      await tester.pumpAndSettle();
      expect(find.byType(TextPanel), findsOneWidget);
      final field = find.byKey(const ValueKey('text-content-field'));
      final editable = tester.widget<EditableText>(
        find.descendant(of: field, matching: find.byType(EditableText)),
      );
      expect(editable.focusNode.hasFocus, isTrue);
      expect(editable.controller.text, 'Titre');
    },
  );
}
