import 'catalog.dart';
import 'models.dart';
import 'session.dart';

/// Vrai si les réglages courants du pinceau correspondent à [brush].
bool brushPresetMatches(
  PixelitySession session,
  String ownerId,
  BrushSpec brush,
) {
  final options = toolById('draw')!.options;
  double value(String id) => session
      .numberValue(ownerId, options.firstWhere((c) => c.id == id))
      .toDouble();
  bool close(String id, double expected) =>
      (value(id) - expected).abs() < 0.001;
  return close('size', brush.size) &&
      close('hardness', brush.hardness) &&
      close('opacity', brush.opacity) &&
      close('flow', brush.flow) &&
      close('smoothing', brush.smoothing) &&
      close('spacing', brush.spacing);
}

/// Applique les réglages du préréglage [brush] au pinceau, y compris les
/// valeurs masquées de l'interface (flux, stabilisation, espacement).
void applyBrushPreset(PixelitySession session, String ownerId, BrushSpec brush) {
  session.setNumber(ownerId, 'size', brush.size);
  session.setNumber(ownerId, 'hardness', brush.hardness);
  session.setNumber(ownerId, 'opacity', brush.opacity);
  session.setNumber(ownerId, 'flow', brush.flow);
  session.setNumber(ownerId, 'smoothing', brush.smoothing);
  session.setNumber(ownerId, 'spacing', brush.spacing);
}

/// Empreinte des réglages de pinceau qui déterminent le préréglage coché.
String brushPresetSignature(PixelitySession session, String ownerId) {
  final options = toolById('draw')!.options;
  final buffer = StringBuffer();
  for (final id in const [
    'size',
    'hardness',
    'opacity',
    'flow',
    'smoothing',
    'spacing',
  ]) {
    final control = options.firstWhere((c) => c.id == id);
    buffer
      ..write(session.numberValue(ownerId, control))
      ..write('|');
  }
  return buffer.toString();
}
