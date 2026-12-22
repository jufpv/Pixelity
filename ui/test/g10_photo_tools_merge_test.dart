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

    // Le bouton Photo ouvre ses options (Effets, Styles, Automatique) dans
    // la première pilule, puis Réglages en tête de la pilule des réglages.
    await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
    await tester.pumpAndSettle();
    final photoOptions = find.byKey(const ValueKey('bottom-pill-photo'));
    expect(photoOptions, findsOneWidget);
    for (final panelId in const ['Effets', 'Styles', 'Automatique']) {
      expect(
        find.descendant(
          of: photoOptions,
          matching: find.byKey(ValueKey('rail-panel-$panelId')),
        ),
        findsOneWidget,
        reason: panelId,
      );
    }
    expect(
      find.descendant(
        of: find.byKey(const ValueKey('bottom-pill-photo-adjustments')),
        matching: find.byKey(const ValueKey('rail-panel-Réglages')),
      ),
      findsOneWidget,
    );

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
    'les options Photo placent Réglages en tête de la pillule des réglages directs',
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

      final adjustmentsPill = find.byKey(
        const ValueKey('bottom-pill-photo-adjustments'),
      );
      expect(adjustmentsPill, findsOneWidget);
      expect(
        find.descendant(
          of: adjustmentsPill,
          matching: find.byKey(const ValueKey('rail-panel-Réglages')),
        ),
        findsOneWidget,
      );
      expect(y('rail-panel-Automatique'), lessThan(y('rail-panel-Réglages')));
      expect(
        y('rail-panel-Réglages'),
        lessThan(y('photo-adjustment-exposure')),
      );
      expect(
        find.descendant(of: adjustmentsPill, matching: find.byType(PillButton)),
        findsNWidgets(catalog.adjustments.length + 1),
      );
      for (var i = 0; i < catalog.adjustments.length; i++) {
        final spec = catalog.adjustments[i];
        final button = find.byKey(ValueKey('photo-adjustment-${spec.id}'));
        expect(button, findsOneWidget, reason: spec.id);
        if (i > 0) {
          final previous = catalog.adjustments[i - 1];
          expect(
            y('photo-adjustment-${previous.id}'),
            lessThan(y('photo-adjustment-${spec.id}')),
            reason: '${previous.id} puis ${spec.id}',
          );
        }
      }
      expect(
        tester
            .widget<PillButton>(
              find.byKey(const ValueKey('photo-adjustment-exposure')),
            )
            .tooltip,
        'Exposition',
      );
      expect(
        tester
            .widget<PillButton>(
              find.byKey(const ValueKey('photo-adjustment-exposure')),
            )
            .icon,
        Icons.exposure,
      );
      expect(
        tester
            .widget<PillButton>(
              find.byKey(const ValueKey('photo-adjustment-superResolution')),
            )
            .tooltip,
        'Super résolution',
      );

      final exposure = find.byKey(const ValueKey('photo-adjustment-exposure'));
      await tester.ensureVisible(exposure);
      await tester.pumpAndSettle();
      await tester.tap(exposure);
      await tester.pumpAndSettle();

      expect(find.byKey(const ValueKey('photo-panel-Réglages')), findsNothing);
      expect(
        find.byKey(const ValueKey('photo-panel-sheet-Réglage:exposure')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('photo-panel-Réglage:exposure')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('adjustments-detail-back')),
        findsNothing,
      );
      expect(tester.widget<PillButton>(exposure).active, isTrue);

      // Chaque réglage dispose de sa propre fenêtre.
      await tester.tap(
        find.byKey(const ValueKey('photo-panel-close-Réglage:exposure')),
      );
      await tester.pumpAndSettle();
      final superResolution = find.byKey(
        const ValueKey('photo-adjustment-superResolution'),
      );
      await tester.ensureVisible(superResolution);
      await tester.pumpAndSettle();
      await tester.tap(superResolution);
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('photo-panel-Réglages')), findsNothing);
      expect(
        find.byKey(const ValueKey('photo-panel-sheet-Réglage:superResolution')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('photo-panel-Réglage:superResolution')),
        findsOneWidget,
      );
      expect(tester.widget<PillButton>(superResolution).active, isTrue);
    },
  );
}
