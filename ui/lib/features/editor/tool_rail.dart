import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pill.dart';
import '../../core/pointer_cursor_icon.dart';
import '../../core/selection_frame_icon.dart';
import '../../core/theme.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';
import '../../domain/session.dart';


Widget Function(Color)? _toolIconBuilder(String toolId) {
  if (toolId == 'arrange') {
    return (Color color) => PointerCursorIcon(
      key: const ValueKey('arrange-pointer-icon'),
      size: 18,
      color: color,
    );
  }
  if (toolId == catalog.selectToolId) {
    return (Color color) => SelectionFrameIcon(
      key: const ValueKey('select-tool-icon'),
      size: 18,
      color: color,
    );
  }
  return null;
}

/// Panneau déclenché depuis le rail (remplace le dock).
class RailPanelAction {
  const RailPanelAction({required this.id, required this.icon, required this.tooltip});

  final String id;
  final IconData icon;
  final String tooltip;
}

/// Rail d'outils flottant (bord droit), découpé en **trois pilules** en verre :
/// 1. les outils texte (texte et texte sur tracé), en haut ;
/// 2. les outils plutôt vectoriels (plumes et formes) ;
/// 3. les outils plutôt pixels : Gomme puis Pinceau en tête, le bouton du
///    panneau Effets, puis sélection automatique, peinture et retouche.
///
/// Les couleurs appartiennent aux outils (réglage `tool:<id>/color`) et non
/// plus à une pastille globale du rail. La pilule des panneaux et celle des
/// outils principaux (Main, Disposition, Sélection, Recadrage) vivent à
/// gauche, [`LeftRail`].
class ToolRail extends StatefulWidget {
  const ToolRail({
    super.key,
    required this.session,
    this.onTool,
    this.onEffects,
    this.effectsActive = false,
  });

  final ImaginSession session;

  /// Sélection d'un outil depuis le rail : l'écran éditeur ouvre le volet de
  /// détails de l'outil, ou le ferme si c'est déjà l'outil actif affiché.
  final ValueChanged<String>? onTool;

  /// Ouvre/ferme le panneau Effets depuis la pilule des outils images.
  final VoidCallback? onEffects;
  final bool effectsActive;

  @override
  State<ToolRail> createState() => _ToolRailState();
}

class _ToolRailState extends State<ToolRail> {
  /// Conservés par l'État du rail : la sélection d'un outil ou l'ouverture d'un
  /// panneau ne doit jamais ramener les listes d'outils en haut.
  final ScrollController _imageToolsController = ScrollController();
  final ScrollController _vectorToolsController = ScrollController();
  final ScrollController _textToolsController = ScrollController();

  @override
  void dispose() {
    _imageToolsController.dispose();
    _vectorToolsController.dispose();
    _textToolsController.dispose();
    super.dispose();
  }

  static bool _isVectorTool(ToolSpec tool) => tool.group == 'Vecteur';

  static bool _isTextTool(ToolSpec tool) => tool.group == 'Texte';

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final onTool = widget.onTool;
    // La Gomme et le Pinceau sont épinglés en tête de la pilule des outils
    // images, dans cet ordre : Gomme nº1, Pinceau nº2.
    const pinnedImageToolIds = ['erase', 'brush'];
    final toolsById = {for (final tool in catalog.tools) tool.id: tool};
    final pinnedImageTools = [
      for (final id in pinnedImageToolIds)
        if (toolsById[id] != null) toolsById[id]!,
    ];
    final imageGroups = <String, List<ToolSpec>>{};
    final vectorGroups = <String, List<ToolSpec>>{};
    final textGroups = <String, List<ToolSpec>>{};
    for (final tool in catalog.tools) {
      if (catalog.isPrimaryTool(tool.id)) continue;
      if (catalog.hiddenRailToolIds.contains(tool.id)) continue;
      if (pinnedImageToolIds.contains(tool.id)) continue;
      final groups = _isTextTool(tool)
          ? textGroups
          : (_isVectorTool(tool) ? vectorGroups : imageGroups);
      groups.putIfAbsent(tool.group, () => []).add(tool);
    }

    Widget toolButton(ToolSpec tool) => PillButton(
      key: ValueKey('rail-tool-${tool.id}'),
      icon: tool.icon,
      iconBuilder: _toolIconBuilder(tool.id),
      tooltip: tool.shortcut == null
          ? tool.name
          : '${tool.name}  ·  ${tool.shortcut}',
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

    Widget groupDivider() => Padding(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 3),
      child: Container(height: 1, color: Pal.glassBorder),
    );

