import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/widgets.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/sidebar_groups.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets(
    'la barre d\'outils verticale à droite défile en bloc sans liste interne',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(500, 500);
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
      expect(railRect.bottom, closeTo(500 - 8, 0.5));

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
        'rail-pill-primary-tools',
        'rail-pill-selection-tools',
        'rail-pill-crop-tools',
        'rail-pill-drawing-tools',
        'rail-pill-warp-tools',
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
    session.selectLayer('l-bg');
    session.selectTool('shape');
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    final row = tester.getRect(
      find.byKey(const ValueKey('editor-options-row')),
    );
    final rail = tester.getRect(find.byKey(const ValueKey('editor-rail')));
    expect(row.top, closeTo(62, 1));
    expect(row.bottom, closeTo(500 - 8, 1));
    expect(row.right, closeTo(rail.left - 6, 1));
    expect(row.width, closeTo(46, 0.5));
    expect(row.left, closeTo(rail.left - 6 - 46, 1));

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
      'bottom-pill-colors',
      'bottom-pill-values',
      'bottom-pill-shapes',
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
    'cliquer un outil masque la barre d\'outils et affiche ses options à sa place',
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
      final optionsBefore = tester.getRect(options);
      final toolsBefore = tester.getRect(tools);
      // À l'état initial, les options sont verticales à gauche des outils.
      expect(optionsBefore.right, closeTo(toolsBefore.left - 6, 1));
      expect(
        find.byKey(const ValueKey('bottom-options-close-button')),
        findsOneWidget,
      );

      // Cliquer un outil anime la disparition des outils et le glissement
      // des options vers leur emplacement, à droite de l'écran.
      await tester.tap(find.byKey(const ValueKey('rail-tool-crop')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      final optionsMid = tester.getRect(options);
      final toolsMid = tester.getRect(tools);
      await tester.pumpAndSettle();
      final optionsAfter = tester.getRect(options);
      final toolsAfter = tester.getRect(tools);

      expect(optionsAfter.right, closeTo(1200 - 8, 1));
      expect(optionsMid.right, greaterThan(optionsBefore.right + 1));
      expect(optionsMid.right, lessThan(optionsAfter.right - 1));
      expect(toolsAfter.left, greaterThan(toolsMid.left + 1));
      expect(toolsMid.left, greaterThan(toolsBefore.left + 1));

      // « Fermer » ramène la barre d'outils à sa place.
      await tester.tap(
        find.byKey(const ValueKey('bottom-options-close-button')),
      );
      await tester.pumpAndSettle();
      final optionsClosed = tester.getRect(options);
      final toolsClosed = tester.getRect(tools);
      expect(optionsClosed.right, closeTo(toolsClosed.left - 6, 1));
      expect(toolsClosed.left, closeTo(toolsBefore.left, 1));
      expect(session.activeToolId, 'crop');
    },
  );
}
