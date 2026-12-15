import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../core/widgets.dart';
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

/// Rail d'outils flottant (bord droit), découpé en **trois pilules** en verre :
/// 1. les outils principaux (Main, Disposition, Sélection, Recadrage) ;
/// 2. les couleurs : pastilles avant-plan / arrière-plan (toucher une pastille
///    ouvre le panneau Couleur, qui porte l'icône palette dans son en-tête) ;
/// 3. les autres outils (liste défilante) ;
/// 4. les panneaux (calques, réglages, effets, plus).
///
/// C'est le seul point d'accès aux outils et aux panneaux depuis la suppression
/// du dock.
class ToolRail extends StatefulWidget {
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
  State<ToolRail> createState() => _ToolRailState();
}

class _ToolRailState extends State<ToolRail> {
  /// Conservé par l'État du rail : la sélection d'un outil ou l'ouverture d'un
  /// panneau ne doit jamais ramener la liste des outils en haut.
  final ScrollController _toolsController = ScrollController();

  @override
  void dispose() {
    _toolsController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final panelActions = widget.panelActions;
    final activePanels = widget.activePanels;
    final onPanel = widget.onPanel;
    final onTool = widget.onTool;
    final onPickColor = widget.onPickColor;
    final toolsById = {for (final tool in catalog.tools) tool.id: tool};
    final primaryTools = [
      for (final id in catalog.primaryToolIds)
        if (toolsById[id] != null) toolsById[id]!,
    ];
    final groups = <String, List<ToolSpec>>{};
    for (final tool in catalog.tools) {
      if (catalog.primaryToolIds.contains(tool.id)) continue;
      groups.putIfAbsent(tool.group, () => []).add(tool);
    }

    Widget toolButton(ToolSpec tool) => _ToolButton(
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
    );

    return Column(
      // Toutes les pilules occupent exactement la même largeur que le rail,
      // pour conserver le même style (largeur et rayon) que celle des outils.
      // Ordre : outils principaux, couleurs, autres outils, panneaux.
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        GlassPanel(
          key: const ValueKey('rail-pill-primary-tools'),
          radius: 23,
          blur: 22,
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 4),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [for (final tool in primaryTools) toolButton(tool)],
            ),
          ),
        ),
        const SizedBox(height: 6),
        GlassPanel(
          key: const ValueKey('rail-pill-colors'),
          radius: 23,
          blur: 22,
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 8),
            child: Center(
              child: _ColorPair(
                foreground: Color(session.foregroundColor),
                background: const Color(0xFF1A1C24),
                onTap: onPickColor,
              ),
            ),
          ),
        ),
        const SizedBox(height: 6),
        Flexible(
          fit: FlexFit.loose,
          child: GlassPanel(
            key: const ValueKey('rail-pill-tools'),
            radius: 23,
            blur: 22,
            child: ListView(
              controller: _toolsController,
              shrinkWrap: true,
              padding: const EdgeInsets.symmetric(vertical: 6),
              children: [
                for (final entry in groups.entries) ...[
                  for (final tool in entry.value) toolButton(tool),
                  if (entry.key != groups.keys.last)
                    const Padding(
                      padding: EdgeInsets.symmetric(horizontal: 12, vertical: 3),
                      child: Divider(height: 1),
                    ),
                ],
              ],
            ),
          ),
        ),
        if (panelActions.isNotEmpty) ...[
          const SizedBox(height: 6),
          GlassPanel(
            key: const ValueKey('rail-pill-panels'),
            radius: 23,
            blur: 22,
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 4),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  for (final action in panelActions)
                    _RailToggle(
                      key: ValueKey('rail-panel-${action.id}'),
                      icon: action.icon,
                      tooltip: action.tooltip,
                      active: activePanels.contains(action.id),
                      onTap: onPanel == null ? null : () => onPanel(action.id),
                    ),
                ],
              ),
            ),
          ),
        ],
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

/// Pastilles avant-plan / arrière-plan superposées, comme dans le panneau
/// Couleur : l'arrière-plan en haut à droite, l'avant-plan par-dessus en bas
/// à gauche.
class _ColorPair extends StatelessWidget {
  const _ColorPair({
    required this.foreground,
    required this.background,
    this.onTap,
  });

  final Color foreground;
  final Color background;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: 30,
      height: 30,
      child: Stack(
        children: [
          Positioned(
            right: 0,
            top: 0,
            child: _ColorChip(
              key: const ValueKey('rail-color-background'),
              color: background,
              onTap: onTap,
              outlined: true,
            ),
          ),
          Positioned(
            left: 0,
            bottom: 0,
            child: _ColorChip(
              key: const ValueKey('rail-color-foreground'),
              color: foreground,
              onTap: onTap,
            ),
          ),
        ],
      ),
    );
  }
}

class _ColorChip extends StatelessWidget {
  const _ColorChip({
    super.key,
    required this.color,
    this.onTap,
    this.outlined = false,
  });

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
          border: Border.all(
            color: outlined ? Pal.glassBorder : Colors.white24,
            width: 1.5,
          ),
        ),
      ),
    );
  }
}
