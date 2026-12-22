import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/domain/adjustment_clipboard.dart';
import 'package:pixelity/core/choice_pill.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/editor/panels/adjustments_panel.dart';
import 'package:material_ui/material_ui.dart';

class _CountingHistogramSession extends MockSession {
  int histogramCalls = 0;

  @override
  Future<HistogramData?> computeHistogram() async {
    histogramCalls++;
    return super.computeHistogram();
  }
}

class _NullHistogramSession extends MockSession {
  @override
  Future<HistogramData?> computeHistogram() async => null;
}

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

Slider _sliderFor(WidgetTester tester, String owner, String controlId) {
  final finder = find.descendant(
    of: find.byKey(ValueKey('control-slider-$owner-$controlId')),
    matching: find.byType(Slider),
  );
  expect(
    finder,
    findsOneWidget,
    reason: 'curseur $owner/$controlId introuvable',
  );
  return tester.widget<Slider>(finder);
}

void main() {
  setUp(AdjustmentClipboard.clear);

  testWidgets(
    'le panneau Réglages expose l\'histogramme, les presets et les 18 réglages',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);

      await _pumpPanel(
        tester,
        AdjustmentsPanel(session: session),
        size: const Size(440, 1900),
      );

      expect(catalog.adjustments, hasLength(18));
      expect(catalog.effects, hasLength(31));
      expect(find.textContaining('18 disponibles'), findsOneWidget);
      expect(find.byKey(const ValueKey('histogram-chart')), findsOneWidget);
      expect(find.byKey(const ValueKey('preset-chaud')), findsOneWidget);
      expect(find.byKey(const ValueKey('preset-cinema')), findsOneWidget);
      final scrollable = find.byType(Scrollable).first;
      await tester.scrollUntilVisible(
        find.byKey(const ValueKey('adjustment-tile-exposure')),
        150,
        scrollable: scrollable,
      );
      // Les tuiles de la bibliothèque reprennent les icônes des pilules.
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('adjustment-tile-exposure')),
          matching: find.byIcon(Icons.exposure),
        ),
        findsOneWidget,
      );
      for (final adjustment in catalog.adjustments) {
        final tile = find.byKey(ValueKey('adjustment-tile-${adjustment.id}'));
        await tester.scrollUntilVisible(tile, 150, scrollable: scrollable);
        expect(tile, findsOneWidget, reason: 'tuile ${adjustment.id} absente');
      }
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('adjustment-tile-superResolution')),
          matching: find.byIcon(Icons.zoom_in),
        ),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'éditer un réglage appliqué met à jour adj:... puis réinitialise',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);

      await _pumpPanel(tester, AdjustmentsPanel(session: session));

      await tester.tap(find.byKey(const ValueKey('applied-adjustment-adj-1')));
      await tester.pumpAndSettle();

      const owner = 'adj:adj-1';
      final spec = catalog.adjustments.firstWhere(
        (a) => a.id == 'colorBalance',
      );
      final amount = spec.controls.firstWhere((c) => c.id == 'amount');

      final slider = _sliderFor(tester, owner, amount.id);
      slider.onChanged!(0.62);
      await tester.pump();
      expect(session.numberValue(owner, amount), closeTo(0.62, 1e-9));

      // Bascule avant/après : appelle setPreviewBypass dans les deux sens.
      expect(session.previewBypass, isFalse);
      await tester.tap(
        find.byKey(const ValueKey('adjustments-preview-bypass')),
      );
      await tester.pump();
      expect(session.previewBypass, isTrue);
      await tester.tap(
        find.byKey(const ValueKey('adjustments-preview-bypass')),
      );
      await tester.pump();
      expect(session.previewBypass, isFalse);

      await tester.tap(find.text('Réinitialiser'));
      await tester.pumpAndSettle();
      expect(
        session.numberValue(owner, amount),
        closeTo(amount.defaultValue, 1e-9),
      );
    },
  );

  testWidgets(
    'appliquer un réglage de la bibliothèque conserve les valeurs du brouillon',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);

      await _pumpPanel(tester, AdjustmentsPanel(session: session));

      await tester.tap(find.byKey(const ValueKey('adjustment-tile-exposure')));
      await tester.pumpAndSettle();

      final spec = catalog.adjustments.firstWhere((a) => a.id == 'exposure');
      final exposure = spec.controls.firstWhere((c) => c.id == 'exposure');

      _sliderFor(tester, 'draft:exposure', exposure.id).onChanged!(1.35);
      await tester.pump();
      expect(
        session.numberValue('draft:exposure', exposure),
        closeTo(1.35, 1e-9),
      );

      await tester.tap(find.text('Appliquer'));
      await tester.pumpAndSettle();

      final applied = session.appliedAdjustments.first;
      expect(applied.spec.id, 'exposure');
      expect(
        session.numberValue('adj:${applied.instanceId}', exposure),
        closeTo(1.35, 1e-9),
      );
      // Retour à la liste après application.
      expect(find.byKey(const ValueKey('histogram-chart')), findsOneWidget);
    },
  );

  testWidgets('appliquer un preset et enregistrer un preset personnalisé', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);

    await _pumpPanel(
      tester,
      AdjustmentsPanel(session: session),
      size: const Size(460, 1900),
    );

    await tester.tap(find.byKey(const ValueKey('preset-chaud')));
    await tester.pumpAndSettle();

    final applied = session.appliedAdjustments.first;
    expect(applied.spec.id, 'whiteBalance');
    final temperature = applied.spec.controls.firstWhere(
      (c) => c.id == 'temperature',
    );
    expect(session.numberValue('adj:${applied.instanceId}', temperature), 7800);
    expect(
      find.textContaining('Preset « Chaleureux » appliqué'),
      findsOneWidget,
    );

    await tester.tap(
      find.byKey(ValueKey('applied-adjustment-${applied.instanceId}')),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('adjustments-save-preset')));
    await tester.pumpAndSettle();
    expect(
      find.textContaining('Preset « Mon Balance des blancs » enregistré'),
      findsOneWidget,
    );

    await tester.tap(find.byKey(const ValueKey('adjustments-detail-back')));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('preset-custom-1')), findsOneWidget);
  });

  testWidgets('copier et coller les réglages entre instances et brouillon', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);

    await _pumpPanel(
      tester,
      AdjustmentsPanel(session: session),
      size: const Size(460, 1900),
    );

    final spec = catalog.adjustments.firstWhere((a) => a.id == 'colorBalance');
    final amount = spec.controls.firstWhere((c) => c.id == 'amount');
    final hue = spec.controls.firstWhere((c) => c.id == 'hue');

    await tester.tap(find.byKey(const ValueKey('applied-adjustment-adj-1')));
    await tester.pumpAndSettle();
    _sliderFor(tester, 'adj:adj-1', amount.id).onChanged!(0.73);
    await tester.pump();
    _sliderFor(tester, 'adj:adj-1', hue.id).onChanged!(120);
    await tester.pump();
    await tester.tap(find.byKey(const ValueKey('adjustments-copy')));
    await tester.pumpAndSettle();
    expect(AdjustmentClipboard.hasData, isTrue);
    expect(AdjustmentClipboard.spec?.id, 'colorBalance');

    await tester.tap(find.byKey(const ValueKey('adjustments-detail-back')));
    await tester.pumpAndSettle();

    // Nouvelle instance appliquée : coller réapplique les valeurs copiées.
    final before = session.appliedAdjustments.length;
    session.applyAdjustmentWithControls(spec);
    await tester.pumpAndSettle();
    expect(session.appliedAdjustments.length, before + 1);
    final secondId = session.appliedAdjustments.first.instanceId;
    // Le double local réutilise parfois le même identifiant que le réglage
    // initial ; on remet les valeurs cibles à zéro avant de vérifier le collage.
    session.resetOwner('adj:$secondId');
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(ValueKey('applied-adjustment-$secondId')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('adjustments-paste')));
    await tester.pumpAndSettle();
    expect(session.numberValue('adj:$secondId', amount), closeTo(0.73, 1e-9));
    expect(session.numberValue('adj:$secondId', hue), closeTo(120, 1e-9));

    // Coller dans un brouillon puis appliquer : la nouvelle instance hérite.
    await tester.tap(find.byKey(const ValueKey('adjustments-detail-back')));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(
      find.byKey(const ValueKey('adjustment-tile-colorBalance')),
      250,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.tap(
      find.byKey(const ValueKey('adjustment-tile-colorBalance')),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('adjustments-paste')));
    await tester.pumpAndSettle();
    expect(
      session.numberValue('draft:colorBalance', amount),
      closeTo(0.73, 1e-9),
    );
    // Laisse le toast disparaître pour ne pas masquer la barre d'application.
    await tester.pump(const Duration(seconds: 4));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Appliquer'));
    await tester.pumpAndSettle();
    final newest = session.appliedAdjustments.first;
    expect(session.appliedAdjustments.length, before + 2);
    expect(
      session.numberValue('adj:${newest.instanceId}', amount),
      closeTo(0.73, 1e-9),
    );
  });

  testWidgets(
    'courbes : contrôle Courbe en S, éditeur graphique et réinitialisation',
    (tester) async {
      final session = MockSession();
      addTearDown(session.dispose);

      await _pumpPanel(
        tester,
        AdjustmentsPanel(session: session),
        size: const Size(460, 1900),
      );

      final spec = catalog.adjustments.firstWhere((a) => a.id == 'curves');
      final strength = spec.controls.firstWhere((c) => c.id == 'strength');
      expect(strength.label, 'Courbe en S');
      expect(strength.kind, ControlKind.slider);
      expect(strength.min, -1);
      expect(strength.max, 1);
      expect(strength.defaultValue, 0);

      await tester.scrollUntilVisible(
        find.byKey(const ValueKey('adjustment-tile-curves')),
        250,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.tap(find.byKey(const ValueKey('adjustment-tile-curves')));
      await tester.pumpAndSettle();

      expect(find.byKey(const ValueKey('curve-editor')), findsOneWidget);
      expect(find.byKey(const ValueKey('curve-editor-canvas')), findsOneWidget);
      expect(find.text('Courbe en S'), findsWidgets);

      _sliderFor(tester, 'draft:curves', strength.id).onChanged!(0.45);
      await tester.pump();
      expect(
        session.numberValue('draft:curves', strength),
        closeTo(0.45, 1e-9),
      );

      await tester.tap(find.text('Réinitialiser'));
      await tester.pumpAndSettle();
      expect(session.numberValue('draft:curves', strength), closeTo(0, 1e-9));
    },
  );

  testWidgets(
    'l\'histogramme est rafraîchi après changement de profil avec anti-rebond',
    (tester) async {
      final session = _CountingHistogramSession();
      addTearDown(session.dispose);

      await _pumpPanel(
        tester,
        AdjustmentsPanel(session: session),
        size: const Size(460, 1900),
      );
      expect(find.byKey(const ValueKey('histogram-chart')), findsOneWidget);
      expect(session.histogramCalls, greaterThanOrEqualTo(1));
      final initialCalls = session.histogramCalls;

      session.setDocumentProfile('Display P3');
      await tester.pump(const Duration(milliseconds: 100));
      expect(
        session.histogramCalls,
        initialCalls,
        reason: 'anti-rebond de 200 ms en cours',
      );

      await tester.pump(const Duration(milliseconds: 150));
      await tester.pump();
      expect(session.histogramCalls, greaterThan(initialCalls));
    },
  );

  testWidgets('l\'histogramme indisponible affiche un état vide', (
    tester,
  ) async {
    final session = _NullHistogramSession();
    addTearDown(session.dispose);

    await _pumpPanel(
      tester,
      AdjustmentsPanel(session: session),
      size: const Size(460, 1900),
    );
    expect(find.byKey(const ValueKey('histogram-empty')), findsOneWidget);
    expect(find.text('Histogramme indisponible'), findsOneWidget);
    expect(find.byKey(const ValueKey('histogram-chart')), findsNothing);
  });

  testWidgets('le panneau Réglages change le profil du document', (
    tester,
  ) async {
    final session = MockSession();
    addTearDown(session.dispose);

    await _pumpPanel(
      tester,
      AdjustmentsPanel(session: session),
      size: const Size(420, 1900),
    );

    expect(
      find.byKey(const ValueKey('document-profile-section')),
      findsOneWidget,
    );
    expect(find.text('Profil du document'), findsOneWidget);

    final section = find.byKey(const ValueKey('document-profile-section'));
    await tester.tap(
      find.descendant(of: section, matching: find.text('Display P3')),
    );
    await tester.pumpAndSettle();

    expect(session.document?.colorSpace, 'Display P3');
    final pill = tester.widget<ChoicePill>(
      find.ancestor(
        of: find.text('Display P3'),
        matching: find.byType(ChoicePill),
      ),
    );
    expect(pill.selected, isTrue);
  });
}
