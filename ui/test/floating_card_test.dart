import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/floating_card.dart';
import 'package:pixelity/core/floating_window.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets(
    'FloatingCard est configurable : taille, fond, titre et fermeture',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(800, 600);
      addTearDown(tester.view.reset);

      var closed = 0;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Center(
              child: FloatingCard(
                title: 'Ma carte',
                width: 280,
                maxHeight: 240,
                backgroundColor: Pal.surfaceHigh,
                closeButtonKey: const ValueKey('card-close'),
                closeTooltip: 'Fermer la carte',
                onClose: () => closed++,
                child: const SizedBox(height: 120, child: Text('Contenu')),
              ),
            ),
          ),
        ),
      );

      expect(find.byType(FloatingCard), findsOneWidget);
      expect(find.text('Ma carte'), findsOneWidget);
      expect(find.text('Contenu'), findsOneWidget);
      expect(tester.getSize(find.byType(FloatingCard)).width, 280);
      final surface = find.descendant(
        of: find.byType(FloatingCard),
        matching: find.byWidgetPredicate(
          (w) =>
              w is DecoratedBox &&
              w.decoration is BoxDecoration &&
              (w.decoration as BoxDecoration).color == Pal.surfaceHigh,
        ),
      );
      expect(surface, findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('card-close')));
      expect(closed, 1);
    },
  );

  testWidgets('FloatingCard plafonne sa hauteur à 50 % de l\'écran', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(800, 600);
    addTearDown(tester.view.reset);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: const Scaffold(
          body: Center(
            child: FloatingCard(
              title: 'Carte haute',
              maxHeight: 520,
              child: SizedBox(height: 900, child: Text('Contenu haut')),
            ),
          ),
        ),
      ),
    );

    final card = tester.getSize(find.byType(FloatingCard));
    expect(card.height, lessThanOrEqualTo(300 + 0.5));
  });

  testWidgets(
    'le menu Document utilise FloatingCard grise avec en-tête simplifié',
    (tester) async {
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

      expect(find.byType(FloatingCard), findsOneWidget);
      final card = find.byType(FloatingCard);
      expect(
        find.descendant(of: card, matching: find.text('Document')),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: card,
          matching: find.text('Document, affichage et préférences'),
        ),
        findsNothing,
      );
      expect(
        find.descendant(
          of: card,
          matching: find.byWidgetPredicate(
            (w) =>
                w is DecoratedBox &&
                w.decoration is BoxDecoration &&
                (w.decoration as BoxDecoration).color == Pal.surfaceAlt,
          ),
        ),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('plus-window-close')), findsOneWidget);

      // Ordre demandé : propriétés, puis options d'affichage, puis
      // sauvegarde/export.
      double topOf(String label) => tester.getTopLeft(find.text(label)).dy;
      expect(
        topOf('Propriétés du document'),
        lessThan(topOf('Redimensionner le canvas')),
      );
      expect(topOf('Redimensionner le canvas'), lessThan(topOf('Règles')));
      expect(topOf('Règles'), lessThan(topOf('Grille')));
      expect(topOf('Grille'), lessThan(topOf('Repères')));
      expect(topOf('Repères'), lessThan(topOf('Magnétisme')));
      expect(topOf('Magnétisme'), lessThan(topOf('Enregistrer')));
      expect(topOf('Enregistrer'), lessThan(topOf('Exporter le document')));
      expect(topOf('Enregistrer sous'), lessThan(topOf('Exporter le document')));
      expect(topOf('Exporter le document'), lessThan(topOf('Partager (PNG)')));

      await tester.tap(find.byKey(const ValueKey('plus-window-close')));
      await tester.pumpAndSettle();
      expect(find.byType(FloatingCard), findsNothing);
      expect(find.byType(FloatingWindow), findsNothing);
    },
  );

  testWidgets('Document : Redimensionner le canvas modifie les dimensions', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(900, 1200);
    addTearDown(tester.view.reset);
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectTool('hand');
    session.selectLayer('l-bg');
    final before = session.document!;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('document-resize-canvas')));
    await tester.pumpAndSettle();

    final widthField = find.byKey(const ValueKey('canvas-resize-width'));
    final heightField = find.byKey(const ValueKey('canvas-resize-height'));
    expect(widthField, findsOneWidget);
    expect(heightField, findsOneWidget);
    await tester.enterText(widthField, '640');
    await tester.enterText(heightField, '480');
    await tester.pump();
    await tester.tap(find.byKey(const ValueKey('canvas-resize-apply')));
    await tester.pumpAndSettle();

    final resized = session.document!;
    expect(resized.width, 640);
    expect(resized.height, 480);
    expect(resized.seed, before.seed);
    expect(session.history.last.label, 'Redimensionner le canvas — 640 × 480');
    expect(find.byType(AlertDialog), findsNothing);
  });
}
