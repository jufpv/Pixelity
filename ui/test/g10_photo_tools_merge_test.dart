import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/domain/models.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  test(
    'les doublons photo sont fusionnés dans les descripteurs canoniques',
    () {
      final patch = catalog.toolById('patch')!;
      final mode = patch.options.firstWhere((option) => option.id == 'mode');
      expect(mode.options, ['Clonage', 'Objet', 'Réparation', 'Correcteur']);

      final light = catalog.toolById('lightBrush')!;
      final lightMode = light.options.firstWhere(
        (option) => option.id == 'mode',
      );
      expect(lightMode.options, ['Éclaircir', 'Assombrir']);

      final detail = catalog.toolById('detailBrush')!;
      final detailMode = detail.options.firstWhere(
        (option) => option.id == 'mode',
      );
      expect(detailMode.options, ['Netteté', 'Adoucir', 'Saturer']);

      final wand = catalog.toolById('wand')!;
      expect(
        wand.options.any((option) => option.id == 'smoothness'),
        isTrue,
        reason: 'la sélection couleur unifiée expose l’adoucissement',
      );

      for (final legacy in const [
        'colorSelect',
        'clone',
        'repair',
        'dodge',
        'burn',
        'sharpenBrush',
        'softenBrush',
        'saturate',
      ]) {
        expect(
          catalog.hiddenRailToolIds.contains(legacy),
          isTrue,
          reason: '$legacy doit rester hors rail',
        );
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
      isEmpty,
    );
    // La Déformation seule a sa propre pilule entre dessin et photo.
    final warpPill = find.byKey(const ValueKey('rail-pill-warp-tools'));
    expect(warpPill, findsOneWidget);
    expect(
      find.descendant(
        of: warpPill,
        matching: find.byKey(const ValueKey('rail-tool-warp')),
      ),
      findsOneWidget,
    );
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
    ]) {
      expect(
        find.byKey(ValueKey('rail-tool-$hidden')),
        findsNothing,
        reason: '$hidden ne doit plus apparaître dans le rail',
      );
    }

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

    // La Sélection par couleur suit l'outil Sélection dans la pilule de
    // sélection, et n'apparaît plus dans la pilule photo.
    final selectionPill = find.byKey(
      const ValueKey('rail-pill-selection-tools'),
    );
    final wandButton = find.byKey(const ValueKey('rail-tool-wand'));
    final selectButton = find.byKey(const ValueKey('rail-tool-select'));
    expect(
      find.descendant(of: selectionPill, matching: wandButton),
      findsOneWidget,
    );
    expect(find.descendant(of: photoPill, matching: wandButton), findsNothing);
    expect(
      tester.getCenter(wandButton).dy,
      greaterThan(tester.getCenter(selectButton).dy),
    );

    // Éclaircir / Assombrir est un pinceau : bouton dans la pilule de dessin,
    // juste sous Dessin, et retiré de la pilule photo.
    final lightButton = find.byKey(const ValueKey('rail-tool-lightBrush'));
    final drawButton = find.byKey(const ValueKey('rail-tool-draw'));
    expect(
      find.descendant(of: drawingPill, matching: lightButton),
      findsOneWidget,
    );
    expect(find.descendant(of: photoPill, matching: lightButton), findsNothing);
    expect(
      tester.getCenter(lightButton).dy,
      greaterThan(tester.getCenter(drawButton).dy),
    );
    expect(
      tester.getTopLeft(lightButton).dy,
      lessThan(
        tester.getTopLeft(find.byKey(const ValueKey('rail-tool-fill'))).dy,
      ),
    );

    // Détails est aussi un pinceau : bouton dans la pilule de dessin, juste
    // sous Éclaircir / Assombrir, et retiré de la pilule photo.
    final detailButton = find.byKey(const ValueKey('rail-tool-detailBrush'));
    expect(
      find.descendant(of: drawingPill, matching: detailButton),
      findsOneWidget,
    );
    expect(
      find.descendant(of: photoPill, matching: detailButton),
      findsNothing,
    );
    expect(
      tester.getCenter(detailButton).dy,
      greaterThan(tester.getCenter(lightButton).dy),
    );
    expect(
      tester.getTopLeft(detailButton).dy,
      lessThan(
        tester.getTopLeft(find.byKey(const ValueKey('rail-tool-fill'))).dy,
      ),
    );

    // Tampon & réparation rejoint la pilule de dessin, sous Détails, et
    // quitte la pilule photo.
    final patchButton = find.byKey(const ValueKey('rail-tool-patch'));
    expect(
      find.descendant(of: drawingPill, matching: patchButton),
      findsOneWidget,
    );
    expect(find.descendant(of: photoPill, matching: patchButton), findsNothing);
    expect(
      tester.getCenter(patchButton).dy,
      greaterThan(tester.getCenter(detailButton).dy),
    );
    expect(
      tester.getTopLeft(patchButton).dy,
      lessThan(
        tester.getTopLeft(find.byKey(const ValueKey('rail-tool-fill'))).dy,
      ),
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

    strokeWith('patch', 'Clonage', 'Clonage');
    strokeWith('patch', 'Objet', 'Réparation');
    strokeWith('patch', 'Correcteur', 'Réparation');
    strokeWith('lightBrush', 'Éclaircir', 'Éclaircir');
    strokeWith('lightBrush', 'Assombrir', 'Assombrir');
    strokeWith('detailBrush', 'Netteté', 'Netteté');
    strokeWith('detailBrush', 'Adoucir', 'Adoucir');
    strokeWith('detailBrush', 'Saturer', 'Saturer');
  });
}
