import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/floating_window.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('FloatingWindow se déplace, se borne à l\'écran et se masque', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: FloatingWindow(
            windowKey: const ValueKey('test-window'),
            child: SizedBox(
              width: 200,
              height: 120,
              child: FloatingWindowDragHandle(
                key: const ValueKey('test-drag-handle'),
                child: const Center(child: Text('Fenêtre')),
              ),
            ),
          ),
        ),
      ),
    );

    final window = find.byKey(const ValueKey('test-window'));
    final initial = tester.getRect(window);
    expect(initial.center.dx, closeTo(215, 1));
    expect(initial.center.dy, closeTo(450, 1));

    await tester.drag(
      find.byKey(const ValueKey('test-drag-handle')),
      const Offset(50, -40),
    );
    await tester.pumpAndSettle();
    final moved = tester.getRect(window);
    expect(moved.left - initial.left, closeTo(50, 1));
    expect(moved.top - initial.top, closeTo(-40, 1));

    await tester.drag(
      find.byKey(const ValueKey('test-drag-handle')),
      const Offset(2000, 2000),
    );
    await tester.pumpAndSettle();
    final clamped = tester.getRect(window);
    expect(clamped.right, lessThanOrEqualTo(430 - 8 + 0.1));
    expect(clamped.bottom, lessThanOrEqualTo(900 - 8 + 0.1));
  });

  testWidgets('le menu Plus utilise la même FloatingWindow déplaçable', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(900, 1200);
    addTearDown(tester.view.reset);
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectTool('hand');
    session.selectLayer('l-bg');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
    await tester.pumpAndSettle();

    expect(find.byType(FloatingWindow), findsOneWidget);
    expect(find.byKey(const ValueKey('plus-window')), findsOneWidget);
    expect(find.text('Exporter le document'), findsOneWidget);
    final initial = tester.getRect(find.byKey(const ValueKey('plus-window')));
    await tester.drag(
      find.byKey(const ValueKey('plus-window-drag-handle')),
      const Offset(60, 40),
    );
    await tester.pumpAndSettle();
    final moved = tester.getRect(find.byKey(const ValueKey('plus-window')));
    expect(moved.left - initial.left, closeTo(60, 1));
    expect(moved.top - initial.top, closeTo(40, 1));

    await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
    await tester.pumpAndSettle();
    expect(find.byType(FloatingWindow), findsNothing);
  });
}
