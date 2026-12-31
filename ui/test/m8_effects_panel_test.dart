import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/choice_pill.dart';
import 'package:pixelity/core/floating_card.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/effects_panel.dart';
import 'package:material_ui/material_ui.dart';

Future<MockSession> _pumpPanel(
  WidgetTester tester, {
  Size size = const Size(480, 1400),
  VoidCallback? onClose,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
  final session = MockSession();
  addTearDown(session.dispose);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: Scaffold(
        body: EffectsPanel(session: session, onClose: onClose),
      ),
    ),
  );
  await tester.pumpAndSettle();
  return session;
}

Future<void> _tapCategory(WidgetTester tester, String category) async {
  final chip = find.widgetWithText(ChoiceChip, category);
  final scrollable = find.descendant(
    of: find.byType(ChoicePillScroller),
    matching: find.byType(Scrollable),
  );
  if (chip.evaluate().isEmpty) {
    // Revenir au début de la rangée horizontale puis avancer jusqu'à la
    // pilule demandée (ListView.builder ne construit que les éléments visibles).
    tester.state<ScrollableState>(scrollable).position.jumpTo(0);
    await tester.pumpAndSettle();
  }
  var steps = 0;
  while (chip.evaluate().isEmpty && steps < 20) {
    await tester.drag(find.byType(ChoicePillScroller), const Offset(-150, 0));
    await tester.pumpAndSettle();
    steps++;
  }
  expect(chip, findsOneWidget, reason: 'pilule de catégorie "$category"');
  await tester.ensureVisible(chip);
  await tester.pumpAndSettle();
  await tester.tap(chip);
  await tester.pump();
}

Slider _slider(WidgetTester tester, String owner, String controlId) {
  final finder = find.descendant(
    of: find.byKey(ValueKey('control-slider-$owner-$controlId')),
    matching: find.byType(Slider),
  );
  expect(finder, findsOneWidget, reason: 'curseur $owner/$controlId absent');
  return tester.widget<Slider>(finder);
}

String _searchText(WidgetTester tester) {
  final editable = find.descendant(
    of: find.byType(TextField),
    matching: find.byType(EditableText),
  );
  return tester.widget<EditableText>(editable).controller.text;
}

