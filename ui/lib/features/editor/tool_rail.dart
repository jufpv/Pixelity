import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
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

/// Rail d'outils flottant (bord droit), découpé en **quatre pilules** en verre :
/// 1. les couleurs : pastilles avant-plan / arrière-plan (toucher une pastille
///    ouvre le panneau Couleur, qui porte l'icône palette dans son en-tête) ;
/// 2. les outils plutôt images : Gomme puis Pinceau en tête, le bouton du
///    panneau Effets, puis sélection automatique, peinture et retouche ;
/// 3. les outils plutôt vectoriels (plumes et formes) ;
/// 4. les outils texte (texte et texte sur tracé), dans leur propre pilule.
///
/// La pilule des panneaux et celle des outils principaux (Main, Disposition,
/// Édition de tracés, Sélection, Recadrage) vivent à gauche, [`LeftRail`].
class ToolRail extends StatefulWidget {
  const ToolRail({
    super.key,
    required this.session,
    this.onTool,
    this.onPickColor,
    this.onEffects,
    this.effectsActive = false,
  });

  final ImaginSession session;

  /// Sélection d'un outil depuis le rail : l'écran éditeur ouvre le volet de
  /// détails de l'outil, ou le ferme si c'est déjà l'outil actif affiché.
  final ValueChanged<String>? onTool;
  final VoidCallback? onPickColor;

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
    final onPickColor = widget.onPickColor;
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
      if (pinnedImageToolIds.contains(tool.id)) continue;
      final groups = _isTextTool(tool)
          ? textGroups
          : (_isVectorTool(tool) ? vectorGroups : imageGroups);
      groups.putIfAbsent(tool.group, () => []).add(tool);
    }

    Widget toolButton(ToolSpec tool) => PillButton(
      key: ValueKey('rail-tool-${tool.id}'),
      icon: tool.icon,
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

    Widget groupDivider() => const Padding(
      padding: EdgeInsets.symmetric(horizontal: 12, vertical: 3),
      child: Divider(height: 1),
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
      // Ordre : couleurs, outils images, outils vectoriels, outils texte.
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Pill(
          key: const ValueKey('rail-pill-colors'),
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Center(
            child: _ColorPair(
              foreground: Color(session.foregroundColor),
              background: const Color(0xFF1A1C24),
              onTap: onPickColor,
            ),
          ),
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
              tooltip: 'Effets',
              active: widget.effectsActive,
              onTap: widget.onEffects,
            ),
          ],
        ),
        const SizedBox(height: 6),
        toolList(
          key: const ValueKey('rail-pill-vector-tools'),
          controller: _vectorToolsController,
          groups: vectorGroups,
        ),
        const SizedBox(height: 6),
        toolList(
          key: const ValueKey('rail-pill-text-tools'),
          controller: _textToolsController,
          groups: textGroups,
        ),
      ],
    );
  }
}

/// Rail flottant du bord gauche : pilule des panneaux (calques), pilule des
/// outils principaux (Main, Disposition, Édition de tracés, Sélection) puis
/// pilule secondaire (Réglages, Recadrage). Les panneaux ouverts depuis la
/// pilule des panneaux s'affichent eux aussi à gauche.
class LeftRail extends StatelessWidget {
  const LeftRail({
    super.key,
    required this.session,
    required this.panelActions,
    this.lowerPanelActions = const [],
    this.activePanels = const {},
    this.onPanel,
    this.onTool,
  });

  final ImaginSession session;
  final List<RailPanelAction> panelActions;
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
          key: const ValueKey('rail-pill-panels'),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (final action in panelActions)
                PillButton(
                  key: ValueKey('rail-panel-${action.id}'),
                  icon: action.icon,
                  tooltip: action.tooltip,
                  active: activePanels.contains(action.id),
                  onTap: handler == null ? null : () => handler(action.id),
                ),
            ],
          ),
        ),
        const SizedBox(height: 6),
        Pill(
          key: const ValueKey('rail-pill-primary-tools'),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (final tool in primaryTools)
                PillButton(
                  key: ValueKey('rail-tool-${tool.id}'),
                  icon: tool.icon,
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
