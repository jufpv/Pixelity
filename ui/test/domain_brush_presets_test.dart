import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/brush_presets.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;

void main() {
  num valueOf(MockSession session, String owner, String controlId) {
    final tool = catalog.toolById('draw')!;
    final control = tool.options.firstWhere((c) => c.id == controlId);
    return session.numberValue(owner, control);
  }

  test('applyBrushPreset écrit les six valeurs et correspond au preset', () {
    final session = MockSession();
    addTearDown(session.dispose);
    final owner = catalog.toolOwnerId('draw');
    final brush = catalog.brushes.first;

    applyBrushPreset(session, owner, brush);

    expect(valueOf(session, owner, 'size'), closeTo(brush.size, 0.001));
    expect(valueOf(session, owner, 'hardness'), closeTo(brush.hardness, 0.001));
    expect(valueOf(session, owner, 'opacity'), closeTo(brush.opacity, 0.001));
    expect(valueOf(session, owner, 'flow'), closeTo(brush.flow, 0.001));
    expect(
      valueOf(session, owner, 'smoothing'),
      closeTo(brush.smoothing, 0.001),
    );
    expect(valueOf(session, owner, 'spacing'), closeTo(brush.spacing, 0.001));
    expect(brushPresetMatches(session, owner, brush), isTrue);
  });

  test('un autre pinceau ne correspond pas après modification', () {
    final session = MockSession();
    addTearDown(session.dispose);
    final owner = catalog.toolOwnerId('draw');
    final brush = catalog.brushes[0];
    final other = catalog.brushes[1];

    applyBrushPreset(session, owner, brush);
    expect(brushPresetMatches(session, owner, brush), isTrue);
    expect(brushPresetMatches(session, owner, other), isFalse);

    session.setNumber(owner, 'size', brush.size + 1);
    expect(brushPresetMatches(session, owner, brush), isFalse);
    expect(brushPresetMatches(session, owner, other), isFalse);
  });
}
