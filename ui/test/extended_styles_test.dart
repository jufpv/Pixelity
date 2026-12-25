import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/panels/style_panel.dart';

import 'support/mock_session.dart';

Future<void> _pumpPanel(
  WidgetTester tester,
  Widget child, {
  Size size = const Size(800, 600),
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(theme: buildTheme(), home: Scaffold(body: child)),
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
  testWidgets(
    'StylePanel : contours multiples, ombre interne, lueurs, biseau et satin',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);
      session.addVectorLayer(const VectorData(), name: 'Forme');
      final id = session.selectedLayer!.id;
      LayerStyleData? current() =>
          session.layers.firstWhere((l) => l.id == id).styles;

      await _pumpPanel(tester, StylePanel(session: session));

      // Contours multiples : ajout puis suppression, les styles restent
      // cohérents (champ historique + liste effective).
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-stroke-toggle')),
      );
      await _tapVisible(tester, find.byKey(const ValueKey('style-stroke-add')));
      var style = current()!;
      expect(style.effectiveStrokes, hasLength(2));
      expect(style.stroke, isNotNull);
      expect(style.strokes, hasLength(2));
      // Le second contour est sélectionné : on édite sa largeur.
      await _setSlider(tester, 'style-stroke-width', 6);
      style = current()!;
      expect(style.effectiveStrokes[1].width, 6);
      expect(style.effectiveStrokes[0].width, 2);
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-stroke-delete-1')),
      );
      style = current()!;
      expect(style.effectiveStrokes, hasLength(1));
      expect(style.stroke!.width, 2);

      // Ombre interne.
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-inner-shadow-toggle')),
      );
      style = current()!;
      expect(style.innerShadows, hasLength(1));
      await _setSlider(tester, 'style-inner-shadow-offset-x', 8);
      await _setSlider(tester, 'style-inner-shadow-offset-y', 6);
      await _setSlider(tester, 'style-inner-shadow-blur', 14);
      await _setSlider(tester, 'style-inner-shadow-spread', 3);
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-inner-shadow-color-${0xFFE4572E}')),
      );
      var inner = current()!.innerShadows.single;
      expect(inner.offsetX, 8);
      expect(inner.offsetY, 6);
      expect(inner.blur, 14);
      expect(inner.spread, 3);
      // L'alpha d'origine de l'ombre est préservé par la palette.
      expect(inner.colorArgb, 0x80E4572E);

      // Lueur externe.
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-outer-glow-toggle')),
      );
      style = current()!;
      expect(style.outerGlow, isNotNull);
      await _setSlider(tester, 'style-outer-glow-blur', 22);
      await _setSlider(tester, 'style-outer-glow-spread', 5);
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-outer-glow-color-${0xFF2DD4BF}')),
      );
      var glow = current()!.outerGlow!;
      expect(glow.blur, 22);
      expect(glow.spread, 5);
      expect(glow.colorArgb, 0xFF2DD4BF);

      // Lueur interne.
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-inner-glow-toggle')),
      );
      await _setSlider(tester, 'style-inner-glow-blur', 16);
      await _setSlider(tester, 'style-inner-glow-spread', -2);
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-inner-glow-color-${0xFF7BD88F}')),
      );
      glow = current()!.innerGlow!;
      expect(glow.blur, 16);
      expect(glow.spread, -2);
      expect(glow.colorArgb, 0xFF7BD88F);

      // Biseau.
      await _tapVisible(tester, find.byKey(const ValueKey('style-bevel-toggle')));
      style = current()!;
      expect(style.bevel, isNotNull);
      await _setSlider(tester, 'style-bevel-size', 12);
      await _setSlider(tester, 'style-bevel-angle', 90);
      await _setSlider(tester, 'style-bevel-altitude', 30);
      await _setSlider(tester, 'style-bevel-soften', 4);
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-bevel-highlight-${0xFF2DD4BF}')),
      );
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-bevel-shadow-${0xFFE4572E}')),
      );
      final bevel = current()!.bevel!;
      expect(bevel.size, 12);
      expect(bevel.angleDegrees, 90);
      expect(bevel.altitude, 30);
      expect(bevel.soften, 4);
      expect(bevel.highlightColorArgb, 0xFF2DD4BF);
      expect(bevel.shadowColorArgb, 0xFFE4572E);

      // Satin.
      await _tapVisible(tester, find.byKey(const ValueKey('style-satin-toggle')));
      style = current()!;
      expect(style.satin, isNotNull);
      await _setSlider(tester, 'style-satin-angle', 120);
      await _setSlider(tester, 'style-satin-distance', 10);
      await _setSlider(tester, 'style-satin-size', 18);
      await _setSlider(tester, 'style-satin-blur', 6);
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-satin-color-${0xFFF0C808}')),
      );
      final satin = current()!.satin!;
      expect(satin.angleDegrees, 120);
      expect(satin.distance, 10);
      expect(satin.size, 18);
      expect(satin.blur, 6);
      expect(satin.colorArgb, 0xC8F0C808);

      // Toutes les éditions précédentes sont conservées ensemble.
      style = current()!;
      expect(style.effectiveStrokes, hasLength(1));
      expect(style.innerShadows, hasLength(1));
      expect(style.outerGlow, isNotNull);
      expect(style.innerGlow, isNotNull);
      expect(style.bevel, isNotNull);
      expect(style.satin, isNotNull);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'StylePanel : panneau étendu sans débordement en 800×600 et désactivation',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);
      session.addVectorLayer(const VectorData(), name: 'Forme');
      final id = session.selectedLayer!.id;
      LayerStyleData? current() =>
          session.layers.firstWhere((l) => l.id == id).styles;

      await _pumpPanel(
        tester,
        SizedBox(width: 340, height: 560, child: StylePanel(session: session)),
      );
      for (final key in [
        'style-stroke-toggle',
        'style-inner-shadow-toggle',
        'style-outer-glow-toggle',
        'style-inner-glow-toggle',
        'style-bevel-toggle',
        'style-satin-toggle',
      ]) {
        await _tapVisible(tester, find.byKey(ValueKey(key)));
      }
      var style = current()!;
      expect(style.effectiveStrokes, hasLength(1));
      expect(style.innerShadows, hasLength(1));
      expect(style.outerGlow, isNotNull);
      expect(style.innerGlow, isNotNull);
      expect(style.bevel, isNotNull);
      expect(style.satin, isNotNull);
      expect(tester.takeException(), isNull);

      // Désactivation individuelle : les autres effets restent actifs.
      await _tapVisible(
        tester,
        find.byKey(const ValueKey('style-outer-glow-toggle')),
      );
      style = current()!;
      expect(style.outerGlow, isNull);
      expect(style.innerGlow, isNotNull);
      expect(style.bevel, isNotNull);
      expect(style.satin, isNotNull);
      expect(style.innerShadows, hasLength(1));

      // Effacer le style retire aussi les effets étendus.
      await _tapVisible(tester, find.byKey(const ValueKey('style-clear')));
      expect(current(), isNull);
      expect(tester.takeException(), isNull);
    },
  );
}
