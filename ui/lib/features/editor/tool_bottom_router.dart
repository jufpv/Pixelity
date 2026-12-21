import 'package:material_ui/material_ui.dart';

import '../../domain/catalog.dart' as catalog;
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_arrange_controls.dart';
import 'bottom_brush_controls.dart';
import 'bottom_crop_controls.dart';
import 'bottom_nodes_controls.dart';
import 'bottom_paint_controls.dart';
import 'bottom_pen_controls.dart';
import 'bottom_photo_controls.dart';
import 'bottom_retouch_controls.dart';
import 'bottom_select_controls.dart';
import 'bottom_shape_controls.dart';
import 'bottom_text_controls.dart';
import 'bottom_tool_controls.dart';
import 'bottom_tool_pill.dart';
import 'bottom_wand_controls.dart';
import 'bottom_warp_controls.dart';
import 'warp_tool_controller.dart';

/// Outils basculés vers la nouvelle pastille d'outils en bas de l'écran.
///
/// La migration est progressive : les outils du rail (`hand`, `arrange`,
/// `select`, `nodes`, `booléens`) et le Recadrage (`crop`) sont désormais
/// validés sur la pastille. Les outils non migrés conservent leur panneau
/// latéral `ToolSettingsPanel`.
const Set<String> kMigratedBottomPillTools = <String>{
  'hand',
  'crop',
  'arrange',
  'nodes',
  'photo',
  'select',
  'wand',
  'shape',
  'pen',
  'draw',
  'fill',
  'detailBrush',
  'patch',
  'layerSelect',
  'warp',
  'text',
  'pathText',
};

/// Indique si l'outil [toolId] utilise déjà la pastille d'outils en bas.
///
/// Le paramètre [migrated] permet aux tests et au déploiement progressif de
/// surcharger l'ensemble des outils migrés sans modifier la constante.
bool usesBottomToolPill(
  String toolId, {
  Set<String> migrated = kMigratedBottomPillTools,
}) => migrated.contains(toolId);

