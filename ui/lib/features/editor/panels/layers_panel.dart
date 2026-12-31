import 'package:material_ui/material_ui.dart';

import '../../../core/boolean_icons.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import '../vector_tools.dart';
import 'fill_layer_editor.dart';
import 'layer_thumbnail_cache.dart';

/// Teinte blanche discrète des lignes de calques non sélectionnées (le panneau
/// de calques porte déjà le flou d'arrière-plan).
const Color layerRowTint = Color(0x1CFFFFFF);

/// Teinte blanche renforcée de la ligne de calque sélectionnée.
const Color layerRowSelectedTint = Color(0x42FFFFFF);

/// Largeur nécessaire pour envelopper la ligne de calque la plus large
/// (icônes, vignette, menu et indentation comprises).
double layersPanelWidth(List<PixelityLayer> layers) {
  var maxWidth = 72.0;
  for (final layer in layers) {
    var width = 6.0; // padding intérieur uniforme (3 px × 2)
    if (layer.isGroup) width += 32;
    width += 68; // vignette (carré ×2)
    if (layer.hasMask) width += 4 + 12;
    if (layer.styles != null) width += 4 + 12;
    if (layer.effects.isNotEmpty) width += 4 + 32;
    if (layer.locked) width += 4 + 12;
    width += layer.depth * 12.0;
    if (width > maxWidth) maxWidth = width;
  }
  return maxWidth + 8; // padding horizontal de la liste
}

class LayersPanel extends StatefulWidget {
  const LayersPanel({
    super.key,
    required this.session,
    this.shrinkWrap = false,
    this.thumbnailDebounce = const Duration(milliseconds: 200),
    this.multiSelect = false,
  });

  final PixelitySession session;
  final bool shrinkWrap;
  final Duration thumbnailDebounce;

  /// Active la sélection multiple par appui sur les lignes de la liste.
  final bool multiSelect;

  @override
  State<LayersPanel> createState() => _LayersPanelState();
}

class _LayerEntry {
  const _LayerEntry({required this.layer, required this.index});

  final PixelityLayer layer;
  final int index;
}

class _LayerBlock {
  _LayerBlock(this.root);

  final _LayerEntry root;
  final List<_LayerEntry> children = [];
}

class _LayersPanelState extends State<LayersPanel> {
  late final LayerThumbnailCache _thumbnails = LayerThumbnailCache(
    debounce: widget.thumbnailDebounce,
  );
  String _layoutSignature = '';
  Set<String> _highlightedIds = const {};

  @override
  void initState() {
    super.initState();
    _syncDerivedState(widget.session);
    _thumbnails.sync(widget.session);
  }

