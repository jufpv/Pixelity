import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/app.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

void _configureView(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

void main() {
  testWidgets('smoke golden : rendu déterministe non vide de l’éditeur', (
    tester,
  ) async {
    _configureView(tester, const Size(430, 900));
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectTool('hand');
    session.selectLayer('l-bg');

    const boundaryKey = ValueKey('m9-render-boundary');
    await tester.pumpWidget(
      RepaintBoundary(
        key: boundaryKey,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);

    final boundary = tester.renderObject<RenderRepaintBoundary>(
      find.byKey(boundaryKey),
    );
    final bytes = await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 1);
      expect(image.width, 430);
      expect(image.height, 900);
      final data = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
      image.dispose();
      return data;
    });
    expect(bytes, isNotNull);
    final data = bytes!.buffer.asUint8List();
    expect(data.length, 430 * 900 * 4);

    // Le rendu ne doit pas être un aplat vide : on échantillonne plusieurs
    // pixels et on vérifie qu'il existe des variations de luminance.
    var minLum = 255;
    var maxLum = 0;
    for (var i = 0; i < data.length; i += 4 * 997) {
      final lum = (data[i] + data[i + 1] + data[i + 2]) ~/ 3;
      if (data[i + 3] > 0) {
        if (lum < minLum) minLum = lum;
        if (lum > maxLum) maxLum = lum;
      }
    }
    expect(data.any((value) => value != 0), isTrue);
    expect(maxLum - minLum, greaterThan(8));
  });

  testWidgets('smoke : l’application démarre en FR, EN et ES sans exception', (
    tester,
  ) async {
    for (final language in const ['Français', 'English', 'Español']) {
      _configureView(tester, const Size(844, 390));
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('hand');
      session.selectLayer('l-bg');
      session.setLanguage(language);

      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull, reason: 'accueil $language');

      final expected = switch (language) {
        'English' => 'Recent',
        'Español' => 'Recientes',
        _ => 'Récents',
      };
      expect(find.text(expected), findsOneWidget);

      await tester.pumpWidget(
        MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull, reason: 'éditeur $language');
    }
  });
}
