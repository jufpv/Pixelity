import 'dart:math' as math;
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
  max: 500,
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

/// Aucune forme n'est affichée directement dans la pilule de la Plume :
/// toutes les formes sont regroupées dans « Formes ».
const List<VectorShapeSpec> primaryShapeLibrary = [];

/// Formes disponibles dans la fenêtre flottante « Formes ».
const List<VectorShapeSpec> moreShapeLibrary = [
  VectorShapeSpec('line', 'Ligne', Icons.horizontal_rule),
  VectorShapeSpec('rectangle', 'Carré', Icons.crop_square),
  VectorShapeSpec('ellipse', 'Rond', Icons.circle_outlined),
  VectorShapeSpec('triangle', 'Triangle', Icons.change_history),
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

bool _validNodeHandle(VectorPointData? handle) =>
    handle != null &&
    handle.x.isFinite &&
    handle.y.isFinite &&
    (handle.x != 0 || handle.y != 0);

({int startIndex, double radius, double maxRadius})? _roundedPairInfoAt(
  SubpathData sp,
  int startIndex,
) {
  final len = sp.nodes.length;
  if (len < 3 || startIndex < 0 || startIndex + 1 >= len) return null;
  final endIndex = startIndex + 1;
  final prevIndex = startIndex > 0
      ? startIndex - 1
      : (sp.closed ? len - 1 : -1);
  final nextIndex = endIndex + 1 < len ? endIndex + 1 : (sp.closed ? 0 : -1);
  if (prevIndex < 0 ||
      nextIndex < 0 ||
      prevIndex == endIndex ||
      nextIndex == startIndex ||
      prevIndex == nextIndex) {
    return null;
  }
  final start = sp.nodes[startIndex];
  final end = sp.nodes[endIndex];
  final prev = sp.nodes[prevIndex];
  final next = sp.nodes[nextIndex];
  if (start.smooth ||
      end.smooth ||
      _validNodeHandle(start.inHandle) ||
      _validNodeHandle(end.outHandle) ||
      _validNodeHandle(prev.outHandle) ||
      _validNodeHandle(next.inHandle)) {
    return null;
  }
  final out = start.outHandle;
  final inn = end.inHandle;
  if (out == null || !_validNodeHandle(out)) return null;
  if (inn == null || !_validNodeHandle(inn)) return null;
  final outLen = math.sqrt(out.x * out.x + out.y * out.y);
  final inLen = math.sqrt(inn.x * inn.x + inn.y * inn.y);
  final d1x = out.x / outLen;
  final d1y = out.y / outLen;
  final d2x = inn.x / inLen;
  final d2y = inn.y / inLen;
  final rhsX = end.point.x - start.point.x;
  final rhsY = end.point.y - start.point.y;
  final det = -d1x * d2y + d2x * d1y;
  if (!det.isFinite || det.abs() <= 1e-4) return null;
  final t = (-rhsX * d2y + d2x * rhsY) / det;
  final s = (d1x * rhsY - d1y * rhsX) / det;
  if (!t.isFinite || !s.isFinite || t <= 1e-6 || s <= 1e-6) return null;
  final tolerance = 0.01 * math.max(1.0, math.max(t.abs(), s.abs()));
  if ((t - s).abs() > tolerance) return null;
  final cornerX = start.point.x + d1x * t;
  final cornerY = start.point.y + d1y * t;
  if (!cornerX.isFinite || !cornerY.isFinite) return null;
  final ux = prev.point.x - cornerX;
  final uy = prev.point.y - cornerY;
  final vx = next.point.x - cornerX;
  final vy = next.point.y - cornerY;
  final uLen = math.sqrt(ux * ux + uy * uy);
  final vLen = math.sqrt(vx * vx + vy * vy);
  if (!uLen.isFinite || !vLen.isFinite || uLen <= 1e-6 || vLen <= 1e-6) {
    return null;
  }
  final uxNorm = ux / uLen;
  final uyNorm = uy / uLen;
  final vxNorm = vx / vLen;
  final vyNorm = vy / vLen;
  final startVx = start.point.x - cornerX;
  final startVy = start.point.y - cornerY;
  final endVx = end.point.x - cornerX;
  final endVy = end.point.y - cornerY;
  final startLen = math.sqrt(startVx * startVx + startVy * startVy);
  final endLen = math.sqrt(endVx * endVx + endVy * endVy);
  if (startLen <= 1e-6 || endLen <= 1e-6) return null;
  final startDirDiff = math.sqrt(
    math.pow(startVx / startLen - uxNorm, 2) +
        math.pow(startVy / startLen - uyNorm, 2),
  );
  final endDirDiff = math.sqrt(
    math.pow(endVx / endLen - vxNorm, 2) + math.pow(endVy / endLen - vyNorm, 2),
  );
  final handleDir1 = math.sqrt(
    math.pow(d1x + uxNorm, 2) + math.pow(d1y + uyNorm, 2),
  );
  final handleDir2 = math.sqrt(
    math.pow(d2x + vxNorm, 2) + math.pow(d2y + vyNorm, 2),
  );
  if (startDirDiff > 0.02 ||
      endDirDiff > 0.02 ||
      handleDir1 > 0.02 ||
      handleDir2 > 0.02) {
    return null;
  }
  final cosTheta = (uxNorm * vxNorm + uyNorm * vyNorm).clamp(-1.0, 1.0);
  final sinTheta = math.sqrt(math.max(0.0, 1.0 - cosTheta * cosTheta));
  if (sinTheta < 0.05) return null;
  final tanHalf = sinTheta / math.max(1.0 + cosTheta, 1e-6);
  if (!tanHalf.isFinite || tanHalf <= 1e-6) return null;
  final tangent = 0.5 * (startLen + endLen);
  final radius = tangent * tanHalf;
  final theta = math.atan2(sinTheta, cosTheta).clamp(0.0, math.pi);
  final handleLen = (4.0 / 3.0) * math.tan(theta / 4.0) * radius;
  final handleTolerance = 0.02 * math.max(handleLen, 1.0) + 1e-6;
  if ((outLen - handleLen).abs() > handleTolerance ||
      (inLen - handleLen).abs() > handleTolerance) {
    return null;
  }
  final maxRadius = 0.5 * math.min(uLen, vLen) * tanHalf;
  if (!radius.isFinite || !maxRadius.isFinite || maxRadius <= 1e-6) {
    return null;
  }
  return (startIndex: startIndex, radius: radius, maxRadius: maxRadius);
}

/// Informations de rayon du nœud sélectionné : coin angulaire éligible
/// (`isRounded = false`, rayon par défaut) ou nœud d'un arrondi existant
/// (`isRounded = true`, rayon courant ajustable).
({
  String layerId,
  int subpath,
  int node,
  int pairStart,
  bool isRounded,
  double radius,
  double maxRadius,
})?
selectedCornerRadiusInfo(PixelitySession session) {
  final layer = session.selectedLayer;
  if (layer == null || layer.kind != LayerKind.vector) return null;
  final data = layer.vector;
  final ref = selectedNodeRef.value;
  if (data == null || ref == null) return null;
  final path = data.shape?.toPathData() ?? data.path;
  final subpaths = path.subpaths;
  if (ref.subpathIndex < 0 || ref.subpathIndex >= subpaths.length) {
    return null;
  }
  final sp = subpaths[ref.subpathIndex];
  final len = sp.nodes.length;
  if (len < 3 || ref.nodeIndex < 0 || ref.nodeIndex >= len) return null;

  final rounded =
      _roundedPairInfoAt(sp, ref.nodeIndex) ??
      (ref.nodeIndex > 0 ? _roundedPairInfoAt(sp, ref.nodeIndex - 1) : null);
  if (rounded != null) {
    return (
      layerId: layer.id,
      subpath: ref.subpathIndex,
      node: rounded.startIndex,
      pairStart: rounded.startIndex,
      isRounded: true,
      radius: rounded.radius,
      maxRadius: rounded.maxRadius,
    );
  }

  final prevIndex = ref.nodeIndex > 0
      ? ref.nodeIndex - 1
      : (sp.closed ? len - 1 : -1);
  final nextIndex = ref.nodeIndex + 1 < len
      ? ref.nodeIndex + 1
      : (sp.closed ? 0 : -1);
  if (prevIndex < 0 || nextIndex < 0 || prevIndex == nextIndex) return null;
  final corner = sp.nodes[ref.nodeIndex];
  final prev = sp.nodes[prevIndex];
  final next = sp.nodes[nextIndex];
  if (corner.smooth ||
      _validNodeHandle(corner.inHandle) ||
      _validNodeHandle(corner.outHandle) ||
      _validNodeHandle(prev.outHandle) ||
      _validNodeHandle(next.inHandle)) {
    return null;
  }
  final ux = prev.point.x - corner.point.x;
  final uy = prev.point.y - corner.point.y;
  final vx = next.point.x - corner.point.x;
  final vy = next.point.y - corner.point.y;
  final uLen = math.sqrt(ux * ux + uy * uy);
  final vLen = math.sqrt(vx * vx + vy * vy);
  if (!uLen.isFinite || !vLen.isFinite || uLen <= 1e-6 || vLen <= 1e-6) {
    return null;
  }
  final uxNorm = ux / uLen;
  final uyNorm = uy / uLen;
  final vxNorm = vx / vLen;
  final vyNorm = vy / vLen;
  final cosTheta = (uxNorm * vxNorm + uyNorm * vyNorm).clamp(-1.0, 1.0);
  final sinTheta = math.sqrt(math.max(0.0, 1.0 - cosTheta * cosTheta));
  if (sinTheta < 0.05) return null;
  final tanHalf = sinTheta / math.max(1.0 + cosTheta, 1e-6);
  if (!tanHalf.isFinite || tanHalf <= 1e-6) return null;
  final maxRadius = 0.5 * math.min(uLen, vLen) * tanHalf;
  final radius = math.min(math.min(uLen, vLen) * 0.25, maxRadius);
  if (!radius.isFinite || !maxRadius.isFinite || radius <= 1e-6) return null;
  return (
    layerId: layer.id,
    subpath: ref.subpathIndex,
    node: ref.nodeIndex,
    pairStart: ref.nodeIndex,
    isRounded: false,
    radius: radius,
    maxRadius: maxRadius,
  );
}

/// Vrai si le nœud sélectionné peut être arrondi ou est déjà arrondi.
bool canRoundSelectedNode(PixelitySession session) =>
    selectedCornerRadiusInfo(session) != null;

/// Convertit le coin sélectionné en arrondi (deux nœuds tangents).
bool roundSelectedNodeCorner(PixelitySession session) {
  final corner = selectedCornerRadiusInfo(session);
  if (corner == null || corner.isRounded) return false;
  session.roundNodeCorner(
    corner.layerId,
    corner.subpath,
    corner.node,
    corner.radius,
  );
  return true;
}

/// Position document du nœud sélectionné, ou `null` si aucun nœud valide
/// n'est sélectionné.
({String layerId, int subpath, int node, double x, double y})?
selectedNodeDocumentPosition(PixelitySession session) {
  final layer = session.selectedLayer;
  if (layer == null || layer.kind != LayerKind.vector) return null;
  final data = layer.vector;
  final ref = selectedNodeRef.value;
  if (data == null || ref == null) return null;
  final path = data.shape?.toPathData() ?? data.path;
  final subpaths = path.subpaths;
  if (ref.subpathIndex < 0 || ref.subpathIndex >= subpaths.length) {
    return null;
  }
  final nodes = subpaths[ref.subpathIndex].nodes;
  if (ref.nodeIndex < 0 || ref.nodeIndex >= nodes.length) return null;
  final point = nodes[ref.nodeIndex].point;
  final world = layerWorldTransform(session.layers, layer.id);
  final doc = world.applyPoint(ui.Offset(point.x, point.y));
  if (!doc.dx.isFinite || !doc.dy.isFinite) return null;
  return (
    layerId: layer.id,
    subpath: ref.subpathIndex,
    node: ref.nodeIndex,
    x: doc.dx,
    y: doc.dy,
  );
}

/// Positionne le nœud sélectionné à partir de coordonnées document.
///
/// Retourne `false` si la position n'est pas finie ou si la transformation du
/// calque n'est pas inversible.
bool setSelectedNodeDocumentPosition(
  PixelitySession session, {
  required String layerId,
  required int subpath,
  required int node,
  required double x,
  required double y,
}) {
  if (!x.isFinite || !y.isFinite) return false;
  final world = layerWorldTransform(session.layers, layerId);
  final local = world.inversePoint(ui.Offset(x, y));
  if (local == null || !local.dx.isFinite || !local.dy.isFinite) {
    return false;
  }
  session.setNodePosition(layerId, subpath, node, local.dx, local.dy);
  return true;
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
