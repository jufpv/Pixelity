import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/floating_card.dart';
import 'package:pixelity/core/floating_window.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/layers_panel.dart';
import 'package:material_ui/material_ui.dart';

const _panels = ['Effets', 'Styles', 'Automatique', 'Réglages'];

Future<MockSession> _pumpEditor(
  WidgetTester tester, {
  Size size = const Size(1200, 900),
  FakeViewPadding padding = FakeViewPadding.zero,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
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
  testWidgets('les 4 options Photo s\'ouvrent dans le panneau Propriétés', (
    tester,
  ) async {
    await _pumpEditor(tester);
    await _openPhotoOptions(tester);

    for (final id in _panels) {
      await tester.tap(find.byKey(ValueKey('rail-panel-$id')));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull, reason: id);

      expect(
        find.byKey(ValueKey('photo-panel-sheet-$id')),
        findsNothing,
        reason: id,
      );
      expect(find.byType(FloatingWindow), findsNothing, reason: id);
      expect(
        find.byKey(const ValueKey('layers-bottom-properties-content')),
        findsOneWidget,
        reason: id,
      );
      expect(find.byType(LayersPanel), findsNothing, reason: id);

      final panel = find.byKey(ValueKey('photo-panel-$id'));
      expect(panel, findsOneWidget, reason: id);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('layers-bottom-properties-content')),
          matching: panel,
        ),
        findsOneWidget,
        reason: id,
      );
      final card = tester.widget<FloatingCard>(panel);
      expect(card.embedded, isTrue, reason: id);

      final panelRect = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );
      final cardRect = tester.getRect(panel);
      expect(cardRect.left, greaterThanOrEqualTo(panelRect.left - 0.5));
      expect(cardRect.right, lessThanOrEqualTo(panelRect.right + 0.5));
      expect(
        cardRect.bottom,
        lessThanOrEqualTo(panelRect.bottom - 46 + 0.5),
        reason: id,
      );

      // La croix referme le contenu et revient aux Calques.
      await tester.tap(find.byKey(ValueKey('photo-panel-close-$id')));
      await tester.pumpAndSettle();
      expect(panel, findsNothing, reason: id);
      expect(find.byType(LayersPanel), findsOneWidget, reason: id);
    }
  });

  testWidgets(
    'un second appui sur l\'option Photo active referme son panneau',
    (tester) async {
      await _pumpEditor(tester);
      await _openPhotoOptions(tester);
      await tester.tap(find.byKey(const ValueKey('rail-panel-Effets')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('photo-panel-Effets')), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('rail-panel-Effets')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('photo-panel-Effets')), findsNothing);
      expect(find.byType(LayersPanel), findsOneWidget);
    },
  );

  testWidgets(
    'les options Photo restent dans le panneau Propriétés en paysage avec encoches',
    (tester) async {
      await _pumpEditor(
        tester,
        size: const Size(844, 390),
        padding: const FakeViewPadding(
          left: 44,
          right: 44,
          top: 24,
          bottom: 20,
        ),
      );
      await _openPhotoOptions(tester);
      await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);

      expect(
        find.byKey(const ValueKey('photo-panel-sheet-Réglages')),
        findsNothing,
      );
      final panel = find.byKey(const ValueKey('photo-panel-Réglages'));
      expect(panel, findsOneWidget);
      final panelRect = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );
      final card = tester.getRect(panel);
      expect(card.left, greaterThanOrEqualTo(panelRect.left - 0.5));
      expect(card.right, lessThanOrEqualTo(panelRect.right + 0.5));
      expect(card.top, greaterThanOrEqualTo(panelRect.top - 0.5));
      expect(card.bottom, lessThanOrEqualTo(panelRect.bottom - 46 + 0.5));
      expect(card.left, greaterThanOrEqualTo(44 + 8 - 0.5));
      expect(card.right, lessThanOrEqualTo(844 - 44 - 8 + 0.5));
      expect(card.top, greaterThanOrEqualTo(24 - 0.5));
      expect(card.bottom, lessThanOrEqualTo(390 - 20 - 8 + 0.5));
    },
  );
}
