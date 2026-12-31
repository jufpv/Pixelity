import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pill.dart';
import '../../core/theme.dart';

/// État partagé de l'ébauche de Plume entre le canevas et le panneau
/// Propriétés.
///
/// Le canevas reste propriétaire du tracé en cours ; il publie seulement le
/// nombre de points et l'action de validation pour que le bouton « Terminer
/// tracé » du panneau Propriétés reflète l'ébauche en cours.
class PenDraftController extends ChangeNotifier {
  int _pointCount = 0;
  VoidCallback? _onFinish;
  VoidCallback? _onUndoLastPoint;

  /// Action du bouton unique Valider, nulle tant que le tracé est trop court.
  VoidCallback? get onValidate => _pointCount >= 2 ? _onFinish : null;

  /// Vrai lorsqu'une ébauche possède au moins un nœud annulable.
  bool get hasDraft => _pointCount > 0 && _onUndoLastPoint != null;

  /// Retire le dernier nœud de l'ébauche en cours. Retourne `false` si aucune
  /// ébauche n'est active, afin que l'appelant puisse annuler l'historique.
  bool undoLastPoint() {
    final callback = _onUndoLastPoint;
    if (_pointCount <= 0 || callback == null) return false;
    callback();
    return true;
  }

  /// Met à jour l'état publié par le canevas.
  void sync({
    required int pointCount,
    VoidCallback? onFinish,
    VoidCallback? onUndoLastPoint,
  }) {
    final changed = _pointCount != pointCount;
    _pointCount = pointCount;
    _onFinish = onFinish;
    _onUndoLastPoint = onUndoLastPoint;
    if (changed) notifyListeners();
  }

  /// Efface l'ébauche publiée (changement d'outil, nouveau document, etc.).
  void clear() {
    sync(pointCount: 0);
  }
}

/// Bouton compact Valider de l'ébauche, utilisé par l'overlay du canevas
/// lorsque le panneau Propriétés n'est pas présent (tests isolés).
class PenDraftActions extends StatelessWidget {
  const PenDraftActions({super.key, required this.onValidate});

  final VoidCallback? onValidate;

  @override
  Widget build(BuildContext context) {
    final strings = AppStrings.of(context);
    final enabled = onValidate != null;
    return KeyedSubtree(
      key: const ValueKey('pen-finish-path'),
      child: SizedBox(
        width: PillButton.width,
        child: PillButton(
          key: const ValueKey('pen-validate-path'),
          icon: Icons.done,
          tooltip: strings.t('penValidate'),
          active: false,
          onTap: onValidate,
          iconBuilder: enabled
              ? null
              : (_) => const Icon(Icons.done, size: 18, color: Pal.textFaint),
        ),
      ),
    );
  }
}
