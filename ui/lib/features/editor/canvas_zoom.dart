import 'package:material_ui/material_ui.dart';

/// État de zoom du canevas, partagé entre le geste de pincement, le double-tap
/// et l'indicateur de l'en-tête.
///
/// `factor == 1` correspond à l'ajustement à l'écran. Le pourcentage affiché
/// est le zoom réel par rapport aux pixels du document (`fitScale * factor`).
class CanvasZoom extends ChangeNotifier {
  double _fitScale = 0;
  double _factor = 1;

  double get fitScale => _fitScale;
  double get factor => _factor;
  double get scale => _fitScale * _factor;

  /// Pourcentage réel, borné à l'affichage (1–1600 %).
  int get percent => (_fitScale > 0 ? (scale * 100).round() : 100).clamp(1, 1600);

  bool get isFit => (_factor - 1).abs() < 0.001;

  void setFit(double fit) {
    if (fit <= 0 || (fit - _fitScale).abs() < 0.000001) return;
    _fitScale = fit;
    notifyListeners();
  }

  void setFactor(double factor) {
    final next = factor.clamp(0.05, 60.0);
    if ((next - _factor).abs() < 0.0001) return;
    _factor = next;
    notifyListeners();
  }

  void zoomBy(double ratio) => setFactor(_factor * ratio);

  void fitToScreen() => setFactor(1);

  /// Fixe un zoom exprimé en pourcentage réel (100 % = 1 pixel écran par pixel).
  void setPercent(double percent) {
    if (_fitScale <= 0) return;
    setFactor((percent / 100) / _fitScale);
  }
}

/// Décale le contenu pour que le point du document sous [focal] reste sous les
/// doigts pendant un zoom de rapport [ratio].
///
/// [pan] est le décalage du canevas par rapport au centre du viewport [center],
/// [focal] la position courante du centre des deux doigts (après déplacement),
/// [delta] le déplacement des doigts pendant la frame.
Offset panAfterZoom({
  required Offset pan,
  required Offset focal,
  required Offset center,
  required double ratio,
  Offset delta = Offset.zero,
}) {
  return pan * ratio + (focal - center) * (1 - ratio) + delta * ratio;
}
