import 'package:material_ui/material_ui.dart';

import '../../domain/session.dart';
import 'bottom_tool_controls.dart';
import 'bottom_tool_pill.dart';

/// Outils basculés vers la nouvelle pastille d'outils en bas de l'écran.
///
/// La migration est progressive : cet ensemble reste vide tant qu'un outil
/// n'a pas été validé sur la pastille. Les outils non migrés conservent leur
/// panneau latéral `ToolSettingsPanel`.
const Set<String> kMigratedBottomPillTools = <String>{};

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
}) {
  final tool = session.activeTool;
  if (!usesBottomToolPill(tool.id, migrated: migrated)) return null;
  if (tool.options.isEmpty) return null;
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
