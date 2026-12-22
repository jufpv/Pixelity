import 'package:material_ui/material_ui.dart';

import '../domain/catalog.dart' as catalog;
import 'layer_select_icon.dart';
import 'pen_tool_icon.dart';
import 'selection_frame_icon.dart';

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
    return SelectionFrameIcon(key: key, size: size, color: color);
  }
  if (toolId == 'pen') {
    return PenToolIcon(key: key, size: size, color: color);
  }
  return null;
}
