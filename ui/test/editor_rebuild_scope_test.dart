import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/app.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/sidebar_groups.dart';
import 'package:pixelity/features/editor/panels/panel_scaffold.dart';
import 'package:pixelity/features/editor/panels/style_panel.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void _configureView(WidgetTester tester) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
  addTearDown(tester.view.reset);
}

void main() {
  testWidgets(
    'un réglage de panneau met à jour le panneau sans reconstruire la coque ni le canevas',
    (tester) async {
      _configureView(tester);
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('text');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(
            session: session,
            migratedBottomPillTools: const {},
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Premier réglage : le document passe à « modifié », ce qui met à jour
      // légitimement l'en-tête. On part ensuite d'un état déjà modifié pour
      // isoler les ticks suivants d'un curseur.
      session.setNumber('tool:text', 'size', 55);
      await tester.pumpAndSettle();

      final canvasBefore = tester.widget<CanvasPane>(find.byType(CanvasPane));
      final docPillBefore = tester.widget<Pill>(
        find.byKey(const ValueKey('editor-document-pill')),
      );
      final undoPillBefore = tester.widget<Pill>(
        find.byKey(const ValueKey('editor-undo-pill')),
      );
      final primaryPillBefore = tester.widget<Pill>(
        find.byKey(const ValueKey('rail-pill-layer-select-tools')),
      );
      final sidebarBefore = tester.widget<ToolRailSidebar>(
        find.byType(ToolRailSidebar),
      );
      final panelBefore = tester.widget<ToolSettingsPanel>(
        find.byType(ToolSettingsPanel),
      );
      final slider = find.byKey(
        const ValueKey('control-slider-tool:text-size'),
      );
      expect(tester.widget<SliderRow>(slider).value, 55);

      session.setNumber('tool:text', 'size', 140);
      await tester.pumpAndSettle();

      // Le panneau et son curseur suivent la valeur de session.
      expect(tester.widget<SliderRow>(slider).value, 140);
      expect(
        identical(
          tester.widget<ToolSettingsPanel>(find.byType(ToolSettingsPanel)),
          panelBefore,
        ),
        isFalse,
        reason: 'le sous-arbre du panneau doit se reconstruire',
      );

      // La coque (en-tête, rails) et le canevas gardent leurs widgets.
      expect(
        identical(
          tester.widget<CanvasPane>(find.byType(CanvasPane)),
          canvasBefore,
        ),
        isTrue,
        reason: 'CanvasPane ne doit pas être recréé par un tick de contrôle',
      );
      expect(
        identical(
          tester.widget<Pill>(
            find.byKey(const ValueKey('editor-document-pill')),
          ),
          docPillBefore,
        ),
        isTrue,
        reason:
            'la pastille document de l\'en-tête ne doit pas se reconstruire',
      );
      expect(
        identical(
          tester.widget<Pill>(find.byKey(const ValueKey('editor-undo-pill'))),
          undoPillBefore,
        ),
        isTrue,
        reason: 'la pastille Annuler ne doit pas se reconstruire',
      );
      expect(
        identical(
          tester.widget<Pill>(
            find.byKey(const ValueKey('rail-pill-layer-select-tools')),
          ),
          primaryPillBefore,
        ),
        isTrue,
        reason: 'la pilule Sélection de calque ne doit pas se reconstruire',
      );
      expect(
        identical(
          tester.widget<ToolRailSidebar>(find.byType(ToolRailSidebar)),
          sidebarBefore,
        ),
        isTrue,
      );
    },
  );

  testWidgets(
    'un réglage de la pilule du bas actualise la pilule sans reconstruire la coque',
    (tester) async {
      _configureView(tester);
      final session = MockSession();
      addTearDown(session.dispose);
      // Document déjà modifié : le tick de contrôle ne change pas l'en-tête.
      session.document!.dirty = true;
      session.selectLayer('l-bg');
      session.selectTool('select');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-select')));
      await tester.pumpAndSettle();

      expect(find.byType(BottomToolPill), findsOneWidget);
      expect(
        find.byKey(const ValueKey('control-choice-tool:select-mode')),
        findsOneWidget,
      );
      final canvasBefore = tester.widget<CanvasPane>(find.byType(CanvasPane));
      final docPillBefore = tester.widget<Pill>(
        find.byKey(const ValueKey('editor-document-pill')),
      );
      final pillBefore = tester.widget<BottomToolPill>(
        find.byType(BottomToolPill),
      );

      session.setChoice('tool:select', 'mode', 'Ajouter');
      await tester.pumpAndSettle();

      // La pilule du bas se reconstruit pour refléter le mode choisi.
      expect(
        find.byKey(const ValueKey('control-option-tool:select-mode-Ajouter')),
        findsOneWidget,
      );
      expect(
        identical(
          tester.widget<BottomToolPill>(find.byType(BottomToolPill)),
          pillBefore,
        ),
        isFalse,
        reason: 'la pilule du bas doit se reconstruire',
      );
      // La coque et le canevas ne sont pas recréés.
      expect(
        identical(
          tester.widget<CanvasPane>(find.byType(CanvasPane)),
          canvasBefore,
        ),
        isTrue,
      );
      expect(
        identical(
          tester.widget<Pill>(
            find.byKey(const ValueKey('editor-document-pill')),
          ),
          docPillBefore,
        ),
        isTrue,
      );
    },
  );

  testWidgets(
    'pixelityApp ne reconstruit pas MaterialApp sur un tick de contrôle éditeur',
    (tester) async {
      _configureView(tester);
      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Painted Hills', width: 1200, height: 900),
      );

      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Painted Hills').first);
      await tester.pumpAndSettle();
      expect(find.byType(EditorScreen), findsOneWidget);
      session.selectTool('text');
      await tester.pumpAndSettle();

      session.setNumber('tool:text', 'size', 55);
      await tester.pumpAndSettle();

      final appBefore = tester.widget<MaterialApp>(find.byType(MaterialApp));
      final canvasBefore = tester.widget<CanvasPane>(find.byType(CanvasPane));
      final docPillBefore = tester.widget<Pill>(
        find.byKey(const ValueKey('editor-document-pill')),
      );
      final sliderTrigger = find.byKey(
        const ValueKey('control-slider-tool:text-size'),
      );
      await tester.tap(sliderTrigger);
      await tester.pumpAndSettle();
      final slider = find.descendant(
        of: find.byKey(const ValueKey('text-value-slider-size')),
        matching: find.byType(Slider),
      );
      expect(tester.widget<Slider>(slider).value, 55);

      session.setNumber('tool:text', 'size', 140);
      await tester.pumpAndSettle();

      expect(tester.widget<Slider>(slider).value, 140);
      expect(
        identical(
          tester.widget<MaterialApp>(find.byType(MaterialApp)),
          appBefore,
        ),
        isTrue,
        reason: 'MaterialApp ne doit pas être reconstruit par un réglage',
      );
      expect(
        identical(
          tester.widget<CanvasPane>(find.byType(CanvasPane)),
          canvasBefore,
        ),
        isTrue,
      );
      expect(
        identical(
          tester.widget<Pill>(
            find.byKey(const ValueKey('editor-document-pill')),
          ),
          docPillBefore,
        ),
        isTrue,
      );
    },
  );

  testWidgets(
    'le zoom met à jour le canevas et l\'indicateur sans recréer CanvasPane',
    (tester) async {
      _configureView(tester);
      final session = MockSession();
      addTearDown(session.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final canvasBefore = tester.widget<CanvasPane>(find.byType(CanvasPane));
      final zoomChip = find.byKey(const ValueKey('editor-zoom-chip'));
      expect(zoomChip, findsOneWidget);

      await tester.tap(zoomChip);
      await tester.pumpAndSettle();
      await tester.tap(find.text('200 %'));
      await tester.pumpAndSettle();

      expect(
        find.descendant(of: zoomChip, matching: find.text('200 %')),
        findsOneWidget,
        reason: 'l\'indicateur de zoom reflète le nouveau pourcentage',
      );
      expect(
        identical(
          tester.widget<CanvasPane>(find.byType(CanvasPane)),
          canvasBefore,
        ),
        isTrue,
        reason: 'le zoom est écouté par CanvasPane lui-même, sans reconstruire son widget parent',
      );
    },
  );

  testWidgets(
    'un pincement zoome sans recréer CanvasPane ni la coque de l\'éditeur',
    (tester) async {
      _configureView(tester);
      final session = MockSession();
      addTearDown(session.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final canvasBefore = tester.widget<CanvasPane>(find.byType(CanvasPane));
      final docPillBefore = tester.widget<Pill>(
        find.byKey(const ValueKey('editor-document-pill')),
      );
      final zoomChip = find.byKey(const ValueKey('editor-zoom-chip'));
      final zoomBefore = tester
          .widget<Text>(
            find.descendant(of: zoomChip, matching: find.byType(Text)),
          )
          .data;

      final first = await tester.startGesture(
        const Offset(500, 450),
        pointer: 1,
      );
      final second = await tester.startGesture(
        const Offset(700, 450),
        pointer: 2,
      );
      await tester.pump();
      for (var i = 0; i < 4; i++) {
        await first.moveBy(const Offset(-12, 0));
        await second.moveBy(const Offset(12, 0));
        await tester.pump(const Duration(milliseconds: 16));
      }
      await first.up();
      await second.up();
      await tester.pumpAndSettle();

      final zoomAfter = tester
          .widget<Text>(
            find.descendant(of: zoomChip, matching: find.byType(Text)),
          )
          .data;
      expect(
        zoomAfter,
        isNot(zoomBefore),
        reason: 'le pincement doit mettre à jour l\'indicateur de zoom',
      );
      expect(
        identical(
          tester.widget<CanvasPane>(find.byType(CanvasPane)),
          canvasBefore,
        ),
        isTrue,
        reason: 'le canevas écoute le zoom lui-même sans reconstruire son hôte',
      );
      expect(
        identical(
          tester.widget<Pill>(
            find.byKey(const ValueKey('editor-document-pill')),
          ),
          docPillBefore,
        ),
        isTrue,
        reason: 'la coque de l\'éditeur ne doit pas se reconstruire au zoom',
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'basculer les règles reconstruit le canevas sans reconstruire l\'en-tête',
    (tester) async {
      _configureView(tester);
      final session = MockSession();
      addTearDown(session.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final canvasBefore = tester.widget<CanvasPane>(find.byType(CanvasPane));
      final docPillBefore = tester.widget<Pill>(
        find.byKey(const ValueKey('editor-document-pill')),
      );

      session.toggleRulers();
      await tester.pumpAndSettle();

      expect(
        identical(
          tester.widget<CanvasPane>(find.byType(CanvasPane)),
          canvasBefore,
        ),
        isFalse,
        reason: 'le canevas doit refléter les règles activées',
      );
      expect(
        identical(
          tester.widget<Pill>(
            find.byKey(const ValueKey('editor-document-pill')),
          ),
          docPillBefore,
        ),
        isTrue,
        reason: 'l\'en-tête ne dépend pas des règles',
      );
    },
  );

  testWidgets(
    'StylePanel ignore les ticks de session sans rapport avec le style',
    (tester) async {
      _configureView(tester);
      final session = MockSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Styles', width: 200, height: 200),
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(body: StylePanel(session: session)),
        ),
      );
      await tester.pumpAndSettle();
      final before = tester.widget<PanelScaffold>(find.byType(PanelScaffold));

      session.setNumber('tool:text', 'size', 42);
      await tester.pump();
      expect(
        identical(
          tester.widget<PanelScaffold>(find.byType(PanelScaffold)),
          before,
        ),
        isTrue,
        reason:
            'un curseur d\'outil ne doit pas reconstruire le panneau Styles',
      );

      session.setLayerStyle(
        session.selectedLayer!.id,
        const LayerStyleData(
          stroke: StyleStrokeData(
            colorArgb: 0xFF000000,
            width: 2,
            position: 'outside',
          ),
        ),
      );
      await tester.pump();
      expect(
        identical(
          tester.widget<PanelScaffold>(find.byType(PanelScaffold)),
          before,
        ),
        isFalse,
        reason: 'un changement de style reconstruit le panneau',
      );
    },
  );
}
