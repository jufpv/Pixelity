import '../domain/session.dart';

/// Métadonnées de transport associées à une [CanvasFrame] sans modifier le
/// contrat public de `domain/session.dart`.
///
/// Les frames du moteur GPU arrivent déjà **prémultipliées** (résolution sRGB
/// prémultipliée dans le shader GPU, sans passe CPU plein cadre ; repli legacy
/// prémultiplié en place côté Rust, sans allocation Dart). Les frames CPU
/// gardent le format historique RGBA8 sRGB droit. Le canevas consulte ce
/// registre pour éviter le `premultiplyRgba` O(n) sur les frames GPU et décoder
/// directement les pixels.
final Expando<bool> _premultipliedFrames =
    Expando<bool>('pixelity.frame.premultiplied');

/// Marque [frame] comme prémultipliée (`true`) ou droite (`false`).
void markFramePremultiplied(CanvasFrame frame, bool premultiplied) {
  _premultipliedFrames[frame] = premultiplied;
}

/// Vrai si les pixels de [frame] sont déjà prémultipliés (frame GPU).
bool isFramePremultiplied(CanvasFrame frame) =>
    _premultipliedFrames[frame] ?? false;
