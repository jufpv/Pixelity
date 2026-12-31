import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/floating_card.dart';
import 'package:pixelity/core/floating_panel_transition.dart';
import 'package:pixelity/core/floating_window.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

const _panels = ['Effets', 'Styles', 'Automatique', 'Réglages'];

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

Future<void> _openPhotoOptions(WidgetTester tester) async {
  final photo = find.byKey(const ValueKey('rail-tool-photo'));
  await tester.ensureVisible(photo);
  await tester.pumpAndSettle();
  await tester.tap(photo);
  await tester.pumpAndSettle();
}

void main() {
  testWidgets(
    'les 4 outils Photo ouvrent la même fenêtre flottante opaque que la couleur',
    (tester) async {
      await _pumpEditor(tester);
      await _openPhotoOptions(tester);

      for (final id in _panels) {
        await tester.tap(find.byKey(ValueKey('rail-panel-$id')));
        await tester.pumpAndSettle();

        final sheet = find.byKey(ValueKey('photo-panel-sheet-$id'));
        expect(sheet, findsOneWidget, reason: id);
        expect(
          tester.widget<FloatingWindow>(find.byType(FloatingWindow)),
          isNotNull,
        );
        expect(find.byType(FloatingPanelTransition), findsOneWidget);
        expect(find.byKey(const ValueKey('editor-panel-left')), findsNothing);
        expect(find.byKey(const ValueKey('editor-panel-right')), findsNothing);

        final cardFinder = find.byKey(ValueKey('photo-panel-$id'));
        expect(cardFinder, findsOneWidget, reason: id);
        final card = tester.widget<FloatingCard>(cardFinder);
        expect(card.backgroundColor, Pal.surfaceAlt, reason: id);
        expect(card.onClose, isNotNull, reason: id);
        expect(card.dragHandleKey, ValueKey('photo-panel-drag-$id'));
        expect(card.closeButtonKey, ValueKey('photo-panel-close-$id'));

        final rect = tester.getRect(cardFinder);
        expect(rect.width, lessThanOrEqualTo(324), reason: id);
        expect((rect.center.dx - 600).abs(), lessThan(2), reason: id);
        expect(rect.left, greaterThanOrEqualTo(8 - 0.5), reason: id);
        expect(rect.right, lessThanOrEqualTo(1200 - 8 + 0.5), reason: id);
        expect(rect.top, greaterThanOrEqualTo(8 - 0.5), reason: id);
        expect(rect.bottom, lessThanOrEqualTo(900 - 8 + 0.5), reason: id);
        expect(
          rect.height,
          lessThanOrEqualTo(900 * 0.5 + 0.5),
          reason: '$id plafonné à 50 % de l\'écran',
        );

        // La croix de la carte ferme la fenêtre.
        await tester.tap(find.byKey(ValueKey('photo-panel-close-$id')));
        await tester.pumpAndSettle();
        expect(sheet, findsNothing, reason: id);
      }
    },
  );

  testWidgets(
    'la fenêtre Photo est déplaçable et se referme au second appui sur son option',
    (tester) async {
      await _pumpEditor(tester);
      await _openPhotoOptions(tester);
      await tester.tap(find.byKey(const ValueKey('rail-panel-Effets')));
      await tester.pumpAndSettle();

      final cardFinder = find.byKey(const ValueKey('photo-panel-Effets'));
      final initial = tester.getRect(cardFinder);
      final handle = find.byKey(const ValueKey('photo-panel-drag-Effets'));
      await tester.drag(handle, const Offset(80, -120));
      await tester.pumpAndSettle();
      final moved = tester.getRect(cardFinder);
      expect(moved.left - initial.left, closeTo(80, 1));
      expect(moved.top - initial.top, closeTo(-120, 1));

      // Glisser au-delà des bords reste borné à l'écran, à droite du rail
      // d'outils placé à gauche.
      await tester.drag(handle, const Offset(4000, 4000));
      await tester.pumpAndSettle();
      final clamped = tester.getRect(cardFinder);
      expect(clamped.right, lessThanOrEqualTo(1200 - 8 + 0.1));
      expect(clamped.bottom, lessThanOrEqualTo(900 - 8 + 0.1));
      final rail = tester.getRect(
        find.byKey(const ValueKey('editor-options-row')),
      );
      expect(clamped.left, greaterThan(rail.right));

      // La fenêtre reste hors du rail : un second appui sur l'option active
      // referme la fenêtre.
      await tester.tap(find.byKey(const ValueKey('rail-panel-Effets')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('photo-panel-Effets')), findsNothing);
      expect(
        find.byKey(const ValueKey('photo-panel-sheet-Effets')),
        findsNothing,
      );
    },
  );

  testWidgets(
    'en paysage avec encoches la fenêtre Photo reste dans les zones sûres',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(844, 390);
      const padding = FakeViewPadding(left: 44, right: 44, top: 24, bottom: 20);
      tester.view.padding = padding;
      tester.view.viewPadding = padding;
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
      await _openPhotoOptions(tester);
      await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
      await tester.pumpAndSettle();

      final rect = tester.getRect(
        find.byKey(const ValueKey('photo-panel-Réglages')),
      );
      expect(rect.left, greaterThanOrEqualTo(44 + 8 - 0.5));
      expect(rect.right, lessThanOrEqualTo(844 - 44 - 8 + 0.5));
      expect(rect.top, greaterThanOrEqualTo(24 - 0.5));
      expect(rect.bottom, lessThanOrEqualTo(390 - 20 + 0.5));
      expect(rect.height, lessThanOrEqualTo(390 * 0.5 + 0.5));
    },
  );
}