    Widget toolList({
      required Key key,
      required ScrollController controller,
      required Map<String, List<ToolSpec>> groups,
      List<Widget> leading = const [],
    }) {
      return Flexible(
        fit: FlexFit.loose,
        child: Pill(
          key: key,
          padding: EdgeInsets.zero,
          child: ListView(
            controller: controller,
            shrinkWrap: true,
            padding: const EdgeInsets.symmetric(vertical: 6),
            children: [
              ...leading,
              if (leading.isNotEmpty && groups.isNotEmpty) groupDivider(),
              for (final entry in groups.entries) ...[
                for (final tool in entry.value) toolButton(tool),
                if (entry.key != groups.keys.last) groupDivider(),
              ],
            ],
          ),
        ),
      );
    }

    return Column(
      // Toutes les pilules occupent exactement la même largeur que le rail.
      // Ordre : outils texte, outils vectoriels, puis outils pixels.
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        toolList(
          key: const ValueKey('rail-pill-text-tools'),
          controller: _textToolsController,
          groups: textGroups,
        ),
        const SizedBox(height: 6),
        toolList(
          key: const ValueKey('rail-pill-vector-tools'),
          controller: _vectorToolsController,
          groups: vectorGroups,
        ),
        const SizedBox(height: 6),
        toolList(
          key: const ValueKey('rail-pill-image-tools'),
          controller: _imageToolsController,
          groups: imageGroups,
          leading: [
            for (final tool in pinnedImageTools) toolButton(tool),
            PillButton(
              key: const ValueKey('rail-panel-Effets'),
              icon: Icons.auto_awesome,
              tooltip: AppStrings.of(context).t('effects'),
              active: widget.effectsActive,
              onTap: widget.onEffects,
            ),
          ],
        ),
      ],
    );
  }
}

/// Rail flottant du bord gauche : pilule des outils principaux (Main,
/// Disposition, Sélection) puis pilule secondaire (Réglages, Recadrage). Le
/// panneau Calques est désormais dans l'en-tête.
class LeftRail extends StatelessWidget {
  const LeftRail({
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
    final handler = onPanel;
    final toolsById = {for (final tool in catalog.tools) tool.id: tool};
    final primaryTools = [
      for (final id in catalog.primaryToolIds)
        if (toolsById[id] != null) toolsById[id]!,
    ];
    final secondaryTools = [
      for (final id in catalog.secondaryToolIds)
        if (toolsById[id] != null) toolsById[id]!,
    ];
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Pill(
          key: const ValueKey('rail-pill-primary-tools'),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (final tool in primaryTools)
                PillButton(
                  key: ValueKey('rail-tool-${tool.id}'),
                  icon: tool.icon,
                  iconBuilder: _toolIconBuilder(tool.id),
                  tooltip: tool.shortcut == null
                      ? tool.name
                      : '${tool.name}  ·  ${tool.shortcut}',
                  active: session.activeToolId == tool.id,
                  onTap: () {
                    final onToolHandler = onTool;
                    if (onToolHandler != null) {
                      onToolHandler(tool.id);
                    } else {
                      session.selectTool(tool.id);
                    }
                  },
                ),
            ],
          ),
        ),
        if (lowerPanelActions.isNotEmpty || secondaryTools.isNotEmpty) ...[
          const SizedBox(height: 6),
          Pill(
            key: const ValueKey('rail-pill-lower-tools'),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                for (final action in lowerPanelActions)
                  PillButton(
                    key: ValueKey('rail-panel-${action.id}'),
                    icon: action.icon,
                    tooltip: action.tooltip,
                    active: activePanels.contains(action.id),
                    onTap: handler == null ? null : () => handler(action.id),
                  ),
                for (final tool in secondaryTools)
                  PillButton(
                    key: ValueKey('rail-tool-${tool.id}'),
                    icon: tool.icon,
                    iconBuilder: _toolIconBuilder(tool.id),
                    tooltip: tool.shortcut == null
                        ? tool.name
                        : '${tool.name}  ·  ${tool.shortcut}',
                    active: session.activeToolId == tool.id,
                    onTap: () {
                      final onToolHandler = onTool;
                      if (onToolHandler != null) {
                        onToolHandler(tool.id);
                      } else {
                        session.selectTool(tool.id);
                      }
                    },
                  ),
              ],
            ),
          ),
        ],
      ],
    );
  }
}
