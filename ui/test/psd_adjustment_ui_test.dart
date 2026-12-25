import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:pixelity/core/theme.dart';
import 'package:pixelity/domain/adjustment_clipboard.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/editor/panels/adjustments_panel.dart';

import 'support/mock_session.dart';

Future<void> _pumpPanel(
  WidgetTester tester,
  PixelitySession session, {
  Size size = const Size(800, 600),
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: Scaffold(body: AdjustmentsPanel(session: session)),
    ),
  );
  await tester.pumpAndSettle();
}

Future<void> _reveal(WidgetTester tester, Finder finder) async {
  if (finder.evaluate().isEmpty) {
    await tester.scrollUntilVisible(
      finder,
      160,
      scrollable: find.byType(Scrollable).first,
    );
  } else {
    await tester.ensureVisible(finder);
  }
  await tester.pumpAndSettle();
}

Future<void> _openDraft(
  WidgetTester tester,
  MockSession session,
  String adjustmentId,
) async {
  await _pumpPanel(tester, session);
  final tile = find.byKey(ValueKey('adjustment-tile-$adjustmentId'));
  await _reveal(tester, tile);
  await tester.tap(tile);
  await tester.pumpAndSettle();
}

Future<void> _openApplied(
  WidgetTester tester,
  MockSession session,
  String instanceId,
) async {
  await _pumpPanel(tester, session);
  final row = find.byKey(ValueKey('applied-adjustment-$instanceId'));
  await _reveal(tester, row);
  await tester.tap(row);
  await tester.pumpAndSettle();
}

Future<void> _setSlider(WidgetTester tester, String key, double value) async {
  final widget = find.byKey(ValueKey(key));
  await _reveal(tester, widget);
  final slider = find.descendant(of: widget, matching: find.byType(Slider));
  expect(slider, findsOneWidget, reason: 'curseur $key introuvable');
  tester.widget<Slider>(slider).onChanged!(value);
  await tester.pumpAndSettle();
}

double? _psdValue(MockSession session, String ownerId, String controlId) {
  final value = session
      .numberValue(
        ownerId,
        ControlSpec(
          id: controlId,
          label: controlId,
          kind: ControlKind.slider,
          defaultValue: double.nan,
        ),
      )
      .toDouble();
  return value.isNaN ? null : value;
}