  @override
  void didUpdateWidget(covariant LayersPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      _thumbnails.reset();
      _layoutSignature = '';
    }
    _syncDerivedState(widget.session);
    _thumbnails.sync(widget.session);
  }

  @override
  void dispose() {
    _thumbnails.dispose();
    super.dispose();
  }

  /// Recalcule largeur de pilule et surbrillance de groupes uniquement quand
  /// la structure de la pile ou la sélection change, hors du `build`.
  void _syncDerivedState(PixelitySession session) {
    final layers = session.layers;
    final selectedIds = session.selectedLayerIds;
    final selectedKey = (selectedIds.toList()..sort()).join(',');
    final buffer = StringBuffer(selectedKey);
    for (final layer in layers) {
      buffer
        ..write('|${layer.id}:${layer.depth}:${layer.isGroup ? 1 : 0}:')
        ..write('${layer.hasMask ? 1 : 0}:${layer.styles != null ? 1 : 0}:')
        ..write('${layer.effects.isNotEmpty ? 1 : 0}:')
        ..write('${layer.expanded ? 1 : 0}:')
        ..write('${layer.visible ? 1 : 0}:')
        ..write('${layer.locked ? 1 : 0}');
    }
    final signature = buffer.toString();
    if (signature == _layoutSignature) return;
    _layoutSignature = signature;
    // La surbrillance blanche d'un groupe s'étend à tous ses descendants
    // (calques de profondeur supérieure qui le suivent dans la pile).
    final highlightedIds = <String>{...selectedIds};
    for (final layer in layers) {
      if (!layer.isGroup) continue;
      final children = session.descendantLayerIds(layer.id);
      if (children.isEmpty) continue;
      if (selectedIds.contains(layer.id)) {
        // Ancien état ou restauration : un groupe sélectionné met aussi ses
        // enfants en surbrillance.
        highlightedIds.addAll(children);
      } else if (children.every(selectedIds.contains)) {
        // Un groupe dont tous les enfants sont sélectionnés normalement
        // reste surligné comme conteneur.
        highlightedIds.add(layer.id);
      }
    }
    _highlightedIds = highlightedIds;
  }

  /// Lignes réellement affichées : les descendants d'un groupe replié sont
  /// masqués de la liste. Chaque entrée conserve son index dans la pile
  /// complète pour la réorganisation.
  List<_LayerEntry> _visibleEntries(PixelitySession session) {
    final layers = session.layers;
    final entries = <_LayerEntry>[];
    int? collapsedDepth;
    for (var i = 0; i < layers.length; i++) {
      final layer = layers[i];
      if (collapsedDepth != null) {
        if (layer.depth > collapsedDepth) continue;
        collapsedDepth = null;
      }
      entries.add(_LayerEntry(layer: layer, index: i));
      if (layer.isGroup && !layer.expanded) {
        collapsedDepth = layer.depth;
      }
    }
    return entries;
  }

  /// Regroupe chaque groupe déployé et ses descendants visibles dans un même
  /// bloc, affiché comme une seule boîte.
  List<_LayerBlock> _visibleBlocks(PixelitySession session) {
    final entries = _visibleEntries(session);
    final blocks = <_LayerBlock>[];
    for (final entry in entries) {
      if (blocks.isNotEmpty) {
        final root = blocks.last.root.layer;
        if (root.isGroup && entry.layer.depth > root.depth) {
          blocks.last.children.add(entry);
          continue;
        }
      }
      blocks.add(_LayerBlock(entry));
    }
    return blocks;
  }

  void _handleLayerTap(PixelitySession session, PixelityLayer layer) {
    if (!widget.multiSelect) {
      if (layer.isGroup) {
        session.selectGroupChildren(layer.id);
      } else {
        session.selectLayer(layer.id);
      }
      return;
    }
    final layers = session.layers;
    final targetIds = <String>{};
    if (layer.isGroup) {
      for (final id in session.descendantLayerIds(layer.id)) {
        if (isLayerEffectivelyVisible(layers, id)) targetIds.add(id);
      }
    } else if (isLayerEffectivelyVisible(layers, layer.id)) {
      targetIds.add(layer.id);
    }
    if (targetIds.isEmpty) return;
    final current = session.selectedLayerIds;
    final allSelected = targetIds.every(current.contains);
    final next = <String>{...current};
    if (allSelected) {
      next.removeAll(targetIds);
    } else {
      next.addAll(targetIds);
    }
    if (next.isEmpty) {
      session.clearLayerSelection();
      return;
    }
    String? primary;
    final currentPrimary = session.selectedLayer?.id;
    if (currentPrimary != null && next.contains(currentPrimary)) {
      primary = currentPrimary;
    } else if (next.contains(layer.id) && !layer.isGroup) {
      primary = layer.id;
    } else {
      for (final id in targetIds) {
        if (next.contains(id)) {
          primary = id;
          break;
        }
      }
    }
    session.selectLayers(next, primary: primary);
  }

  void _handleReorder(
    PixelitySession session,
    List<_LayerBlock> blocks,
    int oldIndex,
    int newIndex,
  ) {
    final layers = session.layers;
    if (oldIndex < 0 || oldIndex >= blocks.length) return;
    final oldRoot = blocks[oldIndex].root;
    final oldActual = oldRoot.index;
    final depth = oldRoot.layer.depth;
    var end = oldActual + 1;
    while (end < layers.length && layers[end].depth > depth) {
      end++;
    }
    final blockLength = end - oldActual;
    final remaining = [...blocks]..removeAt(oldIndex);
    final insertBlock = newIndex.clamp(0, remaining.length);
    final int targetInRemaining;
    if (insertBlock >= remaining.length) {
      targetInRemaining = layers.length - blockLength;
    } else {
      final targetActual = remaining[insertBlock].root.index;
      targetInRemaining = targetActual < oldActual
          ? targetActual
          : targetActual - blockLength;
    }
    if (targetInRemaining == oldActual) return;
    session.moveLayer(oldRoot.layer.id, targetInRemaining - oldActual);
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final highlightedIds = _highlightedIds;
    final blocks = _visibleBlocks(session);

    return ReorderableListView.builder(
      shrinkWrap: widget.shrinkWrap,
      // Pendant le glissement, aucun fond/elevation Material sombre n'est
      // ajouté autour de la ligne : l'aperçu reste exactement la surface du
      // calque telle qu'elle apparaît dans la liste.
      proxyDecorator: (child, index, animation) => child,
      padding: EdgeInsets.symmetric(
        vertical: widget.shrinkWrap ? 0 : 10,
        horizontal: 8,
      ),
      physics: widget.shrinkWrap
          ? const NeverScrollableScrollPhysics()
          : const ClampingScrollPhysics(),
      buildDefaultDragHandles: false,
      itemCount: blocks.length,
      onReorderItem: (oldIndex, newIndex) =>
          _handleReorder(session, blocks, oldIndex, newIndex),
      itemBuilder: (context, i) {
        final block = blocks[i];
        final layer = block.root.layer;
        final Widget child;
        if (block.children.isEmpty) {
          child = _LayerTile(
            layer: layer,
            selected: highlightedIds.contains(layer.id),
            onTap: () => _handleLayerTap(session, layer),
            session: session,
            thumbnailCache: _thumbnails,
          );
        } else {
          child = _LayerGroupBox(
            root: layer,
            children: block.children,
            highlightedIds: highlightedIds,
            onTapFor: (item) =>
                () => _handleLayerTap(session, item),
            session: session,
            thumbnailCache: _thumbnails,
          );
        }
        // Un appui long sur un calque démarre sa réorganisation.
        return ReorderableDelayedDragStartListener(
          key: ValueKey('layer-item-${layer.id}'),
          index: i,
          child: child,
        );
      },
    );
  }
}

