import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  test(
    'les doublons photo sont fusionnés dans les descripteurs canoniques',
    () {
      final patch = catalog.toolById('patch')!;
      final mode = patch.options.firstWhere((option) => option.id == 'mode');
      expect(mode.options, ['Clonage', 'Objet', 'Réparation', 'Correcteur']);

      final light = catalog.toolById('lightBrush');
      expect(light, isNull);
      final draw = catalog.toolById('draw')!;
      final drawMode = draw.options.firstWhere((option) => option.id == 'mode');
      expect(drawMode.options, [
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
      ]);

      final detail = catalog.toolById('detailBrush')!;
      expect(detail.name, 'Saturer');
      expect(detail.options.any((option) => option.id == 'mode'), isFalse);

      final wand = catalog.toolById('wand')!;
      expect(
        wand.options.any((option) => option.id == 'smoothness'),
        isTrue,
        reason: 'la sélection couleur unifiée expose l’adoucissement',
      );

      for (final legacy in const ['fill', 'detailBrush', 'patch', 'wand']) {
        expect(
          catalog.hiddenRailToolIds.contains(legacy),
          isTrue,
          reason: '$legacy doit rester hors rail',
        );
      }
      expect(
        catalog.hiddenRailToolIds.contains('warp'),
        isFalse,
        reason: 'la Déformation est de nouveau un outil racine',
      );
      for (final removed in const [
        'colorSelect',
        'clone',
        'repair',
        'dodge',
        'burn',
        'sharpenBrush',
        'softenBrush',
        'saturate',
      ]) {
        expect(catalog.toolById(removed), isNull, reason: removed);
      }
    },
  );

  testWidgets('la pilule photo expose les outils fusionnés sans doublon', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(1200, 900);
    addTearDown(tester.view.reset);
    final session = MockSession();
    addTearDown(session.dispose);
    session.selectLayer('l-bg');

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: EditorScreen(session: session),
      ),
    );
    await tester.pumpAndSettle();

    final photoPill = find.byKey(const ValueKey('rail-pill-photo-tools'));
    expect(photoPill, findsOneWidget);
    final toolButtons =
        find
            .descendant(
              of: photoPill,
              matching: find.byWidgetPredicate(
                (widget) =>
                    widget.key is ValueKey<String> &&
                    (widget.key! as ValueKey<String>).value.startsWith(
                      'rail-tool-',
                    ),
              ),
            )
            .evaluate()
            .toList()
          ..sort(
            (a, b) => tester
                .getTopLeft(find.byKey(a.widget.key!))
                .dy
                .compareTo(tester.getTopLeft(find.byKey(b.widget.key!)).dy),
          );
    expect(
      toolButtons.map(
        (element) => (element.widget.key! as ValueKey<String>).value,
      ),
      ['rail-tool-photo'],
    );
    // La Déformation est un outil racine distinct, dans sa propre pilule.
    expect(find.byKey(const ValueKey('rail-pill-warp-tools')), findsOneWidget);
    expect(find.byKey(const ValueKey('rail-tool-warp')), findsOneWidget);
    expect(
      find.descendant(
        of: photoPill,
        matching: find.byKey(const ValueKey('rail-tool-warp')),
      ),
      findsNothing,
    );
    for (final hidden in const [
      'colorSelect',
      'clone',
      'repair',
      'dodge',
      'burn',
      'sharpenBrush',
      'softenBrush',
      'saturate',
      'fill',
      'detailBrush',
      'patch',
      'wand',
    ]) {
      expect(
        find.byKey(ValueKey('rail-tool-$hidden')),
        findsNothing,
        reason: '$hidden ne doit plus apparaître dans le rail',
      );
    }

    // Le bouton Photo éclate ses 4 options en 4 pilules d'un bouton chacune.
    await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
    await tester.pumpAndSettle();
    const photoPills = {
      'bottom-pill-photo-effects': 'Effets',
      'bottom-pill-photo-styles': 'Styles',
      'bottom-pill-photo-automatic': 'Automatique',
      'bottom-pill-photo-settings': 'Réglages',
    };
    for (final entry in photoPills.entries) {
      final pill = find.byKey(ValueKey(entry.key));
      expect(pill, findsOneWidget, reason: entry.key);
      expect(
        find.descendant(
          of: pill,
          matching: find.byKey(ValueKey('rail-panel-${entry.value}')),
        ),
        findsOneWidget,
        reason: entry.value,
      );
      expect(
        find.descendant(of: pill, matching: find.byType(PillButton)),
        findsOneWidget,
        reason: entry.value,
      );
    }
    expect(find.byKey(const ValueKey('bottom-pill-photo')), findsNothing);
    final effectsIcon = tester
        .widget<PillButton>(find.byKey(const ValueKey('rail-panel-Effets')))
        .icon;
    final stylesIcon = tester
        .widget<PillButton>(find.byKey(const ValueKey('rail-panel-Styles')))
        .icon;
    expect(stylesIcon, Icons.style_outlined);
    expect(stylesIcon, isNot(effectsIcon));

    // Fermer les options réaffiche le rail d'outils.
    await tester.tap(find.byKey(const ValueKey('bottom-options-close-button')));
    await tester.pumpAndSettle();

    // L'outil Dessin fusionné (Peinture, Estompe, Gomme) vit dans la pilule
    // des outils de dessin, sans les anciens boutons séparés.
    final drawingPill = find.byKey(const ValueKey('rail-pill-drawing-tools'));
    expect(
      find.descendant(
        of: drawingPill,
        matching: find.byKey(const ValueKey('rail-tool-draw')),
      ),
      findsOneWidget,
    );
    for (final legacy in const ['brush', 'erase', 'smudge']) {
      expect(
        find.byKey(ValueKey('rail-tool-$legacy')),
        findsNothing,
        reason: '$legacy est fusionné dans Dessin',
      );
    }

    // La Sélection par couleur est intégrée comme forme Couleur de l'outil
    // Sélection : l'ancien bouton wand disparaît du rail.
    final selectionPill = find.byKey(
      const ValueKey('rail-pill-selection-tools'),
    );
    final selectButton = find.byKey(const ValueKey('rail-tool-select'));
    expect(
      find.descendant(of: selectionPill, matching: selectButton),
      findsOneWidget,
    );
    expect(find.byKey(const ValueKey('rail-tool-wand')), findsNothing);
    expect(
      find.descendant(of: photoPill, matching: selectButton),
      findsNothing,
    );

    // Éclaircir / Assombrir et les modes Netteté/Adoucir sont désormais des
    // modes de Dessin : l'ancien bouton lightBrush disparaît du rail.
    expect(find.byKey(const ValueKey('rail-tool-lightBrush')), findsNothing);

    // Remplissage et Saturer sont désormais des modes de Dessin, plus des
    // outils du rail.
    expect(find.byKey(const ValueKey('rail-tool-fill')), findsNothing);
    expect(find.byKey(const ValueKey('rail-tool-detailBrush')), findsNothing);

    // Tampon & réparation disparaît aussi du rail : Clonage et Réparation
    // sont désormais des modes de Dessin.
    expect(find.byKey(const ValueKey('rail-tool-patch')), findsNothing);
    final drawButton = find.byKey(const ValueKey('rail-tool-draw'));
    expect(
      find.descendant(of: drawingPill, matching: drawButton),
      findsOneWidget,
    );
  });

  test('MockSession journalise le libellé de la variante active', () {
    final session = MockSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Fusion', width: 64, height: 64),
    );

    void strokeWith(String tool, String? mode, String expectedLabel) {
      session.selectTool(tool);
      if (mode != null) {
        session.setChoice('tool:$tool', 'mode', mode);
      }
      session.beginStroke(x: 20, y: 20);
      session.updateStroke(x: 28, y: 28);
      session.endStroke();
      expect(session.history.last.label, expectedLabel, reason: '$tool/$mode');
    }

    strokeWith('draw', 'Clonage', 'Clonage');
    strokeWith('draw', 'Réparation', 'Réparation');
    strokeWith('draw', 'Estompe', 'Estompe');
    strokeWith('draw', 'Netteté', 'Netteté');
    strokeWith('draw', 'Adoucir', 'Adoucir');
    strokeWith('draw', 'Exposition', 'Exposition');
    strokeWith('draw', 'Saturer', 'Saturer');
  });

  testWidgets(
    'la pilule Photo sous Réglages ne contient plus de raccourcis de réglages',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(1200, 900);
      addTearDown(tester.view.reset);
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectLayer('l-bg');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
      await tester.pumpAndSettle();

      double y(String key) => tester.getTopLeft(find.byKey(ValueKey(key))).dy;
      expect(y('rail-panel-Effets'), lessThan(y('rail-panel-Styles')));
      expect(y('rail-panel-Styles'), lessThan(y('rail-panel-Automatique')));
      for (final pillKey in const [
        'bottom-pill-photo-effects',
        'bottom-pill-photo-styles',
        'bottom-pill-photo-automatic',
        'bottom-pill-photo-settings',
      ]) {
        expect(find.byKey(ValueKey(pillKey)), findsOneWidget, reason: pillKey);
      }

      final settingsPill = find.byKey(
        const ValueKey('bottom-pill-photo-settings'),
      );
      expect(settingsPill, findsOneWidget);
      expect(
        find.descendant(
          of: settingsPill,
          matching: find.byKey(const ValueKey('rail-panel-Réglages')),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(of: settingsPill, matching: find.byType(PillButton)),
        findsOneWidget,
      );
      expect(y('rail-panel-Automatique'), lessThan(y('rail-panel-Réglages')));
      expect(
        find.byKey(const ValueKey('bottom-pill-photo-adjustments')),
        findsNothing,
      );
      for (final spec in catalog.adjustments) {
        expect(
          find.byKey(ValueKey('photo-adjustment-${spec.id}')),
          findsNothing,
          reason: spec.id,
        );
      }

      // Les réglages restent uniquement dans le panneau Réglages.
      await tester.tap(find.byKey(const ValueKey('rail-panel-Réglages')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('photo-panel-Réglages')),
        findsOneWidget,
      );
      expect(find.textContaining('18 disponibles'), findsOneWidget);
    },
  );
}
