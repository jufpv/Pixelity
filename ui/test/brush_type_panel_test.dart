import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/floating_card.dart';
import 'package:pixelity/core/floating_panel_transition.dart';
import 'package:pixelity/core/floating_window.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

Future<MockSession> _pumpDrawEditor(WidgetTester tester) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(430, 900);
  addTearDown(tester.view.reset);
  final session = MockSession();
  addTearDown(session.dispose);
  session.selectLayer('l-bg');
  session.selectTool('hand');
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('layers-bottom-header')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-properties')));
  await tester.pumpAndSettle();
  return session;
}

void main() {
  testWidgets(
    'Type de pinceau : même fenêtre flottante opaque et déplaçable que la couleur',
    (tester) async {
      await _pumpDrawEditor(tester);
      await tester.tap(find.byKey(const ValueKey('brush-type-selector')));
      await tester.pumpAndSettle();

      final sheet = find.byKey(const ValueKey('brush-type-sheet'));
      expect(sheet, findsOneWidget);
      expect(find.byType(FloatingWindow), findsOneWidget);
      final panel = find.byKey(const ValueKey('brush-type-panel'));
      expect(panel, findsOneWidget);
      expect(find.byType(FloatingCard), findsOneWidget);
      final card = tester.widget<FloatingCard>(panel);
      expect(card.title, 'Type de pinceau');
      expect(card.backgroundColor, Pal.surfaceAlt);
      expect(
        find.descendant(of: sheet, matching: find.text('Type de pinceau')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('brush-type-close')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('brush-type-drag-handle')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: sheet, matching: find.byType(GlassPanel)),
        findsNothing,
      );
      expect(
        find.descendant(of: sheet, matching: find.byType(BackdropFilter)),
        findsNothing,
      );
      for (final brush in catalog.brushes) {
        expect(
          find.byKey(ValueKey('brush-preset-${brush.name}')),
          findsOneWidget,
          reason: brush.name,
        );
      }

      // Même géométrie compacte et centrée que le panneau de couleur.
      final initial = tester.getRect(panel);
      expect(initial.width, lessThanOrEqualTo(324));
      expect(initial.height, lessThan(520));
      expect((initial.center.dx - 215).abs(), lessThan(2));
      expect((initial.center.dy - 450).abs(), lessThan(2));

      // En-tête déplaçable, borné aux bords de l'écran.
      final handle = find.byKey(const ValueKey('brush-type-drag-handle'));
      await tester.drag(handle, const Offset(40, -60));
      await tester.pumpAndSettle();
      final moved = tester.getRect(panel);
      expect(moved.left - initial.left, closeTo(40, 1));
      expect(moved.top - initial.top, closeTo(-60, 1));

      await tester.drag(handle, const Offset(2000, 2000));
      await tester.pumpAndSettle();
      final clamped = tester.getRect(panel);
      expect(clamped.right, lessThanOrEqualTo(430 - 8 + 0.1));
      expect(clamped.bottom, lessThanOrEqualTo(900 - 8 + 0.1));

      await tester.drag(handle, const Offset(-2000, -2000));
      await tester.pumpAndSettle();
      final topLeft = tester.getRect(panel);
      expect(topLeft.left, greaterThanOrEqualTo(8 - 0.1));
      expect(topLeft.top, greaterThanOrEqualTo(8 - 0.1));

      await tester.tap(find.byKey(const ValueKey('brush-type-close')));
      await tester.pumpAndSettle();
      expect(sheet, findsNothing);
    },
  );

  testWidgets(
    'Type de pinceau ouvre et ferme avec la transition flottante commune',
    (tester) async {
      await _pumpDrawEditor(tester);
      await tester.tap(find.byKey(const ValueKey('brush-type-selector')));
      await tester.pump();

      final transition = find.byType(FloatingPanelTransition);
      final fade = find.byKey(const ValueKey('floating-panel-fade'));
      expect(transition, findsOneWidget);
      expect(fade, findsOneWidget);
      expect(tester.widget<FadeTransition>(fade).opacity.value, 0);

      await tester.pump(const Duration(milliseconds: 80));
      final mid = tester.widget<FadeTransition>(fade).opacity.value;
      expect(mid, greaterThan(0));
      expect(mid, lessThan(1));

      await tester.pumpAndSettle();
      expect(tester.widget<FadeTransition>(fade).opacity.value, 1);

      await tester.tap(find.byKey(const ValueKey('brush-type-close')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 80));
      final closing = tester.widget<FadeTransition>(fade).opacity.value;
      expect(closing, greaterThan(0));
      expect(closing, lessThan(1));

      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('brush-type-sheet')), findsNothing);
      expect(transition, findsNothing);
    },
  );
}
