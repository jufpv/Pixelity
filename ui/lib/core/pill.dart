import 'package:material_ui/material_ui.dart';

import 'theme.dart';
import 'widgets.dart';

/// Pilule flottante en verre : enveloppe commune des groupes de boutons des
/// rails de l'éditeur (même rayon, même flou, même teinte).
class Pill extends StatelessWidget {
  const Pill({
    super.key,
    required this.child,
    this.padding = const EdgeInsets.symmetric(vertical: 4),
  });

  final Widget child;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    return GlassPanel(
      radius: 23,
      blur: 22,
      child: Padding(padding: padding, child: child),
    );
  }
}

/// Bouton d'icône d'une pilule.
///
/// Tous les boutons de pilule (outils comme panneaux) partagent exactement la
/// même taille et la même zone de clic : c'est le seul composant de bouton du
/// rail, à l'exception du bouton de couleurs qui affiche deux pastilles.
class PillButton extends StatelessWidget {
  const PillButton({
    super.key,
    required this.icon,
    required this.tooltip,
    required this.active,
    required this.onTap,
    this.onLongPress,
  });

  final IconData icon;
  final String tooltip;
  final bool active;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;

  static const double height = 38;
  static const double horizontalPadding = 3;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: horizontalPadding,
        vertical: 1,
      ),
      child: Tooltip(
        message: tooltip,
        child: Material(
          color: active ? Pal.accentSoft : Colors.transparent,
          borderRadius: BorderRadius.circular(Radii.s),
          child: InkWell(
            onTap: onTap,
            onLongPress: onLongPress,
            borderRadius: BorderRadius.circular(Radii.s),
            child: SizedBox(
              width: double.infinity,
              height: height,
              child: Center(
                child: Icon(
                  icon,
                  size: 18,
                  color: Colors.white,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
