import 'package:material_ui/material_ui.dart';

import '../../domain/catalog.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'bottom_tool_controls.dart';
import 'vector_tools.dart';

/// Contrôles horizontaux de l'outil « Édition de tracés » dans la pilule du bas.
///
/// Regroupe les options génériques de l'outil, les actions sur le nœud
/// sélectionné et les opérations booléennes.
class BottomNodesControls extends StatelessWidget {
  const BottomNodesControls({super.key, required this.session});

  final ImaginSession session;

  void _runBoolean(BuildContext context, String operation) {
    final ok = applyBooleanOperation(session, operation);
    if (ok) return;
    final selected = session.selectedLayer;
    final message =
        selected == null ||
            selected.kind != LayerKind.vector ||
            selected.vector == null
        ? 'Sélectionnez un calque vectoriel'
        : 'Aucun calque vectoriel en dessous dans la pile';
    showVectorToast(context, message);
  }

  @override
  Widget build(BuildContext context) {
    final tool = session.activeTool;
    final controls = tool.id == 'nodes'
        ? tool.options
        : (toolById('nodes')?.options ?? tool.options);

    return ListenableBuilder(
      listenable: Listenable.merge([session, selectedNodeRef]),
      builder: (context, _) {
        final layer = session.selectedLayer;
        final data = layer != null && layer.kind == LayerKind.vector
            ? layer.vector
            : null;
        final ref = selectedNodeRef.value;
        NodeRef? validRef;
        if (data != null && ref != null) {
          final subpaths = data.path.subpaths;
          if (ref.subpathIndex >= 0 && ref.subpathIndex < subpaths.length) {
            final subpath = subpaths[ref.subpathIndex];
            if (ref.nodeIndex >= 0 && ref.nodeIndex < subpath.nodes.length) {
              validRef = ref;
            }
          }
        }
        final canDelete =
            validRef != null &&
            data!.path.subpaths[validRef.subpathIndex].nodes.length - 1 >= 2;
        var canAdd = false;
        if (validRef != null) {
          final subpath = data!.path.subpaths[validRef.subpathIndex];
          canAdd =
              subpath.closed || validRef.nodeIndex < subpath.nodes.length - 1;
        }

        return Row(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            BottomControlList(
              session: session,
              ownerId: 'tool:nodes',
              controls: controls,
            ),
            const BottomControlDivider(),
            BottomActionControl(
              key: const ValueKey('vector-node-delete'),
              label: 'Supprimer le nœud',
              icon: Icons.remove_circle_outline,
              enabled: canDelete,
              onTap: () {
                if (canDelete) deleteSelectedNode(session);
              },
            ),
            BottomActionControl(
              key: const ValueKey('vector-node-add'),
              label: 'Ajouter un nœud',
              icon: Icons.add_circle_outline,
              enabled: canAdd,
              onTap: () {
                if (canAdd) addNodeOnSelectedSegment(session);
              },
            ),
            const BottomControlDivider(),
            BottomActionControl(
              key: const ValueKey('vector-boolean-union'),
              label: 'Union',
              icon: Icons.join_full,
              onTap: () => _runBoolean(context, 'union'),
            ),
            BottomActionControl(
              key: const ValueKey('vector-boolean-subtract'),
              label: 'Soustraction',
              icon: Icons.remove,
              onTap: () => _runBoolean(context, 'subtract'),
            ),
            BottomActionControl(
              key: const ValueKey('vector-boolean-intersect'),
              label: 'Intersection',
              icon: Icons.join_inner,
              onTap: () => _runBoolean(context, 'intersect'),
            ),
            BottomActionControl(
              key: const ValueKey('vector-boolean-exclude'),
              label: 'Exclusion',
              icon: Icons.join_left,
              onTap: () => _runBoolean(context, 'exclude'),
            ),
          ],
        );
      },
    );
  }
}
