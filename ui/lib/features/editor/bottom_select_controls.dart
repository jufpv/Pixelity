import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';

/// Boutons de mode de sélection (=, +, -) partagés par les outils de
/// sélection : Nouveau/Remplacer, Ajouter et Soustraire.
class _SelectionModeButtons extends StatelessWidget {
  const _SelectionModeButtons({required this.session, required this.toolId});

  final ImaginSession session;
  final String toolId;

  @override
  Widget build(BuildContext context) {
    final controls = toolById(toolId)?.options ?? session.activeTool.options;
    ControlSpec? mode;
    for (final control in controls) {
      if (control.id == 'mode') {
        mode = control;
        break;
      }
    }
    final modeControl = mode;
    if (modeControl == null) return const SizedBox.shrink();
    final ownerId = 'tool:$toolId';
    final modeValue = session.choiceValue(ownerId, modeControl);
    return Column(
      key: ValueKey('control-choice-tool:$toolId-mode'),
      mainAxisSize: MainAxisSize.min,
      children: [
        for (final option in modeControl.options)
          SizedBox(
            width: 40,
            child: PillButton(
              key: ValueKey(
                'control-option-$ownerId-${modeControl.id}-$option',
              ),
              icon: modeControl.optionIcons[option] ?? Icons.circle_outlined,
              tooltip: option,
              active: option == modeValue,
              onTap: () => session.setChoice(ownerId, modeControl.id, option),
            ),
          ),
      ],
    );
  }
}

/// Contrôles de l'outil Sélection dans la pilule du bas : modes (=, +, -) et
/// actions contextuelles en boutons standard de pilule, icônes seules.
class BottomSelectControls extends StatelessWidget {
  const BottomSelectControls({super.key, required this.session});

  final ImaginSession session;

  static const String _ownerId = 'tool:$selectToolId';

  static const List<String> _actionIds = ['invert', 'clearSelection'];

  static const Map<String, IconData> _actionIcons = {
    'invert': Icons.swap_horiz,
    'clearSelection': Icons.deselect,
  };

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final controls =
            toolById(selectToolId)?.options ?? session.activeTool.options;
        final byId = <String, ControlSpec>{for (final c in controls) c.id: c};
        final actions = <ControlSpec>[
          for (final id in _actionIds)
            if (byId[id] != null) byId[id]!,
        ];

        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            _SelectionModeButtons(session: session, toolId: selectToolId),
            for (final spec in actions)
              SizedBox(
                width: 40,
                child: PillButton(
                  key: ValueKey('control-action-$_ownerId-${spec.id}'),
                  icon: _actionIcons[spec.id] ?? Icons.play_circle_outline,
                  tooltip: spec.label,
                  active: false,
                  onTap: session.hasSelection
                      ? () {
                          session.runToolAction(_ownerId, spec.id);
                          showToast(context, spec.label);
                        }
                      : null,
                ),
              ),
          ],
        );
      },
    );
  }
}

/// Contrôles de l'outil Sélection de calque dans la pilule du bas : mode de
/// sélection (=, +, -) en boutons standard de pilule.
class BottomLayerSelectControls extends StatelessWidget {
  const BottomLayerSelectControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          _SelectionModeButtons(session: session, toolId: layerSelectToolId),
        ],
      ),
    );
  }
}


/// Actions Masquer / Grouper de l'outil Sélection de calque.
///
/// Deuxième pilule du bas : boutons standard 40 × 40, icônes seules, valables
/// pour un calque unique comme pour une sélection multiple.
class BottomLayerSelectActions extends StatelessWidget {
  const BottomLayerSelectActions({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final selectedIds = session.selectedLayerIds;
        final selected = [
          for (final layer in session.layers)
            if (selectedIds.contains(layer.id)) layer,
        ];
        final canHide = selected.any((layer) => layer.visible);
        final canGroup = selected.isNotEmpty;
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            SizedBox(
              width: PillButton.width,
              child: PillButton(
                key: const ValueKey('layer-select-hide'),
                icon: Icons.visibility_off_outlined,
                tooltip: 'Masquer',
                active: false,
                onTap: canHide
                    ? () => session.setLayersVisibility(selectedIds, false)
                    : null,
              ),
            ),
            SizedBox(
              width: PillButton.width,
              child: PillButton(
                key: const ValueKey('layer-select-group'),
                icon: Icons.create_new_folder_outlined,
                tooltip: 'Grouper',
                active: false,
                onTap: canGroup ? () => session.groupLayers(selectedIds) : null,
              ),
            ),
          ],
        );
      },
    );
  }
}

/// Actions Dupliquer / Supprimer de l'outil Sélection de calque.
///
/// Troisième pilule du bas : boutons standard 40 × 40, icônes seules,
/// valables pour un calque unique comme pour une sélection multiple.
class BottomLayerSelectEditControls extends StatelessWidget {
  const BottomLayerSelectEditControls({super.key, required this.session});

  final ImaginSession session;

  bool _wouldRemoveAllLayers(Set<String> selectedIds) {
    if (selectedIds.isEmpty) return false;
    final covered = <String>{...selectedIds};
    for (final id in selectedIds) {
      covered.addAll(
        session.descendantLayerIds(id, includeGroups: true),
      );
    }
    return session.layers.every((layer) => covered.contains(layer.id));
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final selectedIds = session.selectedLayerIds;
        final canDuplicate = selectedIds.isNotEmpty;
        final canDelete =
            selectedIds.isNotEmpty && !_wouldRemoveAllLayers(selectedIds);
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            SizedBox(
              width: PillButton.width,
              child: PillButton(
                key: const ValueKey('layer-select-duplicate'),
                icon: Icons.copy_all_outlined,
                tooltip: 'Dupliquer',
                active: false,
                onTap: canDuplicate
                    ? () => session.duplicateLayers(selectedIds)
                    : null,
              ),
            ),
            SizedBox(
              width: PillButton.width,
              child: PillButton(
                key: const ValueKey('layer-select-delete'),
                icon: Icons.delete_outline,
                tooltip: 'Supprimer',
                active: false,
                onTap: canDelete
                    ? () => session.deleteLayers(selectedIds)
                    : null,
              ),
            ),
          ],
        );
      },
    );
  }
}
