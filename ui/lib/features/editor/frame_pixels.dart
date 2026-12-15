import 'dart:typed_data';

/// Convertit des pixels RGBA8 sRGB **non prémultipliés** (format du cœur) en
/// RGBA8 **prémultipliés**, format attendu par `decodeImageFromPixels`.
///
/// Sans cette conversion, les pixels partiellement transparents (bords doux de
/// la gomme, calques à opacité réduite) sont interprétés comme déjà
/// prémultipliés et composés trop clairement sur le damier.
Uint8List premultiplyRgba(Uint8List pixels) {
  final out = Uint8List(pixels.length);
  for (var i = 0; i + 3 < pixels.length; i += 4) {
    final alpha = pixels[i + 3];
    if (alpha == 255) {
      out[i] = pixels[i];
      out[i + 1] = pixels[i + 1];
      out[i + 2] = pixels[i + 2];
      out[i + 3] = 255;
    } else if (alpha > 0) {
      out[i] = (pixels[i] * alpha + 127) ~/ 255;
      out[i + 1] = (pixels[i + 1] * alpha + 127) ~/ 255;
      out[i + 2] = (pixels[i + 2] * alpha + 127) ~/ 255;
      out[i + 3] = alpha;
    }
  }
  return out;
}
