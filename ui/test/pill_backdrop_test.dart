import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/floating_window.dart';
import 'package:imagin/core/pill.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

RenderBackdropFilter _backdropOf(WidgetTester tester, Finder scope) {
  final filter = find.descendant(
    of: scope,
    matching: find.byType(BackdropFilter),
  );
  expect(filter, findsOneWidget);
  return tester.renderObject<RenderBackdropFilter>(filter);
}

void main() {
  testWidgets(
    'les pilules de l\'éditeur partagent un BackdropGroup, pas les panneaux',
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

      expect(find.byType(BackdropGroup), findsOneWidget);
      final pillScopes = [
        find.byKey(const ValueKey('editor-back-pill')),
        find.byKey(const ValueKey('editor-undo-pill')),
        find.byKey(const ValueKey('rail-pill-drawing-tools')),
        find.byKey(const ValueKey('rail-pill-photo-tools')),
      ];
      final keys = <Object?>[];
      for (final scope in pillScopes) {
        final render = _backdropOf(tester, scope);
        expect(render.backdropKey, isNotNull);
        keys.add(render.backdropKey);
      }
      for (final key in keys.skip(1)) {
        expect(identical(key, keys.first), isTrue);
      }

      // Les lignes de calques participent aussi au groupe partagé.
      final layerTile = find.byKey(const ValueKey('layer-tile-l-bg'));
      expect(layerTile, findsOneWidget);
      final layerRender = _backdropOf(tester, layerTile);
      expect(layerRender.backdropKey, isNotNull);
      expect(identical(layerRender.backdropKey, keys.first), isTrue);

      // Un panneau latéral conserve son BackdropFilter autonome.
      await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
      await tester.pumpAndSettle();
      final panel = find.byKey(const ValueKey('editor-panel-right'));
      expect(panel, findsOneWidget);
      final panelFilter = find.descendant(
        of: panel,
        matching: find.byType(BackdropFilter),
      );
      expect(panelFilter, findsOneWidget);
      expect(
        tester.renderObject<RenderBackdropFilter>(panelFilter).backdropKey,
        isNull,
      );
    },
  );

  testWidgets(
    'une fenêtre flottante garde son flou autonome même sous un groupe',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(430, 900);
      addTearDown(tester.view.reset);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: BackdropGroup(
            child: Stack(
              children: [
                const Positioned(
                  left: 8,
                  top: 8,
                  child: Pill(child: SizedBox(width: 38, height: 38)),
                ),
                FloatingWindow(
                  windowKey: const ValueKey('window'),
                  child: const SizedBox(width: 160, height: 120),
                ),
              ],
            ),
          ),
        ),
      );

      final pillFilter = _backdropOf(tester, find.byType(Pill));
      expect(pillFilter.backdropKey, isNotNull);

      final windowFilter = find.descendant(
        of: find.byType(FloatingWindow),
        matching: find.byType(BackdropFilter),
      );
      expect(windowFilter, findsOneWidget);
      expect(
        tester.renderObject<RenderBackdropFilter>(windowFilter).backdropKey,
        isNull,
      );
    },
  );
}
