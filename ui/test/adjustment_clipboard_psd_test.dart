import 'package:flutter_test/flutter_test.dart';

import 'package:pixelity/domain/adjustment_clipboard.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';

import 'support/mock_session.dart';

ControlSpec _probe(String id) => ControlSpec(
  id: id,
  label: id,
  kind: ControlKind.slider,
  defaultValue: double.nan,
);

double? _value(MockSession session, String owner, String id) {
  final value = session.numberValue(owner, _probe(id)).toDouble();
  return value.isNaN ? null : value;
}

String? _choice(MockSession session, String owner, String id) {
  final value = session.choiceValue(
    owner,
    ControlSpec(id: id, label: id, kind: ControlKind.choice, defaultChoice: ''),
  );
  return value.isEmpty ? null : value;
}

void main() {
  setUp(AdjustmentClipboard.clear);
  tearDown(AdjustmentClipboard.clear);

  test('copier/coller les courbes PSD remplace les clés cibles obsolètes', () {
    final session = MockSession();
    addTearDown(session.dispose);
    final curves = catalog.adjustments.firstWhere((a) => a.id == 'curves');

    session.setNumber('adj:source', 'strength', 0.42);
    session.setNumber('adj:source', 'blackPoint', 0.08);
    session.setChoice('adj:source', 'interpolation', 'Linéaire');
    session.setControls(
      'adj:source',
      numbers: {
        'psd.curves.rgb.0.x': 0.0,
        'psd.curves.rgb.0.y': 0.0,
        'psd.curves.rgb.1.x': 0.4,
        'psd.curves.rgb.1.y': 0.72,
        'psd.curves.rgb.2.x': 1.0,
        'psd.curves.rgb.2.y': 1.0,
        'psd.curves.red.1.y': 0.6,
      },
    );

    // Le réglage cible porte des clés PSD différentes et un point en trop.
    session.setNumber('adj:target', 'strength', -0.3);
    session.setNumber('adj:target', 'blackPoint', 0.5);
    session.setChoice('adj:target', 'interpolation', 'Monotone');
    session.setControls(
      'adj:target',
      numbers: {
        'psd.curves.rgb.0.x': 0.0,
        'psd.curves.rgb.0.y': 0.2,
        'psd.curves.rgb.1.x': 1.0,
        'psd.curves.rgb.1.y': 0.8,
        'psd.curves.rgb.2.x': 0.7,
        'psd.curves.rgb.2.y': 0.7,
        'psd.curves.rgb.3.x': 0.9,
        'psd.curves.rgb.3.y': 0.9,
        'psd.curves.blue.0.y': 0.3,
      },
    );

    AdjustmentClipboard.copy(session, 'adj:source', curves);
    expect(AdjustmentClipboard.hasData, isTrue);
    expect(AdjustmentClipboard.spec?.id, 'curves');
    expect(AdjustmentClipboard.count, greaterThan(curves.controls.length));

    final applied = AdjustmentClipboard.paste(session, 'adj:target', curves);
    final standardWritable = curves.controls
        .where((control) => control.kind != ControlKind.action)
        .length;
    // Contrôles standard hors action + 7 clés PSD copiées.
    expect(applied, standardWritable + 7);

    // Les contrôles standard sont conservés.
    final strength = curves.controls.firstWhere((c) => c.id == 'strength');
    final blackPoint = curves.controls.firstWhere((c) => c.id == 'blackPoint');
    expect(session.numberValue('adj:target', strength), closeTo(0.42, 1e-9));
    expect(session.numberValue('adj:target', blackPoint), closeTo(0.08, 1e-9));
    expect(_choice(session, 'adj:target', 'interpolation'), 'Linéaire');

    // Les clés PSD copiées sont appliquées.
    expect(
      _value(session, 'adj:target', 'psd.curves.rgb.1.x'),
      closeTo(0.4, 1e-9),
    );
    expect(
      _value(session, 'adj:target', 'psd.curves.rgb.1.y'),
      closeTo(0.72, 1e-9),
    );
    expect(
      _value(session, 'adj:target', 'psd.curves.red.1.y'),
      closeTo(0.6, 1e-9),
    );

    // Les clés PSD cibles absentes du presse-papiers sont supprimées.
    expect(
      _value(session, 'adj:target', 'psd.curves.rgb.2.x'),
      closeTo(1.0, 1e-9),
    );
    expect(
      _value(session, 'adj:target', 'psd.curves.rgb.2.y'),
      closeTo(1.0, 1e-9),
    );
    expect(_value(session, 'adj:target', 'psd.curves.rgb.3.x'), isNull);
    expect(_value(session, 'adj:target', 'psd.curves.rgb.3.y'), isNull);
    expect(_value(session, 'adj:target', 'psd.curves.blue.0.y'), isNull);
  });

  test('copier/coller les niveaux et le mélangeur HSL PSD', () {
    final session = MockSession();
    addTearDown(session.dispose);
    final levels = catalog.adjustments.firstWhere((a) => a.id == 'levels');

    session.setNumber('draft:levels', 'inBlack', 0.11);
    session.setNumber('draft:levels', 'gamma', 1.3);
    session.setChoice('draft:levels', 'channel', 'Bleu');
    session.setControls(
      'draft:levels',
      numbers: {
        'psd.levels.rgb.inBlack': 0.12,
        'psd.levels.rgb.gamma': 1.25,
        'psd.levels.red.outWhite': 0.9,
      },
    );
    session.setControls(
      'adj:cible',
      numbers: {
        'psd.levels.rgb.inBlack': 0.4,
        'psd.levels.rgb.outWhite': 0.5,
        'psd.levels.green.gamma': 2.0,
      },
    );

    AdjustmentClipboard.copy(session, 'draft:levels', levels);
    AdjustmentClipboard.paste(session, 'adj:cible', levels);

    expect(
      _value(session, 'adj:cible', 'psd.levels.rgb.inBlack'),
      closeTo(0.12, 1e-9),
    );
    expect(
      _value(session, 'adj:cible', 'psd.levels.rgb.gamma'),
      closeTo(1.25, 1e-9),
    );
    expect(
      _value(session, 'adj:cible', 'psd.levels.red.outWhite'),
      closeTo(0.9, 1e-9),
    );
    expect(_value(session, 'adj:cible', 'psd.levels.rgb.outWhite'), isNull);
    expect(_value(session, 'adj:cible', 'psd.levels.green.gamma'), isNull);
    expect(_value(session, 'adj:cible', 'inBlack'), closeTo(0.11, 1e-9));
    expect(_choice(session, 'adj:cible', 'channel'), 'Bleu');

    final hsl = catalog.adjustments.firstWhere((a) => a.id == 'hsl');
    session.setNumber('draft:hsl', 'saturation', -0.2);
    session.setControls(
      'draft:hsl',
      numbers: {
        'psd.hsl.master.saturation': -0.4,
        'psd.hsl.reds.hue': 25.0,
        'psd.hsl.reds.luminance': -0.2,
      },
    );
    session.setControls(
      'adj:hsl',
      numbers: {'psd.hsl.master.saturation': 0.5, 'psd.hsl.blues.hue': -60.0},
    );

    AdjustmentClipboard.clear();
    AdjustmentClipboard.copy(session, 'draft:hsl', hsl);
    AdjustmentClipboard.paste(session, 'adj:hsl', hsl);

    expect(
      _value(session, 'adj:hsl', 'psd.hsl.master.saturation'),
      closeTo(-0.4, 1e-9),
    );
    expect(_value(session, 'adj:hsl', 'psd.hsl.reds.hue'), closeTo(25.0, 1e-9));
    expect(
      _value(session, 'adj:hsl', 'psd.hsl.reds.luminance'),
      closeTo(-0.2, 1e-9),
    );
    expect(_value(session, 'adj:hsl', 'psd.hsl.blues.hue'), isNull);
    expect(
      session.choiceValue(
        'adj:hsl',
        hsl.controls.firstWhere((c) => c.id == 'band'),
      ),
      isEmpty,
    );
    expect(_value(session, 'adj:hsl', 'saturation'), closeTo(-0.2, 1e-9));
  });

  test('transporte aussi les contrôles PSD de type choix', () {
    final session = MockSession();
    addTearDown(session.dispose);
    final curves = catalog.adjustments.firstWhere((a) => a.id == 'curves');

    session.setChoice('adj:source', 'psd.curves.mode', 'doux');
    session.setNumber('adj:source', 'psd.curves.force', 0.35);
    session.setChoice('adj:target', 'psd.curves.mode', 'dur');
    session.setChoice('adj:target', 'psd.curves.ancien', 'oui');
    session.setNumber('adj:target', 'psd.curves.force', 0.9);

    final sourceValues = adjustmentValuesOf(session, 'adj:source', curves);
    expect(sourceValues.choices['psd.curves.mode'], 'doux');
    expect(sourceValues.numbers['psd.curves.force'], 0.35);

    AdjustmentClipboard.copy(session, 'adj:source', curves);
    AdjustmentClipboard.paste(session, 'adj:target', curves);

    expect(_choice(session, 'adj:target', 'psd.curves.mode'), 'doux');
    expect(
      _value(session, 'adj:target', 'psd.curves.force'),
      closeTo(0.35, 1e-9),
    );
    expect(_choice(session, 'adj:target', 'psd.curves.ancien'), isNull);
  });

  test('copier/coller PSD vers un brouillon puis appliquer', () {
    final session = MockSession();
    addTearDown(session.dispose);
    session.removeAdjustment('adj-1');
    final curves = catalog.adjustments.firstWhere((a) => a.id == 'curves');

    session.setNumber('adj:source', 'strength', 0.35);
    session.setChoice('adj:source', 'interpolation', 'Catmull-Rom');
    session.setControls(
      'adj:source',
      numbers: {
        'psd.curves.rgb.0.x': 0.0,
        'psd.curves.rgb.0.y': 0.0,
        'psd.curves.rgb.1.x': 0.5,
        'psd.curves.rgb.1.y': 0.75,
        'psd.curves.rgb.2.x': 1.0,
        'psd.curves.rgb.2.y': 1.0,
      },
    );
    session.setNumber('draft:curves', 'strength', -0.2);
    session.setControls(
      'draft:curves',
      numbers: {
        'psd.curves.rgb.0.x': 0.0,
        'psd.curves.rgb.0.y': 0.1,
        'psd.curves.rgb.1.x': 1.0,
        'psd.curves.rgb.1.y': 0.9,
        'psd.curves.rgb.2.x': 0.8,
        'psd.curves.rgb.2.y': 0.8,
        'psd.curves.green.0.y': 0.4,
      },
    );

    AdjustmentClipboard.copy(session, 'adj:source', curves);
    AdjustmentClipboard.paste(session, 'draft:curves', curves);

    expect(
      _value(session, 'draft:curves', 'psd.curves.rgb.1.y'),
      closeTo(0.75, 1e-9),
    );
    expect(
      _value(session, 'draft:curves', 'psd.curves.rgb.2.x'),
      closeTo(1.0, 1e-9),
    );
    expect(
      _value(session, 'draft:curves', 'psd.curves.rgb.2.y'),
      closeTo(1.0, 1e-9),
    );
    expect(_value(session, 'draft:curves', 'psd.curves.green.0.y'), isNull);
    expect(_value(session, 'draft:curves', 'strength'), closeTo(0.35, 1e-9));

    final values = adjustmentValuesOf(session, 'draft:curves', curves);
    session.applyAdjustmentWithControls(
      curves,
      numbers: values.numbers,
      choices: values.choices,
    );
    final newest = session.appliedAdjustments.first;
    final owner = 'adj:${newest.instanceId}';
    expect(_value(session, owner, 'psd.curves.rgb.1.y'), closeTo(0.75, 1e-9));
    expect(_value(session, owner, 'psd.curves.rgb.2.x'), closeTo(1.0, 1e-9));
    expect(_value(session, owner, 'psd.curves.green.0.y'), isNull);
    expect(_value(session, owner, 'strength'), closeTo(0.35, 1e-9));
    expect(_choice(session, owner, 'interpolation'), 'Catmull-Rom');
  });
}
