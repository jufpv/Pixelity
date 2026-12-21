import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/style_panel.dart';
import 'package:pixelity/features/editor/panels/text_panel.dart';
import 'package:material_ui/material_ui.dart';

Future<void> _pumpPanel(
  WidgetTester tester,
  Widget child, {
  Size size = const Size(480, 1700),
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: Scaffold(body: child),
    ),
  );
  await tester.pumpAndSettle();
}

Future<void> _pumpEditor(WidgetTester tester, MockSession session) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(900, 1300);
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await tester.pumpAndSettle();
}

Slider _sliderFor(WidgetTester tester, String key) {
  final finder = find.descendant(
    of: find.byKey(ValueKey(key)),
    matching: find.byType(Slider),
  );
  expect(finder, findsOneWidget, reason: 'curseur $key introuvable');
  return tester.widget<Slider>(finder);
}

Future<void> _setSlider(WidgetTester tester, String key, double value) async {
  final slider = _sliderFor(tester, key);
  slider.onChanged!(value);
  await tester.pump();
}

Future<void> _tapVisible(WidgetTester tester, Finder finder) async {
  await tester.ensureVisible(finder);
  await tester.pumpAndSettle();
  await tester.tap(finder);
  await tester.pumpAndSettle();
}

void main() {
  testWidgets('la pillule texte expose uniquement Texte et Texte sur tracé', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-title');

    await _pumpEditor(tester, session);
    final textPill = find.byKey(const ValueKey('rail-pill-text-tools'));
    expect(textPill, findsOneWidget);
    expect(find.byKey(const ValueKey('rail-panel-Texte')), findsNothing);
    expect(
      find.descendant(of: textPill, matching: find.byType(PillButton)),
      findsOneWidget,
    );
    expect(
      find.descendant(
        of: textPill,
        matching: find.byKey(const ValueKey('rail-tool-text')),
      ),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('rail-tool-pathText')), findsNothing);
    await tester.tap(find.byKey(const ValueKey('rail-tool-text')));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('bottom-pill-text-mode')), findsOneWidget);
    expect(find.byKey(const ValueKey('text-mode-Texte')), findsOneWidget);
    expect(
      find.byKey(const ValueKey('text-mode-Texte sur tracé')),
      findsOneWidget,
    );
    await tester.tap(find.byKey(const ValueKey('text-edit-button')));
    await tester.pumpAndSettle();

    expect(find.byType(TextPanel), findsOneWidget);
    final field = find.byKey(const ValueKey('text-content-field'));
    expect(field, findsOneWidget);
    await tester.enterText(field, 'Bonjour');
    await tester.pump();
    expect(session.selectedLayer!.text!.content, 'Bonjour');
    expect(session.history.last.label, contains('Modifier le texte'));

    // La frappe suivante ne réinitialise pas le champ.
    await tester.enterText(field, 'Bonjour le monde');
    await tester.pump();
    expect(session.selectedLayer!.text!.content, 'Bonjour le monde');
    expect(find.text('Bonjour le monde'), findsOneWidget);
  });

  testWidgets('TextPanel : typographie, couleur, position et texte sur tracé', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);
    session.addTextLayer(const TextData(content: 'Bonjour'));
    final textId = session.selectedLayer!.id;
    session.addVectorLayer(const VectorData(), name: 'Cercle');
    final vectorId = session.selectedLayer!.id;
    session.selectLayer(textId);

    await _pumpPanel(tester, TextPanel(session: session));

    // Contenu
    final field = find.byKey(const ValueKey('text-content-field'));
    await tester.enterText(field, 'Titre');
    await tester.pump();
    expect(session.selectedLayer!.text!.content, 'Titre');

    // Recherche de police
    final fontSearch = find.byKey(const ValueKey('text-font-search'));
    await tester.enterText(fontSearch, 'jetbrains');
    await tester.pump();
    expect(find.text('JetBrains Mono'), findsOneWidget);
    expect(find.text('Roboto'), findsNothing);
    await tester.enterText(fontSearch, '');
    await tester.pump();

    // Police
    await _tapVisible(tester, find.text('Roboto'));
    expect(session.selectedLayer!.text!.fontFamily, 'Roboto');

    // Corps
    await _setSlider(tester, 'text-font-size', 72);
    expect(session.selectedLayer!.text!.fontSize, 72);

    // Graisse
    await _tapVisible(tester, find.text('Bold 700'));
    expect(session.selectedLayer!.text!.fontWeight, 700);

    // Alignement
    await _tapVisible(tester, find.text('Centré'));
    expect(session.selectedLayer!.text!.align, 'center');

    // Interlettrage et interligne
    await _setSlider(tester, 'text-tracking', 0.1);
    expect(session.selectedLayer!.text!.tracking, closeTo(0.1, 1e-9));
    await _setSlider(tester, 'text-line-height', 1.5);
    expect(session.selectedLayer!.text!.lineHeight, closeTo(1.5, 1e-9));

    // Ligatures
    expect(session.selectedLayer!.text!.ligatures, isTrue);
    await _tapVisible(tester, find.byKey(const ValueKey('text-ligatures')));
    expect(session.selectedLayer!.text!.ligatures, isFalse);

    // Couleur
    await _tapVisible(
      tester,
      find.byKey(const ValueKey('text-color-${0xFFE4572E}')),
    );
    expect(session.selectedLayer!.text!.colorArgb, 0xFFE4572E);

    // Position
    await _setSlider(tester, 'text-pos-x', 120);
    await _setSlider(tester, 'text-pos-y', 240);
    expect(session.selectedLayer!.text!.x, 120);
    expect(session.selectedLayer!.text!.y, 240);

    // Texte sur tracé
    await _tapVisible(tester, find.text('Cercle'));
    expect(session.selectedLayer!.text!.pathLayerId, vectorId);
    await _setSlider(tester, 'text-path-offset', 0.25);
    expect(session.selectedLayer!.text!.pathOffset, closeTo(0.25, 1e-9));
    await _setSlider(tester, 'text-path-spacing', 0.1);
    expect(session.selectedLayer!.text!.pathSpacing, closeTo(0.1, 1e-9));
    await _tapVisible(tester, find.byKey(const ValueKey('text-path-flip')));
    expect(session.selectedLayer!.text!.pathFlip, isTrue);

    await _tapVisible(tester, find.byKey(const ValueKey('text-path-detach')));
    expect(session.selectedLayer!.text!.pathLayerId, isNull);

    // Convertir en contour
    await _tapVisible(
      tester,
      find.byKey(const ValueKey('text-convert-outline')),
    );
    final converted = session.layers.firstWhere((l) => l.id == textId);
    expect(converted.kind, LayerKind.vector);
    expect(converted.vector, isNotNull);
    expect(find.text('Texte converti en contour vectoriel'), findsOneWidget);
  });

  testWidgets(
    'StylePanel : contour, ombres et remplissages sur calque vectoriel',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);
      session.addVectorLayer(const VectorData(), name: 'Forme');
      final id = session.selectedLayer!.id;

      await _pumpPanel(tester, StylePanel(session: session));
      expect(find.text('Style non destructif'), findsOneWidget);

      // Contour
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-stroke-toggle')),
      );
      expect(
        session.layers.firstWhere((l) => l.id == id).styles?.stroke,
        isNotNull,
      );
      await _setSlider(tester, 'style-stroke-width', 6);
      expect(session.selectedLayer!.styles!.stroke!.width, 6);
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-stroke-color-${0xFF2DD4BF}')),
      );
      expect(session.selectedLayer!.styles!.stroke!.colorArgb, 0xFF2DD4BF);
      await _tapVisible(tester, find.text('Intérieur'));
      expect(session.selectedLayer!.styles!.stroke!.position, 'inside');

      // Ombres portées
      await _tapVisible(tester, find.byKey(const ValueKey('style-shadow-add')));
      await _tapVisible(tester, find.byKey(const ValueKey('style-shadow-add')));
      expect(session.selectedLayer!.styles!.shadows, hasLength(2));
      expect(session.selectedLayer!.styles!.shadows[1].colorArgb, 0x80000000);
      expect(session.selectedLayer!.styles!.shadows[1].offsetY, 4);
      expect(session.selectedLayer!.styles!.shadows[1].blur, 8);

      // La dernière ombre ajoutée est sélectionnée.
      await _setSlider(tester, 'style-shadow-offset-x', 12);
      expect(session.selectedLayer!.styles!.shadows[1].offsetX, 12);
      await _setSlider(tester, 'style-shadow-blur', 20);
      expect(session.selectedLayer!.styles!.shadows[1].blur, 20);
      await _setSlider(tester, 'style-shadow-spread', 5);
      expect(session.selectedLayer!.styles!.shadows[1].spread, 5);
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-shadow-color-${0xFFE4572E}')),
      );
      expect(
        session.selectedLayer!.styles!.shadows[1].colorArgb,
        (0xFFE4572E & 0x00FFFFFF) | 0x80000000,
      );

      // Supprimer la seconde ombre
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-shadow-delete-1')),
      );
      expect(session.selectedLayer!.styles!.shadows, hasLength(1));

      // Remplissage couleur
      await _tapVisible(tester, find.text('Couleur'));
      expect(session.selectedLayer!.styles!.fill!.kind, 'solid');
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-fill-color-${0xFFF0C808}')),
      );
      expect(session.selectedLayer!.styles!.fill!.colorArgb, 0xFFF0C808);

      // Dégradé linéaire
      await _tapVisible(tester, find.text('Dégradé linéaire'));
      var fill = session.selectedLayer!.styles!.fill!;
      expect(fill.kind, 'linear');
      expect(fill.stops, hasLength(2));
      expect(fill.stops[0].offset, 0);
      expect(fill.stops[1].offset, 1);
      expect(fill.start, isNotNull);
      expect(fill.end, isNotNull);
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-fill-start-${0xFF3F88C5}')),
      );
      expect(
        session.selectedLayer!.styles!.fill!.stops[0].colorArgb,
        0xFF3F88C5,
      );
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-fill-end-${0xFF7BD88F}')),
      );
      expect(
        session.selectedLayer!.styles!.fill!.stops[1].colorArgb,
        0xFF7BD88F,
      );
      final beforeAngle = session.selectedLayer!.styles!.fill!;
      await _setSlider(tester, 'style-fill-angle', 90);
      final afterAngle = session.selectedLayer!.styles!.fill!;
      expect(afterAngle.kind, 'linear');
      expect(afterAngle.end!.x, isNot(closeTo(beforeAngle.end!.x, 1e-6)));

      // Dégradé radial
      await _tapVisible(tester, find.text('Dégradé radial'));
      fill = session.selectedLayer!.styles!.fill!;
      expect(fill.kind, 'radial');
      expect(fill.center, isNotNull);
      expect(fill.radius, 50);
      expect(fill.stops[0].offset, 0);
      expect(fill.stops[1].offset, 1);
      expect(fill.stops[0].colorArgb, 0xFF3F88C5);
      expect(fill.stops[1].colorArgb, 0xFF7BD88F);
      await _setSlider(tester, 'style-fill-center-x', 30);
      await _setSlider(tester, 'style-fill-radius', 80);
      fill = session.selectedLayer!.styles!.fill!;
      expect(fill.center!.x, 30);
      expect(fill.radius, 80);

      // Effacer le style
      await _tapVisible(tester, find.byKey(const ValueKey('style-clear')));
      expect(session.layers.firstWhere((l) => l.id == id).styles, isNull);
      expect(find.text('Style effacé'), findsOneWidget);
    },
  );

  testWidgets('StylePanel : fonctionne aussi sur un calque raster', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-bg');

    await _pumpPanel(tester, StylePanel(session: session));
    await _tapVisible(
      tester,
      find.byKey(const ValueKey('style-stroke-toggle')),
    );
    final raster = session.layers.firstWhere((l) => l.id == 'l-bg');
    expect(raster.styles, isNotNull);
    expect(raster.styles!.stroke, isNotNull);

    session.selectLayer('l-cutout');
    await tester.pumpAndSettle();
    // Changement de calque : le panneau resynchronise sur un style vide.
    expect(find.byKey(const ValueKey('style-stroke-width')), findsNothing);
  });
}
