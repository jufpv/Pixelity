import 'package:material_ui/material_ui.dart';

import 'pill_side_label.dart';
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
    this.fadeMask,
    this.blurFactor = 1.0,
  }) : assert(child != null || children != null);

  /// Padding uniforme commun à toutes les pilules de l'éditeur.
  static const EdgeInsets defaultPadding = EdgeInsets.all(3);

  final Widget? child;
  final List<Widget>? children;
  final Axis axis;
  final EdgeInsetsGeometry? padding;
  final GlassFadeMask? fadeMask;
  final double blurFactor;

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
    final resolvedPadding = padding ?? defaultPadding;
    return GlassPanel(
      radius: 23,
      blur: Pal.pillBlur,
      tint: Pal.pillTint,
      fadeMask: fadeMask,
      blurFactor: blurFactor,
      grouped: true,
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
    this.sideLabel,
  });

  final IconData icon;
  final String tooltip;
  final bool active;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;
  final Widget Function(Color color)? iconBuilder;

  /// Texte du libellé latéral ; par défaut l'infobulle complète.
  final String? sideLabel;

  static const double height = 40;
  static const double width = 40;

  @override
  Widget build(BuildContext context) {
    Widget button = Tooltip(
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
    );
    if (PillLabelScope.enabledOf(context)) {
      button = PillSideLabelWrapper(label: sideLabel ?? tooltip, child: button);
    }
    return Semantics(
      container: true,
      button: true,
      enabled: onTap != null,
      selected: active,
      label: tooltip,
      excludeSemantics: true,
      child: button,
    );
  }
}
