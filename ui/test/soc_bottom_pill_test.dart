import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/domain/controls.dart';
import 'package:imagin/features/editor/bottom_tool_controls.dart';
import 'package:imagin/features/editor/bottom_tool_pill.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/tool_bottom_router.dart';
import 'package:imagin/features/editor/tool_settings_panel.dart';
import 'package:material_ui/material_ui.dart';

/// Session de test qui mémorise les actions exécutées par les contrôles.
class _TrackingMockSession extends MockSession {
  final List<String> actions = <String>[];

  @override
  void runToolAction(String ownerId, String controlId) {
    actions.add('$ownerId/$controlId');
    super.runToolAction(ownerId, controlId);
  }
}

void _useSurface(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

Future<void> _tapControlLabel(
  WidgetTester tester,
  Key key,
  String label,
) async {
  final control = find.byKey(key);
  final text = find.descendant(of: control, matching: find.text(label));
  final target = text.evaluate().isNotEmpty ? text : control;
  await tester.tap(target);
  await tester.pumpAndSettle();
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
      final session = _TrackingMockSession();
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

      expect(
        find.byKey(const ValueKey('control-choice-tool:crop-ratio')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-slider-tool:crop-straighten')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-choice-tool:crop-cropOverlay')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-toggle-tool:crop-deleteOutside')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('control-action-tool:crop-resetCrop')),
        findsOneWidget,
      );
      expect(find.byType(BottomControlDivider), findsWidgets);

      // Curseur : le glissement met à jour la valeur de session.
      final straighten = option('straighten');
      expect(session.numberValue('tool:crop', straighten), 0);
      final slider = find.descendant(
        of: find.byKey(const ValueKey('control-slider-tool:crop-straighten')),
        matching: find.byType(Slider),
      );
      expect(slider, findsOneWidget);
      await tester.drag(slider, const Offset(30, 0));
      await tester.pumpAndSettle();
      final straightened = session
          .numberValue('tool:crop', straighten)
          .toDouble();
      expect(straightened, isNot(0));
      expect(straightened, inInclusiveRange(-45, 45));

      // Bascule : toucher le libellé inverse la valeur.
      final deleteOutside = option('deleteOutside');
      expect(session.numberValue('tool:crop', deleteOutside), 1);
      await _tapControlLabel(
        tester,
        const ValueKey('control-toggle-tool:crop-deleteOutside'),
        'Supprimer les pixels hors zone',
      );
      expect(session.numberValue('tool:crop', deleteOutside), 0);

      // Choix : sélectionner une option met à jour le choix de session.
      final ratio = option('ratio');
      expect(session.choiceValue('tool:crop', ratio), isNot('16:9'));
      await _tapChoiceOption(
        tester,
        const ValueKey('control-choice-tool:crop-ratio'),
        '16:9',
      );
      expect(session.choiceValue('tool:crop', ratio), '16:9');

      // Action : le clic déclenche l'action de session sans erreur.
      await tester.tap(
        find.byKey(const ValueKey('control-action-tool:crop-resetCrop')),
      );
      await tester.pump();
      expect(session.actions, contains('tool:crop/resetCrop'));
      expect(tester.takeException(), isNull);
      // Laisse le toast éventuel expirer avant la fin du test.
      await tester.pump(const Duration(seconds: 4));
      await tester.pumpAndSettle();
    });

    testWidgets(
      'le contrôle de couleur du Pinceau ouvre le sélecteur et met à jour la couleur',
      (tester) async {
        _useSurface(tester, const Size(1200, 900));
        final session = MockSession();
        addTearDown(session.dispose);
        final brush = catalog.toolById('brush')!;
        final color = brush.options.firstWhere((o) => o.id == 'color');

        await tester.pumpWidget(
          MaterialApp(
            theme: buildTheme(),
            home: Scaffold(
              body: Center(
                child: BottomControlList(
                  session: session,
                  ownerId: 'tool:brush',
                  controls: [color],
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final colorControl = find.byKey(
          const ValueKey('control-color-tool:brush-color'),
        );
        expect(colorControl, findsOneWidget);
        expect(
          session.numberValue('tool:brush', color).toInt(),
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
        expect(session.numberValue('tool:brush', color).toInt(), 0xFFE4572E);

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
        expect(usesBottomToolPill('brush'), isFalse);
        expect(usesBottomToolPill('brush', migrated: {'crop'}), isFalse);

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

        // Outil migré avec options (Recadrage) : pilule et contrôles.
        session.selectTool('crop');
        await buildFor(const {'crop'});
        expect(built, isA<BottomToolPill>());
        expect(find.byType(BottomToolPill), findsOneWidget);
        expect(find.byType(BottomControlList), findsOneWidget);
        expect(
          find.byKey(const ValueKey('control-slider-tool:crop-straighten')),
          findsOneWidget,
        );
      },
    );
  });

  group('EditorScreen en mode migration progressive', () {
    testWidgets('garde le panneau latéral pour un outil non migré par défaut', (
      tester,
    ) async {
      _useSurface(tester, const Size(1200, 1200));
      final session = MockSession();
      addTearDown(session.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const ValueKey('rail-tool-pen')));
      await tester.pumpAndSettle();
      expect(session.activeToolId, 'pen');
      expect(find.byType(ToolSettingsPanel), findsOneWidget);
      expect(find.byType(BottomToolPill), findsNothing);
    });

    testWidgets(
      'migre Recadrage vers la pilule du bas et laisse les autres au panneau',
      (tester) async {
        _useSurface(tester, const Size(1200, 1200));
        final session = MockSession();
        addTearDown(session.dispose);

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
        expect(find.byType(BottomToolPill), findsOneWidget);
        expect(find.byType(ToolSettingsPanel), findsNothing);
        expect(
          find.byKey(const ValueKey('bottom-tool-pill-surface')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('control-slider-tool:crop-straighten')),
          findsOneWidget,
        );

        await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
        await tester.pumpAndSettle();
        expect(session.activeToolId, 'brush');
        expect(find.byType(BottomToolPill), findsNothing);
        expect(find.byType(ToolSettingsPanel), findsOneWidget);
      },
    );

    testWidgets(
      'migrer la Main ne montre ni pilule du bas ni panneau latéral',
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

        await tester.tap(find.byKey(const ValueKey('rail-tool-hand')));
        await tester.pumpAndSettle();
        expect(session.activeToolId, 'hand');
        expect(find.byType(BottomToolPill), findsNothing);
        expect(find.byType(ToolSettingsPanel), findsNothing);
      },
    );
  });
}
