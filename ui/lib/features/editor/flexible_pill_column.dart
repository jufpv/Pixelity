import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'sidebar_fade.dart';

/// Largeur commune des colonnes de pilules de l'éditeur.
const double pillColumnWidth = 46;

/// Débordement horizontal autorisé pour laisser peindre les ombres des
/// pilules hors de leur colonne étroite.
const double pillColumnShadowOverflow = 96;

/// Colonne verticale flexible des pilules d'interface.
///
/// Le contenu est centré verticalement quand il tient dans la hauteur
/// disponible, puis défile en bloc (sans liste interne scrollable) lorsqu'il la
/// dépasse. Les ombres débordent horizontalement, tandis que le `ClipRect`
/// limite le débordement vertical au viewport de la colonne pour ne jamais
/// recouvrir l'en-tête ou le pied de l'écran.
class FlexiblePillColumn extends StatefulWidget {
  const FlexiblePillColumn({
    super.key,
    required this.child,
    this.scrollKey,
    this.width = pillColumnWidth,
    this.alignment = Alignment.center,
  });

  final Widget child;

  /// Clé appliquée au `SingleChildScrollView` de la colonne.
  final Key? scrollKey;

  /// Largeur cible de la colonne ; bornée par l'espace disponible.
  final double width;

  /// Alignement du contenu lorsqu'il tient dans la hauteur disponible :
  /// centré pour le rail d'outils, en haut pour la colonne d'options.
  final AlignmentGeometry alignment;

  @override
  State<FlexiblePillColumn> createState() => _FlexiblePillColumnState();
}

class _FlexiblePillColumnState extends State<FlexiblePillColumn> {
  final ScrollController _controller = ScrollController();
  final GlobalKey _viewportKey = GlobalKey();

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final height = constraints.maxHeight;
        final availableWidth = constraints.hasBoundedWidth
            ? constraints.maxWidth
            : widget.width;
        final columnWidth = math.min(widget.width, availableWidth);
        final content = SizedBox(width: columnWidth, child: widget.child);
        final scroll = NotificationListener<OverscrollIndicatorNotification>(
          onNotification: (notification) {
            notification.disallowIndicator();
            return true;
          },
          child: ScrollConfiguration(
            behavior: ScrollConfiguration.of(context)
                .copyWith(overscroll: false, scrollbars: false),
            child: SingleChildScrollView(
              key: widget.scrollKey,
              controller: _controller,
              physics: const ClampingScrollPhysics(),
              clipBehavior: Clip.none,
              padding: const EdgeInsets.symmetric(vertical: 28),
              child: ConstrainedBox(
                constraints: BoxConstraints(
                  minHeight: height > 56 ? height - 56 : 0,
                ),
                child: Align(alignment: widget.alignment, child: content),
              ),
            ),
          ),
        );
        final expandedWidth = columnWidth + pillColumnShadowOverflow * 2;
        return SidebarFadeScope(
          viewportKey: _viewportKey,
          controller: _controller,
          child: SizedBox(
            width: columnWidth,
            height: height,
            child: ClipRect(
              clipper: const PillColumnShadowClipper(),
              child: OverflowBox(
                minWidth: expandedWidth,
                maxWidth: expandedWidth,
                minHeight: height,
                maxHeight: height,
                alignment: Alignment.center,
                child: SizedBox(
                  width: expandedWidth,
                  height: height,
                  child: Center(
                    child: SizedBox(
                      key: _viewportKey,
                      width: columnWidth,
                      height: height,
                      child: scroll,
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

/// Autorise les ombres des pilules à déborder horizontalement de la largeur
/// étroite de la colonne, sans laisser le contenu défiler verticalement hors
/// du viewport.
class PillColumnShadowClipper extends CustomClipper<Rect> {
  const PillColumnShadowClipper();

  @override
  Rect getClip(Size size) => Rect.fromLTRB(
    -pillColumnShadowOverflow,
    0,
    size.width + pillColumnShadowOverflow,
    size.height,
  );

  @override
  bool shouldReclip(covariant PillColumnShadowClipper oldClipper) => false;
}
