import 'package:material_ui/material_ui.dart';

import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'bottom_arrange_controls.dart';
import 'bottom_brush_controls.dart';
import 'bottom_crop_controls.dart';
import 'bottom_nodes_controls.dart';
import 'bottom_paint_controls.dart';
import 'bottom_pen_controls.dart';
import 'bottom_photo_controls.dart';
import 'bottom_pill_layout.dart';
import 'bottom_retouch_controls.dart';
import 'bottom_select_controls.dart';
import 'bottom_shape_controls.dart';
import 'bottom_text_controls.dart';
import 'bottom_tool_controls.dart';
import 'bottom_tool_pill.dart';
import 'bottom_wand_controls.dart';
import 'bottom_warp_controls.dart';
import 'canvas_zoom.dart';
import 'vector_tools.dart';
import 'warp_tool_controller.dart';

/// Outils basculés vers la nouvelle pastille d'outils en bas de l'écran.
///
/// La migration est progressive : les outils du rail (`hand`, `arrange`,
/// `select`, `pen`, `booléens`) et le Recadrage (`crop`) sont désormais
/// validés sur la pastille. Les outils non migrés conservent leur panneau
/// latéral `ToolSettingsPanel`.
const Set<String> kMigratedBottomPillTools = <String>{
  'hand',
  'crop',
  'arrange',
  'photo',
  'select',
  'wand',
  'pen',
  'draw',
  'fill',
  'detailBrush',
  'patch',
  'layerSelect',
  'warp',
  'text',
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
  Set<String> activePanels = const {},
  Axis axis = Axis.horizontal,
  Widget? header,
  CanvasZoom? zoom,
}) {
  final tool = session.activeTool;
  if (!usesBottomToolPill(tool.id, migrated: migrated)) return null;

  BottomToolPill zone(List<Widget> pills) =>
      BottomToolPill(pills: pills, axis: axis, header: header);

  if (tool.id == catalog.layerSelectToolId) {
    final fillSelected = session.selectedLayer?.kind == LayerKind.fill;
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-layer-select'),
        child: BottomLayerSelectControls(session: session),
      ),
      if (fillSelected)
        BottomPill(
          key: const ValueKey('bottom-pill-layer-select-actions'),
          child: KeyedSubtree(
            key: const ValueKey('bottom-pill-layer-actions'),
            child: BottomLayerSelectActions(session: session),
          ),
        ),
    ]);
  }
  if (tool.options.isEmpty) return null;

  if (tool.id == 'crop') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-crop'),
        child: BottomCropControls(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-crop-validate'),
        tint: cropValidatePillTint,
        borderColor: cropValidatePillBorder,
        child: BottomCropValidateControls(
          session: session,
          onValidate: onValidateCrop ?? () {},
        ),
      ),
    ]);
  }
  if (tool.id == 'arrange') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-arrange-reset'),
        child: BottomArrangeResetControls(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-arrange'),
        child: BottomArrangeControls(session: session),
      ),
    ]);
  }
  if (tool.id == 'photo') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-photo-effects'),
        child: BottomPhotoPanelButton(
          controlId: 'effects',
          panelId: 'Effets',
          icon: Icons.auto_awesome,
          tooltipKey: 'effects',
          active: activePanels.contains('Effets'),
          onTap: onEffects,
        ),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-photo-styles'),
        child: BottomPhotoPanelButton(
          controlId: 'styles',
          panelId: 'Styles',
          icon: Icons.style_outlined,
          tooltipKey: 'moreStyles',
          active: activePanels.contains('Styles'),
          onTap: onPanel == null ? null : () => onPanel('Styles'),
        ),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-photo-automatic'),
        child: BottomPhotoPanelButton(
          controlId: 'automatic',
          panelId: 'Automatique',
          icon: Icons.auto_fix_high,
          tooltipKey: 'moreAuto',
          active: activePanels.contains('Automatique'),
          onTap: onPanel == null ? null : () => onPanel('Automatique'),
        ),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-photo-settings'),
        child: BottomPhotoPanelButton(
          controlId: 'settings',
          panelId: 'Réglages',
          icon: Icons.tune,
          tooltipKey: 'settings',
          active: activePanels.contains('Réglages'),
          onTap: onPanel == null ? null : () => onPanel('Réglages'),
        ),
      ),
    ]);
  }
  if (tool.id == 'select') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-select-clear'),
        child: BottomSelectClearSelectionControls(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-select-shape'),
        child: BottomSelectShapeSwitch(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-select'),
        child: BottomSelectControls(session: session),
      ),
      BottomPill(
        key: const ValueKey('bottom-pill-select-invert'),
        child: BottomSelectInvertControls(session: session),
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
        child: BottomDrawControls(session: session, zoom: zoom),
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
  if (tool.id == 'text') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-text'),
        child: BottomTextControls(session: session),
      ),
    ]);
  }
  if (tool.id == 'pen') {
    final draft = penDraft;
    return ValueListenableBuilder<bool>(
      valueListenable: penShapeMode,
      builder: (context, shapesMode, _) {
        final modePill = BottomPill(
          key: const ValueKey('bottom-pill-pen-mode'),
          child: BottomPillLayout(
            children: [
              const BottomPenModeSwitch(),
              const KeyedSubtree(
                key: ValueKey('bottom-pill-shapes'),
                child: BottomShapeShapesControls(),
              ),
            ],
          ),
        );
        return zone([
          modePill,
          BottomPill(
            key: const ValueKey('pen-bottom-pill'),
            child: BottomPenControls(
              session: session,
              toolId: tool.id,
              shapesMode: shapesMode,
              zoom: zoom,
            ),
          ),
          BottomPill(
            key: const ValueKey('bottom-pill-nodes'),
            child: BottomNodesControls(session: session),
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
      },
    );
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
