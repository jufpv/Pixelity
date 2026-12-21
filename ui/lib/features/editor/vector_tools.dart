import 'dart:ui' as ui;

import 'package:material_ui/material_ui.dart';

import '../../domain/controls.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';

/// Descripteurs de style du mode Formes de la Plume, conservés sous le
/// propriétaire interne `tool:shape` pour les dégradés et l'application au
/// calque vectoriel sélectionné.
const ControlSpec shapeFillControl = ControlSpec(
  id: 'fill',
  label: 'Remplissage',
  kind: ControlKind.color,
  icon: Icons.format_color_fill,
  defaultValue: 0xFFF2E6D8,
);
const ControlSpec shapeStrokeControl = ControlSpec(
  id: 'stroke',
  label: 'Contour',
  kind: ControlKind.color,
  icon: Icons.border_color,
  defaultValue: 0xFFF2E6D8,
);
const ControlSpec shapeStrokeWidthControl = ControlSpec(
  id: 'strokeWidth',
  label: 'Épaisseur',
  kind: ControlKind.slider,
  icon: Icons.line_weight,
  min: 0,
  max: 40,
  defaultValue: 0,
  step: 1,
  unit: 'px',
);

ControlSpec? shapeControlById(String id) => switch (id) {
  'fill' => shapeFillControl,
  'stroke' => shapeStrokeControl,
  'strokeWidth' => shapeStrokeWidthControl,
  _ => null,
};

/// Spécification d'une forme de la bibliothèque vectorielle (M7).
class VectorShapeSpec {
  const VectorShapeSpec(this.kind, this.label, this.icon);
  final String kind;
  final String label;
  final IconData icon;
}

/// Formes principales affichées par défaut dans la pilule de la Plume.
const List<VectorShapeSpec> primaryShapeLibrary = [
  VectorShapeSpec('line', 'Ligne', Icons.horizontal_rule),
  VectorShapeSpec('rectangle', 'Carré', Icons.crop_square),
  VectorShapeSpec('ellipse', 'Rond', Icons.circle_outlined),
  VectorShapeSpec('triangle', 'Triangle', Icons.change_history),
];

/// Autres formes, disponibles dans la fenêtre flottante du bouton « … ».
const List<VectorShapeSpec> moreShapeLibrary = [
  VectorShapeSpec('pentagon', 'Pentagone', Icons.hexagon_outlined),
  VectorShapeSpec('star', 'Étoile', Icons.star_outline),
  VectorShapeSpec('arrow', 'Flèche', Icons.arrow_forward),
  VectorShapeSpec('heart', 'Cœur', Icons.favorite_outline),
];

/// Bibliothèque complète des huit formes de l'outil Forme.
const List<VectorShapeSpec> vectorShapeLibrary = [
  ...primaryShapeLibrary,
  ...moreShapeLibrary,
];

/// Forme sélectionnée dans la bibliothèque de l'outil Forme.
///
/// État partagé entre le panneau de réglages et le canevas.
final ValueNotifier<String> selectedShapeKind = ValueNotifier<String>(
  'rectangle',
);

String get currentShapeKind {
  final kind = selectedShapeKind.value;
  return vectorShapeLibrary.any((s) => s.kind == kind) ? kind : 'rectangle';
}

/// Mode actif de l'outil Plume : dessin de tracés/nœuds (`false`) ou création
/// de formes paramétriques (`true`).
final ValueNotifier<bool> penShapeMode = ValueNotifier<bool>(false);

/// Référence d'un nœud dans un calque vectoriel sélectionné (outil Nœuds).
class NodeRef {
  const NodeRef(this.subpathIndex, this.nodeIndex);
  final int subpathIndex;
  final int nodeIndex;

  @override
  bool operator ==(Object other) =>
      other is NodeRef &&
      other.subpathIndex == subpathIndex &&
      other.nodeIndex == nodeIndex;

  @override
  int get hashCode => Object.hash(subpathIndex, nodeIndex);

  @override
  String toString() => 'NodeRef($subpathIndex, $nodeIndex)';
}

/// Nœud sélectionné par l'outil Édition de tracés.
final ValueNotifier<NodeRef?> selectedNodeRef = ValueNotifier<NodeRef?>(null);

/// Aperçu local d'une forme en cours de tracé.
class ShapeDraftPreview {
  const ShapeDraftPreview({
    required this.kind,
    required this.rect,
    required this.fillArgb,
    required this.strokeArgb,
    required this.strokeWidth,
  });

  final String kind;
  final Rect rect;
  final int fillArgb;
  final int strokeArgb;
  final double strokeWidth;

  @override
  bool operator ==(Object other) =>
      other is ShapeDraftPreview &&
      other.kind == kind &&
      other.rect == rect &&
      other.fillArgb == fillArgb &&
      other.strokeArgb == strokeArgb &&
      other.strokeWidth == strokeWidth;

  @override
  int get hashCode =>
      Object.hash(kind, rect, fillArgb, strokeArgb, strokeWidth);
}

/// Construit le chemin d'une forme de la bibliothèque en coordonnées document.
///
/// S'appuie sur la conversion unique [`ShapeGeometryData.toPathData`], alignée
/// sur le cœur Rust (`VectorPath::from_shape`).
ui.Path buildShapePath(ShapeGeometryData shape) {
  final path = ui.Path();
  for (final subpath in shape.toPathData().subpaths) {
    path.addPath(buildSubpathPath(subpath), Offset.zero);
  }
  return path;
}

