import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/tool_icons.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'sidebar_fade.dart';

Key? _toolIconKey(String toolId) {
  if (toolId == catalog.layerSelectToolId) {
    return const ValueKey('layer-select-pointer-icon');
  }
  if (toolId == catalog.selectToolId) {
    return const ValueKey('select-tool-icon');
  }
  if (toolId == 'pen') {
    return const ValueKey('pen-tool-icon');
  }
  return null;
}

Widget Function(Color)? _toolIconBuilder(String toolId) {
  if (_toolIconKey(toolId) == null) return null;
  return (Color color) =>
      buildCustomToolIcon(toolId, color, key: _toolIconKey(toolId))!;
}

/// Types des calques actuellement sélectionnés.
Set<LayerKind> _selectedLayerKinds(PixelitySession session) {
  final selectedIds = session.selectedLayerIds;
  return <LayerKind>{
    for (final layer in session.layers)
      if (selectedIds.contains(layer.id)) layer.kind,
  };
}

bool _isContentKind(LayerKind kind) =>
    kind == LayerKind.raster ||
    kind == LayerKind.vector ||
    kind == LayerKind.text;

/// Vrai si l'outil [toolId] peut être utilisé avec les types de calques
/// sélectionnés. Les outils de base restent toujours affichés dans le rail ;
/// ceux qui ne s'appliquent pas à la sélection sont désactivés.
bool _isToolAvailableForKinds(String toolId, Set<LayerKind> selectedKinds) {
  switch (toolId) {
    case 'arrange':
    case 'crop':
      return selectedKinds.isNotEmpty && selectedKinds.every(_isContentKind);
    case catalog.selectToolId:
    case 'draw':
    case 'photo':
    case 'warp':
      return selectedKinds.isNotEmpty &&
          selectedKinds.every((kind) => kind == LayerKind.raster);
    default:
      // Sélection de calque, Texte, Forme et Plume restent toujours
      // disponibles : ils créent leur propre calque ou n'agissent pas sur le
      // contenu.
      return true;
  }
}

Widget Function(Color)? _railIconBuilder(
  ToolSpec tool, {
  required bool enabled,
}) {
  final custom = _toolIconBuilder(tool.id);
  if (enabled) return custom;
  if (custom != null) {
    return (_) => custom(Pal.textFaint);
  }
  return (_) => Icon(tool.icon, size: 18, color: Pal.textFaint);
}

/// Rail d'outils flottant, découpé en pilules en verre :
/// 1. Sélection de calque dans sa propre pilule, en tête ; la Main n'a pas
///    de bouton ni de pilule : c'est le mode racine quand on revient en
///    arrière ;
/// 2. Disposition puis Recadrage, chacun dans sa propre pilule ;
/// 3. outils vectoriels et texte (Plume, Forme dans sa propre pilule, puis
///    Texte), toujours accessibles ;
/// 4. Déformation, après Texte et avant la Sélection de pixels ;
/// 5. Sélection de pixels (formes Rectangle ou Couleur) ;
/// 6. Dessin (Peinture, Estompe, Netteté, Adoucir, Exposition, Saturer,
///    Clonage, Réparation, Remplissage, Gomme) ;
/// 7. Photo : un bouton unique (icône photo) dont les options regroupent
///    Effets, Styles, Automatique et Réglages.
///
/// Tous les outils de base sont affichés en permanence, quel que soit le type
/// de calque actif. Ceux qui ne s'appliquent pas à la sélection active sont
/// désactivés (par exemple Dessin, Photo, Déformation et Sélection de pixels
/// sur un calque vectoriel ou texte).
///
/// En [Axis.horizontal] (barre du bas), chaque pilule aligne ses boutons
/// horizontalement et les groupes défilent ensemble de gauche à droite. En
/// [Axis.vertical] (rail gauche historique), les pilules restent empilées.
///
/// Les couleurs appartiennent aux outils (réglage `tool:<id>/color`) et non
/// plus à une pastille globale du rail. Les pilules principales (Sélection de
/// calque, Sélection de pixels) sont rendues par [`PrimaryToolsPill`].
class ToolRail extends StatelessWidget {
  const ToolRail({
    super.key,
    required this.session,
    this.onTool,
    this.activePanels = const {},
    this.onPanel,
    this.axis = Axis.vertical,
  });

  final PixelitySession session;

  /// Orientation des pilules et du rail : horizontale pour la barre du bas.
  final Axis axis;

  /// Sélection d'un outil depuis le rail : l'écran éditeur ouvre le volet de
  /// détails de l'outil, ou le ferme si c'est déjà l'outil actif affiché.
  final ValueChanged<String>? onTool;

  final Set<String> activePanels;
  final ValueChanged<String>? onPanel;

  static bool _isVectorTool(ToolSpec tool) =>
      tool.group == 'Vecteur' && tool.id != 'shape';

  static bool _isTextTool(ToolSpec tool) => tool.group == 'Texte';

  @override
  Widget build(BuildContext context) => _buildRail(context);

