import 'package:material_ui/material_ui.dart';

import '../domain/catalog.dart' as catalog;
import 'blender_select_icons.dart';
import 'layer_select_icon.dart';
import 'pen_tool_icon.dart';

/// Icône vectorielle personnalisée d'un outil, ou `null` si l'outil utilise
/// son icône Material standard du catalogue.
Widget? buildCustomToolIcon(
  String toolId,
  Color color, {
  double size = 18,
  Key? key,
}) {
  if (toolId == catalog.layerSelectToolId) {
    return LayerSelectIcon(key: key, size: size, color: color);
  }
  if (toolId == catalog.selectToolId) {
    return BlenderSelectIcon(
      key: key,
      kind: BlenderSelectIconKind.selectSet,
      size: size,
      color: color,
    );
  }
  if (toolId == 'pen') {
    return PenToolIcon(key: key, size: size, color: color);
  }
  return null;
}
