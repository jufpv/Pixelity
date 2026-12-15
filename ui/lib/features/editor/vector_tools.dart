import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:material_ui/material_ui.dart';

import '../../domain/models.dart';
import '../../domain/session.dart';

/// Spécification d'une forme de la bibliothèque vectorielle (M7).
class VectorShapeSpec {
  const VectorShapeSpec(this.kind, this.label, this.icon);
  final String kind;
  final String label;
  final IconData icon;
}

/// Bibliothèque des dix formes de l'outil Forme, avec libellés français.
const List<VectorShapeSpec> vectorShapeLibrary = [
  VectorShapeSpec('rectangle', 'Rectangle', Icons.crop_square),
  VectorShapeSpec('roundedRectangle', 'Rectangle arrondi', Icons.rounded_corner),
  VectorShapeSpec('ellipse', 'Ellipse', Icons.circle_outlined),
  VectorShapeSpec('line', 'Ligne', Icons.horizontal_rule),
  VectorShapeSpec('triangle', 'Triangle', Icons.change_history),
  VectorShapeSpec('diamond', 'Losange', Icons.hexagon_outlined),
  VectorShapeSpec('pentagon', 'Pentagone', Icons.hexagon_outlined),
  VectorShapeSpec('star', 'Étoile', Icons.star_outline),
  VectorShapeSpec('arrow', 'Flèche', Icons.arrow_forward),
  VectorShapeSpec('heart', 'Cœur', Icons.favorite_outline),
];

/// Forme sélectionnée dans la bibliothèque de l'outil Forme.
///
/// État partagé entre le panneau de réglages et le canevas.
final ValueNotifier<String> selectedShapeKind = ValueNotifier<String>('rectangle');

String get currentShapeKind {
  final kind = selectedShapeKind.value;
  return vectorShapeLibrary.any((s) => s.kind == kind) ? kind : 'rectangle';
}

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
    required this.cornerRadius,
    required this.fillArgb,
    required this.strokeArgb,
    required this.strokeWidth,
  });

  final String kind;
  final Rect rect;
  final double cornerRadius;
  final int fillArgb;
  final int strokeArgb;
  final double strokeWidth;

  @override
  bool operator ==(Object other) =>
      other is ShapeDraftPreview &&
      other.kind == kind &&
      other.rect == rect &&
      other.cornerRadius == cornerRadius &&
      other.fillArgb == fillArgb &&
      other.strokeArgb == strokeArgb &&
      other.strokeWidth == strokeWidth;

  @override
  int get hashCode =>
      Object.hash(kind, rect, cornerRadius, fillArgb, strokeArgb, strokeWidth);
}

