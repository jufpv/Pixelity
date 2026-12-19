import 'package:material_ui/material_ui.dart';

import '../../domain/session.dart';
import 'panels/layers_panel.dart';
import 'sidebar_fade.dart';
import 'tool_rail.dart';

const double _sidebarWidth = 46;
const double _sidebarShadowOverflow = 96;

/// Groupe de pilules de la sidebar d'outils à gauche (principaux, Disposition,
/// texte, vectoriel, dessin puis photo/retouche), centré verticalement sous
/// l'en-tête, qui défile en bloc s'il dépasse la hauteur disponible : les
/// pilules restent entièrement déroulées et défilent ensemble, sans listes
/// internes scrollables.
class ToolRailSidebar extends StatelessWidget {
  const ToolRailSidebar({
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

/// Ancien nom du rail d'outils, conservé pour compatibilité.
@Deprecated('Le rail d\'outils est désormais à gauche : utiliser ToolRailSidebar.')
typedef RightSidebar = ToolRailSidebar;

/// Zone scrollable de droite dédiée aux calques : même défilement en bloc,
/// même masque progressif haut/bas et même marge de défilement que la zone
/// des outils à gauche, mais avec une largeur suffisante pour afficher les
/// calques.
class LayersSidebar extends StatelessWidget {
  const LayersSidebar({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final expandedWidth = constraints.maxWidth + _sidebarShadowOverflow * 2;
        // La zone de scroll ne prend que la hauteur réelle des calques tant
        // qu'ils tiennent dans l'espace disponible : les zones vides au-dessus
        // et au-dessous laissent passer les gestes vers le canevas. Elle ne
        // s'étire jusqu'à la hauteur maximale que lorsque les calques
        // débordent et doivent défiler.
        final scroll = NotificationListener<OverscrollIndicatorNotification>(
          onNotification: (notification) {
            notification.disallowIndicator();
            return true;
          },
          child: SingleChildScrollView(
            physics: const ClampingScrollPhysics(),
            clipBehavior: Clip.none,
            padding: EdgeInsets.zero,
            child: ListenableBuilder(
              listenable: session,
              builder: (context, _) =>
                  LayersPanel(session: session, shrinkWrap: true),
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
              child: Center(
                child: SizedBox(
                  width: constraints.maxWidth,
                  child: Center(child: scroll),
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

class _CenteredSidebar extends StatefulWidget {
  const _CenteredSidebar({required this.child, this.scrollable = false});

  final Widget child;
  final bool scrollable;

  @override
  State<_CenteredSidebar> createState() => _CenteredSidebarState();
}

class _CenteredSidebarState extends State<_CenteredSidebar> {
  final ScrollController _controller = ScrollController();
  final GlobalKey _viewportKey = GlobalKey();

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final child = widget.child;
    final scrollable = widget.scrollable;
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
            controller: _controller,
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
        return SidebarFadeScope(
          viewportKey: _viewportKey,
          controller: _controller,
          child: ClipRect(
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
                child: Center(
                  child: SizedBox(
                    key: _viewportKey,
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
