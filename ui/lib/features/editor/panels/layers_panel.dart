import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/models.dart';
import '../../../domain/session.dart';

class LayersPanel extends StatelessWidget {
  const LayersPanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    final selected = session.selectedLayer;

    return Column(
      children: [
        PanelHeader(
          title: 'Calques',
          subtitle: '${session.layers.length} éléments · ${session.document?.colorSpace ?? 'sRGB'}',
          onClose: onClose,
          actions: [
            IconAction(icon: Icons.add, tooltip: 'Nouveau calque', onPressed: () => session.addLayer()),
            IconAction(icon: Icons.create_new_folder_outlined, tooltip: 'Nouveau groupe', onPressed: () => session.addGroup('Groupe')),
            IconAction(icon: Icons.masks_outlined, tooltip: 'Ajouter un masque', onPressed: selected == null ? null : () => session.addMask(selected.id)),
          ],
        ),
        if (selected != null) _SelectedLayerHeader(session: session, layer: selected),
        const Divider(height: 1),
        Expanded(
          child: ListView.builder(
            padding: const EdgeInsets.symmetric(vertical: 4),
            itemCount: session.layers.length,
            itemBuilder: (context, i) {
              final layer = session.layers[i];
              return _LayerTile(
                layer: layer,
                selected: selected?.id == layer.id,
                onTap: () => session.selectLayer(layer.id),
                session: session,
              );
            },
          ),
        ),
        const Divider(height: 1),
        _LayersFooter(session: session, selected: selected),
      ],
    );
  }
}

class _SelectedLayerHeader extends StatelessWidget {
  const _SelectedLayerHeader({required this.session, required this.layer});

  final ImaginSession session;
  final ImaginLayer layer;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.s, 0, Gaps.s, Gaps.xs),
      child: Column(
        children: [
          Row(
            children: [
              const SizedBox(width: Gaps.xs),
              Expanded(
                child: PopupMenuButton<String>(
                  tooltip: 'Mode de fusion',
                  initialValue: layer.blend,
                  onSelected: (v) => session.setLayerBlend(layer.id, v),
                  color: Pal.surfaceHigh,
                  constraints: const BoxConstraints(maxHeight: 380, maxWidth: 240),
                  itemBuilder: (_) => [
                    for (final m in catalog.blendModes)
                      PopupMenuItem(
                        value: m,
                        height: 32,
                        child: Row(
                          children: [
                            Icon(m == layer.blend ? Icons.check : Icons.circle, size: m == layer.blend ? 14 : 4, color: m == layer.blend ? Pal.accent : Pal.textFaint),
                            const SizedBox(width: 8),
                            Text(m, style: const TextStyle(fontSize: 12)),
                          ],
                        ),
                      ),
                  ],
                  child: Container(
                    height: 30,
                    padding: const EdgeInsets.symmetric(horizontal: 8),
                    decoration: BoxDecoration(
                      color: Pal.surfaceAlt,
                      borderRadius: BorderRadius.circular(Radii.s),
                      border: Border.all(color: Pal.border),
                    ),
                    child: Row(
                      children: [
                        Expanded(
                          child: Text(
                            layer.blend,
                            style: const TextStyle(fontSize: 11.5),
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                        const Icon(Icons.expand_more, size: 14, color: Pal.textFaint),
                      ],
                    ),
                  ),
                ),
              ),
              const SizedBox(width: Gaps.s),
              SizedBox(
                width: 132,
                child: Row(
                  children: [
                    const Text('Opacité', style: TextStyle(fontSize: 10.5, color: Pal.textDim)),
                    const Spacer(),
                    Text(
                      '${(layer.opacity * 100).round()} %',
                      style: const TextStyle(fontSize: 10.5, fontFeatures: [FontFeature.tabularFigures()]),
                    ),
                  ],
                ),
              ),
            ],
          ),
          SliderTheme(
            data: SliderTheme.of(context).copyWith(trackHeight: 2, thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 5)),
            child: SizedBox(
              height: 24,
              child: Slider(
                value: layer.opacity,
                onChanged: (v) => session.setLayerOpacity(layer.id, v),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _LayerTile extends StatelessWidget {
  const _LayerTile({required this.layer, required this.selected, required this.onTap, required this.session});

  final ImaginLayer layer;
  final bool selected;
  final VoidCallback onTap;
  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1),
      child: Material(
        color: selected ? Pal.accentSoft : Colors.transparent,
        borderRadius: BorderRadius.circular(Radii.s),
        child: InkWell(
          onTap: onTap,
          borderRadius: BorderRadius.circular(Radii.s),
          child: Container(
            padding: EdgeInsets.fromLTRB(4 + layer.depth * 14.0, 5, 4, 5),
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(Radii.s),
              border: Border.all(color: selected ? Pal.accent.withValues(alpha: 0.55) : Colors.transparent),
            ),
            child: Row(
              children: [
                SizedBox(
                  width: 18,
                  child: layer.isGroup
                      ? InkWell(
                          onTap: () => session.toggleLayerExpanded(layer.id),
                          child: Icon(
                            layer.expanded ? Icons.expand_more : Icons.chevron_right,
                            size: 15,
                            color: Pal.textDim,
                          ),
                        )
                      : null,
                ),
                _Thumbnail(layer: layer),
                const SizedBox(width: 8),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Row(
                        children: [
                          Flexible(
                            child: Text(
                              layer.name,
                              style: TextStyle(
                                fontSize: 12,
                                fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
                                color: layer.visible ? Pal.text : Pal.textFaint,
                              ),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ),
                          if (layer.hasMask) ...[
                            const SizedBox(width: 4),
                            const Icon(Icons.masks, size: 11, color: Pal.textDim),
                          ],
                          if (layer.styles != null) ...[
                            const SizedBox(width: 4),
                            const Icon(Icons.auto_awesome, size: 11, color: Pal.accent),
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
                                  const Icon(Icons.auto_awesome_outlined, size: 11, color: Pal.accent),
                                  const SizedBox(width: 1),
                                  Text(
                                    '${layer.effects.length}',
                                    style: const TextStyle(fontSize: 9.5, color: Pal.accent, fontWeight: FontWeight.w600),
                                  ),
                                ],
                              ),
                            ),
                          ],
                        ],
                      ),
                      if (layer.subtitle != null)
                        Text(
                          layer.subtitle!,
                          style: const TextStyle(fontSize: 10, color: Pal.textFaint),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                    ],
                  ),
                ),
                if (layer.locked)
                  const Padding(
                    padding: EdgeInsets.only(right: 2),
                    child: Icon(Icons.lock_outline, size: 12, color: Pal.warn),
                  ),
                IconButton(
                  onPressed: () => session.toggleLayerVisibility(layer.id),
                  icon: Icon(layer.visible ? Icons.visibility_outlined : Icons.visibility_off_outlined, size: 15),
                  color: layer.visible ? Pal.textDim : Pal.textFaint,
                  tooltip: layer.visible ? 'Masquer' : 'Afficher',
                  visualDensity: VisualDensity.compact,
                  constraints: const BoxConstraints.tightFor(width: 28, height: 28),
                  padding: EdgeInsets.zero,
                ),
              ],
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
      width: 34,
      height: 34,
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: Pal.border),
      ),
      child: layer.isGroup
          ? Container(
              color: Pal.surfaceHigh,
              child: const Icon(Icons.folder_outlined, size: 15, color: Pal.textDim),
            )
          : layer.kind == LayerKind.adjustment
              ? Container(
                  color: Pal.surfaceHigh,
                  child: const Icon(Icons.tune, size: 15, color: Pal.accent),
                )
              : layer.kind == LayerKind.text
                  ? Container(
                      color: Pal.surfaceHigh,
                      child: const Icon(Icons.title, size: 16, color: Pal.textDim),
                    )
                  : DecoratedBox(
                      decoration: BoxDecoration(
                        gradient: LinearGradient(
                          begin: Alignment.topLeft,
                          end: Alignment.bottomRight,
                          colors: [
                            HSLColor.fromAHSL(1, hue, 0.4, 0.35).toColor(),
                            HSLColor.fromAHSL(1, (hue + 40) % 360, 0.45, 0.22).toColor(),
                          ],
                        ),
                      ),
                      child: layer.hasMask
                          ? Align(
                              alignment: Alignment.bottomRight,
                              child: Container(
                                width: 14,
                                height: 14,
                                margin: const EdgeInsets.all(2),
                                decoration: BoxDecoration(
                                  color: Colors.white,
                                  borderRadius: BorderRadius.circular(3),
                                ),
                                child: const Icon(Icons.masks, size: 9, color: Colors.black87),
                              ),
                            )
                          : null,
                    ),
    );
  }
}

