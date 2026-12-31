import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/app.dart';
import 'package:pixelity/core/floating_card.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';

void main() {
  testWidgets('l\'accueil présente les récents et ouvre l\'éditeur', (
    tester,
  ) async {
    final session = MockSession();
    session.createDocument(
      const NewDocumentSpec(name: 'Mon Projet', width: 800, height: 600),
    );
    await tester.pumpWidget(PixelityApp(session: session));

    expect(find.text('Pixelity'), findsOneWidget);
    expect(find.text('Récents'), findsOneWidget);
    expect(find.text('Nouveau document'), findsOneWidget);

    await tester.tap(find.text('Mon Projet').first);
    await tester.pumpAndSettle();

    expect(find.byType(EditorScreen), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-panel-Calques')), findsNothing);
    // L'en-tête du panneau Calques est toujours visible en bas de l'écran.
    expect(find.byKey(const ValueKey('layers-bottom-header')), findsOneWidget);
    expect(find.byKey(const ValueKey('layers-bottom-body')), findsNothing);
    await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('layers-bottom-body')), findsOneWidget);
  });

  testWidgets('le dialogue de nouveau document expose les presets', (
    tester,
  ) async {
    final session = MockSession();
    await tester.pumpWidget(PixelityApp(session: session));

    await tester.tap(find.text('Nouveau document'));
    await tester.pumpAndSettle();

    expect(find.text('Créer le document'), findsOneWidget);
    expect(find.text('Photo 24 Mpx'), findsOneWidget);
  });

  testWidgets('l\'éditeur expose outils et panneaux dans le rail', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectTool('draw');
    session.selectLayer('l-bg');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('Painted Hills'), findsWidgets);
    expect(find.byKey(const ValueKey('rail-panel-Réglages')), findsNothing);
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('rail-pill-photo-tools')),
        matching: find.byKey(const ValueKey('rail-tool-photo')),
      ),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('rail-pill-colors')), findsNothing);
    expect(find.byKey(const ValueKey('rail-panel-Plus')), findsNothing);
    expect(find.byKey(const ValueKey('editor-more-button')), findsNothing);
    expect(find.byKey(const ValueKey('editor-document-pill')), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
    await tester.pumpAndSettle();
    expect(find.text('Document'), findsWidgets);
    expect(find.text('Renommer'), findsOneWidget);
    expect(find.text('Enregistrer'), findsOneWidget);
    expect(find.text('Exporter le document'), findsOneWidget);
    await tester.scrollUntilVisible(
      find.text('Règles'),
      100,
      scrollable: find.descendant(
        of: find.byType(FloatingCard),
        matching: find.byType(Scrollable),
      ),
    );
    expect(find.text('Règles'), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
    await tester.pumpAndSettle();

    await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-photo')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();

    expect(find.text('Appliquer'), findsNothing);
    expect(find.textContaining('disponibles'), findsWidgets);
  });

  testWidgets(
    'l\'accueil place les récents à droite en large et dessous en étroit',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);

      tester.view.physicalSize = const Size(1200, 800);
      tester.view.padding = const FakeViewPadding(top: 40);
      tester.view.viewPadding = const FakeViewPadding(top: 40);
      final wideSession = MockSession();
      addTearDown(wideSession.dispose);
      await tester.pumpWidget(PixelityApp(session: wideSession));
      await tester.pumpAndSettle();
      final widePanel = tester.getRect(
        find.byKey(const ValueKey('documents-recents-panel')),
      );
      final wideNew = tester.getRect(
        find.byKey(const ValueKey('documents-new-button')),
      );
      expect(widePanel.left, greaterThan(wideNew.right));
      expect(widePanel.center.dx, greaterThan(600));
      expect(widePanel.top, lessThan(wideNew.top));
      // La colonne droite monte derrière la barre de statut Android et n'a
      // plus de bordure gauche.
      expect(widePanel.top, 0);
      expect(widePanel.bottom, 800);
      final widePanelDecoration =
          tester
                  .widget<Container>(
                    find.byKey(const ValueKey('documents-recents-panel')),
                  )
                  .decoration
              as BoxDecoration;
      expect(widePanelDecoration.border, isNull);
      expect(
        find.byKey(const ValueKey('documents-hero-search-button')),
        findsNothing,
      );
      final wideSearch = tester.getRect(
        find.byKey(const ValueKey('documents-search-button')),
      );
      expect(wideSearch.top, greaterThanOrEqualTo(40));
      final recentsHeader = find.byKey(
        const ValueKey('documents-recents-panel'),
      );
      expect(
        find.descendant(
          of: recentsHeader,
          matching: find.byKey(const ValueKey('documents-search-button')),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: recentsHeader,
          matching: find.byTooltip('Préférences'),
        ),
        findsOneWidget,
      );

      tester.view.physicalSize = const Size(430, 900);
      final narrowSession = MockSession();
      addTearDown(narrowSession.dispose);
      await tester.pumpWidget(PixelityApp(session: narrowSession));
      await tester.pumpAndSettle();
      final narrowPanel = tester.getRect(
        find.byKey(const ValueKey('documents-recents-panel')),
      );
      final narrowNew = tester.getRect(
        find.byKey(const ValueKey('documents-new-button')),
      );
      expect(narrowPanel.top, greaterThanOrEqualTo(narrowNew.bottom));
      expect(narrowPanel.width, closeTo(430, 1));
      final narrowDecoration =
          tester
                  .widget<Container>(
                    find.byKey(const ValueKey('documents-recents-panel')),
                  )
                  .decoration
              as BoxDecoration;
      expect(narrowDecoration.border, isNull);
      expect(tester.takeException(), isNull);
    },
  );
}
