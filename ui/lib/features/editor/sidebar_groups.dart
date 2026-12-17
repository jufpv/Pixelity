import 'package:material_ui/material_ui.dart';

import '../../domain/session.dart';
import 'panels/layers_panel.dart';
import 'tool_rail.dart';

const double _sidebarWidth = 46;
const double _sidebarShadowOverflow = 96;
const double _sidebarFadeExtent = 24;

/// Groupe de pilules de la sidebar droite (Rognage, texte, vectoriel,
/// dessin puis photo/retouche), centré verticalement sous l'en-tête, qui
/// défile en bloc s'il dépasse la hauteur disponible : les pilules restent
/// entièrement déroulées et défilent ensemble, sans listes internes
/// scrollables. (Rognage, texte, vectoriel,
/// dessin puis photo/retouche), centré verticalement sous l'en-tête.
class RightSidebar extends StatelessWidget {
  const RightSidebar({
    super.key,
    required this.session,
    this.onTool,
    this.onEffects,
    this.effectsActive = false,
    this.panelActions = const [],
    this.activePanels = const {},
    this.onPanel,
  });

  final ImaginSession session;
  final ValueChanged<String>? onTool;
  final VoidCallback? onEffects;
  final bool effectsActive;
  final List<RailPanelAction> panelActions;
  final Set<String> activePanels;
  final ValueChanged<String>? onPanel;

  @override
  Widget build(BuildContext context) {
    return _CenteredSidebar(
      scrollable: true,
      child: ToolRail(
        session: session,
        onTool: onTool,
        onEffects: onEffects,
        effectsActive: effectsActive,
        panelActions: panelActions,
        activePanels: activePanels,
        onPanel: onPanel,
      ),
    );
  }
}

/// Zone scrollable de gauche dédiée aux calques : même défilement en bloc,
/// même masque progressif haut/bas et même marge de défilement que la zone
/// de droite, mais avec une largeur suffisante pour afficher les calques.
class LayersSidebar extends StatelessWidget {
  const LayersSidebar({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final expandedWidth = constraints.maxWidth + _sidebarShadowOverflow * 2;
        final scroll = NotificationListener<OverscrollIndicatorNotification>(
          onNotification: (notification) {
            notification.disallowIndicator();
            return true;
          },
          child: SingleChildScrollView(
            physics: const ClampingScrollPhysics(),
            clipBehavior: Clip.none,
            padding: const EdgeInsets.symmetric(vertical: 28),
            child: ConstrainedBox(
              constraints: BoxConstraints(
                minHeight: constraints.maxHeight > 56
                    ? constraints.maxHeight - 56
                    : 0,
              ),
              // Le bloc de calques est centré verticalement lorsqu'il tient
              // dans la zone et défile en bloc lorsqu'il la dépasse.
              child: Center(
                child: ListenableBuilder(
                  listenable: session,
                  builder: (context, _) =>
                      LayersPanel(session: session, shrinkWrap: true),
                ),
              ),
            ),
          ),
        );
        return ClipRect(
          clipper: const _SidebarShadowClipper(),
          child: OverflowBox(
            minWidth: expandedWidth,
            maxWidth: expandedWidth,
            minHeight: constraints.maxHeight,
            maxHeight: constraints.maxHeight,
            alignment: Alignment.center,
            child: SizedBox(
              width: expandedWidth,
              height: constraints.maxHeight,
              child: ShaderMask(
                blendMode: BlendMode.dstIn,
                shaderCallback: (bounds) {
                  final ratio = (_sidebarFadeExtent / bounds.height).clamp(
                    0.0,
                    0.5,
                  );
                  return LinearGradient(
                    begin: Alignment.topCenter,
                    end: Alignment.bottomCenter,
                    colors: const [
                      Colors.transparent,
                      Colors.black,
                      Colors.black,
                      Colors.transparent,
                    ],
                    stops: [0, ratio, 1 - ratio, 1],
                  ).createShader(bounds);
                },
                child: Center(
                  child: SizedBox(
                    width: constraints.maxWidth,
                    height: constraints.maxHeight,
                    child: scroll,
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

class _CenteredSidebar extends StatelessWidget {
  const _CenteredSidebar({required this.child, this.scrollable = false});

  final Widget child;
  final bool scrollable;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final content = SizedBox(width: _sidebarWidth, child: child);
        if (!scrollable) {
          return Center(child: content);
        }
        // Le scroll laisse déborder les ombres horizontalement (Clip.none)
        // tandis que le clipper limite le débordement vertical au viewport du
        // rail, pour que le contenu défilé ne recouvre pas l'en-tête.
        final scroll = NotificationListener<OverscrollIndicatorNotification>(
          onNotification: (notification) {
            notification.disallowIndicator();
            return true;
          },
          child: SingleChildScrollView(
            physics: const ClampingScrollPhysics(),
            clipBehavior: Clip.none,
            padding: const EdgeInsets.symmetric(vertical: 28),
            child: ConstrainedBox(
              constraints: BoxConstraints(
                minHeight: constraints.maxHeight > 56
                    ? constraints.maxHeight - 56
                    : 0,
              ),
              child: Center(child: content),
            ),
          ),
        );
        final expandedWidth = _sidebarWidth + _sidebarShadowOverflow * 2;
        return ClipRect(
          clipper: const _SidebarShadowClipper(),
          // Le masque progressif atténue le contenu aux extrémités haute et
          // basse du viewport de défilement. L'OverflowBox élargit le masque
          // pour ne pas couper les ombres horizontales des pilules.
          child: OverflowBox(
            minWidth: expandedWidth,
            maxWidth: expandedWidth,
            minHeight: constraints.maxHeight,
            maxHeight: constraints.maxHeight,
            alignment: Alignment.center,
            child: SizedBox(
              width: expandedWidth,
              height: constraints.maxHeight,
              child: ShaderMask(
                blendMode: BlendMode.dstIn,
                shaderCallback: (bounds) {
                  final ratio = (_sidebarFadeExtent / bounds.height).clamp(
                    0.0,
                    0.5,
                  );
                  return LinearGradient(
                    begin: Alignment.topCenter,
                    end: Alignment.bottomCenter,
                    colors: const [
                      Colors.transparent,
                      Colors.black,
                      Colors.black,
                      Colors.transparent,
                    ],
                    stops: [0, ratio, 1 - ratio, 1],
                  ).createShader(bounds);
                },
                child: Center(
                  child: SizedBox(
                    width: _sidebarWidth,
                    height: constraints.maxHeight,
                    child: scroll,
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
/// étroite du rail, sans laisser le contenu défiler hors du viewport vertical.
class _SidebarShadowClipper extends CustomClipper<Rect> {
  const _SidebarShadowClipper();

  @override
  Rect getClip(Size size) => Rect.fromLTRB(
    -_sidebarShadowOverflow,
    0,
    size.width + _sidebarShadowOverflow,
    size.height,
  );

  @override
  bool shouldReclip(covariant _SidebarShadowClipper oldClipper) => false;
}