class _LayersFooter extends StatelessWidget {
  const _LayersFooter({required this.session, required this.selected});

  final ImaginSession session;
  final ImaginLayer? selected;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
      child: Row(
        children: [
          IconAction(
            icon: Icons.copy_all_outlined,
            tooltip: 'Dupliquer',
            onPressed: selected == null ? null : () => session.duplicateLayer(selected!.id),
          ),
          IconAction(
            icon: Icons.arrow_upward,
            tooltip: 'Monter',
            onPressed: selected == null ? null : () => session.moveLayer(selected!.id, -1),
          ),
          IconAction(
            icon: Icons.arrow_downward,
            tooltip: 'Descendre',
            onPressed: selected == null ? null : () => session.moveLayer(selected!.id, 1),
          ),
          IconAction(
            icon: selected?.locked == true ? Icons.lock : Icons.lock_open_outlined,
            tooltip: 'Verrouiller',
            active: selected?.locked == true,
            onPressed: selected == null ? null : () => session.toggleLayerLock(selected!.id),
          ),
          const Spacer(),
          IconAction(
            icon: Icons.drive_file_rename_outline,
            tooltip: 'Renommer',
            onPressed: selected == null
                ? null
                : () => _rename(context, selected!),
          ),
          IconAction(
            icon: Icons.delete_outline,
            tooltip: 'Supprimer',
            onPressed: selected == null ? null : () => session.deleteLayer(selected!.id),
          ),
        ],
      ),
    );
  }

  Future<void> _rename(BuildContext context, ImaginLayer layer) async {
    final controller = TextEditingController(text: layer.name);
    final name = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Renommer le calque'),
        content: TextField(
          controller: controller,
          autofocus: true,
          decoration: const InputDecoration(labelText: 'Nom', border: OutlineInputBorder()),
          onSubmitted: (v) => Navigator.pop(context, v),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: const Text('Annuler')),
          FilledButton(onPressed: () => Navigator.pop(context, controller.text), child: const Text('Renommer')),
        ],
      ),
    );
    if (name != null && name.trim().isNotEmpty) session.renameLayer(layer.id, name.trim());
    controller.dispose();
  }
}
