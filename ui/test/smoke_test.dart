import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/app.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';

void main() {
  testWidgets('l\'accueil présente les récents et ouvre l\'éditeur', (tester) async {
    final session = MockSession();
    await tester.pumpWidget(ImaginApp(session: session));

    expect(find.text('ImagIN'), findsOneWidget);
    expect(find.text('Récents'), findsOneWidget);
    expect(find.text('Nouveau document'), findsOneWidget);

    await tester.tap(find.text('Painted Hills').first);
    await tester.pumpAndSettle();

    expect(find.byType(EditorScreen), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-panel-Calques')), findsOneWidget);
  });

  testWidgets('le dialogue de nouveau document expose les presets', (tester) async {
    final session = MockSession();
    await tester.pumpWidget(ImaginApp(session: session));

    await tester.tap(find.text('Nouveau document'));
    await tester.pumpAndSettle();

    expect(find.text('Créer le document'), findsOneWidget);
    expect(find.text('Photo 24 Mpx'), findsOneWidget);
  });

  testWidgets('l\'éditeur expose outils et panneaux dans le rail', (tester) async {
    final session = MockSession();
    session.openRecent(session.recents.first);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('Painted Hills'), findsWidgets);
    expect(find.byKey(const ValueKey('rail-panel-Réglages')), findsOneWidget);
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-photo-tools')),
        matching: find.byKey(const ValueKey('rail-panel-Effets')),
      ),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('rail-pill-colors')), findsNothing);
    expect(find.byKey(const ValueKey('rail-panel-Plus')), findsNothing);
    expect(find.byKey(const ValueKey('editor-more-button')), findsNothing);
    expect(find.byKey(const ValueKey('editor-document-pill')), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
    await tester.pumpAndSettle();
    expect(find.text('Plus'), findsWidgets);
    expect(find.text('Exporter le document'), findsOneWidget);
    expect(find.text('Règles'), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
    await tester.pumpAndSettle();

    await tester.ensureVisible(
      find.byKey(const ValueKey('rail-panel-Réglages')),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();

    expect(find.text('Appliquer'), findsNothing);
    expect(find.textContaining('disponibles'), findsWidgets);
  });
}
