import 'package:material_ui/material_ui.dart';

import '../../domain/session.dart';
import 'flexible_pill_column.dart';
import 'panels/layers_panel.dart';
import 'tool_rail.dart';

const double _sidebarShadowOverflow = pillColumnShadowOverflow;

/// Barre horizontale des pilules d'outils complémentaires juste sous le
/// header (Disposition, sélection, texte, vectoriel, dessin, Déformation puis
/// photo/retouche). La pilule principale Main / Sélection de calque vit dans
/// l'en-tête. Les pilules sont centrées horizontalement quand elles tiennent
/// dans la largeur disponible, puis défilent en bloc de gauche à droite sans
/// liste interne scrollable.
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
    return LayoutBuilder(
      builder: (context, constraints) {
        final maxWidth = constraints.hasBoundedWidth
            ? constraints.maxWidth
            : 0.0;
        final rail = ToolRail(
          session: session,
          axis: Axis.horizontal,
          onTool: onTool,
          onEffects: onEffects,
          effectsActive: effectsActive,
          panelActions: panelActions,
          activePanels: activePanels,
          onPanel: onPanel,
        );
        final scroll = NotificationListener<OverscrollIndicatorNotification>(
          onNotification: (notification) {
            notification.disallowIndicator();
            return true;
          },
          child: ScrollConfiguration(
            behavior: ScrollConfiguration.of(context)
                .copyWith(overscroll: false, scrollbars: false),
            child: SingleChildScrollView(
              key: const ValueKey('bottom-tool-rail-scroll'),
              scrollDirection: Axis.horizontal,
              physics: const ClampingScrollPhysics(),
              clipBehavior: Clip.none,
              child: ConstrainedBox(
                constraints: BoxConstraints(minWidth: maxWidth),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  mainAxisAlignment: MainAxisAlignment.center,
                  children: [rail],
                ),
              ),
            ),
          ),
        );
        return SizedBox(
          width: constraints.hasBoundedWidth ? constraints.maxWidth : null,
          height: constraints.hasBoundedHeight ? constraints.maxHeight : null,
          child: scroll,
        );
      },
    );
  }
}

/// Ancien nom du rail d'outils, conservé pour compatibilité.
@Deprecated('La barre d\'outils est en bas : utiliser ToolRailSidebar.')
typedef RightSidebar = ToolRailSidebar;

/// Zone scrollable de gauche dédiée aux calques : même défilement en bloc,
/// même masque progressif haut/bas et même marge de défilement que la zone
/// des outils, avec une largeur suffisante pour afficher les calques.
class LayersSidebar extends StatelessWidget {
  const LayersSidebar({super.key, required this.session, this.onAddLayer});

  final ImaginSession session;
  final VoidCallback? onAddLayer;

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
              builder: (context, _) => LayersPanel(
                session: session,
                shrinkWrap: true,
                onAddLayer: onAddLayer,
              ),
            ),
          ),
        );
        return ClipRect(
          clipper: const PillColumnShadowClipper(),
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
