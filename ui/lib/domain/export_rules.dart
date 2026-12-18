/// Règles métier de l'export : formats avec perte, transparence, estimation
/// de taille et mise à l'échelle depuis un préréglage de largeur.
///
/// Extraites de la feuille d'export pour être testables indépendamment de
/// l'interface.
String _normalizeFormat(String formatId) => formatId.trim().toLowerCase();

/// Vrai si le format d'export est avec perte (lossy).
bool exportFormatIsLossy(String formatId) {
  final id = _normalizeFormat(formatId);
  return id == 'jpeg' || id == 'webp' || id == 'heic';
}

/// Vrai si le format d'export prend en charge le canal alpha.
bool exportFormatSupportsAlpha(String formatId) {
  final id = _normalizeFormat(formatId);
  return id == 'png' || id == 'webp' || id == 'tiff' || id == 'svg';
}

/// Estimation du poids en octets pour [pixels] pixels exportés dans [format]
/// avec la qualité [quality] (0 à 1).
int estimateExportBytes({
  required String format,
  required int pixels,
  required double quality,
}) {
  final p = pixels;
  final bytes = switch (_normalizeFormat(format)) {
    'png' => p * 0.95,
    'jpeg' => p * 0.22 * (0.4 + quality),
    'webp' => p * 0.16 * (0.4 + quality),
    'tiff' => p * 3.0,
    'psd' => p * 0.7,
    'svg' => p * 0.35,
    _ => p * 0.5,
  };
  return bytes.round();
}

/// Facteur d'échelle correspondant à un préréglage de largeur [presetWidth]
/// pour un document de largeur [documentWidth]. Une largeur nulle signifie
/// « Original » (échelle 1).
double exportScaleForWidthPreset({
  required int presetWidth,
  required int? documentWidth,
}) {
  if (presetWidth == 0) return 1.0;
  return (presetWidth / (documentWidth ?? presetWidth))
      .clamp(0.05, 2)
      .toDouble();
}
