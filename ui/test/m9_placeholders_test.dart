import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/app.dart';
import 'package:pixelity/core/app_info.dart';
import 'package:pixelity/core/choice_pill.dart';
import 'package:pixelity/core/l10n.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/documents/documents_screen.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/export_sheet.dart';
import 'package:pixelity/features/settings/settings_screen.dart';
import 'package:material_ui/material_ui.dart';

void _configureView(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

class _GpuDiagnosticsSession extends MockSession {
  @override
  RendererDiagnostics get rendererDiagnostics => const RendererDiagnostics(
    activeBackend: 'gpu',
    preference: 'auto',
    gpuFeatureEnabled: true,
    gpuPlatformSupported: true,
    gpuAvailable: true,
    gpuAttempted: true,
    deviceBackend: 'vulkan',
    adapterName: 'Mock GPU',
  );
}

ChoicePill _selectedPill(WidgetTester tester, String label) {
  return tester.widget<ChoicePill>(
    find.byWidgetPredicate(
      (widget) => widget is ChoicePill && widget.label == label,
    ),
  );
}

bool _toggleValue(WidgetTester tester, String label) {
  final row = find.ancestor(
    of: find.text(label),
    matching: find.byType(ToggleRow),
  );
  return tester
      .widget<Switch>(find.descendant(of: row, matching: find.byType(Switch)))
      .value;
}

void main() {
  group('M9 — absence de placeholders dans les écrans ciblés', () {
    test('les sources UI ne contiennent plus de textes factices de jalon', () {
      const files = [
        'lib/features/settings/settings_screen.dart',
        'lib/features/documents/documents_screen.dart',
        'lib/features/editor/export_sheet.dart',
        'lib/core/app_info.dart',
        'lib/core/l10n.dart',
        'lib/app.dart',
      ];
      final forbidden = RegExp(
        r'\bM6\b|\bV1\b|\bV2\b|simulation|Recherche globale|placeholder',
        caseSensitive: false,
      );
      for (final path in files) {
        final source = File(path).readAsStringSync();
        expect(
          forbidden.hasMatch(source),
          isFalse,
          reason: '$path contient encore un texte factice',
        );
      }
      expect(
        File('lib/features/documents/documents_screen.dart').readAsStringSync(),
        isNot(contains('M1 alimentée')),
      );
    });

    testWidgets(
      'la carte À propos affiche la version réelle et le diagnostic renderer',
      (tester) async {
        _configureView(tester, const Size(900, 1400));
        final session = _GpuDiagnosticsSession();
        addTearDown(session.dispose);

        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: SettingsScreen(session: session),
          ),
        );
        await tester.pumpAndSettle();

        final card = find.byKey(const ValueKey('settings-about-card'));
        await tester.scrollUntilVisible(
          card,
          300,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();

        expect(
          find.text('$appVersion · Moteur Rust · GPU wgpu actif par défaut'),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('about-version-summary')),
          findsOneWidget,
        );
        expect(find.text(session.rendererDiagnostics.summary), findsOneWidget);
        expect(
          find.text('GPU vulkan (viewport) · CPU (export)'),
          findsOneWidget,
        );
        expect(find.textContaining('M6'), findsNothing);
        expect(find.textContaining('I/O et persistance'), findsNothing);
      },
    );

    testWidgets('stockage : actions désactivées avec messages honnêtes', (
      tester,
    ) async {
      _configureView(tester, const Size(900, 1200));
      final session = MockSession();
      addTearDown(session.dispose);
      final strings = AppStrings.fr;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: SettingsScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final folder = find.byKey(const ValueKey('settings-working-folder'));
      await tester.scrollUntilVisible(
        folder,
        300,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.tap(folder);
      await tester.pumpAndSettle();
      expect(find.text(strings.t('workingFolderUnavailable')), findsOneWidget);
      expect(find.textContaining('M6'), findsNothing);

      final cache = find.byKey(const ValueKey('settings-preview-cache'));
      await tester.ensureVisible(cache);
      await tester.tap(cache);
      await tester.pumpAndSettle();
      expect(find.text(strings.t('previewCacheUnavailable')), findsOneWidget);
      expect(find.textContaining('simulation'), findsNothing);

      final importExport = find.byKey(const ValueKey('settings-import-export'));
      await tester.ensureVisible(importExport);
      await tester.tap(importExport);
      await tester.pumpAndSettle();
      expect(
        find.text(strings.t('settingImportExportUnavailable')),
        findsOneWidget,
      );
      expect(find.textContaining('imgnconfig'), findsNothing);
      expect(find.textContaining('V1'), findsNothing);
    });
  });

  group('M9 — feuille d’export sans placeholder', () {
    Future<void> openSheet(WidgetTester tester, MockSession session) async {
      _configureView(tester, const Size(1200, 1400));
      await tester.pumpWidget(
        MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: buildTheme(),
          home: Scaffold(
            body: Builder(
              builder: (context) => TextButton(
                key: const ValueKey('open-export-sheet'),
                onPressed: () => showExportSheet(context, session),
                child: const Text('open'),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('open-export-sheet')));
      await tester.pumpAndSettle();
      expect(find.byType(ExportSheet), findsOneWidget);
    }

    testWidgets(
      'format expérimental et presse-papiers affichent des messages honnêtes',
      (tester) async {
        final session = MockSession();
        addTearDown(session.dispose);
        final strings = AppStrings.fr;

        await openSheet(tester, session);
        expect(find.text('V2'), findsNothing);
        expect(find.text('Exp.'), findsNothing);

        await tester.tap(find.byKey(const ValueKey('export-format-select')));
        await tester.pumpAndSettle();
        expect(find.text('Exp.'), findsWidgets);
        await tester.tap(find.byKey(const ValueKey('export-format-pdf')).last);
        await tester.pumpAndSettle();
        final warning = find.byKey(
          const ValueKey('export-experimental-warning'),
        );
        expect(warning, findsOneWidget);
        expect(
          tester.widget<Text>(warning).data,
          strings.format('exportExperimentalWarning', {'name': 'PDF'}),
        );
        expect(find.textContaining('M6'), findsNothing);

        await tester.tap(find.byKey(const ValueKey('export-submit')));
        await tester.pumpAndSettle();
        final error = find.byKey(const ValueKey('export-error'));
        expect(error, findsOneWidget);
        expect(
          find.descendant(
            of: error,
            matching: find.text(
              strings.format('exportExperimentalError', {'name': 'PDF'}),
            ),
          ),
          findsOneWidget,
        );
        expect(find.textContaining('M6'), findsNothing);

        await tester.tap(
          find.byKey(const ValueKey('export-destination-clipboard')),
        );
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const ValueKey('export-submit')));
        await tester.pumpAndSettle();
        expect(find.text(strings.t('exportCopyUnavailable')), findsOneWidget);
        expect(find.textContaining('V1'), findsNothing);
      },
    );

    testWidgets('les messages de la feuille d’export suivent la langue', (
      tester,
    ) async {
      final session = MockSession()..setLanguage('English');
      addTearDown(session.dispose);
      final strings = AppStrings.en;

      await openSheet(tester, session);
      await tester.tap(find.byKey(const ValueKey('export-format-select')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('export-format-pdf')).last);
      await tester.pumpAndSettle();
      expect(
        find.text(strings.format('exportExperimentalWarning', {'name': 'PDF'})),
        findsOneWidget,
      );
      await tester.tap(
        find.byKey(const ValueKey('export-destination-clipboard')),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('export-submit')));
      await tester.pumpAndSettle();
      expect(find.text(strings.t('exportCopyUnavailable')), findsOneWidget);
    });
  });

  group('M9 — recherche locale et options de session', () {
    testWidgets(
      'la recherche d’accueil filtre les récents et ouvre le document',
      (tester) async {
        _configureView(tester, const Size(1000, 900));
        final session = MockSession();
        addTearDown(session.dispose);
        session.createDocument(
          const NewDocumentSpec(
            name: 'Affiche Festival',
            width: 800,
            height: 600,
          ),
        );
        session.createDocument(
          const NewDocumentSpec(name: 'Painted Hills', width: 800, height: 600),
        );

        await tester.pumpWidget(PixelityApp(session: session));
        await tester.pumpAndSettle();

        await tester.tap(find.byKey(const ValueKey('documents-search-button')));
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey('documents-search-field')),
          findsOneWidget,
        );

        await tester.enterText(
          find.byKey(const ValueKey('documents-search-field')),
          'zzz',
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey('documents-search-empty')),
          findsOneWidget,
        );

        await tester.enterText(
          find.byKey(const ValueKey('documents-search-field')),
          'Affiche',
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(
            const ValueKey('documents-search-result-Affiche Festival'),
          ),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('documents-search-result-Painted Hills')),
          findsNothing,
        );

        await tester.tap(
          find.byKey(
            const ValueKey('documents-search-result-Affiche Festival'),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.byType(EditorScreen), findsOneWidget);
        expect(session.document?.name, 'Affiche Festival');
      },
    );

    testWidgets(
      'les préférences lisent les options de session et les mettent à jour',
      (tester) async {
        _configureView(tester, const Size(1000, 1500));
        final session = MockSession();
        addTearDown(session.dispose);
        session.setLanguage('English');
        session.setThemeName('Clair');
        session.setUndoDepth(320);
        session.setInterpolation('Lanczos');
        session.setBrushCursor(false);
        session.toggleRulers();
        session.toggleGrid();
        session.toggleGuides();
        session.toggleSnap();
        session.setToolRailSide('Droite');
        session.setCompactPanels(true);
        session.setWorkspace('Retouche');

        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: SettingsScreen(session: session),
          ),
        );
        await tester.pumpAndSettle();

        expect(_selectedPill(tester, 'Light').selected, isTrue);
        expect(_selectedPill(tester, 'English').selected, isTrue);
        expect(_selectedPill(tester, 'Lanczos').selected, isTrue);
        expect(_selectedPill(tester, 'Right').selected, isTrue);
        expect(_selectedPill(tester, 'Retouche').selected, isTrue);
        expect(_toggleValue(tester, 'Show brush cursor'), isFalse);
        expect(_toggleValue(tester, 'Compact panels'), isTrue);
        expect(_toggleValue(tester, 'Rulers'), isTrue);
        expect(_toggleValue(tester, 'Grid'), isTrue);
        expect(_toggleValue(tester, 'Guides'), isTrue);
        expect(_toggleValue(tester, 'Snap'), isFalse);

        final undoRow = tester.widget<SliderRow>(
          find.byWidgetPredicate(
            (widget) => widget is SliderRow && widget.label == 'Undo depth',
          ),
        );
        expect(undoRow.value, 320);
        expect(undoRow.display, '320 states');

        await tester.tap(find.text('Dark'));
        await tester.pumpAndSettle();
        expect(session.themeName, 'Sombre');

        await tester.tap(find.text('Français'));
        await tester.pumpAndSettle();
        expect(session.language, 'Français');
        expect(find.text('Préférences'), findsOneWidget);
      },
    );

    testWidgets('le thème choisi pilote le thème Material de l’application', (
      tester,
    ) async {
      _configureView(tester, const Size(1000, 900));
      final session = MockSession();
      addTearDown(session.dispose);

      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();
      expect(
        Theme.of(tester.element(find.byType(DocumentsScreen))).brightness,
        Brightness.dark,
      );

      session.setThemeName('Clair');
      await tester.pumpAndSettle();
      expect(
        tester.widget<MaterialApp>(find.byType(MaterialApp)).themeMode,
        ThemeMode.light,
      );
      expect(
        Theme.of(tester.element(find.byType(DocumentsScreen))).brightness,
        Brightness.light,
      );

      session.setThemeName('Système');
      await tester.pumpAndSettle();
      expect(
        tester.widget<MaterialApp>(find.byType(MaterialApp)).themeMode,
        ThemeMode.system,
      );

      await tester.tap(find.byTooltip('Préférences'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Sombre'));
      await tester.pumpAndSettle();
      expect(session.themeName, 'Sombre');
      expect(
        tester.widget<MaterialApp>(find.byType(MaterialApp)).themeMode,
        ThemeMode.dark,
      );
    });

    testWidgets(
      'les textes de l’à-propos et du pied de page suivent la langue',
      (tester) async {
        _configureView(tester, const Size(1000, 1400));
        final session = MockSession()..setLanguage('English');
        addTearDown(session.dispose);

        await tester.pumpWidget(PixelityApp(session: session));
        await tester.pumpAndSettle();
        expect(
          find.textContaining('Interface powered by a local session.'),
          findsOneWidget,
        );
        expect(find.textContaining('M1 alimentée'), findsNothing);

        await tester.tap(find.byTooltip('Preferences'));
        await tester.pumpAndSettle();
        final card = find.byKey(const ValueKey('settings-about-card'));
        await tester.scrollUntilVisible(
          card,
          300,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();
        expect(
          find.text('$appVersion · Rust engine · wgpu GPU enabled by default'),
          findsOneWidget,
        );
        expect(find.text('Renderer'), findsOneWidget);
        expect(find.text('Engine'), findsOneWidget);
      },
    );
  });
}
