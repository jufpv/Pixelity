import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/models.dart';
import '../../../domain/session.dart';

/// Largeur nécessaire pour envelopper la ligne de calque la plus large
/// (icônes, vignette, menu et indentation comprises).
double layersPanelWidth(List<ImaginLayer> layers) {
  var maxWidth = 72.0;
  for (final layer in layers) {
    var width = 8.0; // padding intérieur gauche + droit
    if (layer.isGroup) width += 20;
    width += 68; // vignette (carré ×2)
    if (layer.hasMask) width += 4 + 12;
    if (layer.styles != null) width += 4 + 12;
    if (layer.effects.isNotEmpty) width += 4 + 32;
    if (layer.locked) width += 4 + 12;
    width += 2 + 28; // menu d'actions
    width += layer.depth * 12.0;
    if (width > maxWidth) maxWidth = width;
  }
  return maxWidth + 8; // padding horizontal de la liste
}

class LayersPanel extends StatelessWidget {
  const LayersPanel({
    super.key,
    required this.session,
    this.onClose,
    this.shrinkWrap = false,
  });

  final ImaginSession session;
  final VoidCallback? onClose;
  final bool shrinkWrap;

  @override
  Widget build(BuildContext context) {
    final selected = session.selectedLayer;

    return ReorderableListView.builder(
      shrinkWrap: shrinkWrap,
      padding: EdgeInsets.symmetric(
        vertical: shrinkWrap ? 0 : 28,
        horizontal: 4,
      ),
      physics: shrinkWrap
          ? const NeverScrollableScrollPhysics()
          : const ClampingScrollPhysics(),
      buildDefaultDragHandles: false,
      itemCount: session.layers.length,
      onReorderItem: (oldIndex, newIndex) {
        if (oldIndex == newIndex) return;
        final layers = session.layers;
        if (oldIndex < 0 || oldIndex >= layers.length) return;
        session.moveLayer(layers[oldIndex].id, newIndex - oldIndex);
      },
      itemBuilder: (context, i) {
        final layer = session.layers[i];
        // Un appui long sur un calque démarre sa réorganisation.
        return ReorderableDelayedDragStartListener(
          key: ValueKey('layer-item-${layer.id}'),
          index: i,
          child: _LayerTile(
            layer: layer,
            selected: selected?.id == layer.id,
            onTap: () => session.selectLayer(layer.id),
            session: session,
          ),
        );
      },
    );
  }
}

class _LayerTile extends StatelessWidget {
  const _LayerTile({
    required this.layer,
    required this.selected,
    required this.onTap,
    required this.session,
  });

  final ImaginLayer layer;
  final bool selected;
  final VoidCallback onTap;
  final ImaginSession session;

  void _onMenuAction(BuildContext context, String action) {
    switch (action) {
      case 'visibility':
        session.toggleLayerVisibility(layer.id);
      case 'blend':
        _editBlendMode(context, session, layer);
      case 'opacity':
        _editOpacity(context, session, layer);
      case 'duplicate':
        session.duplicateLayer(layer.id);
      case 'rename':
        _renameLayer(context, session, layer);
      case 'group':
        session.groupLayer(layer.id);
      case 'delete':
        session.deleteLayer(layer.id);
    }
  }

