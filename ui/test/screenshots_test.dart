import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:pixelity/app.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/color_picker.dart';

/// Génère les captures d'écran de documentation.
///
///   PIXELITY_SCREENSHOTS=1 flutter test --update-goldens test/screenshots_test.dart
///
/// Les images sont écrites dans docs/screenshots/. Ce sont des rendus de notre
/// interface, produits par notre code : ils peuvent être versionnés.
void main() {
  final enabled = Platform.environment['PIXELITY_SCREENSHOTS'] == '1';

  setUpAll(_loadFonts);

  testWidgets('accueil', (tester) async {
    await _configure(tester, const Size(430, 900));
    final session = MockSession();
    await _pump(tester, PixelityApp(session: session));
    await _capture(tester, '01-accueil.png');
  }, skip: !enabled);

  testWidgets('éditeur — tablette / large', (tester) async {
    await _configure(tester, const Size(1360, 860));
    final session = MockSession();
    await _pump(
      tester,
      MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();
    await _capture(tester, '02-editeur-large.png');
  }, skip: !enabled);

  testWidgets('éditeur — téléphone', (tester) async {
    await _configure(tester, const Size(430, 900));
    final session = MockSession();
    await _pump(
      tester,
      MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await _capture(tester, '03-editeur-phone.png');
  }, skip: !enabled);

  testWidgets('panneau réglages', (tester) async {
    await _configure(tester, const Size(430, 900));
    final session = MockSession();
    await _pump(
      tester,
      MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
    await tester.pumpAndSettle();
    await _capture(tester, '04-reglages.png');
  }, skip: !enabled);

  testWidgets('panneau effets', (tester) async {
    await _configure(tester, const Size(430, 900));
    final session = MockSession();
    await _pump(
      tester,
      MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('rail-panel-Effets')));
    await tester.pumpAndSettle();
    await _capture(tester, '05-effets.png');
  }, skip: !enabled);

  testWidgets('sélecteur de couleur', (tester) async {
    await _configure(tester, const Size(430, 900));
    await _pump(
      tester,
      MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: buildTheme(),
        home: Scaffold(
          body: ColorPicker(
            title: 'Couleur',
            initialColor: 0xFFF2E6D8,
            onChanged: (_) {},
          ),
        ),
      ),
    );
    await _capture(tester, '06-couleur.png');
  }, skip: !enabled);
}

final _boundaryKey = GlobalKey();

Future<void> _configure(WidgetTester tester, Size size) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

Future<void> _pump(WidgetTester tester, Widget child) async {
  await tester.pumpWidget(RepaintBoundary(key: _boundaryKey, child: child));
  await tester.pumpAndSettle();
}

Future<void> _capture(WidgetTester tester, String name) async {
  await expectLater(
    find.byKey(_boundaryKey),
    matchesGoldenFile('../../docs/screenshots/$name'),
  );
}

Future<void> _loadFonts() async {
  Future<void> load(String family, String path) async {
    final file = File(path);
    if (!file.existsSync()) return;
    final bytes = file.readAsBytesSync();
    final loader = FontLoader(family)
      ..addFont(Future.value(ByteData.view(bytes.buffer)));
    await loader.load();
  }

  // Police embarquée dans l'application (déclarée dans pubspec.yaml).
  for (final asset in [
    'assets/fonts/Inter-Regular.ttf',
    'assets/fonts/Inter-Medium.ttf',
    'assets/fonts/Inter-SemiBold.ttf',
    'assets/fonts/Inter-Bold.ttf',
  ]) {
    try {
      final data = await rootBundle.load(asset);
      final loader = FontLoader('Inter')..addFont(Future.value(data));
      await loader.load();
    } catch (_) {
      // ignore : la police déclarée sera chargée par le binding de test
    }
  }

  // Police d'icônes fournie par le SDK Flutter.
  final execDir = File(Platform.resolvedExecutable).parent;
  final candidates = [
    '${execDir.parent.parent.parent.path}/cache/artifacts/material_fonts/MaterialIcons-Regular.otf',
    '/opt/homebrew/share/flutter/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf',
  ];
  for (final c in candidates) {
    await load('MaterialIcons', c);
  }
}
