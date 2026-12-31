import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'floating_window.dart';
import 'theme.dart';

/// Carte flottante réutilisable : surface grise opaque, coins arrondis, bordure
/// et ombre, avec un en-tête simplifié (titre + croix de fermeture) déplaçable
/// lorsqu'elle est placée dans une [FloatingWindow].
///
/// Le fond gris opaque évite le flou d'arrière-plan pour préserver les
/// performances tout en gardant l'apparence des fenêtres flottantes.

/// Dimensions partagées des cartes flottantes compactes.
abstract final class FloatingCardSizing {
  static const double maxCompactWidth = 324.0;

  /// Part maximale de la hauteur d'écran occupée par une carte flottante.
  static const double maxHeightFraction = 0.5;

  /// Hauteur maximale globale d'un panneau flottant : 50 % de l'écran.
  static double maxHalfHeight(BuildContext context) =>
      MediaQuery.sizeOf(context).height * maxHeightFraction;

  /// Taille des fenêtres compactes centrées (couleur, type de pinceau).
  static ({double width, double maxHeight}) compact(
    BuildContext context, {
    double minWidth = 296.0,
  }) {
    final screen = MediaQuery.sizeOf(context);
    return (
      width: math.min(maxCompactWidth, math.max(minWidth, screen.width - 16)),
      maxHeight: maxHalfHeight(context),
    );
  }

  /// Taille des cartes qui tiennent compte des zones sûres (panneaux Photo).
  static ({double width, double maxHeight}) insetAware(
    BuildContext context, {
    double minWidth = 200.0,
  }) {
    final screen = MediaQuery.sizeOf(context);
    final insets = MediaQuery.paddingOf(context);
    final safeAvailable = math.max(0.0, screen.height - insets.vertical - 16);
    return (
      width: math.min(
        maxCompactWidth,
        math.max(minWidth, screen.width - insets.horizontal - 16),
      ),
      maxHeight: math.min(maxHalfHeight(context), safeAvailable),
    );
  }
}

class FloatingCard extends StatelessWidget {
  const FloatingCard({
    super.key,
    required this.title,
    this.subtitle,
    this.leading,
    this.actions = const [],
    required this.child,
    this.onClose,
    this.width,
    this.maxHeight,
    this.contentPadding = const EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.m),
    this.backgroundColor = Pal.surfaceAlt,
    this.dragHandleKey,
    this.closeButtonKey,
    this.closeTooltip = 'Fermer',
    this.embedded = false,
  });

  /// Titre affiché dans l'en-tête.
  final String title;

  /// Sous-titre facultatif affiché sous le titre.
  final String? subtitle;

  /// Icône facultative affichée avant le titre.
  final Widget? leading;

  /// Actions facultatives insérées dans l'en-tête avant la croix de fermeture.
  final List<Widget> actions;

  /// Contenu de la carte, placé sous l'en-tête.
  final Widget child;

  /// Croix de fermeture ; masquée lorsque le callback est nul.
  final VoidCallback? onClose;

  /// Largeur de la carte ; non contrainte lorsqu'elle est nulle.
  final double? width;

  /// Hauteur maximale ; plafonnée globalement à 50 % de la hauteur d'écran.
  final double? maxHeight;

  /// Carte intégrée dans un panneau hôte : remplit l'espace disponible sans
  /// ombre, bordure ni coins arrondis propres.
  final bool embedded;

  final EdgeInsetsGeometry contentPadding;
  final Color backgroundColor;

  /// Clé de la zone de glissement de l'en-tête (dans une [FloatingWindow]).
  final Key? dragHandleKey;

  /// Clé du bouton de fermeture.
  final Key? closeButtonKey;

  final String closeTooltip;

  @override
  Widget build(BuildContext context) {
    final halfScreen = FloatingCardSizing.maxHalfHeight(context);
    final maxH = embedded
        ? double.infinity
        : math.min(maxHeight ?? halfScreen, halfScreen);
    final shape = embedded
        ? BorderRadius.zero
        : const BorderRadius.all(Radius.circular(23));
    return SizedBox(
      width: width,
      child: ConstrainedBox(
        constraints: BoxConstraints(maxHeight: maxH),
        child: DecoratedBox(
          decoration: BoxDecoration(
            color: embedded ? Colors.transparent : backgroundColor,
            borderRadius: shape,
            border: embedded ? null : Border.all(color: Pal.glassBorder),
            boxShadow: embedded
                ? null
                : [
                    BoxShadow(
                      color: Colors.black.withValues(alpha: 0.42),
                      blurRadius: 24,
                      spreadRadius: -4,
                      offset: const Offset(0, 10),
                    ),
                  ],
          ),
          child: ClipRRect(
            borderRadius: shape,
            child: Material(
              type: MaterialType.transparency,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  FloatingWindowDragHandle(
                    key: dragHandleKey,
                    child: Padding(
                      padding: const EdgeInsets.fromLTRB(
                        Gaps.m,
                        Gaps.s,
                        Gaps.s,
                        Gaps.s,
                      ),
                      child: Row(
                        children: [
                          if (leading != null) ...[
                            leading!,
                            const SizedBox(width: Gaps.s),
                          ],
                          Expanded(
                            child: Column(
                              mainAxisSize: MainAxisSize.min,
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  title,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(
                                    fontFamily: UiFont.family,
                                    fontSize: 15.5,
                                    fontWeight: FontWeight.w700,
                                    color: Pal.text,
                                    letterSpacing: -0.2,
                                  ),
                                ),
                                if (subtitle != null)
                                  Padding(
                                    padding: const EdgeInsets.only(top: 1),
                                    child: Text(
                                      subtitle!,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: const TextStyle(
                                        fontFamily: UiFont.family,
                                        fontSize: 11,
                                        color: Pal.textDim,
                                      ),
                                    ),
                                  ),
                              ],
                            ),
                          ),
                          ...actions,
                          if (onClose != null)
                            _FloatingCardCloseButton(
                              key: closeButtonKey,
                              tooltip: closeTooltip,
                              onTap: onClose!,
                            ),
                        ],
                      ),
                    ),
                  ),
                  Flexible(
                    child: Padding(padding: contentPadding, child: child),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _FloatingCardCloseButton extends StatelessWidget {
  const _FloatingCardCloseButton({
    super.key,
    required this.tooltip,
    required this.onTap,
  });

  final String tooltip;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: Semantics(
        button: true,
        label: tooltip,
        excludeSemantics: true,
        child: Material(
          color: Colors.transparent,
          shape: const CircleBorder(),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            onTap: onTap,
            customBorder: const CircleBorder(),
            child: SizedBox(
              width: 28,
              height: 28,
              child: Icon(Icons.close, size: 16, color: Pal.textDim),
            ),
          ),
        ),
      ),
    );
  }
}
