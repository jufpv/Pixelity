import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/arrange_properties_panel.dart';
import 'package:pixelity/features/editor/panels/layers_panel.dart';
import 'package:material_ui/material_ui.dart';

import 'support/mock_session.dart';

VectorData _rectPath(double x, double y, double width, double height) =>
    VectorData(
      path: VectorPathData([
        SubpathData(
          nodes: [
            PathNodeData(point: VectorPointData(x, y)),
            PathNodeData(point: VectorPointData(x + width, y)),
            PathNodeData(point: VectorPointData(x + width, y + height)),
            PathNodeData(point: VectorPointData(x, y + height)),
          ],
          closed: true,
        ),
      ]),
    );

Future<MockSession> _pumpTwoRectSession(WidgetTester tester) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(400, 520);
  addTearDown(tester.view.reset);
  final session = MockSession();
  addTearDown(session.dispose);
  session.createDocument(
    const NewDocumentSpec(name: 'Disposition', width: 200, height: 200),
  );
  session.addVectorLayer(_rectPath(20, 20, 40, 20), name: 'A');
  final first = session.selectedLayer!.id;
  session.addVectorLayer(_rectPath(80, 50, 20, 30), name: 'B');
  final second = session.selectedLayer!.id;
  session.selectLayers({first, second}, primary: first);
  return session;
}