/// Construit le chemin d'un sous-tracé de nœuds (coordonnées document).
ui.Path buildSubpathPath(SubpathData subpath) {
  final path = ui.Path();
  final nodes = subpath.nodes;
  if (nodes.isEmpty) return path;
  path.moveTo(nodes.first.point.x, nodes.first.point.y);
  for (var i = 1; i < nodes.length; i++) {
    _appendSegment(path, nodes[i - 1], nodes[i]);
  }
  if (subpath.closed && nodes.length > 1) {
    _appendSegment(path, nodes.last, nodes.first);
    path.close();
  }
  return path;
}

void _appendSegment(ui.Path path, PathNodeData from, PathNodeData to) {
  final out = from.outHandle;
  final inn = to.inHandle;
  if (out == null && inn == null) {
    path.lineTo(to.point.x, to.point.y);
    return;
  }
  final c1x = from.point.x + (out?.x ?? 0);
  final c1y = from.point.y + (out?.y ?? 0);
  final c2x = to.point.x + (inn?.x ?? 0);
  final c2y = to.point.y + (inn?.y ?? 0);
  path.cubicTo(c1x, c1y, c2x, c2y, to.point.x, to.point.y);
}

/// Construit le chemin complet d'un calque vectoriel (forme et/ou tracés).
ui.Path buildVectorPath(VectorData data) {
  final path = ui.Path();
  final shape = data.shape;
  if (shape != null) path.addPath(buildShapePath(shape), Offset.zero);
  for (final subpath in data.path.subpaths) {
    path.addPath(buildSubpathPath(subpath), Offset.zero);
  }
  return path;
}

/// Supprime le nœud sélectionné s'il reste au moins deux nœuds.
bool deleteSelectedNode(PixelitySession session) {
  final layer = session.selectedLayer;
  if (layer == null || layer.kind != LayerKind.vector) return false;
  final data = layer.vector;
  final ref = selectedNodeRef.value;
  if (data == null || ref == null) return false;
  final subpaths = data.path.subpaths;
  if (ref.subpathIndex < 0 || ref.subpathIndex >= subpaths.length) return false;
  final subpath = subpaths[ref.subpathIndex];
  if (ref.nodeIndex < 0 || ref.nodeIndex >= subpath.nodes.length) return false;
  if (subpath.nodes.length - 1 < 2) return false;
  session.deleteNode(layer.id, ref.subpathIndex, ref.nodeIndex);
  selectedNodeRef.value = null;
  return true;
}

/// Insère un nœud au milieu du segment qui suit le nœud sélectionné.
bool addNodeOnSelectedSegment(PixelitySession session) {
  final layer = session.selectedLayer;
  if (layer == null || layer.kind != LayerKind.vector) return false;
  final data = layer.vector;
  final ref = selectedNodeRef.value;
  if (data == null || ref == null) return false;
  final subpaths = data.path.subpaths;
  if (ref.subpathIndex < 0 || ref.subpathIndex >= subpaths.length) return false;
  final subpath = subpaths[ref.subpathIndex];
  final nodes = subpath.nodes;
  if (ref.nodeIndex < 0 || ref.nodeIndex >= nodes.length) return false;
  if (ref.nodeIndex + 1 >= nodes.length && !subpath.closed) return false;
  session.insertNode(layer.id, ref.subpathIndex, ref.nodeIndex);
  selectedNodeRef.value = NodeRef(ref.subpathIndex, ref.nodeIndex + 1);
  return true;
}

/// Affiche un message éphémère sûr même sans `ScaffoldMessenger` (tests).
void showVectorToast(BuildContext context, String message) {
  final messenger = ScaffoldMessenger.maybeOf(context);
  if (messenger == null) return;
  messenger
    ..hideCurrentSnackBar()
    ..showSnackBar(
      SnackBar(
        content: Text(message),
        behavior: SnackBarBehavior.floating,
        duration: const Duration(seconds: 3),
        margin: const EdgeInsets.all(12),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
      ),
    );
}

/// Vrai si le calque peut participer à une opération booléenne (Vecteur ou
/// Pixel).
bool _isBooleanLayer(PixelityLayer layer) =>
    layer.kind == LayerKind.raster ||
    (layer.kind == LayerKind.vector && layer.vector != null);

/// Applique une opération booléenne entre le calque sélectionné (calque du
/// dessus) et le calque compatible (Vecteur ou Pixel) immédiatement en dessous
/// dans la pile.
///
/// L'ordre de la pile est significatif : le calque du dessous est la base qui
/// reçoit le résultat, et le calque du dessus sert d'opérande (c'est lui qui
/// découpe la base pour une soustraction).
bool applyBooleanOperation(PixelitySession session, String operation) {
  final selected = session.selectedLayer;
  if (selected == null || !_isBooleanLayer(selected)) return false;
  final layers = session.layers;
  final index = layers.indexWhere((l) => l.id == selected.id);
  if (index < 0) return false;
  PixelityLayer? below;
  for (var i = index + 1; i < layers.length; i++) {
    final candidate = layers[i];
    if (_isBooleanLayer(candidate)) {
      below = candidate;
      break;
    }
  }
  if (below == null) return false;
  // Le calque du dessous est la base (A), celui du dessus l'opérande (B) :
  // Soustraction = A − B, donc le calque au-dessus découpe celui du dessous.
  session.booleanVectorLayers(below.id, selected.id, operation);
  selectedNodeRef.value = null;
  return true;
}
