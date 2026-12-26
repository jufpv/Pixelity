import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/app.dart';
import 'package:pixelity/core/l10n.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

void _useSurface(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

void main() {
  test(
    'AppStrings expose un repli français et les catalogues anglais/espagnol',
    () {
      expect(AppStrings.forLanguage('Français'), AppStrings.fr);
      expect(AppStrings.forLanguage('fr'), AppStrings.fr);
      expect(AppStrings.forLanguage('inconnue'), AppStrings.fr);
      expect(AppStrings.forLanguage('English'), AppStrings.en);
      expect(AppStrings.forLanguage('en-US'), AppStrings.en);
      expect(AppStrings.forLanguage('Español'), AppStrings.es);
      expect(AppStrings.forLanguage('es'), AppStrings.es);
      expect(AppStrings.forLanguage('es-ES'), AppStrings.es);

      expect(AppStrings.fr.t('backToDocuments'), 'Retour aux documents');
      expect(AppStrings.en.t('backToDocuments'), 'Back to documents');
      expect(AppStrings.es.t('backToDocuments'), 'Volver a documentos');
      expect(AppStrings.fr.t('moreExport'), 'Exporter le document');
      expect(AppStrings.en.t('moreExport'), 'Export document');
      expect(AppStrings.es.t('moreExport'), 'Exportar documento');
      expect(AppStrings.es.t('exportWidth'), 'Ancho');
      expect(AppStrings.es.t('exportHeight'), 'Alto');
      expect(AppStrings.fr.t('missingKey'), 'missingKey');
      expect(AppStrings.es.t('missingKey'), 'missingKey');

      expect(
        AppStrings.en.format('sharedOk', {'name': 'photo.png'}),
        'photo.png shared',
      );
      expect(
        AppStrings.es.format('sharedOk', {'name': 'photo.png'}),
        'photo.png compartido',
      );
      expect(
        AppStrings.fr.format('settingUndoDepthValue', {'n': '200'}),
        '200 états',
      );
      expect(
        AppStrings.es.format('settingUndoDepthValue', {'n': '200'}),
        '200 estados',
      );
    },
  );

  testWidgets('l’interface bascule FR → EN depuis les préférences', (
    tester,
  ) async {
    _useSurface(tester, const Size(430, 900));
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectTool('draw');
    session.selectLayer('l-bg');

    await tester.pumpWidget(PixelityApp(session: session));
    await tester.pumpAndSettle();

    expect(find.text('Récents'), findsOneWidget);
    expect(find.text('Nouveau document'), findsOneWidget);
    expect(find.byTooltip('Préférences'), findsOneWidget);

    await tester.tap(find.byTooltip('Préférences'));
    await tester.pumpAndSettle();
    expect(find.text('Préférences'), findsOneWidget);
    expect(find.text('Langue'), findsOneWidget);

    await tester.tap(find.text('English'));
    await tester.pumpAndSettle();

    expect(session.language, 'English');
    expect(find.text('Preferences'), findsOneWidget);
    expect(find.text('Language'), findsOneWidget);
    expect(find.text('GENERAL'), findsOneWidget);

    await tester.tap(find.byTooltip('Back'));
    await tester.pumpAndSettle();

    expect(find.text('Recent'), findsOneWidget);
    expect(find.text('New document'), findsOneWidget);
    expect(find.byTooltip('Search'), findsOneWidget);
    expect(find.byTooltip('Preferences'), findsOneWidget);
  });

  testWidgets('l’interface bascule vers l’espagnol depuis les préférences', (
    tester,
  ) async {
    _useSurface(tester, const Size(430, 900));
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectTool('draw');
    session.selectLayer('l-bg');

    await tester.pumpWidget(PixelityApp(session: session));
    await tester.pumpAndSettle();

    await tester.tap(find.byTooltip('Préférences'));
    await tester.pumpAndSettle();
    expect(find.text('Langue'), findsOneWidget);
    await tester.tap(find.text('Español'));
    await tester.pumpAndSettle();

    expect(session.language, 'Español');
    expect(find.text('Preferencias'), findsOneWidget);
    expect(find.text('Idioma'), findsOneWidget);
    expect(find.byTooltip('Atrás'), findsOneWidget);

    await tester.tap(find.byTooltip('Atrás'));
    await tester.pumpAndSettle();
    expect(find.text('Recientes'), findsOneWidget);
    expect(find.text('Nuevo documento'), findsOneWidget);
    expect(find.byTooltip('Buscar'), findsOneWidget);
    expect(find.byTooltip('Preferencias'), findsOneWidget);
  });

  testWidgets(
    'l’éditeur et son menu Document suivent la langue de la session',
    (tester) async {
      _useSurface(tester, const Size(1200, 900));
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('draw');
      session.selectLayer('l-bg');
      session.setLanguage('English');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byTooltip('Back to documents'), findsOneWidget);
      expect(find.byTooltip('Undo · long press: history'), findsOneWidget);
      expect(find.byTooltip('Document'), findsOneWidget);
      expect(find.byTooltip('Photo'), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
      await tester.pumpAndSettle();
      expect(find.byTooltip('Effects'), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
      await tester.pumpAndSettle();

      expect(find.text('Document'), findsWidgets);
      expect(find.text('Export document'), findsOneWidget);
      expect(find.text('Rulers'), findsOneWidget);
      expect(find.text('Close document'), findsNothing);

      await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
      await tester.pumpAndSettle();
      expect(find.byTooltip('Close'), findsWidgets);
    },
  );

  testWidgets('le français reste la langue par défaut sans régression', (
    tester,
  ) async {
    _useSurface(tester, const Size(1200, 900));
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

    expect(find.byTooltip('Retour aux documents'), findsOneWidget);
    expect(find.byTooltip('Document'), findsOneWidget);
    expect(find.byTooltip('Photo'), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
    await tester.pumpAndSettle();
    expect(find.byTooltip('Effets'), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
    await tester.pumpAndSettle();
    expect(find.text('Exporter le document'), findsOneWidget);
    expect(find.text('Règles'), findsOneWidget);
  });
}