/// Boîte unique d'un groupe déployé : l'en-tête du groupe et ses descendants
/// visibles partagent le même contour arrondi et la même bordure.
class _LayerGroupBox extends StatelessWidget {
  const _LayerGroupBox({
    required this.root,
    required this.children,
    required this.highlightedIds,
    required this.onTapFor,
    required this.session,
    required this.thumbnailCache,
  });

  final PixelityLayer root;
  final List<_LayerEntry> children;
  final Set<String> highlightedIds;
  final VoidCallback Function(PixelityLayer layer) onTapFor;
  final PixelitySession session;
  final LayerThumbnailCache thumbnailCache;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: GlassPanel(
        key: ValueKey('layer-group-box-${root.id}'),
        radius: 14,
        blurFactor: 0.0,
        grouped: true,
        shadow: false,
        tint: Colors.transparent,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            _LayerTile(
              layer: root,
              selected: highlightedIds.contains(root.id),
              onTap: onTapFor(root),
              session: session,
              thumbnailCache: thumbnailCache,
              inGroup: true,
              indent: 0,
            ),
            Container(
              height: 1,
              margin: const EdgeInsets.symmetric(horizontal: 12),
              color: Colors.white.withValues(alpha: 0.07),
            ),
            for (final entry in children)
              _LayerTile(
                layer: entry.layer,
                selected: highlightedIds.contains(entry.layer.id),
                onTap: onTapFor(entry.layer),
                session: session,
                thumbnailCache: thumbnailCache,
                inGroup: true,
                indent: (entry.layer.depth - root.depth) * 12.0,
              ),
          ],
        ),
      ),
    );
  }
}

class _LayerTile extends StatelessWidget {
  const _LayerTile({
    required this.layer,
    required this.selected,
    required this.onTap,
    required this.session,
    required this.thumbnailCache,
    this.inGroup = false,
    this.indent = 0,
  });

  final PixelityLayer layer;

  /// Surbrillance visuelle (inclut les enfants d'un groupe sélectionné).
  final bool selected;
  final VoidCallback onTap;
  final PixelitySession session;
  final LayerThumbnailCache thumbnailCache;

  /// Ligne intégrée à la boîte unique d'un groupe déployé.
  final bool inGroup;
  final double indent;

  void _onMenuAction(BuildContext context, String action) {
    switch (action) {
      case 'visibility':
        session.toggleLayerVisibility(layer.id);
      case 'blend':
        _editBlendMode(context, session, layer);
      case 'opacity':
        _editOpacity(context, session, layer);
      case 'fillOpacity':
        _editFillOpacity(context, session, layer);
      case 'clipping':
        session.setLayerClipping(layer.id, !layer.clipping);
      case 'mask':
        _editMaskSettings(context, session, layer);
      case 'editFill':
        showFillLayerEditorDialog(context, session);
      case 'duplicate':
        session.duplicateLayer(layer.id);
      case 'rename':
        _renameLayer(context, session, layer);
      case 'group':
        session.groupLayer(layer.id);
      case 'mergePaths':
        session.mergeVectorPaths(layer.id);
      case 'delete':
        session.deleteLayer(layer.id);
      case 'convertOutline':
        session.convertTextToVector(layer.id);
        showToast(context, 'Texte converti en contour vectoriel');
      case 'tramer':
        session.tramerLayers([layer.id]);
        showToast(context, 'Calque tramé en pixels');
      case 'union':
      case 'subtract':
      case 'intersect':
      case 'exclude':
        if (session.selectedLayer?.id != layer.id) {
          session.selectLayer(layer.id);
        }
        final ok = applyBooleanOperation(session, action);
        if (!ok) {
          showVectorToast(
            context,
            'Aucun calque vectoriel ou pixel en dessous dans la pile',
          );
        }
    }
  }

  Future<void> _showMenu(BuildContext anchorContext) async {
    final box = anchorContext.findRenderObject() as RenderBox?;
    final overlay =
        Overlay.of(anchorContext).context.findRenderObject() as RenderBox?;
    if (box == null || overlay == null) return;
    final topLeft = box.localToGlobal(Offset.zero, ancestor: overlay);
    final bottomRight = box.localToGlobal(
      box.size.bottomRight(Offset.zero),
      ancestor: overlay,
    );
    final maxMenuHeight = (MediaQuery.sizeOf(anchorContext).height - 64).clamp(
      240.0,
      640.0,
    );
    final action = await showMenu<String>(
      context: anchorContext,
      position: RelativeRect.fromRect(
        Rect.fromPoints(topLeft, bottomRight),
        Offset.zero & overlay.size,
      ),
      color: Pal.surfaceHigh,
      constraints: BoxConstraints(maxHeight: maxMenuHeight, maxWidth: 260),
      items: _menuItems(),
    );
    if (action == null || !anchorContext.mounted) return;
    _onMenuAction(anchorContext, action);
  }