void main() {
  setUp(AdjustmentClipboard.clear);
  tearDown(AdjustmentClipboard.clear);

  testWidgets(
    'courbes PSD : ajout, déplacement, suppression d\'un point et canal',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);
      await _openDraft(tester, session, 'curves');

      const owner = 'draft:curves';
      final editors = find.byKey(
        const ValueKey('psd-editors-draft:curves-curves'),
      );
      await _reveal(tester, editors);
      expect(editors, findsOneWidget);
      await _reveal(tester, find.byKey(const ValueKey('psd-curves-add')));
      await tester.tap(find.byKey(const ValueKey('psd-curves-add')));
      await tester.pumpAndSettle();

      expect(_psdValue(session, owner, 'psd.curves.rgb.0.x'), 0);
      expect(
        _psdValue(session, owner, 'psd.curves.rgb.1.x'),
        closeTo(0.5, 1e-9),
      );
      expect(
        _psdValue(session, owner, 'psd.curves.rgb.1.y'),
        closeTo(0.5, 1e-9),
      );
      expect(_psdValue(session, owner, 'psd.curves.rgb.2.x'), 1);

      await _setSlider(tester, 'psd-curves-point-1-y', 0.72);
      expect(
        _psdValue(session, owner, 'psd.curves.rgb.1.y'),
        closeTo(0.72, 1e-9),
      );

      // Un X hors bornes est clampé dans [0, 1] et les points restent triés.
      await _setSlider(tester, 'psd-curves-point-1-x', 1.5);
      expect(
        _psdValue(session, owner, 'psd.curves.rgb.2.x'),
        closeTo(1.0, 1e-9),
      );
      expect(
        _psdValue(session, owner, 'psd.curves.rgb.2.y'),
        closeTo(0.72, 1e-9),
      );

      // Supprimer le point médian déplace la fin de courbe et retire la clé 2.
      await _reveal(tester, find.byKey(const ValueKey('psd-curves-delete-1')));
      await tester.tap(find.byKey(const ValueKey('psd-curves-delete-1')));
      await tester.pumpAndSettle();
      expect(
        _psdValue(session, owner, 'psd.curves.rgb.1.x'),
        closeTo(1.0, 1e-9),
      );
      expect(
        _psdValue(session, owner, 'psd.curves.rgb.1.y'),
        closeTo(1.0, 1e-9),
      );
      expect(_psdValue(session, owner, 'psd.curves.rgb.2.x'), isNull);
      expect(_psdValue(session, owner, 'psd.curves.rgb.2.y'), isNull);

      // Le canal rouge est édité indépendamment du canal RVB.
      await _reveal(
        tester,
        find.byKey(const ValueKey('psd-curves-channel-red')),
      );
      await tester.tap(find.byKey(const ValueKey('psd-curves-channel-red')));
      await tester.pumpAndSettle();
      await _reveal(tester, find.byKey(const ValueKey('psd-curves-add')));
      await tester.tap(find.byKey(const ValueKey('psd-curves-add')));
      await tester.pumpAndSettle();
      await _setSlider(tester, 'psd-curves-point-1-y', 0.6);
      expect(
        _psdValue(session, owner, 'psd.curves.red.1.y'),
        closeTo(0.6, 1e-9),
      );
      expect(
        _psdValue(session, owner, 'psd.curves.rgb.1.y'),
        closeTo(1.0, 1e-9),
      );
    },
  );

  testWidgets('appliquer un brouillon PSD recopie les contrôles structurés', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);
    await _openDraft(tester, session, 'curves');

    await _reveal(tester, find.byKey(const ValueKey('psd-curves-add')));
    await tester.tap(find.byKey(const ValueKey('psd-curves-add')));
    await tester.pumpAndSettle();
    await _setSlider(tester, 'psd-curves-point-1-y', 0.8);

    await tester.tap(find.text('Appliquer'));
    await tester.pumpAndSettle();
    final applied = session.appliedAdjustments.first;
    expect(applied.spec.id, 'curves');
    final owner = 'adj:${applied.instanceId}';
    expect(_psdValue(session, owner, 'psd.curves.rgb.1.y'), closeTo(0.8, 1e-9));
    expect(_psdValue(session, owner, 'psd.curves.rgb.2.x'), 1);
  });

  testWidgets(
    'niveaux PSD : les quatre canaux écrivent leurs cinq paramètres',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);
      await _openDraft(tester, session, 'levels');
      const owner = 'draft:levels';

      await _setSlider(tester, 'psd-levels-rgb-outBlack', 0.05);
      expect(
        _psdValue(session, owner, 'psd.levels.rgb.outBlack'),
        closeTo(0.05, 1e-9),
      );

      await _reveal(
        tester,
        find.byKey(const ValueKey('psd-levels-channel-red')),
      );
      await tester.tap(find.byKey(const ValueKey('psd-levels-channel-red')));
      await tester.pumpAndSettle();
      await _setSlider(tester, 'psd-levels-red-inBlack', 0.12);
      await _setSlider(tester, 'psd-levels-red-gamma', 1.25);
      expect(
        _psdValue(session, owner, 'psd.levels.red.inBlack'),
        closeTo(0.12, 1e-9),
      );
      expect(
        _psdValue(session, owner, 'psd.levels.red.gamma'),
        closeTo(1.25, 1e-9),
      );

      await _reveal(
        tester,
        find.byKey(const ValueKey('psd-levels-channel-green')),
      );
      await tester.tap(find.byKey(const ValueKey('psd-levels-channel-green')));
      await tester.pumpAndSettle();
      await _setSlider(tester, 'psd-levels-green-outWhite', 0.9);
      expect(
        _psdValue(session, owner, 'psd.levels.green.outWhite'),
        closeTo(0.9, 1e-9),
      );

      await _reveal(
        tester,
        find.byKey(const ValueKey('psd-levels-channel-blue')),
      );
      await tester.tap(find.byKey(const ValueKey('psd-levels-channel-blue')));
      await tester.pumpAndSettle();
      await _setSlider(tester, 'psd-levels-blue-inWhite', 0.95);
      expect(
        _psdValue(session, owner, 'psd.levels.blue.inWhite'),
        closeTo(0.95, 1e-9),
      );
    },
  );

  testWidgets('HSL PSD : maître et plage chromatique', (tester) async {
    final session = MockSession();
    addTearDown(session.dispose);
    await _openDraft(tester, session, 'hsl');
    const owner = 'draft:hsl';

    await _setSlider(tester, 'psd-hsl-master-saturation', -0.4);
    expect(
      _psdValue(session, owner, 'psd.hsl.master.saturation'),
      closeTo(-0.4, 1e-9),
    );

    await _reveal(tester, find.byKey(const ValueKey('psd-hsl-band-reds')));
    await tester.tap(find.byKey(const ValueKey('psd-hsl-band-reds')));
    await tester.pumpAndSettle();
    await _setSlider(tester, 'psd-hsl-reds-hue', 25);
    await _setSlider(tester, 'psd-hsl-reds-luminance', -0.2);
    expect(_psdValue(session, owner, 'psd.hsl.reds.hue'), closeTo(25, 1e-9));
    expect(
      _psdValue(session, owner, 'psd.hsl.reds.luminance'),
      closeTo(-0.2, 1e-9),
    );
  });

  testWidgets('mélangeur PSD : matrice 3×3, gris et monochrome', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);
    await _openDraft(tester, session, 'channelMixer');
    const owner = 'draft:channelMixer';

    for (final key in const ['psd-mixer-red-green', 'psd-mixer-gray-blue']) {
      await _reveal(tester, find.byKey(ValueKey(key)));
      final slider = tester.widget<Slider>(
        find.descendant(
          of: find.byKey(ValueKey(key)),
          matching: find.byType(Slider),
        ),
      );
      expect(slider.min, -4, reason: '$key borne basse');
      expect(slider.max, 4, reason: '$key borne haute');
    }

    await _setSlider(tester, 'psd-mixer-red-green', 0.25);
    await _setSlider(tester, 'psd-mixer-blue-blue', 0.8);
    await _setSlider(tester, 'psd-mixer-gray-blue', 0.2);
    expect(
      _psdValue(session, owner, 'psd.mixer.red.green'),
      closeTo(0.25, 1e-9),
    );
    expect(
      _psdValue(session, owner, 'psd.mixer.blue.blue'),
      closeTo(0.8, 1e-9),
    );
    expect(
      _psdValue(session, owner, 'psd.mixer.gray.blue'),
      closeTo(0.2, 1e-9),
    );

    final toggle = find.byKey(const ValueKey('psd-mixer-monochrome'));
    await _reveal(tester, toggle);
    expect(_psdValue(session, owner, 'psd.mixer.monochrome'), isNull);
    await tester.tap(toggle);
    await tester.pumpAndSettle();
    expect(_psdValue(session, owner, 'psd.mixer.monochrome'), 1);
  });

  testWidgets('étalonnage PSD : plages et préservation de la luminosité', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);
    await _openApplied(tester, session, 'adj-1');
    const owner = 'adj:adj-1';

    await _setSlider(tester, 'psd-colorBalance-shadows-cyanRed', 0.32);
    await _setSlider(tester, 'psd-colorBalance-highlights-yellowBlue', -0.25);
    expect(
      _psdValue(session, owner, 'psd.colorBalance.shadows.cyanRed'),
      closeTo(0.32, 1e-9),
    );
    expect(
      _psdValue(session, owner, 'psd.colorBalance.highlights.yellowBlue'),
      closeTo(-0.25, 1e-9),
    );

    final preserve = find.byKey(
      const ValueKey('psd-colorBalance-preserveLuminosity'),
    );
    await _reveal(tester, preserve);
    await tester.tap(preserve);
    await tester.pumpAndSettle();
    expect(_psdValue(session, owner, 'psd.colorBalance.preserveLuminosity'), 0);
  });

  testWidgets('noir et blanc PSD : six curseurs de plage', (tester) async {
    final session = MockSession();
    addTearDown(session.dispose);
    await _openDraft(tester, session, 'monochrome');
    const owner = 'draft:monochrome';

    await _setSlider(tester, 'psd-bw-red', 0.3);
    await _setSlider(tester, 'psd-bw-yellow', 0.2);
    await _setSlider(tester, 'psd-bw-green', 0.1);
    await _setSlider(tester, 'psd-bw-cyan', -0.1);
    await _setSlider(tester, 'psd-bw-blue', -0.2);
    await _setSlider(tester, 'psd-bw-magenta', -0.12);
    expect(_psdValue(session, owner, 'psd.bw.red'), closeTo(0.3, 1e-9));
    expect(_psdValue(session, owner, 'psd.bw.yellow'), closeTo(0.2, 1e-9));
    expect(_psdValue(session, owner, 'psd.bw.green'), closeTo(0.1, 1e-9));
    expect(_psdValue(session, owner, 'psd.bw.cyan'), closeTo(-0.1, 1e-9));
    expect(_psdValue(session, owner, 'psd.bw.blue'), closeTo(-0.2, 1e-9));
    expect(_psdValue(session, owner, 'psd.bw.magenta'), closeTo(-0.12, 1e-9));
  });

  testWidgets(
    'copier/coller PSD entre deux réglages appliqués remplace les clés cibles',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);
      session.removeAdjustment('adj-1');
      final curves = catalog.adjustments.firstWhere((a) => a.id == 'curves');

      session.applyAdjustmentWithControls(
        curves,
        numbers: {
          'strength': 0.4,
          'psd.curves.rgb.0.x': 0.0,
          'psd.curves.rgb.0.y': 0.0,
          'psd.curves.rgb.1.x': 0.4,
          'psd.curves.rgb.1.y': 0.72,
          'psd.curves.rgb.2.x': 1.0,
          'psd.curves.rgb.2.y': 1.0,
        },
        choices: {'interpolation': 'Linéaire'},
      );
      final sourceId = session.appliedAdjustments.first.instanceId;

      session.applyAdjustmentWithControls(
        curves,
        numbers: {
          'strength': -0.3,
          'psd.curves.rgb.0.x': 0.0,
          'psd.curves.rgb.0.y': 0.2,
          'psd.curves.rgb.1.x': 1.0,
          'psd.curves.rgb.1.y': 0.8,
          'psd.curves.rgb.2.x': 0.7,
          'psd.curves.rgb.2.y': 0.7,
          'psd.curves.rgb.3.x': 0.9,
          'psd.curves.rgb.3.y': 0.9,
        },
      );
      final targetId = session.appliedAdjustments.first.instanceId;
      expect(sourceId, isNot(targetId));

      await _openApplied(tester, session, sourceId);
      await _reveal(tester, find.byKey(const ValueKey('adjustments-copy')));
      await tester.tap(find.byKey(const ValueKey('adjustments-copy')));
      await tester.pumpAndSettle();
      expect(AdjustmentClipboard.hasData, isTrue);
      await tester.tap(find.byKey(const ValueKey('adjustments-detail-back')));
      await tester.pumpAndSettle();

      await _openApplied(tester, session, targetId);
      await _reveal(tester, find.byKey(const ValueKey('adjustments-paste')));
      await tester.tap(find.byKey(const ValueKey('adjustments-paste')));
      await tester.pumpAndSettle();

      final target = 'adj:$targetId';
      expect(
        _psdValue(session, target, 'psd.curves.rgb.1.y'),
        closeTo(0.72, 1e-9),
      );
      expect(
        _psdValue(session, target, 'psd.curves.rgb.2.x'),
        closeTo(1.0, 1e-9),
      );
      expect(_psdValue(session, target, 'psd.curves.rgb.3.x'), isNull);
      expect(_psdValue(session, target, 'psd.curves.rgb.3.y'), isNull);
      expect(
        session.numberValue(
          target,
          curves.controls.firstWhere((c) => c.id == 'strength'),
        ),
        closeTo(0.4, 1e-9),
      );
      expect(
        session.choiceValue(
          target,
          curves.controls.firstWhere((c) => c.id == 'interpolation'),
        ),
        'Linéaire',
      );
    },
  );

  testWidgets('coller des réglages PSD sur un brouillon puis appliquer', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);
    session.removeAdjustment('adj-1');
    final curves = catalog.adjustments.firstWhere((a) => a.id == 'curves');

    session.applyAdjustmentWithControls(
      curves,
      numbers: {
        'strength': 0.35,
        'psd.curves.rgb.0.x': 0.0,
        'psd.curves.rgb.0.y': 0.0,
        'psd.curves.rgb.1.x': 0.5,
        'psd.curves.rgb.1.y': 0.75,
        'psd.curves.rgb.2.x': 1.0,
        'psd.curves.rgb.2.y': 1.0,
      },
      choices: {'interpolation': 'Catmull-Rom'},
    );
    final sourceId = session.appliedAdjustments.first.instanceId;

    await _openApplied(tester, session, sourceId);
    await _reveal(tester, find.byKey(const ValueKey('adjustments-copy')));
    await tester.tap(find.byKey(const ValueKey('adjustments-copy')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('adjustments-detail-back')));
    await tester.pumpAndSettle();

    await _openDraft(tester, session, 'curves');
    const draft = 'draft:curves';
    session.setControls(
      draft,
      numbers: {
        'strength': -0.2,
        'psd.curves.rgb.0.x': 0.0,
        'psd.curves.rgb.0.y': 0.1,
        'psd.curves.rgb.1.x': 1.0,
        'psd.curves.rgb.1.y': 0.9,
        'psd.curves.rgb.2.x': 0.8,
        'psd.curves.rgb.2.y': 0.8,
      },
    );
    await tester.pumpAndSettle();

    await _reveal(tester, find.byKey(const ValueKey('adjustments-paste')));
    await tester.tap(find.byKey(const ValueKey('adjustments-paste')));
    await tester.pumpAndSettle();

    expect(
      _psdValue(session, draft, 'psd.curves.rgb.1.y'),
      closeTo(0.75, 1e-9),
    );
    expect(_psdValue(session, draft, 'psd.curves.rgb.2.x'), closeTo(1.0, 1e-9));
    expect(_psdValue(session, draft, 'psd.curves.rgb.2.y'), closeTo(1.0, 1e-9));
    expect(
      session.numberValue(
        draft,
        curves.controls.firstWhere((c) => c.id == 'strength'),
      ),
      closeTo(0.35, 1e-9),
    );

    await tester.pump(const Duration(seconds: 4));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Appliquer'));
    await tester.pumpAndSettle();

    final newest = session.appliedAdjustments.first;
    final owner = 'adj:${newest.instanceId}';
    expect(newest.spec.id, 'curves');
    expect(
      _psdValue(session, owner, 'psd.curves.rgb.1.y'),
      closeTo(0.75, 1e-9),
    );
    expect(_psdValue(session, owner, 'psd.curves.rgb.2.x'), closeTo(1.0, 1e-9));
    expect(
      session.numberValue(
        owner,
        curves.controls.firstWhere((c) => c.id == 'strength'),
      ),
      closeTo(0.35, 1e-9),
    );
    expect(
      session.choiceValue(
        owner,
        curves.controls.firstWhere((c) => c.id == 'interpolation'),
      ),
      'Catmull-Rom',
    );
  });

  testWidgets(
    'enregistrer et réappliquer un preset personnalisé conserve les clés PSD',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);
      session.removeAdjustment('adj-1');
      final curves = catalog.adjustments.firstWhere((a) => a.id == 'curves');

      await _openDraft(tester, session, 'curves');
      const draft = 'draft:curves';
      session.setControls(
        draft,
        numbers: {
          'strength': 0.25,
          'psd.curves.rgb.0.x': 0.0,
          'psd.curves.rgb.0.y': 0.0,
          'psd.curves.rgb.1.x': 0.5,
          'psd.curves.rgb.1.y': 0.8,
          'psd.curves.rgb.2.x': 1.0,
          'psd.curves.rgb.2.y': 1.0,
        },
        choices: {'interpolation': 'Linéaire'},
      );
      await tester.pumpAndSettle();

      await _reveal(
        tester,
        find.byKey(const ValueKey('adjustments-save-preset')),
      );
      await tester.tap(find.byKey(const ValueKey('adjustments-save-preset')));
      await tester.pumpAndSettle();
      expect(
        find.textContaining('Preset « Mon Courbes » enregistré'),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const ValueKey('adjustments-detail-back')));
      await tester.pumpAndSettle();
      await _reveal(tester, find.byKey(const ValueKey('preset-custom-1')));
      expect(find.byKey(const ValueKey('preset-custom-1')), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('preset-custom-1')));
      await tester.pumpAndSettle();

      final applied = session.appliedAdjustments.first;
      final owner = 'adj:${applied.instanceId}';
      expect(applied.spec.id, 'curves');
      expect(
        _psdValue(session, owner, 'psd.curves.rgb.1.y'),
        closeTo(0.8, 1e-9),
      );
      expect(
        _psdValue(session, owner, 'psd.curves.rgb.2.x'),
        closeTo(1.0, 1e-9),
      );
      expect(
        session.numberValue(
          owner,
          curves.controls.firstWhere((c) => c.id == 'strength'),
        ),
        closeTo(0.25, 1e-9),
      );
      expect(
        session.choiceValue(
          owner,
          curves.controls.firstWhere((c) => c.id == 'interpolation'),
        ),
        'Linéaire',
      );
    },
  );
}
