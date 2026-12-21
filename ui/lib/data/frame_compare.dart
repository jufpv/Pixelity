import 'dart:typed_data';

import '../domain/session.dart';
import 'frame_transport.dart';

/// Vrai si [a] et [b] décrivent la même frame affichable.
///
/// La comparaison est volontairement bon marché : identité de l'objet, puis
/// métadonnées de transport et révision de contenu. Le contrat du cœur veut
/// qu'une révision identique décrit un contenu identique pour le même viewport ;
/// parcourir les pixels à chaque notification coûtait un balayage complet du
/// tampon RGBA sur le thread UI.
bool sameCanvasFrame(CanvasFrame a, CanvasFrame b) {
  if (identical(a, b)) return true;
  return a.revision == b.revision &&
      a.width == b.width &&
      a.height == b.height &&
      a.viewport == b.viewport &&
      a.updatedRegion == b.updatedRegion &&
      isFramePremultiplied(a) == isFramePremultiplied(b);
}

/// Comparaison profonde de deux tampons RGBA, réservée aux tests et aux
/// diagnostics : elle ne doit pas être appelée sur le chemin de rendu.
bool sameCanvasPixels(Uint8List a, Uint8List b) {
  if (identical(a, b)) return true;
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}
