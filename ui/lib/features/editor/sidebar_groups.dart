import 'package:material_ui/material_ui.dart';

import '../../domain/session.dart';
import 'tool_rail.dart';

/// Groupe de pilules d'une sidebar, centré verticalement dans la zone de
/// contenu située sous l'en-tête.
///
/// La sidebar gauche peut défiler si son contenu dépasse la hauteur
/// disponible ; la sidebar droite conserve ses listes d'outils internes
/// scrollables et se cale sur la même ligne médiane.
class LeftSidebar extends StatelessWidget {
  const LeftSidebar({
    super.key,
    required this.session,
    this.lowerPanelActions = const [],
    this.activePanels = const {},
    this.onPanel,
    this.onTool,
  });

  final ImaginSession session;
  final List<RailPanelAction> lowerPanelActions;
  final Set<String> activePanels;
  final ValueChanged<String>? onPanel;
  final ValueChanged<String>? onTool;

  @override
  Widget build(BuildContext context) {
    return _CenteredSidebar(
      scrollable: true,
      child: LeftRail(
        session: session,
        lowerPanelActions: lowerPanelActions,
        activePanels: activePanels,
        onPanel: onPanel,
        onTool: onTool,
      ),
    );
  }
}

/// Groupe de pilules de la sidebar droite (outils images, vectoriels, texte),
/// centré verticalement dans la zone de contenu sous l'en-tête.
class RightSidebar extends StatelessWidget {
  const RightSidebar({
    super.key,
    required this.session,
    this.onTool,
    this.onEffects,
    this.effectsActive = false,
  });

  final ImaginSession session;
  final ValueChanged<String>? onTool;
  final VoidCallback? onEffects;
  final bool effectsActive;

  @override
  Widget build(BuildContext context) {
    return _CenteredSidebar(
      child: ToolRail(
        session: session,
        onTool: onTool,
        onEffects: onEffects,
        effectsActive: effectsActive,
      ),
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
        final content = SizedBox(width: 46, child: child);
        if (!scrollable) {
          return Center(child: content);
        }
        return SingleChildScrollView(
          child: ConstrainedBox(
            constraints: BoxConstraints(minHeight: constraints.maxHeight),
            child: Center(child: content),
          ),
        );
      },
    );
  }
}
