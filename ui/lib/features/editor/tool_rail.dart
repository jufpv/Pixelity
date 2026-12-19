import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/eraser_icon.dart';
import '../../core/pill.dart';
import '../../core/pill_switch.dart';
import '../../core/pen_tool_icon.dart';
import '../../core/smudge_icon.dart';
import '../../core/pointer_cursor_icon.dart';
import '../../core/selection_frame_icon.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'sidebar_fade.dart';

Widget Function(Color)? _toolIconBuilder(String toolId) {
  if (toolId == catalog.layerSelectToolId) {
    return (Color color) => PointerCursorIcon(
      key: const ValueKey('layer-select-pointer-icon'),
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
  if (toolId == 'pen') {
    return (Color color) => PenToolIcon(
      key: const ValueKey('pen-tool-icon'),
      size: 18,
      color: color,
    );
  }
  if (toolId == 'erase') {
    return (Color color) =>
        EraserIcon(key: const ValueKey('eraser-icon'), size: 18, color: color);
  }
  if (toolId == 'smudge') {
    return (Color color) => SmudgeIcon(
      key: const ValueKey('smudge-tool-icon'),
      size: 18,
      color: color,
    );
  }
  return null;
}

/// Indique si la barre d'outils sous le header doit afficher au moins une
/// pilule complémentaire (hors pilule principale Main / Sélection de calque,
/// qui vit dans l'en-tête). Masquée en mode Main ainsi que sur un calque sans
/// outils (réglage seul ou aucune sélection).
bool hasToolRailPills(ImaginSession session) {
  if (session.activeToolId == 'hand') return false;
  final selectedIds = session.selectedLayerIds;
  final selectedKinds = <LayerKind>{
    for (final layer in session.layers)
      if (selectedIds.contains(layer.id)) layer.kind,
  };
  if (selectedKinds.isEmpty) return false;
  return selectedKinds.every(
    (kind) =>
        kind == LayerKind.raster ||
        kind == LayerKind.vector ||
        kind == LayerKind.text,
  );
}

/// Panneau déclenché depuis le rail (remplace le dock).
class RailPanelAction {
  const RailPanelAction({
    required this.id,
    required this.icon,
    required this.tooltip,
  });

  final String id;
  final IconData icon;
  final String tooltip;
}

/// Rail d'outils flottant, découpé en pilules en verre :
/// 1. les outils principaux (Main puis Sélection de calque) ;
/// 2. Disposition puis Recadrage ;
/// 3. sur calque pixel uniquement, juste avant le dessin : Sélection puis
///    Sélection par couleur ;
/// 4. les outils texte (texte et texte sur tracé) ;
/// 5. sur calque vectoriel uniquement : les outils vectoriels (plumes et
///    formes) puis une pilule dédiée à l'outil Booléens ;
/// 6. les outils de dessin : Pinceau, Estompe, Éclaircir / Assombrir,
///    Détails, Tampon & réparation, Remplissage puis Gomme ;
/// 7. la Déformation seule, entre le dessin et la photo ;
/// 8. les outils plutôt photo : bouton du panneau Effets, sélection
///    automatique, clonage et retouche.
///
/// En [Axis.horizontal] (barre du bas), chaque pilule aligne ses boutons
/// horizontalement et les groupes défilent ensemble de gauche à droite. En
/// [Axis.vertical] (rail gauche historique), les pilules restent empilées.
///
/// Les couleurs appartiennent aux outils (réglage `tool:<id>/color`) et non
/// plus à une pastille globale du rail. Les pilules principales (Main puis
/// Sélection de calque, puis Sélection puis Sélection par couleur) sont
/// rendues par [`PrimaryToolsPill`].
class ToolRail extends StatelessWidget {
  const ToolRail({
    super.key,
    required this.session,
    this.onTool,
    this.onEffects,
    this.effectsActive = false,
    this.panelActions = const [],
    this.activePanels = const {},
    this.onPanel,
    this.axis = Axis.vertical,
  });

  final ImaginSession session;

  /// Orientation des pilules et du rail : horizontale pour la barre du bas.
  final Axis axis;

  /// Sélection d'un outil depuis le rail : l'écran éditeur ouvre le volet de
  /// détails de l'outil, ou le ferme si c'est déjà l'outil actif affiché.
  final ValueChanged<String>? onTool;

  /// Ouvre/ferme le panneau Effets depuis la pilule photo.
  final VoidCallback? onEffects;
  final bool effectsActive;

  /// Actions de panneaux secondaires affichées dans la pilule photo.
  final List<RailPanelAction> panelActions;
  final Set<String> activePanels;
  final ValueChanged<String>? onPanel;

  static bool _isVectorTool(ToolSpec tool) => tool.group == 'Vecteur';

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
    // Les outils de dessin sont épinglés dans la pilule de dessin dans cet
    // ordre : Pinceau, Estompe, Éclaircir / Assombrir, Détails, Tampon &
    // réparation, Remplissage puis Gomme. Les outils photo/retouche restants
    // vivent dans la pilule juste en dessous.
    const pinnedDrawingToolIds = [
      'brush',
      'smudge',
      'lightBrush',
      'detailBrush',
      'patch',
      'fill',
      'erase',
    ];
    const drawingToolIds = <String>{};
    // Ordre imposé de la pilule vectorielle : Forme, Plume, Édition de tracé.
    const vectorToolOrder = ['shape', 'pen', 'nodes'];
    final toolsById = {for (final tool in catalog.tools) tool.id: tool};
    final selectedIds = session.selectedLayerIds;
    final selectedKinds = <LayerKind>{
      for (final layer in session.layers)
        if (selectedIds.contains(layer.id)) layer.kind,
    };
    // Les groupes affichés sont l'intersection des outils partagés par tous
    // les calques sélectionnés : un outil n'est proposé que s'il convient à
    // chaque type présent dans la sélection.
    final hasSelection = selectedKinds.isNotEmpty;
    final allRaster =
        hasSelection && selectedKinds.every((kind) => kind == LayerKind.raster);
    final allText =
        hasSelection && selectedKinds.every((kind) => kind == LayerKind.text);
    final allVector =
        hasSelection && selectedKinds.every((kind) => kind == LayerKind.vector);
    final showRasterTools = allRaster;
    final showTextTools = allText;
    final showVectorTools = allVector;
    final sharedContentTools =
        hasSelection &&
        selectedKinds.every(
          (kind) =>
              kind == LayerKind.raster ||
              kind == LayerKind.vector ||
              kind == LayerKind.text,
        );
    final topTools = [
      if (sharedContentTools)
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
    final drawingGroups = <String, List<ToolSpec>>{};
    final photoGroups = <String, List<ToolSpec>>{};
    final vectorGroups = <String, List<ToolSpec>>{
      if (orderedVectorTools.isNotEmpty) 'Vecteur': orderedVectorTools,
    };
    final textGroups = <String, List<ToolSpec>>{};
    for (final tool in catalog.tools) {
      if (catalog.isPrimaryTool(tool.id)) continue;
      if (catalog.topRightToolIds.contains(tool.id)) continue;
      if (tool.id == catalog.booleanToolId) continue;
      if (tool.id == 'warp') continue;
      if (catalog.hiddenRailToolIds.contains(tool.id)) continue;
      if (pinnedDrawingToolIds.contains(tool.id)) continue;
      if (_isVectorTool(tool)) continue;
      final groups = _isTextTool(tool)
          ? textGroups
          : (drawingToolIds.contains(tool.id) ? drawingGroups : photoGroups);
      groups.putIfAbsent(tool.group, () => []).add(tool);
    }

    Widget toolButton(ToolSpec tool) => buttonSlot(
      PillButton(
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
      ),
    );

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
      bool asSwitch = false,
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
          asSwitch: asSwitch,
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

    // La pilule Main / Sélection de calque vit en tête de la colonne
    // d'outils à droite, sous forme d'interrupteur vertical.
    addPill(
      primaryPill(
        key: const ValueKey('editor-primary-tools-pill'),
        pillKey: const ValueKey('rail-pill-primary-tools'),
        toolIds: catalog.primaryLayerToolIds,
        asSwitch: true,
      ),
    );
    final showPills = hasToolRailPills(session);
    if (showPills && topTools.isNotEmpty) {
      addPill(
        toolList(
          key: const ValueKey('rail-pill-crop-tools'),
          groups: const {},
          leading: [for (final tool in topTools) toolButton(tool)],
        ),
      );
    }
    if (showPills && showTextTools) {
      addPill(
        toolList(
          key: const ValueKey('rail-pill-text-tools'),
          groups: textGroups,
          leading: [
            PillButton(
              key: const ValueKey('rail-panel-Texte'),
              icon: Icons.text_fields,
              tooltip: AppStrings.of(context).t('moreText'),
              active: activePanels.contains('Texte'),
              onTap: onPanel == null ? null : () => onPanel!('Texte'),
            ),
          ],
        ),
      );
    }
    if (showPills && showVectorTools) {
      addPill(
        toolList(
          key: const ValueKey('rail-pill-vector-tools'),
          groups: vectorGroups,
        ),
      );
      final booleanTool = toolsById[catalog.booleanToolId];
      if (booleanTool != null) {
        addPill(
          toolList(
            key: const ValueKey('rail-pill-boolean-tools'),
            groups: const {},
            leading: [toolButton(booleanTool)],
          ),
        );
      }
    }
    if (showPills && showRasterTools) {
      // Sélection de pixels et Sélection par couleur : réservées au calque
      // pixel actif, juste avant les outils de dessin.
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
          groups: drawingGroups,
          leading: [for (final tool in pinnedDrawingTools) toolButton(tool)],
        ),
      );
      // La Déformation a sa propre pilule, entre le dessin et la photo.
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
      addPill(
        toolList(
          key: const ValueKey('rail-pill-photo-tools'),
          groups: photoGroups,
          leading: [
            PillButton(
              key: const ValueKey('rail-panel-Effets'),
              icon: Icons.auto_awesome,
              tooltip: AppStrings.of(context).t('effects'),
              active: effectsActive,
              onTap: onEffects,
            ),
            for (final action in panelActions)
              PillButton(
                key: ValueKey('rail-panel-${action.id}'),
                icon: action.icon,
                tooltip: action.tooltip,
                active: activePanels.contains(action.id),
                onTap: onPanel == null ? null : () => onPanel!(action.id),
              ),
          ],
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
      // Chaque groupe n'est affiché que pour les types de calques concernés.
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: pills,
    );
  }
}

/// Pilule d'outils principaux (Main puis Sélection de calque, ou Sélection
/// puis Sélection par couleur selon [toolIds]).
class PrimaryToolsPill extends StatelessWidget {
  const PrimaryToolsPill({
    super.key,
    required this.session,
    this.onTool,
    this.axis = Axis.vertical,
    this.fadeMask,
    this.blurFactor = 1.0,
    this.toolIds = catalog.primaryToolIds,
    this.pillKey = const ValueKey('rail-pill-primary-tools'),
    this.asSwitch = false,
  });

  final ImaginSession session;
  final ValueChanged<String>? onTool;
  final Axis axis;
  final GlassFadeMask? fadeMask;
  final double blurFactor;

  /// Outils affichés dans cette pilule, dans l'ordre du catalogue.
  final List<String> toolIds;
  final Key pillKey;

  /// Regroupe les options dans un [PillSwitch] unique (interrupteur segmenté)
  /// au lieu de boutons indépendants.
  final bool asSwitch;

  @override
  Widget build(BuildContext context) {
    final toolsById = {for (final tool in catalog.tools) tool.id: tool};
    final primaryTools = [
      for (final id in toolIds)
        if (toolsById[id] != null) toolsById[id]!,
    ];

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

    if (asSwitch) {
      return Pill(
        key: pillKey,
        fadeMask: fadeMask,
        blurFactor: blurFactor,
        child: PillSwitch<String>(
          key: const ValueKey('rail-primary-tools-switch'),
          value: session.activeToolId,
          axis: axis,
          options: [
            for (final tool in primaryTools)
              PillSwitchOption<String>(
                value: tool.id,
                icon: tool.icon,
                tooltip: tooltipFor(tool),
                key: ValueKey('rail-tool-${tool.id}'),
                iconBuilder: _toolIconBuilder(tool.id),
              ),
          ],
          onChanged: selectTool,
        ),
      );
    }

    return Pill(
      key: pillKey,
      axis: axis,
      fadeMask: fadeMask,
      blurFactor: blurFactor,
      children: [
        for (final tool in primaryTools)
          SizedBox(
            width: PillButton.width,
            height: PillButton.height,
            child: PillButton(
              key: ValueKey('rail-tool-${tool.id}'),
              icon: tool.icon,
              iconBuilder: _toolIconBuilder(tool.id),
              tooltip: tooltipFor(tool),
              active: session.activeToolId == tool.id,
              onTap: () => selectTool(tool.id),
            ),
          ),
      ],
    );
  }
}