  Widget _buildRail(BuildContext context) {
    final horizontal = axis == Axis.horizontal;
    Widget buttonSlot(Widget child) => SizedBox(
      width: PillButton.width,
      height: PillButton.height,
      child: child,
    );
    // L'outil de dessin est épinglé seul : tous ses modes (dont Saturer,
    // Clonage, Réparation et Remplissage) sont dans sa pilule. Les outils
    // photo/retouche restants vivent dans la pilule juste en dessous.
    const pinnedDrawingToolIds = ['draw'];
    // La pilule vectorielle ne contient que la Plume ; Forme vit dans sa
    // propre pilule juste en dessous.
    const vectorToolOrder = ['pen'];
    final toolsById = {for (final tool in catalog.tools) tool.id: tool};
    final selectedKinds = _selectedLayerKinds(session);
    final topTools = [
      for (final id in catalog.topRightToolIds)
        if (toolsById[id] != null) toolsById[id]!,
    ];
    final pinnedDrawingTools = [
      for (final id in pinnedDrawingToolIds)
        if (toolsById[id] != null) toolsById[id]!,
    ];
    final orderedVectorTools = [
      for (final id in vectorToolOrder)
        if (toolsById[id] != null &&
            !catalog.topRightToolIds.contains(id) &&
            !catalog.hiddenRailToolIds.contains(id))
          toolsById[id]!,
      for (final tool in catalog.tools)
        if (_isVectorTool(tool) &&
            !vectorToolOrder.contains(tool.id) &&
            !catalog.topRightToolIds.contains(tool.id) &&
            !catalog.hiddenRailToolIds.contains(tool.id))
          tool,
    ];
    final vectorGroups = <String, List<ToolSpec>>{
      if (orderedVectorTools.isNotEmpty) 'Vecteur': orderedVectorTools,
    };
    final textGroups = <String, List<ToolSpec>>{};
    for (final tool in catalog.tools) {
      if (catalog.isPrimaryTool(tool.id)) continue;
      if (catalog.topRightToolIds.contains(tool.id)) continue;
      if (catalog.hiddenRailToolIds.contains(tool.id)) continue;
      if (pinnedDrawingToolIds.contains(tool.id)) continue;
      if (_isVectorTool(tool)) continue;
      if (!_isTextTool(tool)) continue;
      textGroups.putIfAbsent(tool.group, () => []).add(tool);
    }

    Widget toolButton(ToolSpec tool) {
      final enabled = _isToolAvailableForKinds(tool.id, selectedKinds);
      return buttonSlot(
        PillButton(
          key: ValueKey('rail-tool-${tool.id}'),
          icon: tool.icon,
          iconBuilder: _railIconBuilder(tool, enabled: enabled),
          tooltip: tool.shortcut == null
              ? tool.name
              : '${tool.name}  ·  ${tool.shortcut}',
          active: enabled && session.activeToolId == tool.id,
          onTap: enabled
              ? () {
                  final handler = onTool;
                  if (handler != null) {
                    handler(tool.id);
                  } else {
                    session.selectTool(tool.id);
                  }
                }
              : null,
        ),
      );
    }

    Widget groupDivider() => horizontal
        ? Padding(
            padding: const EdgeInsets.symmetric(horizontal: 3),
            child: Container(width: 1, height: 24, color: Pal.glassBorder),
          )
        : Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 3),
            child: Container(height: 1, color: Pal.glassBorder),
          );

    Widget toolList({
      required Key key,
      required Map<String, List<ToolSpec>> groups,
      List<Widget> leading = const [],
    }) {
      final items = <Widget>[
        for (final widget in leading) buttonSlot(widget),
        if (leading.isNotEmpty && groups.isNotEmpty) groupDivider(),
        for (final entry in groups.entries) ...[
          for (final tool in entry.value) toolButton(tool),
          if (entry.key != groups.keys.last) groupDivider(),
        ],
      ];
      return FadingPill(
        builder: (context, fadeMask, blurFactor) => Pill(
          key: key,
          axis: axis,
          fadeMask: fadeMask,
          blurFactor: blurFactor,
          children: items,
        ),
      );
    }

    Widget primaryPill({
      required Key key,
      required Key pillKey,
      required List<String> toolIds,
    }) => KeyedSubtree(
      key: key,
      child: FadingPill(
        builder: (context, fadeMask, blurFactor) => PrimaryToolsPill(
          session: session,
          onTool: onTool,
          axis: axis,
          fadeMask: fadeMask,
          blurFactor: blurFactor,
          toolIds: toolIds,
          pillKey: pillKey,
        ),
      ),
    );

    final pills = <Widget>[];
    void addPill(Widget pill) {
      if (pills.isNotEmpty) {
        pills.add(
          horizontal ? const SizedBox(width: 6) : const SizedBox(height: 6),
        );
      }
      pills.add(pill);
    }

    // Pilule de Sélection de calque, en tête de la colonne d'outils à droite.
    // La Main n'a pas de bouton : c'est le mode racine du retour en arrière.
    addPill(
      primaryPill(
        key: const ValueKey('editor-layer-select-pill'),
        pillKey: const ValueKey('rail-pill-layer-select-tools'),
        toolIds: catalog.primaryLayerSelectionToolIds,
      ),
    );
    // Disposition et Recadrage ont chacun leur pilule indépendante. Ils
    // restent affichés en permanence et sont désactivés sans calque de
    // contenu sélectionné.
    for (final tool in topTools) {
      addPill(
        toolList(
          key: ValueKey('rail-pill-${tool.id}-tools'),
          groups: const {},
          leading: [toolButton(tool)],
        ),
      );
    }
    // Les pilules vectorielle et texte restent visibles en permanence : ces
    // outils créent eux-mêmes leur propre calque, y compris sans calque
    // sélectionné.
    if (vectorGroups.isNotEmpty) {
      addPill(
        toolList(
          key: const ValueKey('rail-pill-vector-tools'),
          groups: vectorGroups,
        ),
      );
    }
    // Forme est un outil de base indépendant, dans sa propre pilule sous la
    // Plume.
    final shapeTool = toolsById['shape'];
    if (shapeTool != null) {
      addPill(
        toolList(
          key: const ValueKey('rail-pill-shape-tools'),
          groups: const {},
          leading: [toolButton(shapeTool)],
        ),
      );
    }
    if (textGroups.isNotEmpty) {
      addPill(
        toolList(
          key: const ValueKey('rail-pill-text-tools'),
          groups: textGroups,
        ),
      );
    }
    // La Déformation est un outil racine, placé après Forme et Texte, avant
    // la Sélection de pixels. Elle reste affichée en permanence et n'est
    // disponible que sur un calque pixel.
    final warpTool = toolsById['warp'];
    if (warpTool != null) {
      addPill(
        toolList(
          key: const ValueKey('rail-pill-warp-tools'),
          groups: const {},
          leading: [toolButton(warpTool)],
        ),
      );
    }
    // Sélection de pixels, Dessin et Photo restent affichés en permanence ;
    // ils sont désactivés hors calque pixel.
    addPill(
      primaryPill(
        key: const ValueKey('editor-primary-selection-pill'),
        pillKey: const ValueKey('rail-pill-selection-tools'),
        toolIds: catalog.primarySelectionToolIds,
      ),
    );
    addPill(
      toolList(
        key: const ValueKey('rail-pill-drawing-tools'),
        groups: const {},
        leading: [for (final tool in pinnedDrawingTools) toolButton(tool)],
      ),
    );
    final photoTool = toolsById['photo'];
    if (photoTool != null) {
      addPill(
        toolList(
          key: const ValueKey('rail-pill-photo-tools'),
          groups: const {},
          leading: [toolButton(photoTool)],
        ),
      );
    }

    if (horizontal) {
      return Row(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.center,
        children: pills,
      );
    }
    return Column(
      // Toutes les pilules occupent exactement la même largeur que le rail.
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: pills,
    );
  }
}