/// Construit la zone d'actions du bas pour l'outil actif, ou `null`.
///
/// Retourne `null` lorsque l'outil actif n'est pas encore migré ou n'expose
/// aucune option (par exemple l'outil principal). Dans ce cas, l'appelant
/// laisse le panneau latéral `ToolSettingsPanel` prendre le relais.
Widget? buildBottomToolPill(
  BuildContext context,
  PixelitySession session, {
  Set<String> migrated = kMigratedBottomPillTools,
  VoidCallback? onValidateCrop,
  PenDraftController? penDraft,
  WarpToolController? warpController,
  VoidCallback? onEffects,
  ValueChanged<String>? onPanel,
  VoidCallback? onEditText,
  Set<String> activePanels = const {},
  Axis axis = Axis.horizontal,
}) {
  final tool = session.activeTool;
  if (!usesBottomToolPill(tool.id, migrated: migrated)) return null;

  BottomToolPill zone(List<Widget> pills) =>
      BottomToolPill(pills: pills, axis: axis);

  if (tool.id == catalog.layerSelectToolId) {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-layer-select'),
        child: BottomLayerSelectControls(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-layer-select-actions'),
        child: KeyedSubtree(
          key: const ValueKey('bottom-pill-layer-actions'),
          child: BottomLayerSelectActions(session: session),
        ),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-layer-select-edit'),
        child: KeyedSubtree(
          key: const ValueKey('bottom-pill-layer-edit'),
          child: BottomLayerSelectEditControls(session: session),
        ),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-booleans'),
        child: BottomShapeBooleanControls(session: session),
      ),
    ]);
  }
  if (tool.options.isEmpty) return null;

  if (tool.id == 'crop') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-crop'),
        child: BottomCropControls(
          session: session,
          onValidate: onValidateCrop ?? () {},
        ),
      ),
    ]);
  }
  if (tool.id == 'arrange') {
    final modeControl = controlById(tool.options, 'mode');
    final rawMode = modeControl == null
        ? ''
        : session.choiceValue('tool:arrange', modeControl);
    final mode = rawMode.isEmpty
        ? (modeControl?.defaultChoice ?? 'Classique')
        : rawMode;
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-arrange-mode'),
        child: BottomArrangeModeSwitch(
          session: session,
          controller: warpController,
        ),
      ),
      if (mode != 'Déformation')
        BottomPill(
          key: const ValueKey('bottom-pill-arrange'),
          child: BottomArrangeControls(session: session),
        ),
    ]);
  }
  if (tool.id == 'nodes') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-nodes'),
        child: BottomNodesControls(session: session),
      ),
    ]);
  }
  if (tool.id == 'photo') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-photo'),
        child: BottomPhotoOptionsControls(
          onEffects: onEffects,
          onPanel: onPanel,
          activePanels: activePanels,
        ),
      ),
    ]);
  }
  if (tool.id == 'select') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-select-shape'),
        child: BottomSelectShapeSwitch(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-select'),
        child: BottomSelectControls(session: session),
      ),
    ]);
  }
  if (tool.id == 'wand') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-wand'),
        child: BottomWandControls(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-wand-mode'),
        child: BottomWandModeControls(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-wand-actions'),
        child: BottomWandActionControls(session: session),
      ),
    ]);
  }
  if (tool.id == 'shape') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-colors'),
        child: BottomShapeColorsControls(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-values'),
        child: BottomShapeValuesControls(session: session),
      ),
      const BottomPill(
        key: ValueKey('bottom-pill-shapes'),
        child: BottomShapeShapesControls(),
      ),
    ]);
  }
  if (tool.id == 'fill') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-fill'),
        child: BottomFillControls(session: session),
      ),
    ]);
  }
  if (tool.id == 'draw') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-draw-mode'),
        child: BottomDrawModeSwitch(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-draw'),
        child: BottomDrawControls(session: session),
      ),
    ]);
  }
  if (tool.id == 'detailBrush') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-detailBrush'),
        child: BottomDetailBrushControls(session: session),
      ),
    ]);
  }
  if (tool.id == 'patch') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-patch'),
        child: BottomPatchControls(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-patch-options'),
        child: BottomPatchOptionsControls(session: session),
      ),
    ]);
  }
  if (tool.id == 'warp') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-warp-actions'),
        child: BottomWarpActionsControls(
          session: session,
          controller: warpController,
        ),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-warp'),
        child: BottomWarpOptionsControls(session: session),
      ),
    ]);
  }
  if (tool.id == 'text' || tool.id == 'pathText') {
    final onPath = tool.id == 'pathText';
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-text-mode'),
        child: BottomTextModeSwitch(session: session),
      ),
      if (onPath)
        BottomPill(
          key: const ValueKey('bottom-pill-path-text-actions'),
          child: BottomPathTextActions(
            onEditText: onEditText,
            textPanelActive: activePanels.contains('Texte'),
          ),
        )
      else
        BottomPill(
          key: const ValueKey('bottom-pill-text-actions'),
          child: BottomTextActions(
            session: session,
            onEditText: onEditText,
            textPanelActive: activePanels.contains('Texte'),
          ),
        ),
      if (onPath)
        BottomPill(
          key: const ValueKey('bottom-pill-path-text-values'),
          child: BottomPathTextValues(session: session),
        )
      else
        BottomPill(
          key: const ValueKey('bottom-pill-text-values'),
          child: BottomTextValues(session: session),
        ),
    ]);
  }
  if (tool.id == 'pen') {
    final draft = penDraft;
    return zone([
      BottomPill(
        key: const ValueKey('pen-bottom-pill'),
        child: BottomPenControls(session: session, toolId: tool.id),
      ),
      BottomPill(
        key: const ValueKey('pen-validate-pill'),
        child: KeyedSubtree(
          key: const ValueKey('bottom-pill-pen-validate'),
          child: draft == null
              ? const PenDraftActions(onValidate: null)
              : ListenableBuilder(
                  listenable: draft,
                  builder: (context, _) =>
                      PenDraftActions(onValidate: draft.onValidate),
                ),
        ),
      ),
    ]);
  }
  return zone([
    BottomPill(
      key: const ValueKey('bottom-pill-controls'),
      child: BottomControlList(
        session: session,
        ownerId: 'tool:${session.activeToolId}',
        controls: tool.options,
      ),
    ),
  ]);
}