void main() {
  test('le catalogue expose 31 effets répartis en 9 catégories valides', () {
    expect(catalog.effects, hasLength(31));
    expect(catalog.effects.map((effect) => effect.id).toSet(), hasLength(31));
    expect(
      catalog.effects.map((effect) => effect.category).toSet(),
      hasLength(9),
    );

    for (final effect in catalog.effects) {
      expect(effect.id, isNotEmpty);
      expect(effect.name, isNotEmpty);
      expect(effect.category, isNotEmpty);
      expect(effect.controls, isNotEmpty, reason: effect.id);
      final controlIds = <String>{};
      for (final control in effect.controls) {
        expect(controlIds.add(control.id), isTrue, reason: effect.id);
        expect(control.label, isNotEmpty);
        switch (control.kind) {
          case ControlKind.slider:
            expect(control.min, lessThan(control.max), reason: effect.id);
            expect(control.step, greaterThan(0), reason: effect.id);
            final value = control.defaultValue.toDouble();
            expect(
              value,
              inInclusiveRange(control.min, control.max),
              reason: '${effect.id}/${control.id}',
            );
          case ControlKind.choice:
            expect(control.options.length, greaterThanOrEqualTo(2));
            expect(control.options.toSet().length, control.options.length);
            if (control.defaultChoice.isNotEmpty) {
              expect(control.options, contains(control.defaultChoice));
            }
          case ControlKind.toggle:
            expect(control.defaultValue, anyOf(0, 1));
          case ControlKind.color:
            expect(control.defaultValue, greaterThanOrEqualTo(0));
          case ControlKind.action:
            break;
        }
      }
    }
  });

  test('les choix du catalogue exposent un defaultChoice explicite', () {
    final session = MockSession();
    addTearDown(session.dispose);
    final gaussianQuality = catalog.effects
        .firstWhere((effect) => effect.id == 'gaussian')
        .controls
        .firstWhere((control) => control.id == 'quality');
    expect(gaussianQuality.defaultChoice, 'Normale');
    expect(session.choiceValue('effect:gaussian', gaussianQuality), 'Normale');

    final patchMode = catalog
        .toolById('patch')!
        .options
        .firstWhere((control) => control.id == 'mode');
    expect(patchMode.defaultChoice, 'Réparation');
    expect(session.choiceValue('tool:patch', patchMode), 'Réparation');
  });

  testWidgets(
    'ouverture et fermeture du panneau Effets depuis la pilule des outils images',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-panel-Effets')));
      await tester.pumpAndSettle();

      final panel = find.byType(EffectsPanel);
      expect(panel, findsOneWidget);
      // Le panneau Photo s'ouvre dans le panneau Propriétés, plus en fenêtre
      // flottante.
      expect(
        find.byKey(const ValueKey('photo-panel-sheet-Effets')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('editor-panel-left')), findsNothing);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('layers-bottom-properties-content')),
          matching: panel,
        ),
        findsOneWidget,
      );
      final card = tester.widget<FloatingCard>(
        find.byKey(const ValueKey('photo-panel-Effets')),
      );
      expect(card.embedded, isTrue);
      final layersPanelRect = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );
      final cardRect = tester.getRect(
        find.byKey(const ValueKey('photo-panel-Effets')),
      );
      expect(cardRect.right, lessThanOrEqualTo(layersPanelRect.right + 0.5));
      expect(cardRect.bottom, lessThanOrEqualTo(layersPanelRect.bottom));
      expect(
        find.descendant(of: panel, matching: find.text('Effets')),
        findsOneWidget,
      );
      expect(find.text('31 effets · 9 catégories'), findsOneWidget);
      expect(find.text('Rechercher un effet'), findsOneWidget);
      expect(
        tester
            .widget<ChoiceChip>(find.widgetWithText(ChoiceChip, 'Toutes'))
            .selected,
        isTrue,
      );
      expect(find.text('Flou gaussien'), findsOneWidget);

      // Second appui sur la pilule : le panneau se referme.
      await tester.tap(find.byKey(const ValueKey('rail-panel-Effets')));
      await tester.pumpAndSettle();
      expect(find.byType(EffectsPanel), findsNothing);

      // Réouverture puis fermeture par la croix de l'en-tête.
      await tester.tap(find.byKey(const ValueKey('rail-panel-Effets')));
      await tester.pumpAndSettle();
      expect(find.byType(EffectsPanel), findsOneWidget);
      await tester.tap(
        find.descendant(
          of: find.byType(EffectsPanel),
          matching: find.byTooltip('Fermer'),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.byType(EffectsPanel), findsNothing);
    },
  );

  testWidgets('recherche, catégories et état vide du navigateur d\'effets', (
    tester,
  ) async {
    await _pumpPanel(tester, size: const Size(480, 1000));
    final search = find.byType(TextField);

    // Recherche par nom, insensible à la casse.
    await tester.enterText(search, 'flou');
    await tester.pump();
    expect(find.text('Flou gaussien'), findsOneWidget);
    expect(find.text('Flou de mouvement'), findsOneWidget);
    expect(find.text('Bokeh'), findsNothing);

    await tester.enterText(search, 'FLOU');
    await tester.pump();
    expect(find.text('Flou gaussien'), findsOneWidget);
    expect(find.text('Vintage'), findsNothing);

    // Aucun résultat.
    await tester.enterText(search, 'introuvable');
    await tester.pump();
    expect(find.text('Aucun effet'), findsOneWidget);

    // Catégorie Flou sans recherche.
    await tester.enterText(search, '');
    await tester.pump();
    await _tapCategory(tester, 'Flou');
    expect(
      tester
          .widget<ChoiceChip>(find.widgetWithText(ChoiceChip, 'Flou'))
          .selected,
      isTrue,
    );
    expect(find.text('Flou gaussien'), findsOneWidget);
    expect(find.text('Bokeh'), findsOneWidget);
    expect(find.text("Flou d'objectif"), findsOneWidget);
    expect(find.text('Vintage'), findsNothing);

    // Recherche et catégorie se combinent en ET.
    await tester.enterText(search, 'bokeh');
    await tester.pump();
    expect(find.text('Bokeh'), findsOneWidget);
    expect(find.text('Flou gaussien'), findsNothing);

    await tester.enterText(search, 'vintage');
    await tester.pump();
    expect(find.text('Aucun effet'), findsOneWidget);

    // Retour à toutes les catégories : Vintage redevient trouvable.
    await tester.enterText(search, '');
    await tester.pump();
    await _tapCategory(tester, 'Toutes');
    await tester.enterText(search, 'vintage');
    await tester.pump();
    expect(find.text('Vintage'), findsOneWidget);

    // Catégorie tardive accessible par défilement horizontal des pilules.
    await tester.enterText(search, '');
    await tester.pump();
    await _tapCategory(tester, 'Générateurs');
    expect(find.text('Nuages'), findsOneWidget);
    expect(find.text('Bruit'), findsOneWidget);
    expect(find.text('Vintage'), findsNothing);
  });

  testWidgets('recherche insensible à la casse et aux accents', (tester) async {
    await _pumpPanel(tester, size: const Size(480, 1000));
    final search = find.byType(TextField);

    // Sans accent, le nom « Sépia » est trouvé.
    await tester.enterText(search, 'sepia');
    await tester.pump();
    expect(find.text('Sépia'), findsOneWidget);
    expect(find.text('Aucun effet'), findsNothing);

    // Casse et accents sont ignorés dans les deux sens.
    await tester.enterText(search, 'SÉPIA');
    await tester.pump();
    expect(find.text('Sépia'), findsOneWidget);
    expect(find.text('Aucun effet'), findsNothing);

    await tester.enterText(search, 'SEPIA');
    await tester.pump();
    expect(find.text('Sépia'), findsOneWidget);

    // Un autre nom accentué est trouvé sans accent.
    await tester.enterText(search, 'deplacement');
    await tester.pump();
    expect(find.text('Déplacement'), findsOneWidget);
  });

  testWidgets(
    'le champ de recherche conserve son texte et son focus pendant le filtrage',
    (tester) async {
      await _pumpPanel(tester, size: const Size(480, 1000));
      final search = find.byKey(const ValueKey('effects-search-field'));
      final editable = find.descendant(
        of: search,
        matching: find.byType(EditableText),
      );

      await tester.tap(search);
      await tester.pump();
      expect(tester.widget<EditableText>(editable).focusNode.hasFocus, isTrue);

      await tester.enterText(search, 'sepia');
      await tester.pump();
      expect(find.text('Sépia'), findsOneWidget);
      expect(_searchText(tester), 'sepia');
      expect(
        tester.widget<EditableText>(editable).focusNode.hasFocus,
        isTrue,
        reason: 'le champ garde le focus pendant la frappe',
      );

      // La croix visible efface à la fois le champ et le filtre.
      await tester.tap(find.byTooltip('Effacer la recherche'));
      await tester.pump();
      expect(_searchText(tester), isEmpty);
      expect(find.text('Flou gaussien'), findsOneWidget);
    },
  );

  testWidgets(
    'sélection d\'un effet, édition des contrôles, réinitialisation et retour',
    (tester) async {
      final session = await _pumpPanel(tester, onClose: () {});
      await tester.tap(find.text('Flou gaussien'));
      await tester.pumpAndSettle();

      // En-tête de détail.
      expect(find.text('Flou gaussien'), findsOneWidget);
      expect(find.text('Flou'), findsOneWidget);
      expect(find.byTooltip('Retour'), findsOneWidget);
      expect(find.text('NON DESTRUCTIF'), findsOneWidget);
      expect(
        find.text(
          'Aperçu en direct du viewport · appliqué comme effet non destructif',
        ),
        findsOneWidget,
      );

      // Contrôles propres à l'effet et options communes.
      for (final key in const [
        'control-slider-effect:gaussian-radius',
        'control-choice-effect:gaussian-quality',
        'control-slider-effectMeta:gaussian-opacity',
        'control-choice-effectMeta:gaussian-blend',
        'control-toggle-effectMeta:gaussian-mask',
      ]) {
        expect(find.byKey(ValueKey(key)), findsOneWidget, reason: key);
      }

      final gaussian = catalog.effects.firstWhere((e) => e.id == 'gaussian');
      final radius = gaussian.controls.firstWhere((c) => c.id == 'radius');
      final quality = gaussian.controls.firstWhere((c) => c.id == 'quality');

      _slider(tester, 'effect:gaussian', 'radius').onChanged!(36);
      await tester.pump();
      expect(session.numberValue('effect:gaussian', radius), closeTo(36, 1e-9));

      await tester.tap(find.widgetWithText(ChoiceChip, 'Haute'));
      await tester.pump();
      expect(session.choiceValue('effect:gaussian', quality), 'Haute');

      // Réinitialiser ramène les contrôles de l'effet à leurs défauts.
      await tester.tap(find.text('Réinitialiser'));
      await tester.pumpAndSettle();
      expect(
        session.numberValue('effect:gaussian', radius),
        closeTo(radius.defaultValue, 1e-9),
      );
      expect(
        session.choiceValue('effect:gaussian', quality),
        quality.defaultChoice,
      );

      // Retour au navigateur sans appliquer.
      await tester.tap(find.byTooltip('Retour'));
      await tester.pumpAndSettle();
      expect(find.text('31 effets · 9 catégories'), findsOneWidget);
      expect(find.text('Flou gaussien'), findsOneWidget);
      final historyBefore = session.history.length;

      // Sélection puis application : entrée d'historique, toast, retour liste.
      await tester.tap(find.text('Flou gaussien'));
      await tester.pumpAndSettle();
      _slider(tester, 'effect:gaussian', 'radius').onChanged!(24);
      await tester.pump();
      await tester.tap(find.text('Appliquer'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));

      expect(session.history.length, historyBefore + 1);
      expect(session.history.last.label, 'Effet — Flou gaussien');
      expect(session.history.last.icon, Icons.auto_awesome);
      expect(
        find.text('Effet « Flou gaussien » ajouté au calque actif'),
        findsOneWidget,
      );
      expect(find.text('31 effets · 9 catégories'), findsOneWidget);

      // Laisse le toast expirer pour ne pas laisser de minuteur en attente.
      await tester.pump(const Duration(seconds: 4));
      await tester.pumpAndSettle();
    },
  );

  testWidgets(
    'Réinitialiser remet aussi les options communes (effectMeta) à zéro',
    (tester) async {
      final session = await _pumpPanel(tester);
      await tester.tap(find.text('Flou gaussien'));
      await tester.pumpAndSettle();

      final gaussian = catalog.effects.firstWhere((e) => e.id == 'gaussian');
      final radius = gaussian.controls.firstWhere((c) => c.id == 'radius');
      final opacity = const ControlSpec(
        id: 'opacity',
        label: 'Opacité',
        kind: ControlKind.slider,
        min: 0,
        max: 1,
        defaultValue: 1,
        step: 0.01,
        unit: '%',
      );
      final mask = const ControlSpec(
        id: 'mask',
        label: 'Limiter au masque du calque',
        kind: ControlKind.toggle,
        defaultValue: 1,
      );

      _slider(tester, 'effect:gaussian', 'radius').onChanged!(30);
      await tester.pump();
      _slider(tester, 'effectMeta:gaussian', 'opacity').onChanged!(0.4);
      await tester.pump();
      final maskToggle = find.byKey(
        const ValueKey('control-toggle-effectMeta:gaussian-mask'),
      );
      await tester.ensureVisible(maskToggle);
      await tester.pumpAndSettle();
      await tester.tap(maskToggle);
      await tester.pump();
      expect(
        session.numberValue('effectMeta:gaussian', opacity),
        closeTo(0.4, 1e-9),
      );
      expect(session.numberValue('effectMeta:gaussian', mask), 0);

      await tester.tap(find.text('Réinitialiser'));
      await tester.pumpAndSettle();

      // Les contrôles de l'effet et les options communes sont réinitialisés.
      expect(
        session.numberValue('effect:gaussian', radius),
        closeTo(radius.defaultValue, 1e-9),
      );
      // …ainsi que les options communes (propriétaire effectMeta:*).
      expect(
        session.numberValue('effectMeta:gaussian', opacity),
        closeTo(1, 1e-9),
      );
      expect(session.numberValue('effectMeta:gaussian', mask), 1);
    },
  );

  testWidgets(
    'après application depuis une recherche, le champ et le filtre sont réinitialisés',
    (tester) async {
      final session = await _pumpPanel(tester, size: const Size(480, 1000));
      final search = find.byType(TextField);
      await tester.enterText(search, 'gaussien');
      await tester.pump();
      expect(find.text('Flou gaussien'), findsOneWidget);
      expect(find.text('Bokeh'), findsNothing);

      await tester.tap(find.text('Flou gaussien'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Appliquer'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));

      // L'application a bien ajouté l'entrée d'historique et l'instance.
      expect(session.history.last.label, 'Effet — Flou gaussien');
      expect(_searchText(tester), isEmpty);
      expect(session.selectedLayer!.effects, hasLength(1));
      expect(session.selectedLayer!.effects.single.effectId, 'gaussian');
      expect(
        tester
            .widget<ChoiceChip>(find.widgetWithText(ChoiceChip, 'Toutes'))
            .selected,
        isTrue,
      );
      expect(find.text('Flou gaussien'), findsWidgets);
      expect(find.text('Bokeh'), findsOneWidget);

      await tester.pump(const Duration(seconds: 4));
      await tester.pumpAndSettle();
    },
  );

  testWidgets(
    'le retour depuis le détail réinitialise aussi le champ et le filtre',
    (tester) async {
      await _pumpPanel(tester, size: const Size(480, 1000));
      final search = find.byType(TextField);
      await tester.enterText(search, 'gaussien');
      await tester.pump();
      expect(find.text('Flou gaussien'), findsOneWidget);
      expect(find.text('Bokeh'), findsNothing);

      await tester.tap(find.text('Flou gaussien'));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Retour'));
      await tester.pumpAndSettle();

      expect(_searchText(tester), isEmpty);
      expect(find.text('Flou gaussien'), findsOneWidget);
      expect(find.text('Bokeh'), findsOneWidget);
    },
  );
}
