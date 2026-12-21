import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';

/// Parité catalogue UI / specs M8 / cœur (côté Flutter).
///
/// Complète `core/pixelity-core/tests/m8_catalog_parity.rs` qui compare les
/// mêmes sources depuis Rust. Ici on vérifie les invariants des descripteurs
/// UI et les contrôles des outils de retouche attendus par les fiches M8.

const _retouchTools = [
  'clone',
  'repair',
  'dodge',
  'burn',
  'sharpenBrush',
  'softenBrush',
  'saturate',
  'warp',
];

String _readRepoFile(String relative) {
  for (final base in [Directory.current.path, '${Directory.current.path}/..']) {
    final file = File('$base/$relative');
    if (file.existsSync()) return file.readAsStringSync();
  }
  fail('Fichier introuvable : $relative');
}

List<String> _effectIdsInCore() {
  final source = _readRepoFile('core/pixelity-core/src/effects.rs');
  final marker = 'pub const EFFECT_IDS';
  final start = source.indexOf(marker);
  expect(start, isNonNegative, reason: 'EFFECT_IDS introuvable');
  final open = source.indexOf('&[', start);
  final close = source.indexOf('];', open);
  final block = source.substring(open + 2, close);
  return RegExp(r'"([^"]+)"')
      .allMatches(block)
      .map((m) => m.group(1)!)
      .toList();
}

ControlSpec _control(List<ControlSpec> controls, String id, String owner) {
  final matches = controls.where((c) => c.id == id).toList();
  expect(matches, hasLength(1), reason: '$owner : contrôle `$id` unique');
  return matches.single;
}

