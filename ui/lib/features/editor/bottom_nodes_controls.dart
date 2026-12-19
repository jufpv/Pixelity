import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'vector_tools.dart';

/// Contrôles de l'outil « Édition de tracé » dans la pilule standard du bas.
///
/// La pilule expose trois actions en boutons `PillButton` 40 × 40, icônes
/// seules avec infobulles : **Ajouter un nœud**, **Supprimer le nœud** puis
/// **Changer le type de nœud** (lisse/angulaire). Aucun texte n'est affiché
/// dans la pilule.
class BottomNodesControls extends StatelessWidget {
  const BottomNodesControls({super.key, required this.session});

  final ImaginSession session;

  Widget _actionButton({
    required Key key,
    required IconData icon,
    required String tooltip,
    required VoidCallback? onTap,
  }) {
    final enabled = onTap != null;
    return SizedBox(
      width: PillButton.width,
      child: PillButton(
        key: key,
        icon: icon,
        tooltip: tooltip,
        active: false,
        onTap: onTap,
        iconBuilder: enabled
            ? null
            : (_) => Icon(icon, size: 18, color: Pal.textFaint),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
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

        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            _actionButton(
              key: const ValueKey('vector-node-add'),
              icon: Icons.add_circle_outline,
              tooltip: 'Ajouter un nœud',
              onTap: canAdd ? () => addNodeOnSelectedSegment(session) : null,
            ),
            _actionButton(
              key: const ValueKey('vector-node-delete'),
              icon: Icons.remove_circle_outline,
              tooltip: 'Supprimer le nœud',
              onTap: canDelete
                  ? () => deleteSelectedNode(session)
                  : null,
            ),
            KeyedSubtree(
              key: const ValueKey('vector-node-smooth'),
              child: _actionButton(
                key: const ValueKey('vector-node-type'),
                icon: Icons.gesture,
                tooltip: 'Changer le type de nœud',
                onTap: validRef != null && data != null && layer != null
                    ? () => session.setNodeSmooth(
                        layer.id,
                        validRef!.subpathIndex,
                        validRef.nodeIndex,
                      )
                    : null,
              ),
            ),
          ],
        );
      },
    );
  }
}
