import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/features/editor/bottom_tool_controls.dart';
import 'package:pixelity/features/editor/bottom_tool_pill.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/tool_bottom_router.dart';
import 'package:pixelity/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

void _useSurface(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

Future<void> _tapChoiceOption(
  WidgetTester tester,
  Key key,
  String option,
) async {
  final control = find.byKey(key);
  var inControl = find.descendant(of: control, matching: find.text(option));
  if (inControl.evaluate().isEmpty) {
    // Certaines implémentations compactes regroupent les choix dans un menu.
    await tester.tap(control);
    await tester.pumpAndSettle();
    inControl = find.text(option);
  }
  final target = inControl.last;
  await tester.ensureVisible(target);
  await tester.pumpAndSettle();
  await tester.tap(target);
  await tester.pumpAndSettle();
}

void main() {
  group('BottomToolPill', () {
    testWidgets(
      'affiche ses enfants dans une pilule de verre défilante horizontalement',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: Scaffold(
              body: BottomToolPill(
                children: [
                  for (var i = 0; i < 8; i++)
                    SizedBox(
                      width: 180,
                      child: Center(child: Text('Action $i')),
                    ),
                ],
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final surface = find.byKey(const ValueKey('bottom-tool-pill-surface'));
        final scroll = find.byKey(const ValueKey('bottom-tool-pill-scroll'));
        expect(surface, findsOneWidget);
        expect(scroll, findsOneWidget);
        expect(find.text('Action 0'), findsOneWidget);
        expect(find.text('Action 7'), findsOneWidget);

        final scrollable = find.byType(Scrollable);
        expect(scrollable, findsOneWidget);
        final axis = tester.widget<Scrollable>(scrollable).axisDirection;
        expect(
          axis == AxisDirection.right || axis == AxisDirection.left,
          isTrue,
        );
        final position = tester.state<ScrollableState>(scrollable).position;
        expect(position.maxScrollExtent, greaterThan(0));
        expect(tester.getSize(surface).width, lessThanOrEqualTo(920.0));
      },
    );

    testWidgets('respecte la marge de sécurité basse', (tester) async {
      _useSurface(tester, const Size(1200, 900));
      tester.view.padding = const FakeViewPadding(bottom: 34);
      tester.view.viewPadding = const FakeViewPadding(bottom: 34);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: const Scaffold(
            body: BottomToolPill(children: [Text('Réglage')]),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final rect = tester.getRect(
        find.byKey(const ValueKey('bottom-tool-pill-surface')),
      );
      expect(rect.bottom, lessThanOrEqualTo(900 - 34 + 0.5));
    });

    testWidgets(
      'zone de pilules : pas d\'overscroll, ombres non clipées et rangée horizontale',
      (tester) async {
        _useSurface(tester, const Size(800, 600));
        var backgroundTaps = 0;
        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: Scaffold(
              body: Stack(
                children: [
                  Positioned.fill(
                    child: GestureDetector(
                      key: const ValueKey('zone-background'),
                      behavior: HitTestBehavior.opaque,
                      onTap: () => backgroundTaps++,
                    ),
                  ),
                  Align(
                    alignment: Alignment.bottomCenter,
                    child: BottomToolPill(
                      pills: const [
                        BottomPill(
                          child: SizedBox(
                            key: ValueKey('small-pill'),
                            width: 80,
                            height: 40,
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final scroll = find.byKey(const ValueKey('bottom-tool-pill-scroll'));
        expect(scroll, findsOneWidget);
        final scrollView = tester.widget<SingleChildScrollView>(scroll);
        expect(scrollView.clipBehavior, Clip.none);
        expect(scrollView.physics, isA<ClampingScrollPhysics>());
        expect(find.byType(StretchingOverscrollIndicator), findsNothing);
        expect(find.byType(GlowingOverscrollIndicator), findsNothing);

        // La rangée horizontale occupe l'espace disponible et garde 46 px de
        // hauteur, comme une capsule de pilule.
        final scrollRect = tester.getRect(scroll);
        expect(scrollRect.width, closeTo(800, 1));
        expect(scrollRect.height, closeTo(46, 1));

        // Tentative d'overscroll : aucun étirement ni indicateur.
        await tester.drag(scroll, const Offset(-80, 0));
        await tester.pump();
        expect(find.byType(StretchingOverscrollIndicator), findsNothing);

        // Un appui au-dessus de la rangée traverse la zone jusqu'au fond.
        await tester.tapAt(const Offset(100, 600 - 90));
        await tester.pump();
        expect(backgroundTaps, 1);

        // Un appui dans la pilule ne traverse pas.
        await tester.tapAt(
          tester.getCenter(find.byKey(const ValueKey('small-pill'))),
        );
        await tester.pump();
        expect(backgroundTaps, 1);
      },
    );

    testWidgets('ne rend rien quand la liste des enfants est vide', (
      tester,
    ) async {
      _useSurface(tester, const Size(1200, 900));
      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: const Scaffold(
            body: SizedBox.expand(child: BottomToolPill(children: [])),
          ),
        ),
      );
      await tester.pump();

      expect(
        find.byKey(const ValueKey('bottom-tool-pill-surface')),
        findsNothing,
      );
      expect(
        find.byKey(const ValueKey('bottom-tool-pill-scroll')),
        findsNothing,
      );
      expect(find.byType(Scrollable), findsNothing);
    });
  });

  group('BottomControlList', () {
    testWidgets('expose et pilote les contrôles de Recadrage', (tester) async {
      _useSurface(tester, const Size(2200, 1000));
      final session = MockSession();
      addTearDown(session.dispose);
      final crop = catalog.toolById('crop')!;
      ControlSpec option(String id) =>
          crop.options.firstWhere((o) => o.id == id);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: Center(
              child: BottomControlList(
                session: session,
                ownerId: 'tool:crop',
                controls: crop.options,
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final ratioKey = const ValueKey('control-choice-tool:crop-ratio');
      expect(find.byKey(ratioKey), findsOneWidget);
      expect(find.byType(BottomControlDivider), findsNothing);
      for (final removed in const [
        'control-slider-tool:crop-straighten',
        'control-choice-tool:crop-cropOverlay',
        'control-toggle-tool:crop-deleteOutside',
        'control-action-tool:crop-resetCrop',
      ]) {
        expect(find.byKey(ValueKey(removed)), findsNothing);
      }

      // Choix : sélectionner une option met à jour le choix de session.
      final ratio = option('ratio');
      expect(session.choiceValue('tool:crop', ratio), 'Libre');
      await _tapChoiceOption(tester, ratioKey, '16:9');
      expect(session.choiceValue('tool:crop', ratio), '16:9');
    });

    testWidgets(
      'le contrôle de couleur du Pinceau ouvre le sélecteur et met à jour la couleur',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
        final session = MockSession();
        addTearDown(session.dispose);
        final brush = catalog.toolById('draw')!;
        final color = brush.options.firstWhere((o) => o.id == 'color');

        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: Scaffold(
              body: Center(
                child: BottomControlList(
                  session: session,
                  ownerId: 'tool:draw',
                  controls: [color],
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final colorControl = find.byKey(
          const ValueKey('control-color-tool:draw-color'),
        );
        expect(colorControl, findsOneWidget);
        expect(
          session.numberValue('tool:draw', color).toInt(),
          catalog.defaultToolColor,
        );

        await tester.tap(colorControl);
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey('color-picker-sheet')),
          findsOneWidget,
        );

        final swatch = find.byKey(
          const ValueKey('color-picker-swatch-${0xFFE4572E}'),
        );
        await tester.ensureVisible(swatch);
        await tester.pumpAndSettle();
        await tester.tap(swatch);
        await tester.pumpAndSettle();
        expect(session.numberValue('tool:draw', color).toInt(), 0xFFE4572E);

        await tester.tap(find.byTooltip('Fermer').last);
        await tester.pumpAndSettle();
        expect(find.byKey(const ValueKey('color-picker-sheet')), findsNothing);
      },
    );
  });

  group('routeur de la pilule du bas', () {
    testWidgets(
      'respecte la migration progressive des outils et les outils sans option',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
        final session = MockSession();
        addTearDown(session.dispose);

        // Par défaut, les outils de la barre latérale gauche sont migrés.
        expect(usesBottomToolPill('crop'), isTrue);
        expect(usesBottomToolPill('crop', migrated: const {}), isFalse);
        expect(usesBottomToolPill('crop', migrated: {'crop'}), isTrue);
        expect(usesBottomToolPill('draw'), isTrue);
        expect(usesBottomToolPill('draw', migrated: {'crop'}), isFalse);
        expect(usesBottomToolPill('fill'), isTrue);
        expect(usesBottomToolPill('text'), isTrue);
        expect(usesBottomToolPill('pathText'), isFalse);

        Widget? built;
        Future<void> buildFor(Set<String> migrated) async {
          await tester.pumpWidget(
            MaterialApp(
              theme: buildTheme(),
              home: Builder(
                builder: (context) {
                  built = buildBottomToolPill(
                    context,
                    session,
                    migrated: migrated,
                  );
                  return Scaffold(body: built ?? const SizedBox.shrink());
                },
              ),
            ),
          );
          await tester.pumpAndSettle();
        }

        // Outil non migré : aucune pilule.
        session.selectTool('crop');
        await buildFor(const {});
        expect(built, isNull);
        expect(find.byType(BottomToolPill), findsNothing);

        // Outil migré sans options (la Main) : aucune pilule.
        session.selectTool('hand');
        await buildFor(const {'hand'});
        expect(built, isNull);
        expect(find.byType(BottomToolPill), findsNothing);

        // Outil migré avec options (Photo) : pilule et contrôles.
        session.selectTool('photo');
        await buildFor(const {'photo'});
        expect(built, isA<BottomToolPill>());
        expect(find.byType(BottomToolPill), findsOneWidget);
        expect(
          find.byKey(const ValueKey('bottom-pill-photo-effects')),
          findsOneWidget,
        );

        // Les options de Recadrage vivent dans Propriétés : plus de pilule.
        session.selectTool('crop');
        await buildFor(const {'crop'});
        expect(built, isNull);
        expect(find.byType(BottomToolPill), findsNothing);
      },
    );
  });

  testWidgets(
    'tous les outils à pilule utilisent la zone de scroll sans scroll interne',
    (tester) async {
      _useSurface(tester, const Size(1200, 900));
      final session = MockSession();
      addTearDown(session.dispose);

      for (final id in const ['fill', 'detailBrush', 'patch']) {
        session.selectTool(id);
        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: Scaffold(
              body: Builder(
                builder: (context) =>
                    buildBottomToolPill(context, session) ??
                    const SizedBox.shrink(),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.byType(BottomToolPill), findsOneWidget, reason: id);
        expect(
          find.byKey(const ValueKey('bottom-tool-pill-scroll')),
          findsOneWidget,
          reason: id,
        );
        final outer = tester.widget<SingleChildScrollView>(
          find.byKey(const ValueKey('bottom-tool-pill-scroll')),
        );
        expect(outer.scrollDirection, Axis.horizontal, reason: id);
        expect(outer.physics, isA<ClampingScrollPhysics>(), reason: id);
        // Chaque pilule est une capsule horizontale de 46 px de haut, sans
        // défilement interne : seule la rangée d'options défile horizontalement.
        expect(
          find.descendant(
            of: find.byType(BottomPill),
            matching: find.byType(Scrollable),
          ),
          findsNothing,
          reason: id,
        );
        for (final element in find.byType(BottomPill).evaluate()) {
          expect(
            tester.getSize(find.byWidget(element.widget)).height,
            46,
            reason: id,
          );
        }
        expect(tester.takeException(), isNull, reason: id);
      }
    },
  );

  testWidgets(
    'Texte, Dessin, Plume, Rognage, Sélection de calque, Sélection et Déformation n’ont plus de pilule du bas : leurs propriétés vivent dans Propriétés',
    (tester) async {
      _useSurface(tester, const Size(1200, 900));
      final session = MockSession();
      addTearDown(session.dispose);
      for (final id in const [
        'text',
        'draw',
        'pen',
        'crop',
        'layerSelect',
        'select',
        'warp',
      ]) {
        session.selectTool(id);
        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: Builder(
              builder: (context) {
                final pill = buildBottomToolPill(context, session);
                return Scaffold(body: pill ?? const SizedBox.shrink());
              },
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.byType(BottomToolPill), findsNothing, reason: id);
      }
    },
  );

  group('EditorScreen en mode migration progressive', () {
    testWidgets('garde le panneau de repli pour un outil non migré', (
      tester,
    ) async {
      _useSurface(tester, const Size(1200, 1200));
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');
      session.selectTool('text');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(
            session: session,
            migratedBottomPillTools: const {},
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(session.activeToolId, 'text');
      expect(find.byType(ToolSettingsPanel), findsOneWidget);
      expect(find.byType(BottomToolPill), findsNothing);
    });

    testWidgets(
      'expose Recadrage dans Propriétés et laisse Dessin au panneau de repli',
      (tester) async {
        _useSurface(tester, const Size(1200, 1200));
        final session = MockSession();
        addTearDown(session.dispose);
        session.selectLayer('l-bg');

        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: EditorScreen(
              session: session,
              migratedBottomPillTools: const {'crop'},
            ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.tap(find.byKey(const ValueKey('rail-tool-crop')));
        await tester.pumpAndSettle();
        expect(session.activeToolId, 'crop');
        expect(find.byType(BottomToolPill), findsNothing);
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(find.byKey(const ValueKey('editor-rail')), findsOneWidget);
        expect(
          find.byKey(const ValueKey('crop-properties-panel')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('control-choice-tool:crop-ratio')),
          findsOneWidget,
        );

        await tester.tap(find.byKey(const ValueKey('rail-tool-draw')));
        await tester.pumpAndSettle();
        expect(session.activeToolId, 'draw');
        expect(find.byType(BottomToolPill), findsNothing);
        expect(find.byType(ToolSettingsPanel), findsOneWidget);
      },
    );

    testWidgets(
      'la Main est le mode racine sans bouton, pilule ni panneau latéral',
      (tester) async {
        _useSurface(tester, const Size(1200, 1200));
        final session = MockSession();
        addTearDown(session.dispose);

        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: EditorScreen(
              session: session,
              migratedBottomPillTools: const {'hand'},
            ),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.byKey(const ValueKey('rail-tool-hand')), findsNothing);
        expect(find.byType(BottomToolPill), findsNothing);
        // Un outil non migré (Recadrage) ouvre son panneau latéral ; le
        // mode racine (Main) n'a pas de bouton.
        await tester.tap(find.byKey(const ValueKey('rail-tool-crop')));
        await tester.pumpAndSettle();
        expect(session.activeToolId, 'crop');
        expect(find.byType(ToolSettingsPanel), findsOneWidget);
        expect(find.byType(BottomToolPill), findsNothing);
      },
    );
  });
}
