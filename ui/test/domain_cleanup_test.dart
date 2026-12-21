import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/adjustment_clipboard.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;

void main() {
  setUp(AdjustmentClipboard.clear);
  tearDown(AdjustmentClipboard.clear);

  test(
    'helpers de catalogue : recherche, propriétaire et outils primaires',
    () {
      expect(catalog.toolById('draw')?.name, 'Dessin');
      expect(catalog.toolById('inconnu'), isNull);
      expect(catalog.toolOwnerId('draw'), 'tool:draw');
      expect(catalog.isPrimaryTool('layerSelect'), isTrue);
      expect(catalog.isPrimaryTool('select'), isTrue);
      expect(catalog.isPrimaryTool('wand'), isFalse);
      expect(catalog.isPrimaryTool('draw'), isFalse);
    },
  );

  test('adjustmentValuesOf et AdjustmentClipboard sur exposure', () {
    final session = MockSession();
    addTearDown(session.dispose);

    final spec = catalog.adjustments.firstWhere((a) => a.id == 'exposure');
    final exposure = spec.controls.firstWhere((c) => c.id == 'exposure');
    final preserve = spec.controls.firstWhere(
      (c) => c.id == 'preserveLuminance',
    );

    session.setNumber('draft:exposure', 'exposure', 1.35);
    session.setNumber('draft:exposure', 'contrast', 0.2);

    final values = adjustmentValuesOf(session, 'draft:exposure', spec);
    expect(values.numbers['exposure'], 1.35);
    expect(values.numbers['contrast'], 0.2);
    expect(values.numbers['preserveLuminance'], preserve.defaultValue);
    expect(values.choices, isEmpty);

    expect(AdjustmentClipboard.hasData, isFalse);
    expect(AdjustmentClipboard.paste(session, 'adj:cible', spec), 0);

    AdjustmentClipboard.copy(session, 'draft:exposure', spec);
    expect(AdjustmentClipboard.hasData, isTrue);
    expect(AdjustmentClipboard.spec?.id, 'exposure');
    expect(AdjustmentClipboard.count, values.numbers.length);

    final applied = AdjustmentClipboard.paste(session, 'adj:cible', spec);
    expect(applied, values.numbers.length);
    expect(session.numberValue('adj:cible', exposure), 1.35);
    expect(
      session.numberValue(
        'adj:cible',
        spec.controls.firstWhere((c) => c.id == 'contrast'),
      ),
      0.2,
    );

    AdjustmentClipboard.clear();
    expect(AdjustmentClipboard.hasData, isFalse);
    expect(AdjustmentClipboard.count, 0);
  });
}
