import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'panels/brush_preset_panel.dart';
import 'panels/control_list.dart';
import 'panels/shape_preset_panel.dart';
import 'vector_tools.dart';

/// Réglages de l'outil actif, en volet vertical défilant.
///
/// Remplace la barre contextuelle horizontale : les contrôles sont empilés
/// (sliders, bascules, choix) et défilent verticalement dans le panneau
/// flottant unique, à gauche du rail d'outils (ADR-0014).
class ToolSettingsPanel extends StatelessWidget {
  const ToolSettingsPanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    final tool = session.activeTool;
    final owner = 'tool:${tool.id}';
    final options = tool.options;

    return Column(
      children: [
        PanelHeader(
          leading: PanelIconBadge(icon: tool.icon),
          title: tool.name,
          subtitle: [tool.group, if (tool.shortcut != null) 'Raccourci ${tool.shortcut}'].join(' · '),
          onClose: onClose,
          actions: [
            IconAction(
              icon: Icons.restart_alt,
              tooltip: 'Réinitialiser les réglages',
              onPressed: options.isEmpty ? null : () => session.resetOwner(owner),
            ),
          ],
        ),
        const Divider(height: 1),
        Expanded(child: _content(tool, owner)),
      ],
    );
  }

  Widget _content(ToolSpec tool, String owner) {
    switch (tool.id) {
      case 'brush':
        return BrushPresetPanel(session: session);
      case 'shape':
        return ShapePresetPanel(
          session: session,
          footer: _BooleanActions(session: session),
        );
      case 'nodes':
        return ListView(
          key: const ValueKey('nodes-settings-list'),
          padding: const EdgeInsets.only(top: Gaps.xs, bottom: Gaps.l),
          children: [
            _NodeActions(session: session),
            const SizedBox(height: Gaps.s),
            _BooleanActions(session: session),
            if (tool.options.isNotEmpty)
              ControlList(session: session, ownerId: owner, controls: tool.options),
          ],
        );
    }
    final options = tool.options;
    if (options.isEmpty) {
      return const EmptyState(
        icon: Icons.tune,
        title: 'Aucun réglage',
        message: 'Cet outil n\'a pas d\'options.',
      );
    }
    return ListView(
      padding: const EdgeInsets.only(top: Gaps.xs, bottom: Gaps.l),
      children: [
        ControlList(session: session, ownerId: owner, controls: options),
      ],
    );
  }
}

class _NodeActions extends StatelessWidget {
  const _NodeActions({required this.session});
  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<NodeRef?>(
      valueListenable: selectedNodeRef,
      builder: (context, ref, _) {
        final layer = session.selectedLayer;
        final data =
            layer != null && layer.kind == LayerKind.vector ? layer.vector : null;
        NodeRef? validRef;
        if (data != null && ref != null) {
          if (ref.subpathIndex >= 0 &&
              ref.subpathIndex < data.path.subpaths.length) {
            final subpath = data.path.subpaths[ref.subpathIndex];
            if (ref.nodeIndex >= 0 && ref.nodeIndex < subpath.nodes.length) {
              validRef = ref;
            }
          }
        }
        final canDelete = validRef != null &&
            data!.path.subpaths[validRef.subpathIndex].nodes.length - 1 >= 2;
        var canAdd = false;
        if (validRef != null) {
          final subpath = data!.path.subpaths[validRef.subpathIndex];
          canAdd = subpath.closed ||
              validRef.nodeIndex < subpath.nodes.length - 1;
        }
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            const SectionTitle('Nœud sélectionné'),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  _PanelActionButton(
                    key: const ValueKey('vector-node-delete'),
                    icon: Icons.remove_circle_outline,
                    label: 'Supprimer le nœud',
                    onTap: canDelete ? () => deleteSelectedNode(session) : null,
                  ),
                  const SizedBox(height: 6),
                  _PanelActionButton(
                    key: const ValueKey('vector-node-add'),
                    icon: Icons.add_circle_outline,
                    label: 'Ajouter un nœud',
                    onTap: canAdd ? () => addNodeOnSelectedSegment(session) : null,
                  ),
                ],
              ),
            ),
          ],
        );
      },
    );
  }
}

class _BooleanActions extends StatelessWidget {
  const _BooleanActions({required this.session});
  final ImaginSession session;

  void _run(BuildContext context, String operation) {
    final ok = applyBooleanOperation(session, operation);
    if (ok) return;
    final selected = session.selectedLayer;
    final message = selected == null ||
            selected.kind != LayerKind.vector ||
            selected.vector == null
        ? 'Sélectionnez un calque vectoriel'
        : 'Aucun calque vectoriel en dessous dans la pile';
    showVectorToast(context, message);
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SectionTitle('Opérations booléennes'),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              _PanelActionButton(
                key: const ValueKey('vector-boolean-union'),
                icon: Icons.join_full,
                label: 'Union',
                onTap: () => _run(context, 'union'),
              ),
              const SizedBox(height: 6),
              _PanelActionButton(
                key: const ValueKey('vector-boolean-subtract'),
                icon: Icons.remove,
                label: 'Soustraction',
                onTap: () => _run(context, 'subtract'),
              ),
              const SizedBox(height: 6),
              _PanelActionButton(
                key: const ValueKey('vector-boolean-intersect'),
                icon: Icons.join_inner,
                label: 'Intersection',
                onTap: () => _run(context, 'intersect'),
              ),
              const SizedBox(height: 6),
              _PanelActionButton(
                key: const ValueKey('vector-boolean-exclude'),
                icon: Icons.join_left,
                label: 'Exclusion',
                onTap: () => _run(context, 'exclude'),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class _PanelActionButton extends StatelessWidget {
  const _PanelActionButton({
    super.key,
    required this.icon,
    required this.label,
    required this.onTap,
  });

  final IconData icon;
  final String label;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final enabled = onTap != null;
    return SizedBox(
      height: 48,
      child: OutlinedButton.icon(
        onPressed: onTap,
        style: OutlinedButton.styleFrom(
          minimumSize: const Size(0, 48),
          padding: const EdgeInsets.symmetric(horizontal: 10),
          alignment: Alignment.centerLeft,
          foregroundColor: enabled ? Pal.text : Pal.textFaint,
          side: BorderSide(color: enabled ? Pal.border : Pal.border.withValues(alpha: 0.5)),
          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.s)),
        ),
        icon: Icon(icon, size: 16),
        label: Text(
          label,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600),
        ),
      ),
    );
  }
}
