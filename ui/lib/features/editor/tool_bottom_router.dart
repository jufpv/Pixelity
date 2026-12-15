import 'package:material_ui/material_ui.dart';

import '../../domain/catalog.dart';
import '../../domain/session.dart';
import 'bottom_arrange_controls.dart';
import 'bottom_crop_controls.dart';
import 'bottom_nodes_controls.dart';
import 'bottom_select_controls.dart';
import 'bottom_tool_controls.dart';
import 'bottom_tool_pill.dart';

/// Outils basculés vers la nouvelle pastille d'outils en bas de l'écran.
///
/// La migration est progressive : les outils de la barre latérale gauche
/// (`hand`, `crop`, `arrange`, `nodes`, `select`) sont désormais validés sur
/// la pastille. Les outils non migrés conservent leur panneau latéral
/// `ToolSettingsPanel`.
const Set<String> kMigratedBottomPillTools = <String>{
  'hand',
  'crop',
  'arrange',
  'nodes',
  'select',
};

/// Indique si l'outil [toolId] utilise déjà la pastille d'outils en bas.
///
/// Le paramètre [migrated] permet aux tests et au déploiement progressif de
/// surcharger l'ensemble des outils migrés sans modifier la constante.
bool usesBottomToolPill(
  String toolId, {
  Set<String> migrated = kMigratedBottomPillTools,
}) => migrated.contains(toolId);

/// Construit la pastille d'outils du bas pour l'outil actif, ou `null`.
///
/// Retourne `null` lorsque l'outil actif n'est pas encore migré ou n'expose
/// aucune option (par exemple l'outil principal). Dans ce cas, l'appelant
/// laisse le panneau latéral `ToolSettingsPanel` prendre le relais.
Widget? buildBottomToolPill(
  BuildContext context,
  ImaginSession session, {
  Set<String> migrated = kMigratedBottomPillTools,
  VoidCallback? onValidateCrop,
}) {
  final tool = session.activeTool;
  if (!usesBottomToolPill(tool.id, migrated: migrated)) return null;
  if (tool.options.isEmpty) return null;
  if (tool.id == 'crop') {
    return BottomToolPill(
      children: <Widget>[
        BottomCropControls(
          session: session,
          onValidate: onValidateCrop ?? () {},
        ),
      ],
    );
  }
  if (tool.id == 'arrange') {
    final selectionActive =
        session.numberValue('tool:arrange', arrangeSelectionModeControl) > 0;
    return BottomToolPill(
      secondaryChildren: selectionActive
          ? <Widget>[BottomSelectControls(session: session)]
          : const <Widget>[],
      children: <Widget>[BottomArrangeControls(session: session)],
    );
  }
  if (tool.id == 'nodes') {
    return BottomToolPill(
      children: <Widget>[BottomNodesControls(session: session)],
    );
  }
  if (tool.id == 'select') {
    return BottomToolPill(
      children: <Widget>[BottomSelectControls(session: session)],
    );
  }
  return BottomToolPill(
    children: <Widget>[
      BottomControlList(
        session: session,
        ownerId: 'tool:${session.activeToolId}',
        controls: tool.options,
      ),
    ],
  );
}
