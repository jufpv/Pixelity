import 'package:material_ui/material_ui.dart';

/// Mode d'interaction de l'outil Déformation.
enum WarpToolMode {
  /// Grille 3×3 : quatre coins, bords et centre manipulables.
  grid,

  /// Pinceau de déformation locale historique.
  brush,
}

/// Petit contrôleur partagé entre la pilule du bas et le canevas pour
/// basculer entre la grille et le pinceau, et réinitialiser la grille après
/// validation ou annulation.
class WarpToolController extends ChangeNotifier {
  WarpToolMode _mode = WarpToolMode.grid;
  int _resetToken = 0;

  WarpToolMode get mode => _mode;
  bool get isGrid => _mode == WarpToolMode.grid;
  bool get isBrush => _mode == WarpToolMode.brush;

  /// Incrémenté quand le canevas doit relire la grille depuis le calque.
  int get resetToken => _resetToken;

  void setMode(WarpToolMode mode) {
    if (_mode == mode) return;
    _mode = mode;
    _resetToken++;
    notifyListeners();
  }

  void requestGridReset() {
    _resetToken++;
    notifyListeners();
  }
}
