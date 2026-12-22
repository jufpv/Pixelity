import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/widgets.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/sidebar_groups.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets(
    'la barre d\'outils verticale à droite défile en bloc sans liste interne',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(500, 300);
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

      final rail = find.byKey(const ValueKey('editor-rail'));
      final railRect = tester.getRect(rail);
      expect(railRect.right, closeTo(500 - 8, 0.5));
      expect(railRect.width, closeTo(46, 0.5));
      expect(railRect.top, closeTo(62, 0.5));
      expect(railRect.bottom, closeTo(300 - 8, 0.5));

      final scrollable = find.descendant(
        of: rail,
        matching: find.byType(Scrollable),
      );
      expect(scrollable, findsOneWidget);
      final scrollableState = tester.state<ScrollableState>(scrollable);
      expect(
        scrollableState.axisDirection == AxisDirection.down ||
            scrollableState.axisDirection == AxisDirection.up,
        isTrue,
      );
      expect(scrollableState.position.maxScrollExtent, greaterThan(50));
      for (final key in const [
        'rail-pill-layer-select-tools',
        'rail-pill-arrange-tools',
        'rail-pill-crop-tools',
        'rail-pill-selection-tools',
        'rail-pill-drawing-tools',
        'rail-pill-photo-tools',
      ]) {
        expect(
          tester.getSize(find.byKey(ValueKey(key))).width,
          closeTo(46, 0.5),
          reason: key,
        );
      }
      expect(
        find.descendant(
          of: rail,
          matching: find.byType(StretchingOverscrollIndicator),
        ),
        findsNothing,
      );
      expect(
        find.descendant(
          of: rail,
          matching: find.byType(GlowingOverscrollIndicator),
        ),
        findsNothing,
      );
    },
  );

  testWidgets('la colonne d\'options verticale défile en bloc à droite', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(500, 500);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-pen')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('shape-chip-rectangle')));
    await tester.pumpAndSettle();

    final row = tester.getRect(
      find.byKey(const ValueKey('editor-options-row')),
    );
    expect(row.top, closeTo(62, 1));
    expect(row.bottom, closeTo(500 - 8, 1));
    expect(row.right, closeTo(500 - 8, 1));
    expect(row.width, closeTo(46, 0.5));
    expect(row.left, closeTo(500 - 8 - 46, 1));

    final scroll = find.byKey(const ValueKey('bottom-tool-pill-scroll'));
    final scrollView = tester.widget<SingleChildScrollView>(scroll);
    expect(scrollView.scrollDirection, Axis.vertical);
    expect(scrollView.physics, isA<ClampingScrollPhysics>());
    final scrollable = find.descendant(
      of: scroll,
      matching: find.byType(Scrollable),
    );
    final position = tester.state<ScrollableState>(scrollable).position;
    expect(position.maxScrollExtent, greaterThan(0));
    for (final key in const [
      'bottom-pill-pen-mode',
      'bottom-pill-colors',
      'bottom-pill-values',
    ]) {
      final pill = find.byKey(ValueKey(key));
      expect(pill, findsOneWidget, reason: key);
      expect(tester.getSize(pill).width, 46, reason: key);
      expect(
        find.descendant(of: pill, matching: find.byType(Scrollable)),
        findsNothing,
        reason: key,
      );
    }
    expect(find.byKey(const ValueKey('bottom-pill-shapes')), findsOneWidget);
    final glass = tester.widget<GlassPanel>(
      find.descendant(
        of: find.byKey(const ValueKey('bottom-pill-colors')),
        matching: find.byType(GlassPanel),
      ),
    );
    expect(glass.grouped, isTrue);
    expect(glass.tint, Pal.pillTint);
    expect(glass.blur, Pal.pillBlur);
  });

  testWidgets(
    'cliquer un outil remplace la barre d\'outils par ses options puis Fermer sélectionne la Main',
    (tester) async {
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

      final options = find.byKey(const ValueKey('editor-options-row'));
      final tools = find.byType(ToolRailSidebar);
      // À l'état initial, seule la colonne d'outils est visible.
      expect(options, findsNothing);
      expect(tools, findsOneWidget);
      final toolsBefore = tester.getRect(tools);

      // Cliquer un outil anime la disparition des outils et l'arrivée des
      // options à leur place, sans jamais les afficher côte à côte.
      await tester.tap(find.byKey(const ValueKey('rail-tool-crop')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      // Le libellé de l'outil sortant est inclus dans la fondu de transition.
      final labelFades = tester.widgetList<FadeTransition>(
        find.ancestor(
          of: find.text('Rognage'),
          matching: find.byType(FadeTransition),
        ),
      );
      expect(
        labelFades.any(
          (fade) => fade.opacity.value > 0 && fade.opacity.value < 1,
        ),
        isTrue,
      );
      final optionsMid = tester.getRect(options);
      final toolsMid = tester.getRect(tools);
      await tester.pumpAndSettle();
      final optionsAfter = tester.getRect(options);

      expect(optionsAfter.right, closeTo(1200 - 8, 1));
      expect(optionsAfter.width, 46);
      expect(optionsMid.right, lessThan(optionsAfter.right - 1));
      expect(toolsMid.left, greaterThan(toolsBefore.left + 1));
      expect(tools, findsNothing);
      expect(
        find.byKey(const ValueKey('bottom-options-close-button')),
        findsOneWidget,
      );

      // « Fermer » sélectionne la Main et réaffiche la barre d'outils.
      await tester.tap(
        find.byKey(const ValueKey('bottom-options-close-button')),
      );
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'hand');
      expect(options, findsNothing);
      expect(tools, findsOneWidget);
      expect(tester.getRect(tools).left, closeTo(toolsBefore.left, 1));
    },
  );

  testWidgets(
    'la zone de scroll des outils laisse passer les gestes au-dessus et en dessous',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(500, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      var backgroundTaps = 0;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Stack(
              children: [
                Positioned.fill(
                  child: GestureDetector(
                    key: const ValueKey('tools-background'),
                    behavior: HitTestBehavior.opaque,
                    onTap: () => backgroundTaps++,
                    child: const ColoredBox(color: Colors.black),
                  ),
                ),
                Positioned(
                  right: 0,
                  top: 0,
                  bottom: 0,
                  width: 46,
                  child: ToolRailSidebar(session: session),
                ),
              ],
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final scroll = tester.getRect(
        find.byKey(const ValueKey('tool-rail-scroll')),
      );
      expect(scroll.top, greaterThan(20));
      expect(scroll.bottom, lessThan(880));
      final centerX = scroll.center.dx;

      // Au-dessus et en dessous des outils : le geste traverse jusqu'au fond.
      await tester.tapAt(Offset(centerX, scroll.top - 30));
      await tester.pump();
      expect(backgroundTaps, 1);
      await tester.tapAt(Offset(centerX, scroll.bottom + 30));
      await tester.pump();
      expect(backgroundTaps, 2);

      // Sur un bouton d'outil : le geste est bien intercepté par le bouton.
      await tester.tapAt(
        tester.getCenter(find.byKey(const ValueKey('rail-tool-photo'))),
      );
      await tester.pump();
      expect(backgroundTaps, 2);
      expect(session.activeToolId, 'photo');
    },
  );

  testWidgets(
    'les libellés des outils sont à gauche, lisibles sur fond blanc et sans intercepter les gestes',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(500, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('hand');
      var backgroundTaps = 0;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Stack(
              children: [
                Positioned.fill(
                  child: GestureDetector(
                    key: const ValueKey('white-background'),
                    behavior: HitTestBehavior.opaque,
                    onTap: () => backgroundTaps++,
                    child: const ColoredBox(color: Colors.white),
                  ),
                ),
                Positioned(
                  right: 0,
                  top: 0,
                  bottom: 0,
                  width: 46,
                  child: ToolRailSidebar(session: session),
                ),
              ],
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final label = find.text('Photo');
      expect(label, findsOneWidget);
      final button = find.byKey(const ValueKey('rail-tool-photo'));
      final labelRect = tester.getRect(label);
      final buttonRect = tester.getRect(button);
      expect(labelRect.right, lessThanOrEqualTo(buttonRect.left));
      expect((labelRect.center.dy - buttonRect.center.dy).abs(), lessThan(2));

      // Texte blanc sans étiquette de fond, détouré d'une ombre sombre pour
      // rester lisible sur un fond blanc.
      final style = tester.widget<Text>(label).style!;
      expect(style.color, Colors.white);
      expect(style.backgroundColor, isNull);
      expect(style.shadows, isNotEmpty);

      // Le libellé est IgnorePointer : le geste traverse jusqu'au fond et ne
      // sélectionne pas l'outil.
      await tester.tapAt(labelRect.center);
      await tester.pump();
      expect(backgroundTaps, 1);
      expect(session.activeToolId, 'hand');
    },
  );
}
