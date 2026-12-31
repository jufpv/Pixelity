import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

import 'support/mock_session.dart';

void main() {
  testWidgets(
    'les notifications sont centrées en haut sous les pilules avec une largeur maximale',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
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

      // Déclenche un toast depuis une action de Disposition.
      await tester.tap(find.byKey(const ValueKey('rail-tool-arrange')));
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const ValueKey('control-action-tool:arrange-flipH')),
      );
      await tester.pump();

      final toast = find.byKey(const ValueKey('app-toast'));
      expect(toast, findsOneWidget);
      expect(find.text('Miroir horizontal'), findsOneWidget);
      final rect = tester.getRect(toast);
      expect(rect.center.dx, closeTo(600, 1));
      expect(rect.width, lessThanOrEqualTo(toastMaxWidth + 0.5));
      expect(rect.top, closeTo(toastTopOffset, 1.5));
      final headerPill = tester.getRect(
        find.byKey(const ValueKey('editor-document-pill')),
      );
      expect(rect.top, greaterThan(headerPill.bottom));

      // Un message long reste borné à la largeur maximale et centré.
      final context = tester.element(find.byType(EditorScreen));
      showToast(
        context,
        'Message de notification suffisamment long pour vérifier que la '
        'largeur du toast reste bornée à la largeur maximale définie.',
      );
      await tester.pump();
      expect(toast, findsOneWidget);
      final longRect = tester.getRect(toast);
      expect(longRect.center.dx, closeTo(600, 1));
      expect(longRect.width, closeTo(toastMaxWidth, 0.5));
      expect(longRect.top, closeTo(toastTopOffset, 1.5));

      // Le toast disparaît automatiquement.
      await tester.pump(const Duration(seconds: 4));
      await tester.pumpAndSettle();
      expect(toast, findsNothing);
    },
  );
}
