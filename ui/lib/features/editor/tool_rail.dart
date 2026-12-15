import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';
import '../../domain/session.dart';

/// Panneau déclenché depuis le rail (remplace le dock).
class RailPanelAction {
  const RailPanelAction({required this.id, required this.icon, required this.tooltip});

  final String id;
  final IconData icon;
  final String tooltip;
}

/// Rail d'outils flottant (bord droit).
///
/// Il regroupe les outils, les panneaux (calques, réglages, effets, couleur,
/// plus), et les couleurs avant-plan / arrière-plan. C'est le seul point
/// d'accès aux outils et aux panneaux depuis la suppression du dock.
class ToolRail extends StatelessWidget {
  const ToolRail({
    super.key,
    required this.session,
    this.panelActions = const [],
    this.activePanels = const {},
    this.onPanel,
    this.onTool,
    this.onPickColor,
  });

  final ImaginSession session;
  final List<RailPanelAction> panelActions;
  final Set<String> activePanels;
  final ValueChanged<String>? onPanel;

  /// Sélection d'un outil depuis le rail : l'écran éditeur ouvre le volet de
  /// détails de l'outil, ou le ferme si c'est déjà l'outil actif affiché.
  final ValueChanged<String>? onTool;
  final VoidCallback? onPickColor;

  @override
  Widget build(BuildContext context) {
    final groups = <String, List<ToolSpec>>{};
    for (final tool in catalog.tools) {
      groups.putIfAbsent(tool.group, () => []).add(tool);
    }

    return Column(
      children: [
        Expanded(
          child: ListView(
            padding: const EdgeInsets.symmetric(vertical: 6),
            children: [
              for (final entry in groups.entries) ...[
                for (final tool in entry.value)
                  _ToolButton(
                    key: ValueKey('rail-tool-${tool.id}'),
                    tool: tool,
                    active: session.activeToolId == tool.id,
                    onTap: () {
                      final handler = onTool;
                      if (handler != null) {
                        handler(tool.id);
                      } else {
                        session.selectTool(tool.id);
                      }
                    },
                  ),
                if (entry.key != groups.keys.last)
                  const Padding(
                    padding: EdgeInsets.symmetric(horizontal: 12, vertical: 3),
                    child: Divider(height: 1),
                  ),
              ],
            ],
          ),
        ),
        if (panelActions.isNotEmpty) ...[
          const Divider(height: 1),
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: Column(
              children: [
                for (final action in panelActions)
                  _RailToggle(
                    key: ValueKey('rail-panel-${action.id}'),
                    icon: action.icon,
                    tooltip: action.tooltip,
                    active: activePanels.contains(action.id),
                    onTap: onPanel == null ? null : () => onPanel!(action.id),
                  ),
              ],
            ),
          ),
        ],
        const Divider(height: 1),
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Column(
            children: [
              _ColorChip(color: Color(session.foregroundColor), onTap: onPickColor),
              const SizedBox(height: 4),
              _ColorChip(color: const Color(0xFF1A1C24), onTap: onPickColor, outlined: true),
            ],
          ),
        ),
      ],
    );
  }
}

class _RailToggle extends StatelessWidget {
  const _RailToggle({
    super.key,
    required this.icon,
    required this.tooltip,
    required this.active,
    required this.onTap,
  });

  final IconData icon;
  final String tooltip;
  final bool active;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
      child: Tooltip(
        message: tooltip,
        child: Material(
          color: active ? Pal.accentSoft : Colors.transparent,
          borderRadius: BorderRadius.circular(Radii.s),
          child: InkWell(
            onTap: onTap,
            borderRadius: BorderRadius.circular(Radii.s),
            child: SizedBox(
              height: 34,
              child: Icon(icon, size: 17, color: active ? Pal.accent : Pal.textDim),
            ),
          ),
        ),
      ),
    );
  }
}

class _ToolButton extends StatelessWidget {
  const _ToolButton({
    super.key,
    required this.tool,
    required this.active,
    required this.onTap,
  });

  final ToolSpec tool;
  final bool active;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tool.shortcut == null ? tool.name : '${tool.name}  ·  ${tool.shortcut}',
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 1, horizontal: 5),
        child: Material(
          color: active ? Pal.accentSoft : Colors.transparent,
          borderRadius: BorderRadius.circular(Radii.s),
          child: InkWell(
            onTap: onTap,
            borderRadius: BorderRadius.circular(Radii.s),
            child: SizedBox(
              height: 36,
              child: Icon(
                tool.icon,
                size: 18,
                color: active ? Pal.accent : Pal.textDim,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _ColorChip extends StatelessWidget {
  const _ColorChip({required this.color, this.onTap, this.outlined = false});

  final Color color;
  final VoidCallback? onTap;
  final bool outlined;

  @override
  Widget build(BuildContext context) {
    return GestureDetector(
      onTap: onTap,
      child: Container(
        width: 22,
        height: 22,
        decoration: BoxDecoration(
          color: color,
          shape: BoxShape.circle,
          border: Border.all(color: outlined ? Pal.glassBorder : Colors.white24, width: 1.5),
        ),
      ),
    );
  }
}
