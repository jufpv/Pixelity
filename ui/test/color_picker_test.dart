import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/catalog.dart' as catalog;
import 'package:imagin/features/editor/panels/color_picker.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('le sélecteur de couleur est un composant réutilisable', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    int? picked;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: Builder(
            builder: (context) => Center(
              child: ElevatedButton(
                key: const ValueKey('open-color'),
                onPressed: () => showColorPicker(
                  context,
                  title: 'Couleur du pinceau',
                  initialColor: 0xFFF2E6D8,
                  onChanged: (color) => picked = color,
                ),
                child: const Text('Choisir'),
              ),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.byKey(const ValueKey('open-color')));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
    expect(find.text('Couleur du pinceau'), findsOneWidget);
    expect(find.byTooltip('Pipette'), findsOneWidget);

    await tester.tap(
      find.byKey(const ValueKey('color-picker-swatch-${0xFFE4572E}')),
    );
    await tester.pumpAndSettle();
    expect(picked, 0xFFE4572E);

    await tester.tap(find.byTooltip('Fermer'));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('color-picker-sheet')), findsNothing);
  });

  testWidgets('ColorField ouvre le sélecteur et conserve les pastilles rapides', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(430, 900);
    addTearDown(tester.view.reset);

    int? picked;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: ColorField(
            label: 'Couleur',
            prefix: 'champ-couleur',
            colorArgb: 0xFFF2E6D8,
            onChanged: (color) => picked = color,
          ),
        ),
      ),
    );

    await tester.tap(
      find.byKey(const ValueKey('champ-couleur-${0xFFE4572E}')),
    );
    await tester.pump();
    expect(picked, 0xFFE4572E);

    await tester.tap(find.byKey(const ValueKey('champ-couleur-open')));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('color-picker-sheet')), findsOneWidget);
  });

  test('les couleurs sont définies par outil dans le magasin de contrôles', () {
    final session = MockSession();
    addTearDown(session.dispose);

    for (final id in ['brush', 'fill', 'gradient', 'pen', 'freePen', 'shape', 'text']) {
      expect(
        catalog.toolById(id)!.options.where((o) => o.kind.name == 'color'),
        isNotEmpty,
        reason: 'l\'outil $id doit exposer au moins une couleur',
      );
    }

    session.setNumber('tool:brush', 'color', 0xFFFF0000);
    session.setNumber('tool:text', 'color', 0xFF00FF00);
    session.setNumber('tool:shape', 'fill', 0xFF0000FF);
    session.setNumber('tool:shape', 'stroke', 0xFFFFFFFF);

    final brushColor = catalog
        .toolById('brush')!
        .options
        .firstWhere((o) => o.id == 'color');
    final textColor = catalog
        .toolById('text')!
        .options
        .firstWhere((o) => o.id == 'color');
    final shapeFill = catalog
        .toolById('shape')!
        .options
        .firstWhere((o) => o.id == 'fill');
    final shapeStroke = catalog
        .toolById('shape')!
        .options
        .firstWhere((o) => o.id == 'stroke');

    expect(session.numberValue('tool:brush', brushColor).toInt(), 0xFFFF0000);
    expect(session.numberValue('tool:text', textColor).toInt(), 0xFF00FF00);
    expect(session.numberValue('tool:shape', shapeFill).toInt(), 0xFF0000FF);
    expect(session.numberValue('tool:shape', shapeStroke).toInt(), 0xFFFFFFFF);
  });
}