void main() {
  test(
    'les 31 effets du catalogue UI correspondent aux EFFECT_IDS du cœur',
    () {
      final catalogIds = catalog.effects.map((e) => e.id).toList();
      expect(catalogIds, hasLength(31));
      expect(catalogIds.toSet(), hasLength(31), reason: 'identifiants uniques');
      expect(catalogIds, _effectIdsInCore());
    },
  );

  test('descripteurs d\'effets : plages et choix cohérents', () {
    final errors = <String>[];
    for (final effect in catalog.effects) {
      if (effect.controls.isEmpty) {
        errors.add('${effect.id} : aucun contrôle');
      }
      final seen = <String>{};
      for (final control in effect.controls) {
        if (!seen.add(control.id)) {
          errors.add('${effect.id} : contrôle dupliqué ${control.id}');
        }
        switch (control.kind) {
          case ControlKind.slider:
            if (!(control.min < control.max)) {
              errors.add('${effect.id}/${control.id} : min >= max');
            }
            if (control.defaultValue < control.min ||
                control.defaultValue > control.max) {
              errors.add('${effect.id}/${control.id} : défaut hors plage');
            }
          case ControlKind.choice:
            if (control.options.isEmpty) {
              errors.add('${effect.id}/${control.id} : aucun choix');
            }
            if (control.defaultChoice.isEmpty) {
              errors.add(
                '${effect.id}/${control.id} : defaultChoice absent '
                '(session.choiceValue renvoie "")',
              );
            } else if (!control.options.contains(control.defaultChoice)) {
              errors.add(
                '${effect.id}/${control.id} : défaut ${control.defaultChoice} '
                'hors options',
              );
            }
          case ControlKind.toggle:
          case ControlKind.color:
          case ControlKind.action:
            break;
        }
      }
    }
    expect(errors, isEmpty, reason: errors.join('\n'));
  });

  test(
    'outils de retouche M8 : contrôles, plages, défauts et choix des specs',
    () {
      final errors = <String>[];

      void expectSlider(
        String tool,
        String id,
        double min,
        double max,
        double defaultValue,
      ) {
        final toolSpec = catalog.toolById(tool);
        if (toolSpec == null) {
          errors.add('outil $tool absent du catalogue');
          return;
        }
        final c = _control(toolSpec.options, id, tool);
        if (c.kind != ControlKind.slider) {
          errors.add('$tool/$id : curseur attendu');
        }
        if (c.min != min || c.max != max || c.defaultValue != defaultValue) {
          errors.add(
            '$tool/$id : ${c.min}..${c.max} (${c.defaultValue}) '
            'au lieu de $min..$max ($defaultValue)',
          );
        }
      }

      void expectChoice(
        String tool,
        String id,
        List<String> options,
        String defaultChoice,
      ) {
        final toolSpec = catalog.toolById(tool);
        if (toolSpec == null) {
          errors.add('outil $tool absent du catalogue');
          return;
        }
        final c = _control(toolSpec.options, id, tool);
        if (c.kind != ControlKind.choice) {
          errors.add('$tool/$id : choix attendu');
        }
        if (c.options.join('|') != options.join('|')) {
          errors.add('$tool/$id : options ${c.options} au lieu de $options');
        }
        if (c.defaultChoice != defaultChoice) {
          errors.add(
            '$tool/$id : defaultChoice `"${c.defaultChoice}"` '
            'au lieu de `$defaultChoice` (spec M8)',
          );
        }
      }

      void expectToggle(String tool, String id, double defaultValue) {
        final toolSpec = catalog.toolById(tool);
        if (toolSpec == null) return;
        final c = _control(toolSpec.options, id, tool);
        if (c.kind != ControlKind.toggle) {
          errors.add('$tool/$id : bascule attendue');
        }
        if (c.defaultValue != defaultValue) {
          errors.add(
            '$tool/$id : défaut ${c.defaultValue} au lieu de $defaultValue',
          );
        }
      }

      // RTC-01 / RTC-02
      expectSlider('repair', 'size', 1, 300, 48);
      expectChoice('repair', 'mode', [
        'Objet',
        'Réparation',
        'Correcteur',
      ], 'Réparation');
      expectToggle('repair', 'sampleAll', 0);

      expectSlider('clone', 'size', 1, 300, 50);
      expectSlider('clone', 'hardness', 0, 1, 0.5);
      expectToggle('clone', 'aligned', 1);
      expectToggle('clone', 'sampleAll', 0);

      // RTC-03 / RTC-04 / RTC-06
      for (final tool in ['dodge', 'burn']) {
        expectSlider(tool, 'size', 1, 300, 60);
        expectSlider(tool, 'exposure', 0, 1, 0.3);
        expectChoice(tool, 'range', [
          'Tons moyens',
          'Ombres',
          'Hautes lumières',
        ], 'Tons moyens');
      }
      expectSlider('sharpenBrush', 'size', 1, 300, 50);
      expectSlider('sharpenBrush', 'strength', 0, 1, 0.4);
      expectSlider('softenBrush', 'size', 1, 300, 50);
      expectSlider('softenBrush', 'strength', 0, 1, 0.4);
      expectSlider('saturate', 'size', 1, 300, 60);
      expectSlider('saturate', 'strength', 0, 1, 0.4);

      // Outil Dessin fusionné : modes Peinture, Estompe et Gomme sur les
      // mêmes réglages partagés.
      final draw = catalog.toolById('draw');
      if (draw == null) {
        errors.add('outil draw absent du catalogue');
      } else {
        expectChoice('draw', 'mode', [
          'Peinture',
          'Estompe',
          'Netteté',
          'Adoucir',
          'Exposition',
          'Saturer',
          'Clonage',
          'Réparation',
          'Remplissage',
          'Gomme',
        ], 'Peinture');
        expectSlider('draw', 'size', 1, 500, 40);
        expectSlider('draw', 'hardness', 0, 1, 0.7);
        expectSlider('draw', 'opacity', 0, 1, 1);
        expectSlider('draw', 'tolerance', 0, 100, 12);
        expectSlider('draw', 'flow', 0, 1, 0.8);
        expectSlider('draw', 'smoothing', 0, 1, 0.2);
        expectSlider('draw', 'spacing', 0.01, 1, 0.08);
        expect(
          draw.options.any((option) => option.id == 'blend'),
          isFalse,
          reason: 'la Peinture du Dessin reste uniquement en fusion Normal',
        );
        expect(draw.options.any((option) => option.id == 'pressure'), isFalse);
        expect(draw.options.any((option) => option.id == 'restore'), isFalse);
      }

      // RTC-07
      expectSlider('warp', 'size', 10, 500, 150);
      expectSlider('warp', 'strength', 0, 1, 0.5);
      expectChoice('warp', 'mode', [
        'Pousser',
        'Tirer',
        'Contracter',
        'Expanser',
        'Tourner',
      ], 'Pousser');

      for (final tool in _retouchTools) {
        final spec = catalog.toolById(tool);
        if (spec == null) {
          errors.add('outil $tool absent du catalogue');
          continue;
        }
        final group = tool == 'clone' ? 'Peinture' : 'Retouche';
        if (spec.group != group) {
          errors.add('$tool : groupe ${spec.group} au lieu de $group');
        }
      }

      expect(errors, isEmpty, reason: errors.join('\n'));
    },
  );
}
