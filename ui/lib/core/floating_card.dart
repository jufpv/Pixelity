import 'package:material_ui/material_ui.dart';

import 'floating_window.dart';
import 'theme.dart';

/// Carte flottante réutilisable : surface grise opaque, coins arrondis, bordure
/// et ombre, avec un en-tête simplifié (titre + croix de fermeture) déplaçable
/// lorsqu'elle est placée dans une [FloatingWindow].
///
/// Le fond gris opaque évite le flou d'arrière-plan pour préserver les
/// performances tout en gardant l'apparence des fenêtres flottantes.
class FloatingCard extends StatelessWidget {
  const FloatingCard({
    super.key,
    required this.title,
    required this.child,
    this.onClose,
    this.width,
    this.maxHeight,
    this.headerPadding = const EdgeInsets.fromLTRB(
      Gaps.m,
      Gaps.s,
      Gaps.s,
      Gaps.s,
    ),
    this.contentPadding = const EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.m),
    this.backgroundColor = Pal.surfaceAlt,
    this.borderRadius = 23,
    this.dragHandleKey,
    this.closeButtonKey,
    this.closeTooltip = 'Fermer',
    this.titleStyle,
    this.headerActions = const [],
  });

  /// Titre affiché dans l'en-tête.
  final String title;

  /// Contenu de la carte, placé sous l'en-tête.
  final Widget child;

  /// Croix de fermeture ; masquée lorsque le callback est nul.
  final VoidCallback? onClose;

  /// Largeur de la carte ; non contrainte lorsqu'elle est nulle.
  final double? width;

  /// Hauteur maximale ; par défaut l'écran moins une marge de 16 px.
  final double? maxHeight;

  final EdgeInsetsGeometry headerPadding;
  final EdgeInsetsGeometry contentPadding;
  final Color backgroundColor;
  final double borderRadius;

  /// Clé de la zone de glissement de l'en-tête (dans une [FloatingWindow]).
  final Key? dragHandleKey;

  /// Clé du bouton de fermeture.
  final Key? closeButtonKey;

  final String closeTooltip;
  final TextStyle? titleStyle;

  /// Widgets optionnels placés avant la croix de fermeture.
  final List<Widget> headerActions;

  @override
  Widget build(BuildContext context) {
    final screen = MediaQuery.sizeOf(context);
    final maxH =
        maxHeight ?? (screen.height - 16).clamp(120.0, double.infinity);
    final shape = BorderRadius.circular(borderRadius);
    return SizedBox(
      width: width,
      child: ConstrainedBox(
        constraints: BoxConstraints(maxHeight: maxH),
        child: DecoratedBox(
          decoration: BoxDecoration(
            color: backgroundColor,
            borderRadius: shape,
            border: Border.all(color: Pal.glassBorder),
            boxShadow: [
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
                      padding: headerPadding,
                      child: Row(
                        children: [
                          Expanded(
                            child: Text(
                              title,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style:
                                  titleStyle ??
                                  const TextStyle(
                                    fontFamily: UiFont.family,
                                    fontSize: 15.5,
                                    fontWeight: FontWeight.w700,
                                    color: Pal.text,
                                    letterSpacing: -0.2,
                                  ),
                            ),
                          ),
                          ...headerActions,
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
