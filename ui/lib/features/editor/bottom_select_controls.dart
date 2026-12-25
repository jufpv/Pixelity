import 'package:material_ui/material_ui.dart';

import '../../core/blender_select_icons.dart';
import '../../core/pill.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
import 'panels/fill_layer_editor.dart';
import 'tool_choice_switch.dart';

Map<String, Widget Function(Color)> _blenderSelectModeIconBuilders() => {
  'Nouveau': (color) => BlenderSelectIcon(
    kind: BlenderSelectIconKind.selectSet,
    size: 18,
    color: color,
  ),
  'Ajouter': (color) => BlenderSelectIcon(
    kind: BlenderSelectIconKind.selectExtend,
    size: 18,
    color: color,
  ),
  'Soustraire': (color) => BlenderSelectIcon(
    kind: BlenderSelectIconKind.selectSubtract,
    size: 18,
    color: color,
  ),
};

/// Interrupteur segmenté en tête de l'outil Sélection : forme de sélection
/// Rectangle ou Couleur. La forme Couleur partage ensuite exactement les
/// contrôles de mode et les actions de la sélection.
class BottomSelectShapeSwitch extends StatelessWidget {
  const BottomSelectShapeSwitch({super.key, required this.session});

  final PixelitySession session;

  static const String _ownerId = 'tool:$selectToolId';

  @override
  Widget build(BuildContext context) {
    return ToolChoiceSwitch(
      session: session,
      ownerId: _ownerId,
      controlId: 'shape',
      toolId: selectToolId,
      switchKey: const ValueKey('select-shape-switch'),
      optionKeyPrefix: 'select-shape-',
      fallbackOptions: const ['Rectangle', 'Couleur'],
      fallbackChoice: 'Rectangle',
    );
  }
}

/// Contrôles de l'outil Sélection dans la pilule du bas : modes Blender
/// (select_set, select_extend, select_subtract) et actions contextuelles en
/// boutons standard de pilule, icônes seules.
class BottomSelectControls extends StatelessWidget {
  const BottomSelectControls({super.key, required this.session});

  final PixelitySession session;

  static const String _ownerId = 'tool:$selectToolId';

  static const List<String> _actionIds = ['invert', 'clearSelection'];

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
        final mode = byId['mode'];

        return BottomPillLayout(
          children: [
            if (mode != null)
              BottomOptionChoiceButtons(
                session: session,
                ownerId: _ownerId,
                control: mode,
                icons: const {},
                iconBuilders: _blenderSelectModeIconBuilders(),
              ),
            for (final spec in actions)
              SizedBox(
                width: 40,
                child: PillButton(
                  key: ValueKey('control-action-$_ownerId-${spec.id}'),
                  icon: spec.icon ?? Icons.play_circle_outline,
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
/// sélection (select_set, select_extend, select_subtract) en boutons standard
/// de pilule.
class BottomLayerSelectControls extends StatelessWidget {
  const BottomLayerSelectControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    final mode = controlById(
      toolById(layerSelectToolId)?.options ?? session.activeTool.options,
      'mode',
    );
    if (mode == null) return const SizedBox.shrink();
    return BottomOptionChoiceButtons(
      session: session,
      ownerId: 'tool:$layerSelectToolId',
      control: mode,
      icons: const {},
      iconBuilders: _blenderSelectModeIconBuilders(),
    );
  }
}

/// Actions Masquer / Grouper / Dupliquer / Supprimer de l'outil Sélection de
/// calque, regroupées dans une même pilule.
///
/// Boutons standard 40 × 40, icônes seules, valables pour un calque unique
/// comme pour une sélection multiple.
class BottomLayerSelectActions extends StatelessWidget {
  const BottomLayerSelectActions({super.key, required this.session});

  final PixelitySession session;

  bool _wouldRemoveAllLayers(Set<String> selectedIds) {
    if (selectedIds.isEmpty) return false;
    final covered = <String>{...selectedIds};
    for (final id in selectedIds) {
      covered.addAll(session.descendantLayerIds(id, includeGroups: true));
    }
    return session.layers.every((layer) => covered.contains(layer.id));
  }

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
        final canDuplicate = selectedIds.isNotEmpty;
        final canDelete =
            selectedIds.isNotEmpty && !_wouldRemoveAllLayers(selectedIds);
        final fillLayer =
            selected.length == 1 && selected.first.kind == LayerKind.fill
            ? selected.first
            : null;
        return BottomPillLayout(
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
            if (fillLayer != null)
              SizedBox(
                width: PillButton.width,
                child: PillButton(
                  key: const ValueKey('layer-select-edit-fill'),
                  icon: Icons.format_color_fill_outlined,
                  tooltip: 'Modifier le remplissage',
                  active: false,
                  onTap: () => showFillLayerEditorDialog(context, session),
                ),
              ),
          ],
        );
      },
    );
  }
}

/// Actions de conversion de l'outil Sélection de calque, dans la dernière
/// pilule : « Convertir en contour » (calques texte uniquement) puis
/// « Tramer » (tout calque non Pixel vers Pixel).
class BottomLayerSelectConvertControls extends StatelessWidget {
  const BottomLayerSelectConvertControls({super.key, required this.session});

  final PixelitySession session;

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
        final textLayers = [
          for (final layer in selected)
            if (layer.kind == LayerKind.text) layer,
        ];
        final canConvertOutline =
            selected.isNotEmpty && textLayers.length == selected.length;
        final tramerIds = [
          for (final layer in selected)
            if (layer.kind != LayerKind.raster) layer.id,
        ];
        return BottomPillLayout(
          children: [
            SizedBox(
              width: PillButton.width,
              child: PillButton(
                key: const ValueKey('text-convert-outline'),
                icon: Icons.gesture,
                tooltip: 'Convertir en contour',
                active: false,
                onTap: canConvertOutline
                    ? () {
                        for (final layer in textLayers) {
                          session.convertTextToVector(layer.id);
                        }
                        showToast(
                          context,
                          'Texte converti en contour vectoriel',
                        );
                      }
                    : null,
              ),
            ),
            SizedBox(
              width: PillButton.width,
              child: PillButton(
                key: const ValueKey('layer-tramer'),
                icon: Icons.grid_on,
                tooltip: 'Tramer',
                active: false,
                onTap: tramerIds.isEmpty
                    ? null
                    : () {
                        session.tramerLayers(tramerIds);
                        showToast(
                          context,
                          tramerIds.length == 1
                              ? 'Calque tramé en pixels'
                              : 'Calques tramés en pixels',
                        );
                      },
              ),
            ),
          ],
        );
      },
    );
  }
}