Future<MockSession> _pumpArrangePanel(WidgetTester tester) async {
  final session = await _pumpTwoRectSession(tester);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: Scaffold(
        body: SizedBox(
          width: 320,
          height: 480,
          child: ArrangePropertiesPanel(session: session),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
  return session;
}

String _fieldText(WidgetTester tester, String id) => tester
    .widget<TextField>(find.byKey(ValueKey('arrange-position-$id')))
    .controller!
    .text;

Future<void> _setPosition(WidgetTester tester, String x, String y) async {
  await tester.enterText(find.byKey(const ValueKey('arrange-position-x')), x);
  await tester.enterText(find.byKey(const ValueKey('arrange-position-y')), y);
  await tester.pump();
  await tester.testTextInput.receiveAction(TextInputAction.done);
  await tester.pumpAndSettle();
}

Future<void> _setDimensions(
  WidgetTester tester,
  String width,
  String height,
) async {
  await tester.enterText(
    find.byKey(const ValueKey('arrange-position-w')),
    width,
  );
  await tester.enterText(
    find.byKey(const ValueKey('arrange-position-h')),
    height,
  );
  await tester.pump();
  await tester.testTextInput.receiveAction(TextInputAction.done);
  await tester.pumpAndSettle();
}

void main() {
  testWidgets(
    'Disposition : 9 centroïdes et position multi-sélection au pixel près',
    (tester) async {
      final session = await _pumpArrangePanel(tester);

      // Le panneau n'a ni titre ni bouton Appliquer : les champs valident
      // directement la position.
      expect(find.text('Position de la sélection'), findsNothing);
      expect(
        find.byKey(const ValueKey('arrange-position-apply')),
        findsNothing,
      );
      expect(find.text('Appliquer'), findsNothing);

      // Centre par défaut de l'union [20,100] × [20,80].
      expect(_fieldText(tester, 'x'), '60');
      expect(_fieldText(tester, 'y'), '50');
      expect(find.byKey(const ValueKey('arrange-anchor-grid')), findsOneWidget);
      for (var i = 0; i < 9; i++) {
        expect(
          find.byKey(ValueKey('arrange-centroid-$i')),
          findsOneWidget,
          reason: 'centroïde $i',
        );
      }

      const expected = [
        ('20', '20'),
        ('60', '20'),
        ('100', '20'),
        ('20', '50'),
        ('60', '50'),
        ('100', '50'),
        ('20', '80'),
        ('60', '80'),
        ('100', '80'),
      ];
      for (var i = 0; i < expected.length; i++) {
        await tester.tap(find.byKey(ValueKey('arrange-centroid-$i')));
        await tester.pump();
        expect(
          _fieldText(tester, 'x'),
          expected[i].$1,
          reason: 'X du point $i',
        );
        expect(
          _fieldText(tester, 'y'),
          expected[i].$2,
          reason: 'Y du point $i',
        );
      }

      // Le point bas-droite est sélectionné : placer la sélection à (150, 130)
      // déplace les deux calques de (+50, +50).
      await _setPosition(tester, '150', '130');
      final first = session.layers.firstWhere((l) => l.name == 'A');
      final second = session.layers.firstWhere((l) => l.name == 'B');
      for (final layer in [first, second]) {
        expect(layer.transform.e, closeTo(50, 0.001), reason: layer.name);
        expect(layer.transform.f, closeTo(50, 0.001), reason: layer.name);
      }
      expect(session.history.last.label, 'Transformer — 2 calques');
      expect(_fieldText(tester, 'x'), '150');
      expect(_fieldText(tester, 'y'), '130');

      // Puis ancrage haut-gauche à (10, 20) : delta (-60, -50).
      await tester.tap(find.byKey(const ValueKey('arrange-centroid-0')));
      await tester.pump();
      expect(_fieldText(tester, 'x'), '70');
      expect(_fieldText(tester, 'y'), '70');
      await _setPosition(tester, '10', '20');
      final movedFirst = session.layers.firstWhere((l) => l.id == first.id);
      final movedSecond = session.layers.firstWhere((l) => l.id == second.id);
      expect(movedFirst.transform.e, closeTo(-10, 0.001));
      expect(movedFirst.transform.f, closeTo(0, 0.001));
      expect(movedSecond.transform.e, closeTo(-10, 0.001));
      expect(movedSecond.transform.f, closeTo(0, 0.001));
      expect(session.history.last.label, 'Transformer — 2 calques');
    },
  );

  testWidgets(
    'Disposition : le panneau déplace un groupe sélectionné au pixel près',
    (tester) async {
      final session = await _pumpTwoRectSession(tester);
      final ids = {
        for (final layer in session.layers)
          if (layer.name == 'A' || layer.name == 'B') layer.id,
      };
      session.groupLayers(ids);
      final group = session.layers.firstWhere(
        (layer) => layer.kind == LayerKind.group,
      );
      session.selectLayer(group.id);
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: SizedBox(
              width: 320,
              height: 480,
              child: ArrangePropertiesPanel(session: session),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(_fieldText(tester, 'x'), '60');
      expect(_fieldText(tester, 'y'), '50');
      await tester.tap(find.byKey(const ValueKey('arrange-centroid-0')));
      await tester.pump();
      expect(_fieldText(tester, 'x'), '20');
      expect(_fieldText(tester, 'y'), '20');
      await _setPosition(tester, '30', '40');

      final movedGroup = session.layers.firstWhere((l) => l.id == group.id);
      expect(movedGroup.transform.e, closeTo(10, 0.001));
      expect(movedGroup.transform.f, closeTo(20, 0.001));
      for (final layer in session.layers.where(
        (l) => l.depth > group.depth && ids.contains(l.id),
      )) {
        expect(layer.transform, LayerTransform.identity, reason: layer.name);
      }
      expect(session.history.last.label, 'Transformer — Groupe');
    },
  );

  testWidgets(
    'Disposition : les champs X, Y, W et H affichent les bornes et modifient les dimensions',
    (tester) async {
      final session = await _pumpArrangePanel(tester);

      // Bornes par défaut : union [20,100] × [20,80], ancrage centre.
      expect(_fieldText(tester, 'x'), '60');
      expect(_fieldText(tester, 'y'), '50');
      expect(_fieldText(tester, 'w'), '80');
      expect(_fieldText(tester, 'h'), '60');

      // Ancrage centre : doubler W et H agrandit autour du centre (60,50).
      await _setDimensions(tester, '160', '120');
      final centeredA = session.layers.firstWhere((l) => l.name == 'A');
      final centeredB = session.layers.firstWhere((l) => l.name == 'B');
      for (final layer in [centeredA, centeredB]) {
        expect(layer.transform.a, closeTo(2, 0.001), reason: layer.name);
        expect(layer.transform.d, closeTo(2, 0.001), reason: layer.name);
        expect(layer.transform.e, closeTo(-60, 0.001), reason: layer.name);
        expect(layer.transform.f, closeTo(-50, 0.001), reason: layer.name);
      }
      expect(_fieldText(tester, 'x'), '60');
      expect(_fieldText(tester, 'y'), '50');
      expect(_fieldText(tester, 'w'), '160');
      expect(_fieldText(tester, 'h'), '120');
      expect(session.history.last.label, 'Transformer — 2 calques');

      // Ancrage haut-gauche : la nouvelle dimension garde ce coin fixe.
      await tester.tap(find.byKey(const ValueKey('arrange-centroid-0')));
      await tester.pump();
      expect(_fieldText(tester, 'x'), '-20');
      expect(_fieldText(tester, 'y'), '-10');
      // Le verrou de proportions est actif par défaut ; on le désactive
      // pour appliquer des dimensions indépendantes.
      await tester.tap(find.byKey(const ValueKey('arrange-aspect-lock')));
      await tester.pump();
      await _setDimensions(tester, '100', '90');
      final resizedA = session.layers.firstWhere((l) => l.name == 'A');
      final resizedB = session.layers.firstWhere((l) => l.name == 'B');
      // Facteur 100/160 = 0,625 puis 90/120 = 0,75.
      for (final layer in [resizedA, resizedB]) {
        expect(layer.transform.a, closeTo(1.25, 0.001), reason: layer.name);
        expect(layer.transform.d, closeTo(1.5, 0.001), reason: layer.name);
      }
      expect(_fieldText(tester, 'x'), '-20');
      expect(_fieldText(tester, 'y'), '-10');
      expect(_fieldText(tester, 'w'), '100');
      expect(_fieldText(tester, 'h'), '90');
    },
  );

  testWidgets(
    'Disposition : lignes groupées Position, Taille et Rotation compactes',
    (tester) async {
      await _pumpArrangePanel(tester);
      expect(find.text('Position XY'), findsOneWidget);
      expect(find.text('Taille WH'), findsOneWidget);
      expect(find.text('Rotation R'), findsOneWidget);
      // Les lettres X/Y/W/H/R ne sont plus dans les champs et l'unité px a
      // disparu ; seul le degré reste pour la rotation.
      for (final label in const ['X', 'Y', 'W', 'H', 'R']) {
        expect(find.text(label), findsNothing, reason: label);
      }
      expect(find.text('px'), findsNothing);
      for (final id in const ['x', 'y', 'w', 'h']) {
        final decoration = tester
            .widget<TextField>(find.byKey(ValueKey('arrange-position-$id')))
            .decoration!;
        expect(decoration.suffixText, isNull, reason: id);
      }
      expect(
        tester
            .widget<TextField>(find.byKey(const ValueKey('arrange-position-r')))
            .decoration!
            .suffixText,
        '°',
      );
      expect(
        find.byKey(const ValueKey('arrange-position-group')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('arrange-size-group')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('arrange-rotation-group')),
        findsOneWidget,
      );

      final x = tester.getCenter(
        find.byKey(const ValueKey('arrange-position-x')),
      );
      final y = tester.getCenter(
        find.byKey(const ValueKey('arrange-position-y')),
      );
      final w = tester.getCenter(
        find.byKey(const ValueKey('arrange-position-w')),
      );
      final h = tester.getCenter(
        find.byKey(const ValueKey('arrange-position-h')),
      );
      final lock = tester.getCenter(
        find.byKey(const ValueKey('arrange-aspect-lock')),
      );
      final r = tester.getCenter(
        find.byKey(const ValueKey('arrange-position-r')),
      );
      // X et Y sur la même ligne, puis W et H sur la suivante.
      expect(x.dy, closeTo(y.dy, 1));
      expect(w.dy, closeTo(h.dy, 1));
      expect(w.dy, greaterThan(x.dy));
      expect(x.dx, lessThan(y.dx));
      expect(w.dx, lessThan(lock.dx));
      expect(lock.dx, lessThan(h.dx));
      // Troisième ligne : rotation sous Taille.
      expect(r.dy, greaterThan(w.dy));
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('arrange-rotation')),
          matching: find.byKey(const ValueKey('arrange-position-r')),
        ),
        findsOneWidget,
      );
    },
  );

  testWidgets('Disposition : le champ Rotation applique un angle en degrés', (
    tester,
  ) async {
    final session = await _pumpArrangePanel(tester);
    expect(_fieldText(tester, 'r'), '0');

    await tester.enterText(
      find.byKey(const ValueKey('arrange-position-r')),
      '90',
    );
    await tester.pump();
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();

    final a = session.layers.firstWhere((l) => l.name == 'A');
    final b = session.layers.firstWhere((l) => l.name == 'B');
    for (final layer in [a, b]) {
      expect(layer.transform.a, closeTo(0, 0.001), reason: layer.name);
      expect(layer.transform.b, closeTo(1, 0.001), reason: layer.name);
      expect(layer.transform.c, closeTo(-1, 0.001), reason: layer.name);
      expect(layer.transform.d, closeTo(0, 0.001), reason: layer.name);
      expect(layer.transform.e, closeTo(110, 0.001), reason: layer.name);
      expect(layer.transform.f, closeTo(-10, 0.001), reason: layer.name);
    }
    expect(_fieldText(tester, 'x'), '60');
    expect(_fieldText(tester, 'y'), '50');
    expect(_fieldText(tester, 'w'), '60');
    expect(_fieldText(tester, 'h'), '80');
    expect(_fieldText(tester, 'r'), '90');
    expect(session.history.last.label, 'Transformer — 2 calques');
  });

  testWidgets(
    'Disposition : le verrou de proportions est actif par défaut et relie W et H',
    (tester) async {
      final session = await _pumpArrangePanel(tester);

      // Sans réglage préalable, le verrou conserve le ratio 80/60.
      await tester.enterText(
        find.byKey(const ValueKey('arrange-position-w')),
        '160',
      );
      await tester.pump();
      expect(_fieldText(tester, 'h'), '120');

      // La hauteur mise à jour est validée avec la largeur.
      await tester.enterText(
        find.byKey(const ValueKey('arrange-position-h')),
        '120',
      );
      await tester.pump();
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pumpAndSettle();
      expect(_fieldText(tester, 'w'), '160');
      expect(_fieldText(tester, 'h'), '120');
      expect(
        session.layers.firstWhere((l) => l.name == 'A').transform.a,
        closeTo(2, 0.001),
      );

      // Modifier la hauteur verrouillée met à jour la largeur.
      await tester.enterText(
        find.byKey(const ValueKey('arrange-position-h')),
        '60',
      );
      await tester.pump();
      expect(_fieldText(tester, 'w'), '80');

      // Déverrouiller autorise des dimensions indépendantes.
      await tester.tap(find.byKey(const ValueKey('arrange-aspect-lock')));
      await tester.pump();
      await tester.enterText(
        find.byKey(const ValueKey('arrange-position-h')),
        '100',
      );
      await tester.pump();
      expect(_fieldText(tester, 'h'), '100');
      expect(_fieldText(tester, 'w'), '80');
    },
  );

  testWidgets(
    'Disposition : cliquer dans un champ présélectionne sa valeur actuelle',
    (tester) async {
      await _pumpArrangePanel(tester);
      for (final entry in const {
        'x': '60',
        'y': '50',
        'w': '80',
        'h': '60',
        'r': '0',
      }.entries) {
        final field = find.byKey(ValueKey('arrange-position-${entry.key}'));
        await tester.tap(field);
        await tester.pump();
        final controller = tester.widget<TextField>(field).controller!;
        expect(controller.text, entry.value, reason: entry.key);
        expect(
          controller.selection,
          TextSelection(baseOffset: 0, extentOffset: entry.value.length),
          reason: entry.key,
        );
      }
    },
  );

  testWidgets('Disposition : refuse une dimension nulle ou négative', (
    tester,
  ) async {
    final session = await _pumpArrangePanel(tester);
    await tester.tap(find.byKey(const ValueKey('arrange-aspect-lock')));
    await tester.pump();
    await _setDimensions(tester, '0', '60');
    expect(
      find.byKey(const ValueKey('arrange-position-error')),
      findsOneWidget,
    );
    expect(find.text('Dimensions invalides.'), findsOneWidget);
    expect(
      session.layers.firstWhere((l) => l.name == 'A').transform,
      LayerTransform.identity,
    );
  });

  testWidgets(
    'le panneau Propriétés expose Disposition uniquement avec l\'outil actif',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('hand');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      // Sans propriétés pour l'outil Sélection, le bouton Propriétés est
      // grisé et inactif.
      expect(
        tester.widget<Text>(find.text('Propriétés')).style?.color,
        Pal.textFaint,
      );
      await tester.tap(
        find.byKey(const ValueKey('layers-bottom-tab-properties')),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('layers-bottom-body-collapsed')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('arrange-properties-panel')),
        findsNothing,
      );

      session.selectTool('arrange');
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('arrange-properties-panel')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('arrange-position-x')), findsOneWidget);
      expect(
        find.byKey(const ValueKey('layers-bottom-body-collapsed')),
        findsNothing,
      );
      // Le panneau s'ajuste à la hauteur du contenu au lieu de prendre toute
      // la hauteur maximale.
      final bodyHeight = tester
          .getSize(find.byKey(const ValueKey('layers-bottom-body')))
          .height;
      final contentHeight = tester
          .getSize(find.byKey(const ValueKey('arrange-properties-panel')))
          .height;
      expect(bodyHeight, lessThan(300));
      expect(bodyHeight, closeTo(contentHeight, 0.5));

      await tester.tap(find.byKey(const ValueKey('layers-bottom-tab-layers')));
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsOneWidget);
      expect(
        find.byKey(const ValueKey('arrange-properties-panel')),
        findsNothing,
      );
    },
  );
}
