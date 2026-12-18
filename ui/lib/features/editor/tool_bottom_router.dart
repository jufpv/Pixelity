import 'package:material_ui/material_ui.dart';

import '../../domain/session.dart';
import 'bottom_arrange_controls.dart';
import 'bottom_crop_controls.dart';
import 'bottom_nodes_controls.dart';
import 'bottom_select_controls.dart';
import 'bottom_shape_controls.dart';
import 'bottom_tool_controls.dart';
import 'bottom_tool_pill.dart';

/// Outils basculés vers la nouvelle pastille d'outils en bas de l'écran.
///
/// La migration est progressive : les outils du rail gauche (`hand`,
/// `arrange`, `select`, `nodes`) et le Recadrage (`crop`) sont désormais
/// validés sur la pastille. Les outils non migrés conservent leur panneau
/// latéral `ToolSettingsPanel`.
const Set<String> kMigratedBottomPillTools = <String>{
  'hand',
  'crop',
  'arrange',
  'nodes',
  'select',
  'shape',
  'layerSelect',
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
  ImaginSession session, {
  Set<String> migrated = kMigratedBottomPillTools,
  VoidCallback? onValidateCrop,
  double leftObstruction = 0,
  double rightObstruction = 0,
}) {
  final tool = session.activeTool;
  if (!usesBottomToolPill(tool.id, migrated: migrated)) return null;

  BottomToolPill zone(List<Widget> pills) => BottomToolPill(
    pills: pills,
    leftObstruction: leftObstruction,
    rightObstruction: rightObstruction,
  );

  if (tool.id == 'layerSelect') {
    return zone([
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
    return zone([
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
  if (tool.id == 'select') {
    return zone([
      BottomPill(
        key: const ValueKey('bottom-pill-select'),
        child: BottomSelectControls(session: session),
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
