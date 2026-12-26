import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';
import 'support/mock_session.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/documents/documents_screen.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  test('MockSession fournit une vignette PNG pour un projet récent', () async {
    final session = MockSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Mon Projet', width: 200, height: 100),
    );
    session.addVectorLayer(
      const VectorData(
        shape: ShapeGeometryData(
          kind: 'ellipse',
          x: 20,
          y: 10,
          width: 80,
          height: 80,
        ),
        path: VectorPathData([]),
        fill: FillData.solid(0xFFE4572E),
      ),
      name: 'Forme',
    );
    final thumbnail = await session.recentThumbnail('Mon Projet', size: 64);
    expect(thumbnail, isNotNull);
    expect(thumbnail!.sublist(0, 8), [137, 80, 78, 71, 13, 10, 26, 10]);
    expect(await session.recentThumbnail('Inconnu', size: 64), isNull);
  });

  test('MockSession conserve au maximum 20 projets récents', () async {
    final session = MockSession();
    addTearDown(session.dispose);
    expect(session.recents, isEmpty);
    for (var i = 0; i < 22; i++) {
      session.createDocument(
        NewDocumentSpec(name: 'Projet $i', width: 32, height: 32),
      );
    }
    expect(session.recents, hasLength(20));
    expect(session.recents.first.name, 'Projet 21');
    expect(session.recents.last.name, 'Projet 2');
    expect(await session.recentThumbnail('Projet 0'), isNull);
    expect(await session.recentThumbnail('Projet 21'), isNotNull);
  });

  testWidgets('les projets récents affichent leur miniature réelle', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);
    final session = MockSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Projet Initial', width: 200, height: 100),
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: DocumentsScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    expect(
      find.byKey(const ValueKey('documents-recent-thumbnail-Projet Initial')),
      findsOneWidget,
    );

    session.createDocument(
      const NewDocumentSpec(name: 'Mon Projet', width: 200, height: 100),
    );
    session.addVectorLayer(
      const VectorData(
        shape: ShapeGeometryData(
          kind: 'rectangle',
          x: 20,
          y: 10,
          width: 80,
          height: 60,
        ),
        path: VectorPathData([]),
        fill: FillData.solid(0xFF7C5CFF),
      ),
      name: 'Forme',
    );
    session.closeDocument();
    await tester.pumpAndSettle();

    expect(
      find.byKey(const ValueKey('documents-recent-thumbnail-Mon Projet')),
      findsOneWidget,
    );
  });

  testWidgets('un projet temporaire affiche un avertissement jusqu\'à sauvegarde', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);
    final session = MockSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Brouillon', width: 200, height: 100),
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: DocumentsScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();
    expect(
      find.byKey(const ValueKey('documents-recent-warning-Brouillon')),
      findsOneWidget,
    );
    expect(
      find.text('Non enregistré — sauvegardez pour éviter une perte'),
      findsOneWidget,
    );

    await session.setDocumentLocation('content://documents/Brouillon.pixelity');
    await tester.pumpAndSettle();
    expect(
      find.byKey(const ValueKey('documents-recent-warning-Brouillon')),
      findsNothing,
    );
  });
}
