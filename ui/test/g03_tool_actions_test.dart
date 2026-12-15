import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/models.dart';

void _expectTransform(
  LayerTransform t, {
  required double a,
  required double b,
  required double c,
  required double d,
  required double e,
  required double f,
}) {
  expect(t.a, closeTo(a, 1e-9));
  expect(t.b, closeTo(b, 1e-9));
  expect(t.c, closeTo(c, 1e-9));
  expect(t.d, closeTo(d, 1e-9));
  expect(t.e, closeTo(e, 1e-9));
  expect(t.f, closeTo(f, 1e-9));
}

MockSession _sessionWithCustomTransform() {
  final session = MockSession();
  session.selectLayer('l-bg');
  final layer = session.selectedLayer!;
  expect(layer.id, 'l-bg');
  layer.transform = const LayerTransform(a: 2, b: 3, c: 4, d: 5, e: 6, f: 7);
  return session;
}

class _RecordingSelectionSession extends MockSession {
  final List<String> calls = <String>[];

  @override
  void invertSelection() => calls.add('invert');

  @override
  void growSelection(int radius) => calls.add('grow:$radius');

  @override
  void shrinkSelection(int radius) => calls.add('shrink:$radius');

  @override
  void featherSelection(double radius) => calls.add('feather:$radius');

  @override
  void clearSelection() => calls.add('clearSelection');

  @override
  void maskFromSelection(String layerId) => calls.add('mask:$layerId');
}

void main() {
  group('MockSession.runToolAction — tool:arrange', () {
    test('flipH inverse a/b et préserve les autres coordonnées', () {
      final session = _sessionWithCustomTransform();
      addTearDown(session.dispose);
      var notifications = 0;
      session.addListener(() => notifications++);
      final historyBefore = session.history.length;

      session.runToolAction('tool:arrange', 'flipH');

      _expectTransform(
        session.selectedLayer!.transform,
        a: -2,
        b: -3,
        c: 4,
        d: 5,
        e: 6,
        f: 7,
      );
      expect(session.history.length, historyBefore + 1);
      expect(session.history.last.label, 'Miroir horizontal — Arrière-plan');
      expect(notifications, greaterThan(0));
    });

    test('flipV inverse c/d et préserve les autres coordonnées', () {
      final session = _sessionWithCustomTransform();
      addTearDown(session.dispose);
      final historyBefore = session.history.length;

      session.runToolAction('tool:arrange', 'flipV');

      _expectTransform(
        session.selectedLayer!.transform,
        a: 2,
        b: 3,
        c: -4,
        d: -5,
        e: 6,
        f: 7,
      );
      expect(session.history.length, historyBefore + 1);
      expect(session.history.last.label, 'Miroir vertical — Arrière-plan');
    });

    test(
      'rotate90 applique la rotation quart de tour et pousse l’historique',
      () {
        final session = _sessionWithCustomTransform();
        addTearDown(session.dispose);
        final historyBefore = session.history.length;

        session.runToolAction('tool:arrange', 'rotate90');

        _expectTransform(
          session.selectedLayer!.transform,
          a: 0,
          b: 1,
          c: -1,
          d: 0,
          e: 0,
          f: 0,
        );
        expect(session.history.length, historyBefore + 1);
        expect(session.history.last.label, 'Rotation — Arrière-plan');
      },
    );

    test('resetTransform rétablit l’identité et pousse l’historique', () {
      final session = _sessionWithCustomTransform();
      addTearDown(session.dispose);
      final historyBefore = session.history.length;

      session.runToolAction('tool:arrange', 'resetTransform');

      _expectTransform(
        session.selectedLayer!.transform,
        a: 1,
        b: 0,
        c: 0,
        d: 1,
        e: 0,
        f: 0,
      );
      expect(session.history.length, historyBefore + 1);
      expect(
        session.history.last.label,
        'Réinitialiser la transformation — Arrière-plan',
      );
    });

    test('align et distribute restent sans effet tant que non implémentés', () {
      final session = _sessionWithCustomTransform();
      addTearDown(session.dispose);
      final historyBefore = session.history.length;

      session.runToolAction('tool:arrange', 'align');
      session.runToolAction('tool:arrange', 'distribute');

      _expectTransform(
        session.selectedLayer!.transform,
        a: 2,
        b: 3,
        c: 4,
        d: 5,
        e: 6,
        f: 7,
      );
      expect(session.history.length, historyBefore);
    });
  });

  group('MockSession.runToolAction — tool:crop', () {
    test('resetCrop efface le recadrage actif et notifie les auditeurs', () {
      final session = MockSession();
      addTearDown(session.dispose);
      session.applyCrop(x: 10, y: 20, width: 100, height: 50, angleDegrees: 5);
      expect(session.crop, isNotNull);

      var notifications = 0;
      session.addListener(() => notifications++);
      session.runToolAction('tool:crop', 'resetCrop');

      expect(session.crop, isNull);
      expect(notifications, greaterThan(0));
    });

    test('resetCrop sans recadrage actif ne lève pas et notifie', () {
      final session = MockSession();
      addTearDown(session.dispose);
      var notifications = 0;
      session.addListener(() => notifications++);

      session.runToolAction('tool:crop', 'resetCrop');

      expect(session.crop, isNull);
      expect(notifications, greaterThan(0));
    });
  });

  group('MockSession.runToolAction — actions de sélection', () {
    test('route chaque action vers les méthodes de session avec les bons paramètres', () {
      final session = _RecordingSelectionSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.setNumber('tool:select', 'growRadius', 24);
      session.setNumber('tool:select', 'feather', 3.5);
      var notifications = 0;
      session.addListener(() => notifications++);

      session.runToolAction('tool:select', 'invert');
      session.runToolAction('tool:select', 'grow');
      session.runToolAction('tool:select', 'shrink');
      session.runToolAction('tool:select', 'featherSelection');
      session.runToolAction('tool:select', 'clearSelection');
      session.runToolAction('tool:select', 'mask');

      expect(session.calls, [
        'invert',
        'grow:24',
        'shrink:24',
        'feather:3.5',
        'clearSelection',
        'mask:l-bg',
      ]);
      expect(notifications, greaterThanOrEqualTo(6));
    });

    test(
      'utilise les valeurs par défaut du catalogue pour grow et feather',
      () {
        final session = _RecordingSelectionSession();
        addTearDown(session.dispose);

        session.runToolAction('tool:wand', 'grow');
        session.runToolAction('tool:wand', 'shrink');
        session.runToolAction('tool:wand', 'featherSelection');

        expect(session.calls, ['grow:10', 'shrink:10', 'feather:0.0']);
      },
    );

    test('MockSession de base route les actions sans exception et notifie', () {
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      var notifications = 0;
      session.addListener(() => notifications++);

      for (final action in const [
        'invert',
        'grow',
        'shrink',
        'featherSelection',
        'clearSelection',
        'mask',
      ]) {
        session.runToolAction('tool:select', action);
      }

      expect(notifications, greaterThanOrEqualTo(6));
    });
  });
}