/// Construit le chemin d'une forme de la bibliothèque en coordonnées document.
ui.Path buildShapePath(ShapeGeometryData shape) {
  final left = shape.x;
  final top = shape.y;
  final w = math.max(0.0, shape.width);
  final h = math.max(0.0, shape.height);
  final right = left + w;
  final bottom = top + h;
  final cx = left + w / 2;
  final cy = top + h / 2;
  final path = ui.Path();

  switch (shape.kind) {
    case 'roundedRectangle':
      final radius = shape.cornerRadius
          .clamp(0.0, math.min(w, h) / 2)
          .toDouble();
      path.addRRect(
        RRect.fromRectAndRadius(
          Rect.fromLTWH(left, top, w, h),
          Radius.circular(radius),
        ),
      );
    case 'ellipse':
      path.addOval(Rect.fromLTWH(left, top, w, h));
    case 'line':
      path
        ..moveTo(left, top)
        ..lineTo(right, bottom);
    case 'triangle':
      path
        ..moveTo(cx, top)
        ..lineTo(right, bottom)
        ..lineTo(left, bottom)
        ..close();
    case 'diamond':
      path
        ..moveTo(cx, top)
        ..lineTo(right, cy)
        ..lineTo(cx, bottom)
        ..lineTo(left, cy)
        ..close();
    case 'pentagon':
      final sides = shape.sides < 3 ? 5 : shape.sides;
      final points = <Offset>[];
      for (var i = 0; i < sides; i++) {
        final angle = -math.pi / 2 + i * 2 * math.pi / sides;
        points.add(Offset(cx + w / 2 * math.cos(angle), cy + h / 2 * math.sin(angle)));
      }
      path.addPolygon(points, true);
    case 'star':
      final sides = shape.sides < 3 ? 5 : shape.sides;
      final inner = shape.innerRatio.clamp(0.05, 0.95);
      final points = <Offset>[];
      for (var i = 0; i < sides * 2; i++) {
        final angle = -math.pi / 2 + i * math.pi / sides;
        final factor = i.isEven ? 1.0 : inner;
        points.add(
          Offset(cx + w / 2 * factor * math.cos(angle), cy + h / 2 * factor * math.sin(angle)),
        );
      }
      path.addPolygon(points, true);
    case 'arrow':
      path
        ..moveTo(left, top + h * 0.25)
        ..lineTo(left + w * 0.6, top + h * 0.25)
        ..lineTo(left + w * 0.6, top)
        ..lineTo(right, cy)
        ..lineTo(left + w * 0.6, bottom)
        ..lineTo(left + w * 0.6, top + h * 0.75)
        ..lineTo(left, top + h * 0.75)
        ..close();
    case 'heart':
      path
        ..moveTo(cx, bottom)
        ..cubicTo(
          left - w * 0.08,
          top + h * 0.62,
          left + w * 0.1,
          top - h * 0.06,
          cx,
          top + h * 0.24,
        )
        ..cubicTo(
          right - w * 0.1,
          top - h * 0.06,
          right + w * 0.08,
          top + h * 0.62,
          cx,
          bottom,
        )
        ..close();
    default:
      path.addRect(Rect.fromLTWH(left, top, w, h));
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

/// Chemin d'une ébauche de plume libre (points bruts).
ui.Path buildPolylinePath(List<Offset> points) {
  final path = ui.Path();
  if (points.isEmpty) return path;
  path.moveTo(points.first.dx, points.first.dy);
  for (final p in points.skip(1)) {
    path.lineTo(p.dx, p.dy);
  }
  return path;
}

/// Lisse les points capturés par la plume libre en nœuds de Bézier.
List<PathNodeData> smoothFreehandNodes(List<Offset> rawPoints, double smoothing) {
  final points = <Offset>[];
  for (final p in rawPoints) {
    if (points.isEmpty || (points.last - p).distance >= 0.05) {
      points.add(p);
    }
  }
  if (points.length < 2) {
    return [for (final p in points) PathNodeData(point: VectorPointData(p.dx, p.dy))];
  }
  final s = smoothing.clamp(0.0, 1.0);
  final smooth = s > 0.01;
  final factor = (1 / 6) * (0.4 + 1.2 * s);
  final nodes = <PathNodeData>[];
  for (var i = 0; i < points.length; i++) {
    final p = points[i];
    if (!smooth) {
      nodes.add(PathNodeData(point: VectorPointData(p.dx, p.dy)));
      continue;
    }
    Offset tangent;
    if (i == 0) {
      tangent = (points[1] - p) * factor;
    } else if (i == points.length - 1) {
      tangent = (p - points[i - 1]) * factor;
    } else {
      tangent = (points[i + 1] - points[i - 1]) * factor;
    }
    nodes.add(
      PathNodeData(
        point: VectorPointData(p.dx, p.dy),
        inHandle: VectorPointData(-tangent.dx, -tangent.dy),
        outHandle: VectorPointData(tangent.dx, tangent.dy),
        smooth: true,
      ),
    );
  }
  return nodes;
}

/// Évalue un segment de Bézier (ou ligne) au paramètre [t] ∈ [0, 1].
VectorPointData evaluateSegment(PathNodeData from, PathNodeData to, double t) {
  final p0x = from.point.x;
  final p0y = from.point.y;
  final p1x = from.point.x + (from.outHandle?.x ?? 0);
  final p1y = from.point.y + (from.outHandle?.y ?? 0);
  final p2x = to.point.x + (to.inHandle?.x ?? 0);
  final p2y = to.point.y + (to.inHandle?.y ?? 0);
  final p3x = to.point.x;
  final p3y = to.point.y;
  final u = 1 - t;
  final x = u * u * u * p0x +
      3 * u * u * t * p1x +
      3 * u * t * t * p2x +
      t * t * t * p3x;
  final y = u * u * u * p0y +
      3 * u * u * t * p1y +
      3 * u * t * t * p2y +
      t * t * t * p3y;
  return VectorPointData(x, y);
}

/// Supprime le nœud sélectionné s'il reste au moins deux nœuds.
bool deleteSelectedNode(ImaginSession session) {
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
  final nodes = List<PathNodeData>.of(subpath.nodes)..removeAt(ref.nodeIndex);
  final newSubpaths = List<SubpathData>.of(subpaths);
  newSubpaths[ref.subpathIndex] = SubpathData(
    nodes: nodes,
    closed: subpath.closed,
  );
  session.updateVectorLayer(
    layer.id,
    data.copyWith(path: VectorPathData(newSubpaths)),
  );
  selectedNodeRef.value = null;
  return true;
}

/// Insère un nœud au milieu du segment qui suit le nœud sélectionné.
bool addNodeOnSelectedSegment(ImaginSession session) {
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
  final from = nodes[ref.nodeIndex];
  var nextIndex = ref.nodeIndex + 1;
  if (nextIndex >= nodes.length) {
    if (!subpath.closed) return false;
    nextIndex = 0;
  }
  final to = nodes[nextIndex];
  final mid = evaluateSegment(from, to, 0.5);
  final insertAt = ref.nodeIndex + 1;
  final updatedNodes = List<PathNodeData>.of(nodes)
    ..insert(insertAt, PathNodeData(point: mid));
  final newSubpaths = List<SubpathData>.of(subpaths);
  newSubpaths[ref.subpathIndex] = SubpathData(
    nodes: updatedNodes,
    closed: subpath.closed,
  );
  session.updateVectorLayer(
    layer.id,
    data.copyWith(path: VectorPathData(newSubpaths)),
  );
  selectedNodeRef.value = NodeRef(ref.subpathIndex, insertAt);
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

/// Applique une opération booléenne entre le calque vectoriel sélectionné et
/// le calque vectoriel immédiatement en dessous dans la pile.
bool applyBooleanOperation(ImaginSession session, String operation) {
  final selected = session.selectedLayer;
  if (selected == null ||
      selected.kind != LayerKind.vector ||
      selected.vector == null) {
    return false;
  }
  final layers = session.layers;
  final index = layers.indexWhere((l) => l.id == selected.id);
  if (index < 0) return false;
  ImaginLayer? below;
  for (var i = index + 1; i < layers.length; i++) {
    final candidate = layers[i];
    if (candidate.kind == LayerKind.vector && candidate.vector != null) {
      below = candidate;
      break;
    }
  }
  if (below == null) return false;
  session.booleanVectorLayers(selected.id, below.id, operation);
  selectedNodeRef.value = null;
  return true;
}