/// Pilule d'outils principaux (Sélection de calque ou Sélection de pixels
/// selon [toolIds]).
class PrimaryToolsPill extends StatelessWidget {
  const PrimaryToolsPill({
    super.key,
    required this.session,
    this.onTool,
    this.axis = Axis.vertical,
    this.fadeMask,
    this.blurFactor = 1.0,
    this.toolIds = catalog.primaryToolIds,
    this.pillKey = const ValueKey('rail-pill-layer-select-tools'),
  });

  final PixelitySession session;
  final ValueChanged<String>? onTool;
  final Axis axis;
  final GlassFadeMask? fadeMask;
  final double blurFactor;

  /// Outils affichés dans cette pilule, dans l'ordre du catalogue.
  final List<String> toolIds;
  final Key pillKey;

  @override
  Widget build(BuildContext context) {
    final toolsById = {for (final tool in catalog.tools) tool.id: tool};
    final primaryTools = [
      for (final id in toolIds)
        if (toolsById[id] != null) toolsById[id]!,
    ];
    final selectedKinds = _selectedLayerKinds(session);

    void selectTool(String id) {
      final onToolHandler = onTool;
      if (onToolHandler != null) {
        onToolHandler(id);
      } else {
        session.selectTool(id);
      }
    }

    String tooltipFor(ToolSpec tool) =>
        tool.shortcut == null ? tool.name : '${tool.name}  ·  ${tool.shortcut}';

    return Pill(
      key: pillKey,
      axis: axis,
      fadeMask: fadeMask,
      blurFactor: blurFactor,
      children: [
        for (final tool in primaryTools)
          Builder(
            builder: (context) {
              final enabled = _isToolAvailableForKinds(tool.id, selectedKinds);
              return SizedBox(
                width: PillButton.width,
                height: PillButton.height,
                child: PillButton(
                  key: ValueKey('rail-tool-${tool.id}'),
                  icon: tool.icon,
                  iconBuilder: _railIconBuilder(tool, enabled: enabled),
                  tooltip: tooltipFor(tool),
                  active: enabled && session.activeToolId == tool.id,
                  onTap: enabled ? () => selectTool(tool.id) : null,
                ),
              );
            },
          ),
      ],
    );
  }
}