  @override
  Widget build(BuildContext context) {
    return ColoredBox(
      color: Colors.transparent,
      child: Align(
        alignment: Alignment.centerLeft,
        child: Padding(
          padding: EdgeInsets.only(left: layer.depth * 12.0, top: 2, bottom: 2),
          child: GlassPanel(
            key: ValueKey('layer-tile-${layer.id}'),
            radius: 12,
            blur: 22,
            tint: selected ? Colors.white.withValues(alpha: 0.75) : null,
            child: InkWell(
              onTap: onTap,
              borderRadius: BorderRadius.circular(12),
              child: Padding(
                key: ValueKey('layer-content-${layer.id}'),
                padding: const EdgeInsets.all(4),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (layer.isGroup)
                      InkWell(
                        onTap: () => session.toggleLayerExpanded(layer.id),
                        borderRadius: BorderRadius.circular(12),
                        child: SizedBox(
                          width: 20,
                          height: 34,
                          child: Icon(
                            layer.expanded
                                ? Icons.expand_more
                                : Icons.chevron_right,
                            size: 15,
                            color: Pal.textDim,
                          ),
                        ),
                      ),
                    Opacity(
                      opacity: layer.visible ? 1 : 0.4,
                      child: _Thumbnail(layer: layer),
                    ),
                    if (layer.hasMask) ...[
                      const SizedBox(width: 4),
                      const Icon(Icons.masks, size: 12, color: Pal.textDim),
                    ],
                    if (layer.styles != null) ...[
                      const SizedBox(width: 4),
                      const Icon(
                        Icons.auto_awesome,
                        size: 12,
                        color: Pal.accent,
                      ),
                    ],
                    if (layer.effects.isNotEmpty) ...[
                      const SizedBox(width: 4),
                      Tooltip(
                        message:
                            '${layer.effects.length} effet${layer.effects.length > 1 ? 's' : ''}',
                        child: Row(
                          key: ValueKey('layer-effects-${layer.id}'),
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            const Icon(
                              Icons.auto_awesome_outlined,
                              size: 11,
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
                    ],
                    if (layer.locked) ...[
                      const SizedBox(width: 4),
                      const Icon(Icons.lock_outline, size: 12, color: Pal.warn),
                    ],
                    const SizedBox(width: 2),
                    PopupMenuButton<String>(
                      key: ValueKey('layer-menu-${layer.id}'),
                      tooltip: 'Options du calque',
                      padding: EdgeInsets.zero,
                      color: Pal.surfaceHigh,
                      constraints: const BoxConstraints(
                        maxHeight: 360,
                        maxWidth: 220,
                      ),
                      onSelected: (action) => _onMenuAction(context, action),
                      itemBuilder: (_) => [
                        PopupMenuItem<String>(
                          key: const ValueKey('layer-menu-name'),
                          enabled: false,
                          height: 34,
                          child: Text(
                            layer.name,
                            style: const TextStyle(
                              fontSize: 12,
                              fontWeight: FontWeight.w600,
                            ),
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
                        const PopupMenuItem(
                          key: ValueKey('layer-menu-action-blend'),
                          value: 'blend',
                          height: 34,
                          child: Row(
                            children: [
                              Icon(
                                Icons.merge_type,
                                size: 15,
                                color: Pal.textDim,
                              ),
                              SizedBox(width: 8),
                              Text(
                                'Mode de fusion',
                                style: TextStyle(fontSize: 12),
                              ),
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
                          key: ValueKey('layer-menu-action-duplicate'),
                          value: 'duplicate',
                          height: 34,
                          child: Row(
                            children: [
                              Icon(
                                Icons.copy_all_outlined,
                                size: 15,
                                color: Pal.textDim,
                              ),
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
                              Icon(
                                Icons.drive_file_rename_outline,
                                size: 15,
                                color: Pal.textDim,
                              ),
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
                              Icon(
                                Icons.delete_outline,
                                size: 15,
                                color: Pal.warn,
                              ),
                              SizedBox(width: 8),
                              Text('Supprimer', style: TextStyle(fontSize: 12)),
                            ],
                          ),
                        ),
                      ],
                      child: const SizedBox(
                        width: 28,
                        height: 28,
                        child: Center(
                          child: Icon(
                            Icons.more_horiz,
                            size: 16,
                            color: Pal.textDim,
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _Thumbnail extends StatelessWidget {
  const _Thumbnail({required this.layer});
  final ImaginLayer layer;

  @override
  Widget build(BuildContext context) {
    final hue = (layer.id.hashCode % 360).abs().toDouble();
    return Container(
      key: ValueKey('layer-thumbnail-${layer.id}'),
      width: 68,
      height: 68,
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: Pal.border),
      ),
      child: layer.isGroup
          ? Container(
              color: Pal.surfaceHigh,
              child: const Icon(
                Icons.folder_outlined,
                size: 30,
                color: Pal.textDim,
              ),
            )
          : layer.kind == LayerKind.adjustment
          ? Container(
              color: Pal.surfaceHigh,
              child: const Icon(Icons.tune, size: 30, color: Pal.accent),
            )
          : layer.kind == LayerKind.text
          ? Container(
              color: Pal.surfaceHigh,
              child: const Icon(Icons.title, size: 32, color: Pal.textDim),
            )
          : DecoratedBox(
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  begin: Alignment.topLeft,
                  end: Alignment.bottomRight,
                  colors: [
                    HSLColor.fromAHSL(1, hue, 0.4, 0.35).toColor(),
                    HSLColor.fromAHSL(
                      1,
                      (hue + 40) % 360,
                      0.45,
                      0.22,
                    ).toColor(),
                  ],
                ),
              ),
              child: layer.hasMask
                  ? Align(
                      alignment: Alignment.bottomRight,
                      child: Container(
                        width: 24,
                        height: 24,
                        margin: const EdgeInsets.all(4),
                        decoration: BoxDecoration(
                          color: Colors.white,
                          borderRadius: BorderRadius.circular(5),
                        ),
                        child: const Icon(
                          Icons.masks,
                          size: 15,
                          color: Colors.black87,
                        ),
                      ),
                    )
                  : null,
            ),
    );
  }
}

Future<void> _editBlendMode(
  BuildContext context,
  ImaginSession session,
  ImaginLayer layer,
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
  ImaginSession session,
  ImaginLayer layer,
) async {
  final value = await showDialog<double>(
    context: context,
    builder: (_) => _LayerOpacityDialog(initialOpacity: layer.opacity),
  );
  if (value != null) session.setLayerOpacity(layer.id, value);
}

class _LayerOpacityDialog extends StatefulWidget {
  const _LayerOpacityDialog({required this.initialOpacity});

  final double initialOpacity;

  @override
  State<_LayerOpacityDialog> createState() => _LayerOpacityDialogState();
}

class _LayerOpacityDialogState extends State<_LayerOpacityDialog> {
  late double _value = widget.initialOpacity.clamp(0.0, 1.0);

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Opacité'),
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
              key: const ValueKey('layer-opacity-slider'),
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
  ImaginSession session,
  ImaginLayer layer,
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
