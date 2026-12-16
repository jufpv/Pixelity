import 'package:material_ui/material_ui.dart';

import 'theme.dart';
import 'widgets.dart';

/// Pilule flottante en verre : enveloppe commune des groupes de boutons des
/// rails de l'éditeur (même rayon, même flou, même teinte).
///
/// Par défaut verticale (rails) ; `axis: Axis.horizontal` aligne ses
/// [children] côte à côte, par exemple « Annuler | Plus ».
class Pill extends StatelessWidget {
  const Pill({
    super.key,
    this.child,
    this.children,
    this.axis = Axis.vertical,
    this.padding,
  }) : assert(child != null || children != null);

  final Widget? child;
  final List<Widget>? children;
  final Axis axis;
  final EdgeInsetsGeometry? padding;

  @override
  Widget build(BuildContext context) {
    final content = children == null
        ? child!
        : Flex(
            direction: axis,
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: axis == Axis.horizontal
                ? CrossAxisAlignment.center
                : CrossAxisAlignment.stretch,
            children: children!,
          );
    final resolvedPadding = padding ??
        (axis == Axis.horizontal
            ? const EdgeInsets.all(4)
            : const EdgeInsets.symmetric(vertical: 4));
    return GlassPanel(
      radius: 23,
      blur: 22,
      child: Padding(padding: resolvedPadding, child: content),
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
    this.iconBuilder,
  });

  final IconData icon;
  final String tooltip;
  final bool active;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;
  final Widget Function(Color color)? iconBuilder;

  static const double height = 38;
  static const double horizontalPadding = 3;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      container: true,
      button: true,
      enabled: onTap != null,
      selected: active,
      label: tooltip,
      excludeSemantics: true,
      child: Padding(
        padding: const EdgeInsets.symmetric(
          horizontal: horizontalPadding,
          vertical: 1,
        ),
        child: Tooltip(
          message: tooltip,
          child: Material(
            color: active ? Colors.white : Colors.transparent,
            shape: const CircleBorder(),
            clipBehavior: Clip.antiAlias,
            child: InkWell(
              onTap: onTap,
              onLongPress: onLongPress,
              canRequestFocus: onTap != null,
              customBorder: const CircleBorder(),
              focusColor: Pal.accent.withValues(alpha: 0.48),
              hoverColor: Colors.white.withValues(alpha: 0.14),
              child: SizedBox(
                width: double.infinity,
                height: height,
                child: Center(
                  child: iconBuilder != null
                      ? iconBuilder!(active ? Colors.black : Colors.white)
                      : Icon(
                          icon,
                          size: 18,
                          color: active ? Colors.black : Colors.white,
                        ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
