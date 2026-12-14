import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/app.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';
import 'package:imagin/core/theme.dart';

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
    expect(find.text('Calques'), findsWidgets);
  });

  testWidgets('le dialogue de nouveau document expose les presets', (tester) async {
    final session = MockSession();
    await tester.pumpWidget(ImaginApp(session: session));

    await tester.tap(find.text('Nouveau document'));
    await tester.pumpAndSettle();

    expect(find.text('Créer le document'), findsOneWidget);
    expect(find.text('Photo 24 Mpx'), findsOneWidget);
  });

  testWidgets('l\'éditeur expose outils, réglages et export', (tester) async {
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
    expect(find.text('Réglages'), findsWidgets);
    expect(find.text('Plus'), findsWidgets);
  });
}
