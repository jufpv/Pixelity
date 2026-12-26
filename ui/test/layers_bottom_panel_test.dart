import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/layers_bottom_panel.dart';
import 'package:pixelity/features/editor/panels/layers_panel.dart';

import 'support/mock_session.dart';

void main() {
  testWidgets('panneau dédié : en-tête permanent, clic et glissement', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(800, 600);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-bg');
    final expandedChanges = <bool>[];
    var addCalls = 0;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Align(
            alignment: Alignment.bottomLeft,
            child: SizedBox(
              width: 360,
              child: LayersBottomPanel(
                session: session,
                onAddLayer: () => addCalls++,
                onExpandedChanged: expandedChanges.add,
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    // En-tête permanent et replié par défaut.
    expect(find.byKey(const ValueKey('layers-bottom-header')), findsOneWidget);
    expect(find.text('Calques'), findsOneWidget);
    expect(find.textContaining('l-bg'), findsNothing);
    expect(find.byType(LayersPanel), findsNothing);
    expect(
      find.byKey(const ValueKey('layers-bottom-subtitle')),
      findsOneWidget,
    );

    // Clic : le corps se déroule au-dessus de l'en-tête, qui reste en bas.
    final headerBefore = tester.getRect(
      find.byKey(const ValueKey('layers-bottom-header')),
    );
    await tester.tap(find.byKey(const ValueKey('layers-bottom-header')));
    await tester.pumpAndSettle();
    expect(find.byType(LayersPanel), findsOneWidget);
    expect(expandedChanges, [true]);
    final headerAfter = tester.getRect(
      find.byKey(const ValueKey('layers-bottom-header')),
    );
    expect(headerAfter, headerBefore, reason: 'en-tête immobile en bas');
    final body = tester.getRect(find.byKey(const ValueKey('layers-bottom-body')));
    expect(body.bottom, lessThanOrEqualTo(headerBefore.top));

    // Glissement vers le bas : le panneau se replie.
    await tester.drag(
      find.byKey(const ValueKey('layers-bottom-header')),
      const Offset(0, 60),
    );
    await tester.pumpAndSettle();
    expect(find.byType(LayersPanel), findsNothing);
    expect(expandedChanges, [true, false]);

    // Glissement vers le haut : le panneau se redéploie.
    await tester.drag(
      find.byKey(const ValueKey('layers-bottom-header')),
      const Offset(0, -60),
    );
    await tester.pumpAndSettle();
    expect(find.byType(LayersPanel), findsOneWidget);
    expect(expandedChanges, [true, false, true]);

    // Le sous-titre suit la session et le « + » de l'en-tête ajoute un
    // calque sans replier le panneau.
    session.selectLayer('l-bg');
    session.addLayer(kind: LayerKind.raster, name: 'Nouveau');
    await tester.pumpAndSettle();
    expect(
      find.byKey(const ValueKey('layers-bottom-count')),
      findsNothing,
    );
    expect(
      tester
          .widget<Text>(find.byKey(const ValueKey('layers-bottom-subtitle')))
          .data,
      contains('Nouveau'),
    );
    await tester.tap(find.byKey(const ValueKey('layers-bottom-add')));
    await tester.pumpAndSettle();
    expect(addCalls, 1);
    expect(find.byType(LayersPanel), findsOneWidget);
  });

  testWidgets(
    'grand écran : panneau Calques ancré en bas à gauche, largeur bornée',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('draw');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final panel = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );
      expect(panel.left, closeTo(8, 0.5));
      expect(panel.width, closeTo(300, 0.5));
      expect(panel.bottom, closeTo(900 - 8, 0.5));
      final rail = tester.getRect(find.byKey(const ValueKey('editor-rail')));
      expect(panel.right, lessThan(rail.left));

      // Visible aussi pour un outil autre que Sélection de calque.
      expect(find.byKey(const ValueKey('layers-bottom-header')), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('layers-bottom-header')));
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'téléphone paysage : panneau ancré à gauche, largeur bornée et zone sûre',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(844, 390);
      tester.view.padding = const FakeViewPadding(
        left: 44,
        right: 44,
        top: 24,
        bottom: 20,
      );
      tester.view.viewPadding = const FakeViewPadding(
        left: 44,
        right: 44,
        top: 24,
        bottom: 20,
      );
      addTearDown(tester.view.reset);

      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('layerSelect');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      final panel = tester.getRect(
        find.byKey(const ValueKey('editor-layers-panel')),
      );
      final rail = tester.getRect(find.byKey(const ValueKey('editor-rail')));
      expect(panel.left, closeTo(44 + 8, 0.5));
      expect(panel.width, closeTo(300, 0.5));
      expect(panel.bottom, closeTo(390 - 20 - 8, 0.5));
      expect(panel.right, lessThan(rail.left));
      expect(panel.top, greaterThan(rail.top));

      await tester.tap(find.byKey(const ValueKey('layers-bottom-header')));
      await tester.pumpAndSettle();
      expect(find.byType(LayersPanel), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );
}