  PopupMenuItem<String> _booleanMenuItem(
    String value,
    String label,
    IconData icon, {
    Widget? customIcon,
  }) {
    return PopupMenuItem<String>(
      key: ValueKey('layer-menu-action-boolean-$value'),
      value: value,
      height: 34,
      child: Row(
        children: [
          SizedBox(
            width: 15,
            height: 15,
            child: Center(
              child: customIcon ?? Icon(icon, size: 15, color: Pal.textDim),
            ),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              label,
              style: const TextStyle(fontSize: 12),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
          ),
        ],
      ),
    );
  }

  List<PopupMenuEntry<String>> _menuItems() {
    return [
      PopupMenuItem<String>(
        key: const ValueKey('layer-menu-name'),
        enabled: false,
        height: 34,
        child: Text(
          layer.name,
          style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600),
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
        ),
      ),
      PopupMenuItem(
        key: const ValueKey('layer-menu-action-visibility'),
        value: 'visibility',
        height: 34,
        child: Row(
          children: [
            Icon(
              layer.visible
                  ? Icons.visibility_outlined
                  : Icons.visibility_off_outlined,
              size: 15,
              color: Pal.textDim,
            ),
            const SizedBox(width: 8),
            Text(
              layer.visible ? 'Masquer' : 'Afficher',
              style: const TextStyle(fontSize: 12),
            ),
          ],
        ),
      ),
      const PopupMenuItem(
        key: ValueKey('layer-menu-action-group'),
        value: 'group',
        height: 34,
        child: Row(
          children: [
            Icon(
              Icons.create_new_folder_outlined,
              size: 15,
              color: Pal.textDim,
            ),
            SizedBox(width: 8),
            Text('Grouper', style: TextStyle(fontSize: 12)),
          ],
        ),
      ),
      if (layer.kind == LayerKind.vector)
        const PopupMenuItem(
          key: ValueKey('layer-menu-action-mergePaths'),
          value: 'mergePaths',
          height: 34,
          child: Row(
            children: [
              Icon(Icons.join_full, size: 15, color: Pal.textDim),
              SizedBox(width: 8),
              Flexible(
                child: Text(
                  'Fusionner les tracés',
                  style: TextStyle(fontSize: 12),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ],
          ),
        ),
      if (layer.kind == LayerKind.text)
        const PopupMenuItem(
          key: ValueKey('layer-menu-action-convert-outline'),
          value: 'convertOutline',
          height: 34,
          child: Row(
            children: [
              Icon(Icons.gesture, size: 15, color: Pal.textDim),
              SizedBox(width: 8),
              Expanded(
                child: Text(
                  'Convertir en contour',
                  style: TextStyle(fontSize: 12),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ],
          ),
        ),
      if (layer.kind != LayerKind.raster)
        const PopupMenuItem(
          key: ValueKey('layer-menu-action-tramer'),
          value: 'tramer',
          height: 34,
          child: Row(
            children: [
              Icon(Icons.grid_on, size: 15, color: Pal.textDim),
              SizedBox(width: 8),
              Expanded(
                child: Text(
                  'Tramer',
                  style: TextStyle(fontSize: 12),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ],
          ),
        ),
      if (layer.kind == LayerKind.raster ||
          (layer.kind == LayerKind.vector && layer.vector != null)) ...[
        _booleanMenuItem('union', 'Union', Icons.join_full),
        _booleanMenuItem(
          'subtract',
          'Soustraction',
          Icons.remove_circle_outline,
          customIcon: const BooleanSubtractIcon(size: 15, color: Pal.textDim),
        ),
        _booleanMenuItem('intersect', 'Intersection', Icons.join_inner),
        _booleanMenuItem(
          'exclude',
          'Exclusion',
          Icons.join_left,
          customIcon: const BooleanExclusionIcon(size: 15, color: Pal.textDim),
        ),
      ],
      const PopupMenuItem(
        key: ValueKey('layer-menu-action-blend'),
        value: 'blend',
        height: 34,
        child: Row(
          children: [
            Icon(Icons.merge_type, size: 15, color: Pal.textDim),
            SizedBox(width: 8),
            Text('Mode de fusion', style: TextStyle(fontSize: 12)),
          ],
        ),
      ),
      const PopupMenuItem(
        key: ValueKey('layer-menu-action-opacity'),
        value: 'opacity',
        height: 34,
        child: Row(
          children: [
            Icon(Icons.opacity, size: 15, color: Pal.textDim),
            SizedBox(width: 8),
            Text('Opacité', style: TextStyle(fontSize: 12)),
          ],
        ),
      ),
      const PopupMenuItem(
        key: ValueKey('layer-menu-action-fill-opacity'),
        value: 'fillOpacity',
        height: 34,
        child: Row(
          children: [
            Icon(Icons.opacity, size: 15, color: Pal.textDim),
            SizedBox(width: 8),
            Expanded(
              child: Text(
                'Opacité de remplissage',
                style: TextStyle(fontSize: 12),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ],
        ),
      ),
      PopupMenuItem(
        key: const ValueKey('layer-menu-action-clipping'),
        value: 'clipping',
        height: 34,
        child: Row(
          children: [
            Icon(Icons.content_cut_outlined, size: 15, color: Pal.textDim),
            const SizedBox(width: 8),
            const Expanded(
              child: Text(
                'Écrêter au calque inférieur',
                style: TextStyle(fontSize: 12),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            if (layer.clipping)
              const Icon(Icons.check, size: 14, color: Pal.accent),
          ],
        ),
      ),
      const PopupMenuItem(
        key: ValueKey('layer-menu-action-mask'),
        value: 'mask',
        height: 34,
        child: Row(
          children: [
            Icon(Icons.gradient_outlined, size: 15, color: Pal.textDim),
            SizedBox(width: 8),
            Expanded(
              child: Text(
                'Masque bitmap…',
                style: TextStyle(fontSize: 12),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ],
        ),
      ),
      if (layer.kind == LayerKind.fill)
        const PopupMenuItem(
          key: ValueKey('layer-menu-action-fill'),
          value: 'editFill',
          height: 34,
          child: Row(
            children: [
              Icon(
                Icons.format_color_fill_outlined,
                size: 15,
                color: Pal.textDim,
              ),
              SizedBox(width: 8),
              Expanded(
                child: Text(
                  'Modifier le remplissage…',
                  style: TextStyle(fontSize: 12),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ],
          ),
        ),
      const PopupMenuItem(
        key: ValueKey('layer-menu-action-duplicate'),
        value: 'duplicate',
        height: 34,
        child: Row(
          children: [
            Icon(Icons.copy_all_outlined, size: 15, color: Pal.textDim),
            SizedBox(width: 8),
            Text('Dupliquer', style: TextStyle(fontSize: 12)),
          ],
        ),
      ),
      const PopupMenuItem(
        key: ValueKey('layer-menu-action-rename'),
        value: 'rename',
        height: 34,
        child: Row(
          children: [
            Icon(Icons.drive_file_rename_outline, size: 15, color: Pal.textDim),
            SizedBox(width: 8),
            Text('Renommer', style: TextStyle(fontSize: 12)),
          ],
        ),
      ),
      const PopupMenuItem(
        key: ValueKey('layer-menu-action-delete'),
        value: 'delete',
        height: 34,
        child: Row(
          children: [
            Icon(Icons.delete_outline, size: 15, color: Pal.warn),
            SizedBox(width: 8),
            Text('Supprimer', style: TextStyle(fontSize: 12)),
          ],
        ),
      ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final kindLabel = _LayerTypeBadge._specFor(layer.kind).$2;
    final customSubtitle = layer.subtitle?.trim();
    final subtitle = (customSubtitle != null && customSubtitle.isNotEmpty)
        ? customSubtitle
        : kindLabel;
    final tile = GlassPanel(
      key: ValueKey('layer-tile-${layer.id}'),
      radius: inGroup ? 0 : 14,
      borderColor: inGroup ? Colors.transparent : null,
      // Seul le panneau de calques porte le flou d'arrière-plan ; les lignes
      // sont de simples surfaces teintées pour éviter un double blur.
      blurFactor: 0.0,
      grouped: true,
      shadow: false,
      tint: selected ? layerRowSelectedTint : layerRowTint,
      child: Builder(
        builder: (tileContext) => InkWell(
          onTap: onTap,
          borderRadius: BorderRadius.circular(inGroup ? 0 : 14),
          child: Padding(
            key: ValueKey('layer-content-${layer.id}'),
            padding: EdgeInsets.fromLTRB(8 + indent, 8, 8, 8),
            child: Row(
              children: [
                Stack(
                  clipBehavior: Clip.none,
                  children: [
                    Container(
                      width: 46,
                      height: 46,
                      decoration: BoxDecoration(
                        color: Pal.surface.withValues(alpha: 0.55),
                        borderRadius: BorderRadius.circular(10),
                        border: Border.all(color: Pal.glassBorder),
                      ),
                      clipBehavior: Clip.antiAlias,
                      child: Opacity(
                        opacity: layer.visible ? 1 : 0.4,
                        child: _Thumbnail(layer: layer, cache: thumbnailCache),
                      ),
                    ),
                    Positioned(
                      left: -3,
                      top: -3,
                      child: _LayerTypeBadge(layer: layer),
                    ),
                  ],
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        children: [
                          Expanded(
                            child: Text(
                              layer.name,
                              key: ValueKey('layer-name-${layer.id}'),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 13,
                                fontWeight: FontWeight.w600,
                                color: layer.visible ? Pal.text : Pal.textDim,
                              ),
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 2),
                      Row(
                        children: [
                          if (layer.hasMask) ...[
                            const Icon(
                              Icons.masks,
                              size: 11,
                              color: Pal.textDim,
                            ),
                            const SizedBox(width: 3),
                          ],
                          if (layer.styles != null) ...[
                            const Icon(
                              Icons.auto_awesome,
                              size: 11,
                              color: Pal.accent,
                            ),
                            const SizedBox(width: 3),
                          ],
                          if (layer.effects.isNotEmpty) ...[
                            Tooltip(
                              message:
                                  '${layer.effects.length} effet${layer.effects.length > 1 ? 's' : ''}',
                              child: Row(
                                key: ValueKey('layer-effects-${layer.id}'),
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  const Icon(
                                    Icons.auto_awesome_outlined,
                                    size: 10,
                                    color: Pal.accent,
                                  ),
                                  const SizedBox(width: 1),
                                  Text(
                                    '${layer.effects.length}',
                                    style: const TextStyle(
                                      fontSize: 9.5,
                                      color: Pal.accent,
                                      fontWeight: FontWeight.w600,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                            const SizedBox(width: 4),
                          ],
                          Expanded(
                            child: Text(
                              subtitle,
                              key: ValueKey('layer-subtitle-${layer.id}'),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                fontSize: 10.5,
                                color: Pal.textFaint,
                              ),
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
                if (layer.locked) ...[
                  const SizedBox(width: 4),
                  const Icon(Icons.lock_outline, size: 13, color: Pal.warn),
                ],
                const SizedBox(width: 2),
                Builder(
                  builder: (buttonContext) => Tooltip(
                    message: 'Options du calque',
                    child: Semantics(
                      button: true,
                      label: 'Options du calque — ${layer.name}',
                      excludeSemantics: true,
                      child: InkWell(
                        key: ValueKey('layer-menu-button-${layer.id}'),
                        borderRadius: BorderRadius.circular(10),
                        onTap: () => _showMenu(buttonContext),
                        child: const SizedBox(
                          width: 26,
                          height: 30,
                          child: Center(
                            child: Icon(
                              Icons.more_horiz,
                              size: 18,
                              color: Pal.textDim,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
                const SizedBox(width: 2),
                _LayerVisibilityToggle(layer: layer, session: session),
                if (layer.isGroup) ...[
                  const SizedBox(width: 2),
                  Tooltip(
                    message: layer.expanded
                        ? 'Replier le groupe'
                        : 'Déplier le groupe',
                    child: Semantics(
                      button: true,
                      expanded: layer.expanded,
                      label: layer.expanded
                          ? 'Replier le groupe'
                          : 'Déplier le groupe',
                      excludeSemantics: true,
                      child: InkWell(
                        key: ValueKey('layer-group-toggle-${layer.id}'),
                        onTap: () => session.toggleLayerExpanded(layer.id),
                        borderRadius: BorderRadius.circular(10),
                        child: SizedBox(
                          width: 28,
                          height: 40,
                          child: Center(
                            child: Icon(
                              layer.expanded
                                  ? Icons.expand_more
                                  : Icons.chevron_right,
                              size: 20,
                              color: Pal.textDim,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
    if (inGroup) return tile;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: tile,
    );
  }
}

/// Petit repère de type de calque affiché en haut à gauche de la vignette.
class _LayerTypeBadge extends StatelessWidget {
  const _LayerTypeBadge({required this.layer});

  final PixelityLayer layer;

  static (IconData, String) _specFor(LayerKind kind) => switch (kind) {
    LayerKind.raster => (Icons.photo_outlined, 'Pixel'),
    LayerKind.vector => (Icons.polyline_outlined, 'Vecteur'),
    LayerKind.text => (Icons.title, 'Texte'),
    LayerKind.adjustment => (Icons.tune, 'Réglage'),
    LayerKind.group => (Icons.folder_outlined, 'Groupe'),
    LayerKind.fill => (Icons.format_color_fill_outlined, 'Remplissage'),
  };

  @override
  Widget build(BuildContext context) {
    final (icon, label) = _specFor(layer.kind);
    return IgnorePointer(
      child: Semantics(
        label: label,
        excludeSemantics: true,
        child: Container(
          key: ValueKey('layer-type-icon-${layer.id}'),
          width: 16,
          height: 16,
          decoration: BoxDecoration(
            color: Pal.bg.withValues(alpha: 0.86),
            borderRadius: BorderRadius.circular(5),
            border: Border.all(color: Pal.glassBorder),
          ),
          alignment: Alignment.center,
          child: Icon(icon, size: 10, color: Colors.white),
        ),
      ),
    );
  }
}

class _Thumbnail extends StatelessWidget {
  const _Thumbnail({required this.layer, required this.cache});

  final PixelityLayer layer;
  final LayerThumbnailCache cache;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      key: ValueKey('layer-thumbnail-${layer.id}'),
      width: 44,
      height: 44,
      child: ListenableBuilder(
        listenable: cache,
        builder: (context, _) {
          final bytes = cache.bytesFor(layer.id);
          if (bytes != null) {
            return Image.memory(
              bytes,
              key: ValueKey('layer-thumbnail-image-${layer.id}'),
              fit: BoxFit.contain,
              gaplessPlayback: true,
              filterQuality: FilterQuality.medium,
            );
          }
          // Tant qu'aucune vignette n'est disponible (calque vide, réglage
          // sans pixels ou chargement en cours), la case reste transparente.
          return const SizedBox.expand();
        },
      ),
    );
  }
}

/// Interrupteur compact de visibilité d'un calque, façon panneau de calques.
class _LayerVisibilityToggle extends StatelessWidget {
  const _LayerVisibilityToggle({required this.layer, required this.session});

  final PixelityLayer layer;
  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    final visible = layer.visible;
    final label = visible ? 'Masquer' : 'Afficher';
    return Tooltip(
      message: label,
      child: Semantics(
        button: true,
        toggled: visible,
        label: '$label ${layer.name}',
        excludeSemantics: true,
        child: GestureDetector(
          key: ValueKey('layer-visibility-${layer.id}'),
          behavior: HitTestBehavior.opaque,
          onTap: () => session.toggleLayerVisibility(layer.id),
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 160),
            curve: Curves.easeOutCubic,
            width: 38,
            height: 22,
            padding: const EdgeInsets.all(2),
            alignment: visible ? Alignment.centerRight : Alignment.centerLeft,
            decoration: BoxDecoration(
              color: visible ? Pal.accent : Pal.surfaceHigh,
              borderRadius: BorderRadius.circular(Radii.pill),
              border: Border.all(color: visible ? Pal.accent : Pal.border),
            ),
            child: Container(
              width: 16,
              height: 16,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                color: visible ? Colors.white : Pal.textDim,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

Future<void> _editBlendMode(
  BuildContext context,
  PixelitySession session,
  PixelityLayer layer,
) async {
  final mode = await showDialog<String>(
    context: context,
    builder: (dialogContext) => AlertDialog(
      title: const Text('Mode de fusion'),
      content: SizedBox(
        width: 260,
        height: 360,
        child: ListView(
          children: [
            for (final m in catalog.blendModes)
              ListTile(
                key: ValueKey('layer-blend-option-$m'),
                dense: true,
                contentPadding: const EdgeInsets.symmetric(horizontal: 4),
                leading: Icon(
                  m == layer.blend ? Icons.check : Icons.circle,
                  size: m == layer.blend ? 16 : 6,
                  color: m == layer.blend ? Pal.accent : Pal.textFaint,
                ),
                title: Text(m, style: const TextStyle(fontSize: 12)),
                onTap: () => Navigator.pop(dialogContext, m),
              ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(dialogContext),
          child: const Text('Annuler'),
        ),
      ],
    ),
  );
  if (mode != null) session.setLayerBlend(layer.id, mode);
}

Future<void> _editOpacity(
  BuildContext context,
  PixelitySession session,
  PixelityLayer layer,
) async {
  final value = await showDialog<double>(
    context: context,
    builder: (_) => _LayerOpacityDialog(initialOpacity: layer.opacity),
  );
  if (value != null) session.setLayerOpacity(layer.id, value);
}

Future<void> _editFillOpacity(
  BuildContext context,
  PixelitySession session,
  PixelityLayer layer,
) async {
  final value = await showDialog<double>(
    context: context,
    builder: (_) => _LayerOpacityDialog(
      initialOpacity: layer.fillOpacity,
      title: 'Opacité de remplissage',
      sliderKey: 'layer-fill-opacity-slider',
    ),
  );
  if (value != null) session.setLayerFillOpacity(layer.id, value);
}

Future<void> _editMaskSettings(
  BuildContext context,
  PixelitySession session,
  PixelityLayer layer,
) async {
  final settings = await showDialog<_MaskSettings>(
    context: context,
    builder: (_) => _LayerMaskDialog(
      density: layer.maskDensity,
      feather: layer.maskFeather,
      inverted: layer.maskInverted,
      linked: layer.maskLinked,
      disabled: layer.maskDisabled,
    ),
  );
  if (settings == null) return;
  session.setLayerMaskSettings(
    layer.id,
    density: settings.density,
    feather: settings.feather,
    inverted: settings.inverted,
    linked: settings.linked,
    disabled: settings.disabled,
  );
}

class _MaskSettings {
  const _MaskSettings({
    required this.density,
    required this.feather,
    required this.inverted,
    required this.linked,
    required this.disabled,
  });

  final double density;
  final double feather;
  final bool inverted;
  final bool linked;
  final bool disabled;
}

class _LayerMaskDialog extends StatefulWidget {
  const _LayerMaskDialog({
    required this.density,
    required this.feather,
    required this.inverted,
    required this.linked,
    required this.disabled,
  });

  final double density;
  final double feather;
  final bool inverted;
  final bool linked;
  final bool disabled;

  @override
  State<_LayerMaskDialog> createState() => _LayerMaskDialogState();
}

class _LayerMaskDialogState extends State<_LayerMaskDialog> {
  late double _density = widget.density.clamp(0.0, 1.0);
  late double _feather = widget.feather.isFinite && widget.feather > 0
      ? widget.feather
      : 0.0;
  late bool _inverted = widget.inverted;
  late bool _linked = widget.linked;
  late bool _disabled = widget.disabled;

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Masque bitmap'),
      content: SizedBox(
        width: 280,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                'Densité ${(_density * 100).round()} %',
                key: const ValueKey('layer-mask-density-value'),
              ),
              Slider(
                key: const ValueKey('layer-mask-density-slider'),
                value: _density,
                onChanged: (value) => setState(() => _density = value),
              ),
              Text(
                'Plume ${_feather.toStringAsFixed(1)} px',
                key: const ValueKey('layer-mask-feather-value'),
              ),
              Slider(
                key: const ValueKey('layer-mask-feather-slider'),
                value: _feather.clamp(0.0, 64.0),
                max: 64.0,
                onChanged: (value) => setState(() => _feather = value),
              ),
              SwitchListTile(
                key: const ValueKey('layer-mask-inverted-switch'),
                dense: true,
                contentPadding: EdgeInsets.zero,
                title: const Text('Inverser', style: TextStyle(fontSize: 12)),
                value: _inverted,
                onChanged: (value) => setState(() => _inverted = value),
              ),
              SwitchListTile(
                key: const ValueKey('layer-mask-linked-switch'),
                dense: true,
                contentPadding: EdgeInsets.zero,
                title: const Text(
                  'Lier au calque',
                  style: TextStyle(fontSize: 12),
                ),
                value: _linked,
                onChanged: (value) => setState(() => _linked = value),
              ),
              SwitchListTile(
                key: const ValueKey('layer-mask-disabled-switch'),
                dense: true,
                contentPadding: EdgeInsets.zero,
                title: const Text('Désactiver', style: TextStyle(fontSize: 12)),
                value: _disabled,
                onChanged: (value) => setState(() => _disabled = value),
              ),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Annuler'),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(
            context,
            _MaskSettings(
              density: _density,
              feather: _feather,
              inverted: _inverted,
              linked: _linked,
              disabled: _disabled,
            ),
          ),
          child: const Text('Appliquer'),
        ),
      ],
    );
  }
}

class _LayerOpacityDialog extends StatefulWidget {
  const _LayerOpacityDialog({
    required this.initialOpacity,
    this.title = 'Opacité',
    this.sliderKey = 'layer-opacity-slider',
  });

  final double initialOpacity;
  final String title;
  final String sliderKey;

  @override
  State<_LayerOpacityDialog> createState() => _LayerOpacityDialogState();
}

class _LayerOpacityDialogState extends State<_LayerOpacityDialog> {
  late double _value = widget.initialOpacity.clamp(0.0, 1.0);

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: Text(widget.title),
      content: SizedBox(
        width: 260,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(
              '${(_value * 100).round()} %',
              style: const TextStyle(
                fontFeatures: [FontFeature.tabularFigures()],
              ),
            ),
            Slider(
              key: ValueKey(widget.sliderKey),
              value: _value,
              onChanged: (v) => setState(() => _value = v),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Annuler'),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(context, _value),
          child: const Text('Appliquer'),
        ),
      ],
    );
  }
}

Future<void> _renameLayer(
  BuildContext context,
  PixelitySession session,
  PixelityLayer layer,
) async {
  final name = await showDialog<String>(
    context: context,
    builder: (_) => _RenameLayerDialog(initialName: layer.name),
  );
  if (name != null && name.trim().isNotEmpty) {
    session.renameLayer(layer.id, name.trim());
  }
}

class _RenameLayerDialog extends StatefulWidget {
  const _RenameLayerDialog({required this.initialName});

  final String initialName;

  @override
  State<_RenameLayerDialog> createState() => _RenameLayerDialogState();
}

class _RenameLayerDialogState extends State<_RenameLayerDialog> {
  late final TextEditingController _controller = TextEditingController(
    text: widget.initialName,
  );

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Renommer le calque'),
      content: TextField(
        controller: _controller,
        autofocus: true,
        decoration: const InputDecoration(
          labelText: 'Nom',
          border: OutlineInputBorder(),
        ),
        onSubmitted: (v) => Navigator.pop(context, v),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Annuler'),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(context, _controller.text),
          child: const Text('Renommer'),
        ),
      ],
    );
  }
}
