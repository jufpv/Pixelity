import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/app.dart';
import 'package:pixelity/core/floating_card.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/settings/settings_screen.dart';
import 'package:material_ui/material_ui.dart';

void _configureView(
  WidgetTester tester,
  Size size, {
  FakeViewPadding padding = FakeViewPadding.zero,
  FakeViewPadding viewInsets = FakeViewPadding.zero,
}) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  tester.view.padding = padding;
  tester.view.viewPadding = padding;
  tester.view.viewInsets = viewInsets;
  addTearDown(tester.view.reset);
}

void main() {
  testWidgets(
    'éditeur en paysage avec encoches : rails, en-tête et panneau restent dans les zones sûres',
    (tester) async {
      const size = Size(844, 390);
      const padding = FakeViewPadding(left: 44, right: 44, top: 24, bottom: 20);
      _configureView(tester, size, padding: padding);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('layerSelect');
      session.selectLayer('l-bg');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);

      final back = tester.getRect(
        find.byKey(const ValueKey('editor-back-pill')),
      );
      final undoPill = tester.getRect(
        find.byKey(const ValueKey('editor-undo-pill')),
      );
      final primaryPill = tester.getRect(
        find.byKey(const ValueKey('rail-pill-layer-select-tools')),
      );
      final rail = tester.getRect(find.byKey(const ValueKey('editor-rail')));
      final layersPanel = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );

      expect(back.left, greaterThanOrEqualTo(44 + 8 - 0.5));
      expect(back.top, greaterThanOrEqualTo(24));
      expect(undoPill.right, lessThanOrEqualTo(844 - 44 - 8 + 0.5));
      // Les outils sont à gauche, en colonne sous le header.
      expect(rail.left, closeTo(44 + 8, 0.5));
      expect(rail.width, 46);
      expect(rail.top, closeTo(24 + 8 + 48 + 6, 0.5));
      expect(rail.bottom, closeTo(390 - 20 - 8, 0.5));
      // La pilule Sélection de calque est en tête de la colonne d'outils à
      // gauche ; la Main n'a pas de bouton (mode racine).
      expect(primaryPill.width, 46);
      expect(primaryPill.left, closeTo(rail.left, 0.5));
      expect(primaryPill.top, greaterThan(rail.top));
      expect(primaryPill.bottom, lessThanOrEqualTo(rail.bottom));
      // Panneau Calques ancré en bas à droite, en-tête replié visible en
      // permanence, sans recouvrir la colonne d'outils de gauche.
      expect(layersPanel.right, closeTo(844 - 44 - 8, 0.5));
      expect(layersPanel.width, closeTo(300, 0.5));
      expect(layersPanel.bottom, closeTo(390 - 20 - 8, 0.5));
      expect(layersPanel.top, closeTo(layersPanel.bottom - 46, 0.5));
      expect(layersPanel.left, greaterThan(rail.right));

      // Réglages est une option de l'outil Photo : son panneau s'ouvre dans
      // le panneau Propriétés en bas à droite.
      await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-photo')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);

      expect(
        find.byKey(const ValueKey('photo-panel-sheet-Réglages')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('layers-bottom-properties-content')),
        findsOneWidget,
      );
      final expandedPanel = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );
      final card = tester.getRect(
        find.byKey(const ValueKey('photo-panel-Réglages')),
      );
      expect(card.left, greaterThanOrEqualTo(expandedPanel.left - 0.5));
      expect(card.right, lessThanOrEqualTo(expandedPanel.right + 0.5));
      expect(card.top, greaterThanOrEqualTo(expandedPanel.top - 0.5));
      expect(card.bottom, lessThanOrEqualTo(expandedPanel.bottom - 46 + 0.5));
      expect(card.left, greaterThanOrEqualTo(44 + 8 - 0.5));
      expect(card.right, lessThanOrEqualTo(844 - 44 - 8 + 0.5));
      expect(card.top, greaterThanOrEqualTo(24 - 0.5));
      expect(card.bottom, lessThanOrEqualTo(390 - 20 - 8 + 0.5));

      // Fermer les options réaffiche le rail d'outils.
      await tester.tap(
        find.byKey(const ValueKey('bottom-options-close-button')),
      );
      await tester.pumpAndSettle();

      // La rangée d'options (Recadrage) est ancrée en bas de l'écran, dans
      // les zones sûres ; l'en-tête Calques reste visible en bas à droite.
      await tester.ensureVisible(find.byKey(const ValueKey('rail-tool-crop')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-crop')));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(
        find.byKey(const ValueKey('layers-bottom-header')),
        findsOneWidget,
      );
      final row = tester.getRect(
        find.byKey(const ValueKey('editor-options-row')),
      );
      final pill = tester.getRect(
        find.byKey(const ValueKey('bottom-tool-pill-surface')),
      );
      final viewport = tester.getRect(
        find.byKey(const ValueKey('bottom-tool-pill-scroll')),
      );
      expect(row.left, closeTo(44 + 8, 1));
      expect(row.right, closeTo(44 + 8 + 46, 1));
      expect(layersPanel.left, greaterThanOrEqualTo(row.right - 0.5));
      expect(row.top, closeTo(24 + 8 + 48 + 6, 1));
      expect(row.bottom, closeTo(390 - 20 - 8, 1));
      expect(pill.width, 46);
      // 7 proportions dans la pilule Rognage ; la validation est dans une
      // pilule indépendante en dessous.
      expect(pill.height, 7 * 40 + 6);
      expect(pill.left, greaterThanOrEqualTo(row.left - 0.5));
      expect(pill.right, lessThanOrEqualTo(row.right + 0.5));
      expect(pill.center.dx, closeTo(row.center.dx, 1));
      final validatePill = tester.getRect(
        find.byKey(const ValueKey('bottom-pill-crop-validate')),
      );
      expect(validatePill.top, greaterThan(pill.bottom));
      expect(validatePill.width, 46);
      expect(validatePill.height, 40 + 6);
      expect(validatePill.center.dx, closeTo(row.center.dx, 1));
      // Le défilement vertical occupe toute la zone du dock, croix de
      // fermeture comprise : elle reste en tête du contenu scrollable.
      expect(viewport.top, closeTo(row.top, 1));
      expect(viewport.bottom, closeTo(row.bottom, 1));
      expect(viewport.left, closeTo(row.left, 1));
      expect(viewport.right, closeTo(row.right, 1));
      final closePill = find.byKey(const ValueKey('bottom-options-close'));
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('bottom-tool-pill-scroll')),
          matching: closePill,
        ),
        findsOneWidget,
      );
      final closeBefore = tester.getTopLeft(closePill).dy;
      expect(closeBefore, greaterThanOrEqualTo(viewport.top));
      await tester.drag(
        find.byKey(const ValueKey('bottom-tool-pill-scroll')),
        const Offset(0, -120),
      );
      await tester.pumpAndSettle();
      expect(
        tester.getTopLeft(closePill).dy,
        lessThan(closeBefore),
        reason: 'la croix de fermeture doit défiler avec les options',
      );
      expect(find.byType(BottomToolPill), findsOneWidget);
    },
  );

  testWidgets(
    'éditeur : aucun débordement sur téléphone, paysage et tablette',
    (tester) async {
      for (final size in const [
        Size(320, 568),
        Size(568, 320),
        Size(844, 390),
        Size(1024, 768),
      ]) {
        _configureView(tester, size);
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
        expect(tester.takeException(), isNull, reason: 'ouverture $size');

        final panel = find.byKey(const ValueKey('editor-panel-left'));
        if (panel.evaluate().isNotEmpty) {
          final panelRect = tester.getRect(panel);
          final railRect = tester.getRect(
            find.byKey(const ValueKey('editor-rail')),
          );
          expect(
            panelRect.overlaps(railRect),
            isFalse,
            reason: 'panneau $size',
          );
          expect(panelRect.left, greaterThanOrEqualTo(0));
          expect(panelRect.right, lessThanOrEqualTo(size.width));
        }

        final cropButton = find.byKey(const ValueKey('rail-tool-crop'));
        await tester.ensureVisible(cropButton);
        await tester.pumpAndSettle();
        await tester.tap(cropButton);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull, reason: 'recadrage $size');
        expect(
          find.byKey(const ValueKey('crop-validate-button')),
          findsOneWidget,
        );

        await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull, reason: 'menu Plus $size');
        expect(find.text('Renommer'), findsOneWidget);
        final menuScroll = find.descendant(
          of: find.byType(FloatingCard),
          matching: find.byType(Scrollable),
        );
        await tester.scrollUntilVisible(
          find.text('Exporter le document'),
          80,
          scrollable: menuScroll,
        );
        expect(find.text('Exporter le document'), findsOneWidget);
        await tester.scrollUntilVisible(
          find.text('Propriétés du document'),
          80,
          scrollable: menuScroll,
        );
        expect(find.text('Propriétés du document'), findsOneWidget);
        expect(
          tester.takeException(),
          isNull,
          reason: 'défilement menu Plus $size',
        );
      }
    },
  );

  testWidgets('feuilles et préférences en paysage avec clavier et safe area', (
    tester,
  ) async {
    const size = Size(844, 390);
    const padding = FakeViewPadding(left: 44, right: 44, bottom: 20);
    _configureView(
      tester,
      size,
      padding: padding,
      viewInsets: const FakeViewPadding(bottom: 120),
    );

    final session = MockSession();
    addTearDown(session.dispose);
    session.selectTool('hand');
    session.selectLayer('l-bg');

    await tester.pumpWidget(PixelityApp(session: session));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);

    await tester.tap(find.text('Nouveau document'));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);

    final create = tester.getRect(find.text('Créer le document'));
    expect(create.bottom, lessThanOrEqualTo(390));
    expect(create.left, greaterThanOrEqualTo(44 - 0.5));
    expect(create.right, lessThanOrEqualTo(844 - 44 + 0.5));

    Navigator.of(tester.element(find.text('Créer le document'))).pop();
    await tester.pumpAndSettle();

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: SettingsScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.text('Préférences'), findsOneWidget);
  });

  testWidgets('la pilule du bas tient compte des marges latérales sûres', (
    tester,
  ) async {
    _configureView(
      tester,
      const Size(500, 400),
      padding: const FakeViewPadding(left: 30, right: 30, bottom: 16),
    );
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: const Scaffold(
          body: Align(
            alignment: Alignment.bottomCenter,
            child: BottomToolPill(children: [Text('Action')]),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final rect = tester.getRect(
      find.byKey(const ValueKey('bottom-tool-pill-surface')),
    );
    expect(rect.left, greaterThanOrEqualTo(30 + 12 - 0.5));
    expect(rect.right, lessThanOrEqualTo(500 - 30 - 12 + 0.5));
    expect(rect.bottom, lessThanOrEqualTo(400 - 16 - 12 + 0.5));
  });
}
