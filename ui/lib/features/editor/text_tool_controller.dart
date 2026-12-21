import 'package:material_ui/material_ui.dart';

/// Demandes d'édition de contenu texte entre le canevas, la pilule du bas et
/// le panneau Texte.
class TextToolController extends ChangeNotifier {
  bool _pendingContentEdit = false;

  /// Demande l'ouverture du panneau Texte avec le champ de contenu focalisé
  /// et son texte sélectionné.
  void requestContentEdit() {
    _pendingContentEdit = true;
    notifyListeners();
  }

  /// Consomme une demande en attente (appelé par le panneau Texte).
  bool consumeContentEdit() {
    if (!_pendingContentEdit) return false;
    _pendingContentEdit = false;
    return true;
  }
}
