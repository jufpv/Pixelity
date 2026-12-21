import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/panels/effects_panel.dart';
import 'package:pixelity/features/editor/panels/layers_panel.dart';
import 'package:material_ui/material_ui.dart';

Future<void> _pump(
  WidgetTester tester,
  Widget child, {
  Size size = const Size(480, 1200),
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

void main() {
  group('MockSession — pile d\'effets', () {
    test(
      'addEffect crée une instance ordonnée et reporte les réglages brouillon',
      () {
        final session = MockSession();
        addTearDown(session.dispose);
        final layer = session.selectedLayer!;
        expect(layer.effects, isEmpty);

        final gaussian = catalog.effectById('gaussian')!;
        final radius = gaussian.controls.firstWhere((c) => c.id == 'radius');
        final quality = gaussian.controls.firstWhere((c) => c.id == 'quality');
        session.setNumber('effect:gaussian', 'radius', 42);
        session.setChoice('effect:gaussian', 'quality', 'Haute');
        session.setNumber('effectMeta:gaussian', 'opacity', 0.6);
        final historyBefore = session.history.length;

        session.addEffect(layer.id, 'gaussian');
        expect(layer.effects, hasLength(1));
        final fx = layer.effects.single;
        expect(fx.effectId, 'gaussian');
        expect(fx.enabled, isTrue);
        expect(session.history.length, historyBefore + 1);
        expect(session.history.last.label, 'Effet — Flou gaussien');
        expect(
          session.numberValue('effect:${fx.id}', radius),
          closeTo(42, 1e-9),
        );
        expect(session.choiceValue('effect:${fx.id}', quality), 'Haute');
        expect(
          session.numberValue(
            'effectMeta:${fx.id}',
            const ControlSpec(
              id: 'opacity',
              label: 'Opacité',
              kind: ControlKind.slider,
              min: 0,
              max: 1,
              defaultValue: 1,
            ),
          ),
          closeTo(0.6, 1e-9),
        );

        // Un effet inconnu est refusé sans modifier la pile ni l'historique.
        final len = session.history.length;
        session.addEffect(layer.id, 'effetDuFutur');
        session.addEffect('calque-absent', 'sepia');
        expect(layer.effects, hasLength(1));
        expect(session.history.length, len);
      },
    );

    test('toggle, move, remove et rastériser + nettoyage des contrôles', () {
      final session = MockSession();
      addTearDown(session.dispose);
      final layer = session.selectedLayer!;
      session.addEffect(layer.id, 'gaussian');
      session.addEffect(layer.id, 'sepia');
      session.addEffect(layer.id, 'glow');
      final ids = layer.effects.map((e) => e.id).toList();
      expect(ids, hasLength(3));

      session.toggleEffect(layer.id, ids[0]);
      expect(layer.effects.first.enabled, isFalse);
      session.toggleEffect(layer.id, ids[0]);
      expect(layer.effects.first.enabled, isTrue);

      session.moveEffect(layer.id, ids[2], -1);
      expect(layer.effects.map((e) => e.id).toList(), [ids[0], ids[2], ids[1]]);
      // Déplacement hors bornes : sans effet.
      session.moveEffect(layer.id, ids[0], -1);
      expect(layer.effects.first.id, ids[0]);

      final sepia = catalog.effectById('sepia')!;
      final intensity = sepia.controls.firstWhere((c) => c.id == 'intensity');
      session.setNumber('effect:${ids[1]}', 'intensity', 0.3);
      session.removeEffect(layer.id, ids[1]);
      expect(layer.effects.map((e) => e.id).toList(), [ids[0], ids[2]]);
      expect(
        session.numberValue('effect:${ids[1]}', intensity),
        closeTo(intensity.defaultValue, 1e-9),
      );

      session.rasterizeEffects(layer.id);
      expect(layer.effects, isEmpty);
      expect(
        session.history.last.label,
        'Rastériser les effets — ${layer.name}',
      );

      // Rastériser un calque sans effet est un no-op.
      final len = session.history.length;
      session.rasterizeEffects(layer.id);
      expect(session.history.length, len);
    });

    test('undo/redo restaurent la pile et les contrôles d\'instances', () {
      final session = MockSession();
      addTearDown(session.dispose);
      final layer = session.selectedLayer!;
      final sepia = catalog.effectById('sepia')!;
      final intensity = sepia.controls.firstWhere((c) => c.id == 'intensity');

      session.addEffect(layer.id, 'sepia');
      final id = layer.effects.single.id;
      session.setNumber('effect:$id', 'intensity', 0.25);
      session.toggleEffect(layer.id, id);
      expect(layer.effects.single.enabled, isFalse);

      session.undo(); // annule le toggle
      expect(layer.effects.single.enabled, isTrue);
      session.undo(); // annule l'ajout
      expect(layer.effects, isEmpty);
      session.redo(); // rétablit l'ajout
      expect(layer.effects.single.id, id);
      expect(session.numberValue('effect:$id', intensity), closeTo(0.25, 1e-9));
      session.redo(); // rétablit le toggle
      expect(layer.effects.single.enabled, isFalse);

      session.toggleEffect(layer.id, id); // réactive
      session.removeEffect(layer.id, id);
      expect(layer.effects, isEmpty);
      session.undo(); // restaure l'effet supprimé et ses contrôles
      expect(layer.effects.single.id, id);
      expect(session.numberValue('effect:$id', intensity), closeTo(0.25, 1e-9));

      session.rasterizeEffects(layer.id);
      expect(layer.effects, isEmpty);
      session.undo(); // annule la rastérisation
      expect(layer.effects.single.id, id);
    });

    test(
      'dupliquer un calque duplique la pile avec de nouveaux identifiants',
      () {
        final session = MockSession();
        addTearDown(session.dispose);
        final layer = session.selectedLayer!;
        layer.effects = const []; // liste fixe : la session doit la remplacer
        session.addEffect(layer.id, 'gaussian');
        session.addEffect(layer.id, 'vintage');
        final first = layer.effects.first;
        final sepia = catalog.effectById('sepia')!;
        session.setNumber('effect:${first.id}', 'radius', 17);
        final radius = catalog
            .effectById('gaussian')!
            .controls
            .firstWhere((c) => c.id == 'radius');

        session.duplicateLayer(layer.id);
        final copy = session.layers.firstWhere(
          (l) => l.id != layer.id && l.name.endsWith('copie'),
        );
        expect(copy.effects, hasLength(2));
        expect(
          copy.effects
              .map((e) => e.id)
              .toSet()
              .intersection(layer.effects.map((e) => e.id).toSet()),
          isEmpty,
        );
        expect(copy.effects.first.effectId, first.effectId);
        expect(
          session.numberValue('effect:${copy.effects.first.id}', radius),
          closeTo(17, 1e-9),
        );
        expect(
          session.numberValue('effect:${first.id}', radius),
          closeTo(17, 1e-9),
        );
        expect(sepia.id, 'sepia');
      },
    );

    test(
      'les presets d\'effets sont propres, valides et associés au catalogue',
      () {
        expect(catalog.effectPresets, isNotEmpty);
        expect(
          catalog.effectPresets.map((p) => p.id).toSet().length,
          catalog.effectPresets.length,
        );
        for (final preset in catalog.effectPresets) {
          final spec = catalog.effectById(preset.effectId);
          expect(spec, isNotNull, reason: preset.id);
          expect(spec!, same(preset.spec));
          expect(preset.name, isNotEmpty);
          expect(preset.description, isNotEmpty);
          final controls = {for (final c in spec.controls) c.id: c};
          for (final entry in preset.numbers.entries) {
            final c = controls[entry.key];
            expect(c, isNotNull, reason: '${preset.id}/${entry.key}');
            expect(
              c!.kind,
              anyOf(ControlKind.slider, ControlKind.toggle, ControlKind.color),
            );
            if (c.kind == ControlKind.color) {
              expect(
                entry.value,
                greaterThanOrEqualTo(0),
                reason: '${preset.id}/${entry.key}',
              );
            } else {
              expect(
                entry.value.toDouble(),
                inInclusiveRange(c.min, c.max),
                reason: '${preset.id}/${entry.key}',
              );
            }
          }
          for (final entry in preset.choices.entries) {
            final c = controls[entry.key];
            expect(c, isNotNull, reason: '${preset.id}/${entry.key}');
            expect(c!.kind, ControlKind.choice);
            expect(c.options, contains(entry.value));
          }
        }
        expect(
          catalog.effectPresetsFor('gaussian').length,
          greaterThanOrEqualTo(2),
        );
      },
    );
  });

  group('UI — pile d\'effets', () {
    testWidgets(
      'ajout depuis le détail, pile visible, activer/monter/supprimer/rastériser',
      (tester) async {
        final session = MockSession();
        addTearDown(session.dispose);
        await _pump(tester, EffectsPanel(session: session));
        expect(find.byKey(const ValueKey('effects-stack')), findsOneWidget);
        expect(
          find.byKey(const ValueKey('effects-stack-empty')),
          findsOneWidget,
        );
        expect(find.textContaining('Pile d\'effets'), findsOneWidget);

        // Ajout d'un premier effet via le détail.
        await tester.tap(find.text('Flou gaussien'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Appliquer'));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 300));
        expect(session.selectedLayer!.effects, hasLength(1));
        final firstId = session.selectedLayer!.effects.first.id;
        expect(
          find.byKey(ValueKey('effect-instance-$firstId')),
          findsOneWidget,
        );

        // Ajout d'un second effet sans passer par le détail de l'UI.
        session.addEffect(session.selectedLayer!.id, 'sepia');
        await tester.pump();
        final secondId = session.selectedLayer!.effects.last.id;
        expect(
          find.byKey(ValueKey('effect-instance-$secondId')),
          findsOneWidget,
        );

        // Monter le second effet.
        await tester.tap(find.byKey(ValueKey('effect-up-$secondId')));
        await tester.pump();
        expect(session.selectedLayer!.effects.first.id, secondId);

        // Désactiver puis réactiver.
        await tester.tap(find.byKey(ValueKey('effect-toggle-$secondId')));
        await tester.pump();
        expect(session.selectedLayer!.effects.first.enabled, isFalse);
        expect(find.text('Désactivé'), findsOneWidget);
        await tester.tap(find.byKey(ValueKey('effect-toggle-$secondId')));
        await tester.pump();
        expect(session.selectedLayer!.effects.first.enabled, isTrue);

        // Descendre le second effet.
        await tester.tap(find.byKey(ValueKey('effect-down-$secondId')));
        await tester.pump();
        expect(session.selectedLayer!.effects.last.id, secondId);

        // Supprimer le premier.
        await tester.tap(find.byKey(ValueKey('effect-remove-$firstId')));
        await tester.pump();
        expect(session.selectedLayer!.effects.map((e) => e.id), [secondId]);
        expect(find.byKey(ValueKey('effect-instance-$firstId')), findsNothing);

        // Rastériser vide la pile.
        await tester.tap(find.byKey(const ValueKey('effects-rasterize')));
        await tester.pump();
        expect(session.selectedLayer!.effects, isEmpty);
        expect(
          find.byKey(const ValueKey('effects-stack-empty')),
          findsOneWidget,
        );

        await tester.pump(const Duration(seconds: 4));
        await tester.pumpAndSettle();
      },
    );

    testWidgets('un effet inconnu reste visible, signalé et supprimable', (
      tester,
    ) async {
      final session = MockSession();
      addTearDown(session.dispose);
      final layer = session.selectedLayer!;
      layer.effects = [
        EffectInstance(id: 'fx-futur', effectId: 'effetDuFutur'),
        EffectInstance(id: 'fx-gauss', effectId: 'gaussian', enabled: false),
      ];
      await _pump(tester, EffectsPanel(session: session));
      expect(
        find.byKey(const ValueKey('effect-instance-fx-futur')),
        findsOneWidget,
      );
      expect(find.text('Effet inconnu — effetDuFutur'), findsOneWidget);
      expect(find.byTooltip('Effet inconnu du catalogue'), findsOneWidget);
      expect(find.text('Flou gaussien'), findsNWidgets(2)); // pile + carte

      await tester.tap(find.byKey(const ValueKey('effect-remove-fx-futur')));
      await tester.pump();
      expect(layer.effects.map((e) => e.id), ['fx-gauss']);
    });

    testWidgets('LayersPanel affiche un indicateur d\'effets sur le calque', (
      tester,
    ) async {
      final session = MockSession();
      addTearDown(session.dispose);
      await _pump(
        tester,
        ListenableBuilder(
          listenable: session,
          builder: (_, _) => LayersPanel(session: session),
        ),
        size: const Size(480, 700),
      );
      for (final layer in session.layers) {
        expect(find.byKey(ValueKey('layer-effects-${layer.id}')), findsNothing);
      }
      final selected = session.selectedLayer!;
      session.addEffect(selected.id, 'gaussian');
      session.addEffect(selected.id, 'sepia');
      await tester.pump();
      expect(
        find.byKey(ValueKey('layer-effects-${selected.id}')),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(ValueKey('layer-effects-${selected.id}')),
          matching: find.text('2'),
        ),
        findsOneWidget,
      );
    });

    testWidgets(
      'les presets du détail remplissent les contrôles du brouillon',
      (tester) async {
        final session = MockSession();
        addTearDown(session.dispose);
        await _pump(tester, EffectsPanel(session: session));
        await tester.tap(find.text('Flou gaussien'));
        await tester.pumpAndSettle();

        final preset = catalog
            .effectPresetsFor('gaussian')
            .firstWhere((p) => p.id == 'arriere-plan-flou');
        final gaussian = catalog.effectById('gaussian')!;
        final radius = gaussian.controls.firstWhere((c) => c.id == 'radius');
        await tester.ensureVisible(
          find.byKey(ValueKey('effect-preset-${preset.id}')),
        );
        await tester.tap(find.byKey(ValueKey('effect-preset-${preset.id}')));
        await tester.pump();
        expect(
          session.numberValue('effect:gaussian', radius),
          closeTo(preset.numbers['radius']!.toDouble(), 1e-9),
        );
        await tester.pump(const Duration(seconds: 4));
        await tester.pumpAndSettle();
      },
    );
  });
}
