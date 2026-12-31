import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'controls.dart';

/// Modèles de l'interface. Ils reflètent le contrat du futur cœur Rust
/// (`pixelity-core`) : noms indépendants, aucune structure propriétaire.

enum LayerKind { raster, group, text, vector, adjustment, fill }

// ---------------------------------------------------------------------------
// Modèle vectoriel, texte et styles de calque (M7)
// ---------------------------------------------------------------------------

/// Point flottant en pixels du document.
class VectorPointData {
  const VectorPointData(this.x, this.y);
  final double x;
  final double y;
}

/// Nœud d'un tracé de Bézier.
class PathNodeData {
  const PathNodeData({
    required this.point,
    this.inHandle,
    this.outHandle,
    this.smooth = false,
  });
  final VectorPointData point;
  final VectorPointData? inHandle;
  final VectorPointData? outHandle;
  final bool smooth;

  PathNodeData copyWith({
    VectorPointData? point,
    VectorPointData? inHandle,
    VectorPointData? outHandle,
    bool? smooth,
  }) => PathNodeData(
    point: point ?? this.point,
    inHandle: inHandle ?? this.inHandle,
    outHandle: outHandle ?? this.outHandle,
    smooth: smooth ?? this.smooth,
  );
}

/// Sous-tracé ouvert ou fermé.
class SubpathData {
  const SubpathData({required this.nodes, this.closed = false});
  final List<PathNodeData> nodes;
  final bool closed;
}

/// Tracé vectoriel composé de sous-tracés.
class VectorPathData {
  const VectorPathData(this.subpaths);
  final List<SubpathData> subpaths;
}

/// Géométrie d'une forme de la bibliothèque.
class ShapeGeometryData {
  const ShapeGeometryData({
    required this.kind,
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    this.cornerRadius = 0,
    this.sides = 5,
    this.innerRatio = 0.5,
  });
  final String kind;
  final double x;
  final double y;
  final double width;
  final double height;
  final double cornerRadius;
  final int sides;
  final double innerRatio;

  /// Convertit la forme paramétrique en tracé (même géométrie que le cœur
  /// Rust `VectorPath::from_shape`).
  VectorPathData toPathData() {
    const kappa = 0.5522848;
    final left = x;
    final top = y;
    final w = math.max(0.0, width);
    final h = math.max(0.0, height);
    final right = left + w;
    final bottom = top + h;
    if (!left.isFinite ||
        !top.isFinite ||
        !w.isFinite ||
        !h.isFinite ||
        w <= 0 ||
        h <= 0) {
      return const VectorPathData([]);
    }

    SubpathData polygon(List<VectorPointData> points) => SubpathData(
      nodes: [for (final p in points) PathNodeData(point: p)],
      closed: true,
    );

    PathNodeData node(
      double px,
      double py, {
      VectorPointData? inHandle,
      VectorPointData? outHandle,
      bool smooth = false,
    }) => PathNodeData(
      point: VectorPointData(px, py),
      inHandle: inHandle,
      outHandle: outHandle,
      smooth: smooth,
    );

    SubpathData subpath;
    switch (kind) {
      case 'roundedRectangle':
        final maxRadius = math.min(w, h) * 0.5;
        final radius = cornerRadius.isFinite
            ? cornerRadius.clamp(0.0, maxRadius).toDouble()
            : 0.0;
        if (radius <= 1e-6) {
          subpath = polygon([
            VectorPointData(left, top),
            VectorPointData(right, top),
            VectorPointData(right, bottom),
            VectorPointData(left, bottom),
          ]);
        } else {
          final k = radius * kappa;
          subpath = SubpathData(
            closed: true,
            nodes: [
              node(left + radius, top, inHandle: VectorPointData(-k, 0)),
              node(right - radius, top, outHandle: VectorPointData(k, 0)),
              node(right, top + radius, inHandle: VectorPointData(0, -k)),
              node(right, bottom - radius, outHandle: VectorPointData(0, k)),
              node(right - radius, bottom, inHandle: VectorPointData(k, 0)),
              node(left + radius, bottom, outHandle: VectorPointData(-k, 0)),
              node(left, bottom - radius, inHandle: VectorPointData(0, k)),
              node(left, top + radius, outHandle: VectorPointData(0, -k)),
            ],
          );
        }
      case 'ellipse':
        final cx = (left + right) * 0.5;
        final cy = (top + bottom) * 0.5;
        final rx = (right - left) * 0.5;
        final ry = (bottom - top) * 0.5;
        final kx = rx * kappa;
        final ky = ry * kappa;
        subpath = SubpathData(
          closed: true,
          nodes: [
            node(
              cx + rx,
              cy,
              inHandle: VectorPointData(0, -ky),
              outHandle: VectorPointData(0, ky),
              smooth: true,
            ),
            node(
              cx,
              cy + ry,
              inHandle: VectorPointData(kx, 0),
              outHandle: VectorPointData(-kx, 0),
              smooth: true,
            ),
            node(
              cx - rx,
              cy,
              inHandle: VectorPointData(0, ky),
              outHandle: VectorPointData(0, -ky),
              smooth: true,
            ),
            node(
              cx,
              cy - ry,
              inHandle: VectorPointData(-kx, 0),
              outHandle: VectorPointData(kx, 0),
              smooth: true,
            ),
          ],
        );
      case 'line':
        subpath = SubpathData(
          closed: false,
          nodes: [node(left, top), node(right, bottom)],
        );
      case 'triangle':
        final cx = left + w * 0.5;
        subpath = polygon([
          VectorPointData(cx, top),
          VectorPointData(right, bottom),
          VectorPointData(left, bottom),
        ]);
      case 'diamond':
        final cx = left + w * 0.5;
        final cy = top + h * 0.5;
        subpath = polygon([
          VectorPointData(cx, top),
          VectorPointData(right, cy),
          VectorPointData(cx, bottom),
          VectorPointData(left, cy),
        ]);
      case 'pentagon':
        final sidesClamped = sides < 3 ? 3 : math.min(sides, 64);
        final raw = <Offset>[];
        for (var i = 0; i < sidesClamped; i++) {
          final angle = -math.pi / 2 + 2 * math.pi * i / sidesClamped;
          raw.add(Offset(math.cos(angle), math.sin(angle)));
        }
        subpath = polygon(_normalizeShapePoints(raw, left, top, right, bottom));
      case 'star':
        final branches = sides < 3 ? 3 : math.min(sides, 64);
        final ratio = innerRatio.isFinite
            ? innerRatio.clamp(0.05, 0.95).toDouble()
            : 0.5;
        final step = math.pi / branches;
        final raw = <Offset>[];
        for (var i = 0; i < branches * 2; i++) {
          final angle = -math.pi / 2 + step * i;
          final r = i.isEven ? 1.0 : ratio;
          raw.add(Offset(math.cos(angle) * r, math.sin(angle) * r));
        }
        subpath = polygon(_normalizeShapePoints(raw, left, top, right, bottom));
      case 'arrow':
        final cy = (top + bottom) * 0.5;
        final shaftHalf = h * 0.25;
        final headBase = left + w * 0.6;
        subpath = polygon([
          VectorPointData(left, cy - shaftHalf),
          VectorPointData(headBase, cy - shaftHalf),
          VectorPointData(headBase, top),
          VectorPointData(right, cy),
          VectorPointData(headBase, bottom),
          VectorPointData(headBase, cy + shaftHalf),
          VectorPointData(left, cy + shaftHalf),
        ]);
      case 'heart':
        VectorPointData p(double u, double v) =>
            VectorPointData(left + u * w, top + v * h);
        VectorPointData hnd(double u, double v) =>
            VectorPointData(u * w, v * h);
        PathNodeData heartNode(
          double u,
          double v,
          double iu,
          double iv,
          double ou,
          double ov,
          bool smooth,
        ) => PathNodeData(
          point: p(u, v),
          inHandle: hnd(iu, iv),
          outHandle: hnd(ou, ov),
          smooth: smooth,
        );
        subpath = SubpathData(
          closed: true,
          nodes: [
            heartNode(
              0.5,
              1,
              0.3333333,
              -0.2777778,
              -0.3333333,
              -0.2777778,
              false,
            ),
            heartNode(0, 0.2777778, 0, 0.1666667, 0, -0.2, true),
            heartNode(0.2777778, 0, -0.1333333, 0, 0.1111111, 0, true),
            heartNode(
              0.5,
              0.1888889,
              -0.03333333,
              -0.1111111,
              0.03333333,
              -0.1111111,
              false,
            ),
            heartNode(0.7222222, 0, -0.1111111, 0, 0.1333333, 0, true),
            heartNode(1, 0.2777778, 0, -0.2, 0, 0.1666667, true),
          ],
        );
      default:
        subpath = polygon([
          VectorPointData(left, top),
          VectorPointData(right, top),
          VectorPointData(right, bottom),
          VectorPointData(left, bottom),
        ]);
    }
    return VectorPathData([subpath]);
  }

  static List<VectorPointData> _normalizeShapePoints(
    List<Offset> raw,
    double left,
    double top,
    double right,
    double bottom,
  ) {
    var minX = double.infinity;
    var minY = double.infinity;
    var maxX = double.negativeInfinity;
    var maxY = double.negativeInfinity;
    for (final point in raw) {
      minX = math.min(minX, point.dx);
      minY = math.min(minY, point.dy);
      maxX = math.max(maxX, point.dx);
      maxY = math.max(maxY, point.dy);
    }
    final spanX = maxX - minX;
    final spanY = maxY - minY;
    return [
      for (final point in raw)
        () {
          final u = spanX.abs() > 1e-6 ? (point.dx - minX) / spanX : 0.5;
          final v = spanY.abs() > 1e-6 ? (point.dy - minY) / spanY : 0.5;
          return VectorPointData(
            left + u * (right - left),
            top + v * (bottom - top),
          );
        }(),
    ];
  }

  ShapeGeometryData copyWith({
    double? x,
    double? y,
    double? width,
    double? height,
    double? cornerRadius,
    int? sides,
    double? innerRatio,
  }) => ShapeGeometryData(
    kind: kind,
    x: x ?? this.x,
    y: y ?? this.y,
    width: width ?? this.width,
    height: height ?? this.height,
    cornerRadius: cornerRadius ?? this.cornerRadius,
    sides: sides ?? this.sides,
    innerRatio: innerRatio ?? this.innerRatio,
  );
}

/// Arrêt de dégradé.
class GradientStopData {
  const GradientStopData(this.offset, this.colorArgb);
  final double offset;
  final int colorArgb;
}

/// Remplissage d'un tracé ou d'un style (couleur unie ou dégradé).
class FillData {
  const FillData.solid(this.colorArgb)
    : kind = 'solid',
      start = null,
      end = null,
      center = null,
      radius = 0,
      stops = const [];
  const FillData.linear({
    required this.start,
    required this.end,
    required this.stops,
  }) : kind = 'linear',
       colorArgb = 0,
       center = null,
       radius = 0;
  const FillData.radial({
    required this.center,
    required this.radius,
    required this.stops,
  }) : kind = 'radial',
       colorArgb = 0,
       start = null,
       end = null;

  final String kind;
  final int colorArgb;
  final VectorPointData? start;
  final VectorPointData? end;
  final VectorPointData? center;
  final double radius;
  final List<GradientStopData> stops;
}

/// Spécification de remplissage dégradé de l'outil Forme, indépendante de la
/// géométrie du calque cible : les arrêts sont projetés sur la boîte
/// englobante locale de la forme ou du tracé.
class ShapeFillGradientData {
  const ShapeFillGradientData({
    required this.kind,
    required this.stops,
    this.angleDegrees = 0,
  });

  /// `linear` ou `radial`.
  final String kind;
  final List<GradientStopData> stops;

  /// Angle du dégradé linéaire en degrés (0° = gauche vers droite).
  final double angleDegrees;

  /// Extrait un dégradé d'un remplissage de calque (linéaire ou radial).
  static ShapeFillGradientData? fromFill(FillData? fill) {
    if (fill == null || fill.kind == 'solid' || fill.stops.length < 2) {
      return null;
    }
    var angle = 0.0;
    if (fill.kind == 'linear' && fill.start != null && fill.end != null) {
      final dx = fill.end!.x - fill.start!.x;
      final dy = fill.end!.y - fill.start!.y;
      if (dx.isFinite && dy.isFinite && (dx != 0 || dy != 0)) {
        angle = math.atan2(dy, dx) * 180 / math.pi;
        if (angle < 0) angle += 360;
      }
    }
    return ShapeFillGradientData(
      kind: fill.kind == 'radial' ? 'radial' : 'linear',
      stops: List.of(fill.stops),
      angleDegrees: angle,
    );
  }

  /// Construit le remplissage concret pour une boîte englobante locale.
  FillData toFillData(Rect bounds) {
    final sorted = [...stops]..sort((a, b) => a.offset.compareTo(b.offset));
    final normalized = [
      for (final stop in sorted)
        GradientStopData(stop.offset.clamp(0.0, 1.0), stop.colorArgb),
    ];
    final left = bounds.left.isFinite ? bounds.left : 0.0;
    final top = bounds.top.isFinite ? bounds.top : 0.0;
    final width = bounds.width.isFinite && bounds.width > 0
        ? bounds.width
        : 1.0;
    final height = bounds.height.isFinite && bounds.height > 0
        ? bounds.height
        : 1.0;
    if (kind == 'radial') {
      final cx = left + width / 2;
      final cy = top + height / 2;
      final radius = math.max(0.5, math.max(width, height) / 2);
      if (normalized.isEmpty) {
        return const FillData.solid(0xFF000000);
      }
      return FillData.radial(
        center: VectorPointData(cx, cy),
        radius: radius,
        stops: normalized,
      );
    }
    if (normalized.isEmpty) return const FillData.solid(0xFF000000);
    final radians = angleDegrees * math.pi / 180;
    final cosA = math.cos(radians);
    final sinA = math.sin(radians);
    final cx = left + width / 2;
    final cy = top + height / 2;
    final halfLength = (width * cosA.abs() + height * sinA.abs()) / 2;
    final dx = cosA * halfLength;
    final dy = sinA * halfLength;
    return FillData.linear(
      start: VectorPointData(cx - dx, cy - dy),
      end: VectorPointData(cx + dx, cy + dy),
      stops: normalized,
    );
  }
}

/// Bornes locales exactes d'un tracé, extrema des courbes de Bézier compris.
///
/// Retourne `null` si le tracé ne contient aucun point fini.
Rect? vectorPathBounds(VectorPathData path) {
  double? minX;
  double? minY;
  double? maxX;
  double? maxY;
  void include(double x, double y) {
    if (!x.isFinite || !y.isFinite) return;
    minX = minX == null ? x : math.min(minX!, x);
    minY = minY == null ? y : math.min(minY!, y);
    maxX = maxX == null ? x : math.max(maxX!, x);
    maxY = maxY == null ? y : math.max(maxY!, y);
  }

  double cubic(double p0, double p1, double p2, double p3, double t) {
    final u = 1 - t;
    return u * u * u * p0 +
        3 * u * u * t * p1 +
        3 * u * t * t * p2 +
        t * t * t * p3;
  }

  List<double> extrema(double p0, double p1, double p2, double p3) {
    final a = -p0 + 3 * p1 - 3 * p2 + p3;
    final b = 2 * (p2 - 2 * p1 + p0);
    final c = p1 - p0;
    const eps = 1e-7;
    final roots = <double>[];
    if (a.abs() <= eps) {
      if (b.abs() > eps) roots.add(-c / b);
    } else {
      final disc = b * b - 4 * a * c;
      if (disc >= 0) {
        final root = math.sqrt(disc);
        roots
          ..add((-b - root) / (2 * a))
          ..add((-b + root) / (2 * a));
      }
    }
    return roots.where((t) => t.isFinite && t > eps && t < 1 - eps).toList();
  }

  for (final subpath in path.subpaths) {
    final nodes = subpath.nodes;
    if (nodes.isEmpty) continue;
    for (final node in nodes) {
      include(node.point.x, node.point.y);
    }
    final segments = subpath.closed ? nodes.length : nodes.length - 1;
    for (var i = 0; i < segments; i++) {
      final from = nodes[i];
      final to = nodes[(i + 1) % nodes.length];
      if (from.outHandle == null && to.inHandle == null) continue;
      final p0x = from.point.x;
      final p0y = from.point.y;
      final out = from.outHandle;
      final inn = to.inHandle;
      final p1x = p0x + (out?.x ?? 0);
      final p1y = p0y + (out?.y ?? 0);
      final p2x = to.point.x + (inn?.x ?? 0);
      final p2y = to.point.y + (inn?.y ?? 0);
      final p3x = to.point.x;
      final p3y = to.point.y;
      for (final t in extrema(p0x, p1x, p2x, p3x)) {
        include(cubic(p0x, p1x, p2x, p3x, t), p0y);
      }
      for (final t in extrema(p0y, p1y, p2y, p3y)) {
        include(p0x, cubic(p0y, p1y, p2y, p3y, t));
      }
    }
  }
  if (minX == null || minY == null || maxX == null || maxY == null) {
    return null;
  }
  return Rect.fromLTRB(minX!, minY!, maxX!, maxY!);
}

/// Boîte englobante locale d'un contenu vectoriel (coordonnées des tracés).
Rect vectorDataBounds(VectorData data) {
  final bounds = vectorPathBounds(data.path);
  if (bounds != null) {
    return Rect.fromLTWH(
      bounds.left,
      bounds.top,
      math.max(1.0, bounds.width),
      math.max(1.0, bounds.height),
    );
  }
  final shape = data.shape;
  if (shape != null) {
    final w = shape.width.isFinite && shape.width > 0 ? shape.width : 1.0;
    final h = shape.height.isFinite && shape.height > 0 ? shape.height : 1.0;
    final x = shape.x.isFinite ? shape.x : 0.0;
    final y = shape.y.isFinite ? shape.y : 0.0;
    return Rect.fromLTWH(x, y, w, h);
  }
  return const Rect.fromLTWH(0, 0, 1, 1);
}

/// Contour d'un tracé vectoriel.
class PathStrokeData {
  const PathStrokeData({
    required this.colorArgb,
    required this.width,
    this.cap = 'butt',
    this.join = 'miter',
    this.dash = const [],
    this.gradient,
    this.opacity = 1.0,
  });
  final int colorArgb;
  final double width;
  final String cap;
  final String join;
  final List<double> dash;

  /// Dégradé optionnel du contour (sinon [colorArgb] est utilisé).
  final FillData? gradient;

  /// Opacité du contour dans `[0, 1]` (défaut `1.0`).
  final double opacity;

  PathStrokeData copyWith({
    int? colorArgb,
    double? width,
    String? cap,
    String? join,
    List<double>? dash,
    FillData? gradient,
    double? opacity,
    bool clearGradient = false,
  }) => PathStrokeData(
    colorArgb: colorArgb ?? this.colorArgb,
    width: width ?? this.width,
    cap: cap ?? this.cap,
    join: join ?? this.join,
    dash: dash ?? this.dash,
    gradient: clearGradient ? null : (gradient ?? this.gradient),
    opacity: opacity ?? this.opacity,
  );

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is PathStrokeData &&
          colorArgb == other.colorArgb &&
          width == other.width &&
          cap == other.cap &&
          join == other.join &&
          _listEquals(dash, other.dash) &&
          gradient == other.gradient &&
          opacity == other.opacity;

  @override
  int get hashCode => Object.hash(
    colorArgb,
    width,
    cap,
    join,
    Object.hashAll(dash),
    gradient,
    opacity,
  );
}

bool _listEquals<T>(List<T> a, List<T> b) {
  if (identical(a, b)) return true;
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

/// Données d'un calque vectoriel.
class VectorData {
  const VectorData({
    this.shape,
    this.path = const VectorPathData([]),
    this.fill,
    this.stroke,
    this.fills = const [],
    this.strokes = const [],
    this.fillRule = 'nonzero',
  });
  final ShapeGeometryData? shape;
  final VectorPathData path;
  final FillData? fill;
  final PathStrokeData? stroke;

  /// Remplissages multiples empilés (prioritaires sur [fill] s'ils sont non
  /// vides).
  final List<FillData> fills;

  /// Contours multiples empilés (prioritaires sur [stroke] s'ils sont non
  /// vides).
  final List<PathStrokeData> strokes;
  final String fillRule;

  /// Liste effective des remplissages, sans doublon avec le champ historique.
  List<FillData> get effectiveFills {
    if (fills.isNotEmpty) return fills;
    return fill == null ? const [] : [fill!];
  }

  /// Liste effective des contours, sans doublon avec le champ historique.
  List<PathStrokeData> get effectiveStrokes {
    if (strokes.isNotEmpty) return strokes;
    return stroke == null ? const [] : [stroke!];
  }

  VectorData copyWith({
    ShapeGeometryData? shape,
    VectorPathData? path,
    FillData? fill,
    PathStrokeData? stroke,
    List<FillData>? fills,
    List<PathStrokeData>? strokes,
    String? fillRule,
    bool clearShape = false,
  }) => VectorData(
    shape: clearShape ? null : (shape ?? this.shape),
    path: path ?? this.path,
    fill: fill ?? this.fill,
    stroke: stroke ?? this.stroke,
    fills: fills ?? this.fills,
    strokes: strokes ?? this.strokes,
    fillRule: fillRule ?? this.fillRule,
  );
}

/// Contour de style de calque.
class StyleStrokeData {
  const StyleStrokeData({
    required this.colorArgb,
    required this.width,
    this.position = 'outside',
  });
  final int colorArgb;
  final double width;
  final String position;

  StyleStrokeData copyWith({int? colorArgb, double? width, String? position}) =>
      StyleStrokeData(
        colorArgb: colorArgb ?? this.colorArgb,
        width: width ?? this.width,
        position: position ?? this.position,
      );

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is StyleStrokeData &&
          colorArgb == other.colorArgb &&
          width == other.width &&
          position == other.position;

  @override
  int get hashCode => Object.hash(colorArgb, width, position);
}

/// Ombre portée de style de calque.
class DropShadowData {
  const DropShadowData({
    required this.colorArgb,
    this.offsetX = 0,
    this.offsetY = 4,
    this.blur = 8,
    this.spread = 0,
  });
  final int colorArgb;
  final double offsetX;
  final double offsetY;
  final double blur;
  final double spread;

  DropShadowData copyWith({
    int? colorArgb,
    double? offsetX,
    double? offsetY,
    double? blur,
    double? spread,
  }) => DropShadowData(
    colorArgb: colorArgb ?? this.colorArgb,
    offsetX: offsetX ?? this.offsetX,
    offsetY: offsetY ?? this.offsetY,
    blur: blur ?? this.blur,
    spread: spread ?? this.spread,
  );

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is DropShadowData &&
          colorArgb == other.colorArgb &&
          offsetX == other.offsetX &&
          offsetY == other.offsetY &&
          blur == other.blur &&
          spread == other.spread;

  @override
  int get hashCode => Object.hash(colorArgb, offsetX, offsetY, blur, spread);
}

/// Ombre interne d'un style de calque.
class InnerShadowData {
  const InnerShadowData({
    required this.colorArgb,
    this.offsetX = 0,
    this.offsetY = 4,
    this.blur = 8,
    this.spread = 0,
  });
  final int colorArgb;
  final double offsetX;
  final double offsetY;
  final double blur;
  final double spread;

  InnerShadowData copyWith({
    int? colorArgb,
    double? offsetX,
    double? offsetY,
    double? blur,
    double? spread,
  }) => InnerShadowData(
    colorArgb: colorArgb ?? this.colorArgb,
    offsetX: offsetX ?? this.offsetX,
    offsetY: offsetY ?? this.offsetY,
    blur: blur ?? this.blur,
    spread: spread ?? this.spread,
  );

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is InnerShadowData &&
          colorArgb == other.colorArgb &&
          offsetX == other.offsetX &&
          offsetY == other.offsetY &&
          blur == other.blur &&
          spread == other.spread;

  @override
  int get hashCode => Object.hash(colorArgb, offsetX, offsetY, blur, spread);
}

/// Lueur externe ou interne d'un style de calque.
class GlowData {
  const GlowData({required this.colorArgb, this.blur = 8, this.spread = 0});
  final int colorArgb;
  final double blur;
  final double spread;

  GlowData copyWith({int? colorArgb, double? blur, double? spread}) => GlowData(
    colorArgb: colorArgb ?? this.colorArgb,
    blur: blur ?? this.blur,
    spread: spread ?? this.spread,
  );

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is GlowData &&
          colorArgb == other.colorArgb &&
          blur == other.blur &&
          spread == other.spread;

  @override
  int get hashCode => Object.hash(colorArgb, blur, spread);
}

/// Biseau / relief directionnel d'un style de calque.
class BevelData {
  const BevelData({
    this.size = 6,
    this.angleDegrees = 135,
    this.altitude = 45,
    this.soften = 0,
    this.highlightColorArgb = 0xFFFFFFFF,
    this.shadowColorArgb = 0xFF000000,
  });
  final double size;
  final double angleDegrees;
  final double altitude;
  final double soften;
  final int highlightColorArgb;
  final int shadowColorArgb;

  BevelData copyWith({
    double? size,
    double? angleDegrees,
    double? altitude,
    double? soften,
    int? highlightColorArgb,
    int? shadowColorArgb,
  }) => BevelData(
    size: size ?? this.size,
    angleDegrees: angleDegrees ?? this.angleDegrees,
    altitude: altitude ?? this.altitude,
    soften: soften ?? this.soften,
    highlightColorArgb: highlightColorArgb ?? this.highlightColorArgb,
    shadowColorArgb: shadowColorArgb ?? this.shadowColorArgb,
  );

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is BevelData &&
          size == other.size &&
          angleDegrees == other.angleDegrees &&
          altitude == other.altitude &&
          soften == other.soften &&
          highlightColorArgb == other.highlightColorArgb &&
          shadowColorArgb == other.shadowColorArgb;

  @override
  int get hashCode => Object.hash(
    size,
    angleDegrees,
    altitude,
    soften,
    highlightColorArgb,
    shadowColorArgb,
  );
}

/// Satin d'un style de calque.
class SatinData {
  const SatinData({
    required this.colorArgb,
    this.angleDegrees = 45,
    this.distance = 4,
    this.size = 8,
    this.blur = 3,
  });
  final int colorArgb;
  final double angleDegrees;
  final double distance;
  final double size;
  final double blur;

  SatinData copyWith({
    int? colorArgb,
    double? angleDegrees,
    double? distance,
    double? size,
    double? blur,
  }) => SatinData(
    colorArgb: colorArgb ?? this.colorArgb,
    angleDegrees: angleDegrees ?? this.angleDegrees,
    distance: distance ?? this.distance,
    size: size ?? this.size,
    blur: blur ?? this.blur,
  );

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is SatinData &&
          colorArgb == other.colorArgb &&
          angleDegrees == other.angleDegrees &&
          distance == other.distance &&
          size == other.size &&
          blur == other.blur;

  @override
  int get hashCode =>
      Object.hash(colorArgb, angleDegrees, distance, size, blur);
}

/// Style de calque non destructif.
class LayerStyleData {
  const LayerStyleData({
    this.stroke,
    this.strokes = const [],
    this.shadows = const [],
    this.fill,
    this.innerShadows = const [],
    this.outerGlow,
    this.innerGlow,
    this.bevel,
    this.satin,
  });

  /// Contour historique (premier contour de la liste effective).
  final StyleStrokeData? stroke;

  /// Contours multiples. Liste complète normalisée (incluant `stroke` quand
  /// elle en contient plusieurs), ou contours additionnels si `stroke` diffère
  /// du premier.
  final List<StyleStrokeData> strokes;
  final List<DropShadowData> shadows;
  final FillData? fill;
  final List<InnerShadowData> innerShadows;
  final GlowData? outerGlow;
  final GlowData? innerGlow;
  final BevelData? bevel;
  final SatinData? satin;

  /// Liste effective des contours, sans doublon avec le champ historique.
  List<StyleStrokeData> get effectiveStrokes {
    if (strokes.isEmpty) {
      return stroke == null ? const [] : [stroke!];
    }
    if (stroke != null && strokes.first == stroke) return strokes;
    return [?stroke, ...strokes];
  }

  bool get isEmpty =>
      effectiveStrokes.isEmpty &&
      shadows.isEmpty &&
      fill == null &&
      innerShadows.isEmpty &&
      outerGlow == null &&
      innerGlow == null &&
      bevel == null &&
      satin == null;

  /// Construit un style en conservant la convention canonique : `stroke`
  /// reflète le premier contour et `strokes` porte la liste complète
  /// uniquement lorsqu'elle contient plus d'un contour.
  LayerStyleData withStrokes(List<StyleStrokeData> list) {
    final normalized = List<StyleStrokeData>.unmodifiable(list);
    return LayerStyleData(
      stroke: normalized.isEmpty ? null : normalized.first,
      strokes: normalized.length > 1 ? normalized : const [],
      shadows: shadows,
      fill: fill,
      innerShadows: innerShadows,
      outerGlow: outerGlow,
      innerGlow: innerGlow,
      bevel: bevel,
      satin: satin,
    );
  }

  LayerStyleData copyWith({
    StyleStrokeData? stroke,
    List<StyleStrokeData>? strokes,
    List<DropShadowData>? shadows,
    FillData? fill,
    List<InnerShadowData>? innerShadows,
    GlowData? outerGlow,
    GlowData? innerGlow,
    BevelData? bevel,
    SatinData? satin,
    bool clearStroke = false,
    bool clearFill = false,
    bool clearOuterGlow = false,
    bool clearInnerGlow = false,
    bool clearBevel = false,
    bool clearSatin = false,
  }) => LayerStyleData(
    stroke: clearStroke ? null : (stroke ?? this.stroke),
    strokes: strokes ?? this.strokes,
    shadows: shadows ?? this.shadows,
    fill: clearFill ? null : (fill ?? this.fill),
    innerShadows: innerShadows ?? this.innerShadows,
    outerGlow: clearOuterGlow ? null : (outerGlow ?? this.outerGlow),
    innerGlow: clearInnerGlow ? null : (innerGlow ?? this.innerGlow),
    bevel: clearBevel ? null : (bevel ?? this.bevel),
    satin: clearSatin ? null : (satin ?? this.satin),
  );
}

/// Point de référence dans le repère local d'un calque texte.
class TextPointData {
  const TextPointData(this.x, this.y);
  final double x;
  final double y;
}

/// Plage de texte exprimée en unités UTF-16 (convention PSD).
class TextRangeData {
  const TextRangeData({this.start = 0, this.length = 0});
  final int start;
  final int length;
  int get end => start + length;
  bool get isEmpty => length == 0;
}

/// Style de caractère complet d'une plage de texte.
class TextCharacterStyleData {
  const TextCharacterStyleData({
    this.fontFamily = 'Inter',
    this.fontSize = 48,
    this.fontWeight = 400,
    this.italic = false,
    this.colorArgb = 0xFFFFFFFF,
    this.tracking = 0,
    this.kerning = 0,
    this.baselineShift = 0,
    this.horizontalScale = 1,
    this.verticalScale = 1,
    this.ligatures = true,
    this.underline = false,
    this.strikethrough = false,
  });

  final String fontFamily;
  final double fontSize;
  final int fontWeight;
  final bool italic;
  final int colorArgb;
  final double tracking;
  final double kerning;
  final double baselineShift;
  final double horizontalScale;
  final double verticalScale;
  final bool ligatures;
  final bool underline;
  final bool strikethrough;

  TextCharacterStyleData copyWith({
    String? fontFamily,
    double? fontSize,
    int? fontWeight,
    bool? italic,
    int? colorArgb,
    double? tracking,
    double? kerning,
    double? baselineShift,
    double? horizontalScale,
    double? verticalScale,
    bool? ligatures,
    bool? underline,
    bool? strikethrough,
  }) => TextCharacterStyleData(
    fontFamily: fontFamily ?? this.fontFamily,
    fontSize: fontSize ?? this.fontSize,
    fontWeight: fontWeight ?? this.fontWeight,
    italic: italic ?? this.italic,
    colorArgb: colorArgb ?? this.colorArgb,
    tracking: tracking ?? this.tracking,
    kerning: kerning ?? this.kerning,
    baselineShift: baselineShift ?? this.baselineShift,
    horizontalScale: horizontalScale ?? this.horizontalScale,
    verticalScale: verticalScale ?? this.verticalScale,
    ligatures: ligatures ?? this.ligatures,
    underline: underline ?? this.underline,
    strikethrough: strikethrough ?? this.strikethrough,
  );
}

/// Surcharge de style de caractère sur une plage UTF-16.
class TextCharacterRunData {
  const TextCharacterRunData({required this.range, required this.style});
  final TextRangeData range;
  final TextCharacterStyleData style;
}

/// Style de paragraphe complet (base ou surcharge de plage).
class TextParagraphStyleData {
  const TextParagraphStyleData({
    this.align = 'left',
    this.lineHeight = 1.2,
    this.spaceBefore = 0,
    this.spaceAfter = 0,
    this.firstLineIndent = 0,
    this.startIndent = 0,
    this.endIndent = 0,
    this.hyphenation = false,
    this.direction = 'ltr',
  });

  final String align;
  final double lineHeight;
  final double spaceBefore;
  final double spaceAfter;
  final double firstLineIndent;
  final double startIndent;
  final double endIndent;
  final bool hyphenation;
  final String direction;
}

/// Surcharge de style de paragraphe sur une plage UTF-16.
class TextParagraphRunData {
  const TextParagraphRunData({required this.range, required this.style});
  final TextRangeData range;
  final TextParagraphStyleData style;
}

/// Paramètres d'un calque texte.
///
/// Pixelity édite toujours une zone de texte unique et délimitée. Les champs
/// `origin` (`point`/`paragraph`) et `pointOrigin` conservent l'origine
/// sémantique PSD, tandis que `characterRuns`/`paragraphRuns` préservent les
/// styles riches par plage.
class TextData {
  static const double defaultBoxWidth = 320;
  static const double defaultBoxHeight = 160;

  const TextData({
    this.content = 'Texte',
    this.fontFamily = 'Inter',
    this.fontSize = 48,
    this.fontWeight = 400,
    this.italic = false,
    this.colorArgb = 0xFFFFFFFF,
    this.align = 'left',
    this.tracking = 0,
    this.kerning = 0,
    this.baselineShift = 0,
    this.horizontalScale = 1,
    this.verticalScale = 1,
    this.lineHeight = 1.2,
    this.ligatures = true,
    this.underline = false,
    this.strikethrough = false,
    this.x = 0,
    this.y = 0,
    this.boxWidth = defaultBoxWidth,
    this.boxHeight = defaultBoxHeight,
    this.overflow = 'clip',
    this.spaceBefore = 0,
    this.spaceAfter = 0,
    this.firstLineIndent = 0,
    this.startIndent = 0,
    this.endIndent = 0,
    this.hyphenation = false,
    this.direction = 'ltr',
    this.origin = 'paragraph',
    this.pointOrigin,
    this.characterRuns = const [],
    this.paragraphRuns = const [],
    this.pathLayerId,
    this.pathOffset = 0,
    this.pathFlip = false,
    this.pathSpacing = 0,
  });

  final String content;
  final String fontFamily;
  final double fontSize;
  final int fontWeight;
  final bool italic;
  final int colorArgb;
  final String align;
  final double tracking;
  final double kerning;
  final double baselineShift;
  final double horizontalScale;
  final double verticalScale;
  final double lineHeight;
  final bool ligatures;
  final bool underline;
  final bool strikethrough;
  final double x;
  final double y;
  final double boxWidth;
  final double boxHeight;
  final String overflow;
  final double spaceBefore;
  final double spaceAfter;
  final double firstLineIndent;
  final double startIndent;
  final double endIndent;
  final bool hyphenation;
  final String direction;
  final String origin;
  final TextPointData? pointOrigin;
  final List<TextCharacterRunData> characterRuns;
  final List<TextParagraphRunData> paragraphRuns;
  final String? pathLayerId;
  final double pathOffset;
  final bool pathFlip;
  final double pathSpacing;

  TextData copyWith({
    String? content,
    String? fontFamily,
    double? fontSize,
    int? fontWeight,
    bool? italic,
    int? colorArgb,
    String? align,
    double? tracking,
    double? kerning,
    double? baselineShift,
    double? horizontalScale,
    double? verticalScale,
    double? lineHeight,
    bool? ligatures,
    bool? underline,
    bool? strikethrough,
    double? x,
    double? y,
    double? boxWidth,
    double? boxHeight,
    String? overflow,
    double? spaceBefore,
    double? spaceAfter,
    double? firstLineIndent,
    double? startIndent,
    double? endIndent,
    bool? hyphenation,
    String? direction,
    String? origin,
    TextPointData? pointOrigin,
    bool clearPointOrigin = false,
    List<TextCharacterRunData>? characterRuns,
    List<TextParagraphRunData>? paragraphRuns,
    String? pathLayerId,
    double? pathOffset,
    bool? pathFlip,
    double? pathSpacing,
    bool clearPath = false,
  }) => TextData(
    content: content ?? this.content,
    fontFamily: fontFamily ?? this.fontFamily,
    fontSize: fontSize ?? this.fontSize,
    fontWeight: fontWeight ?? this.fontWeight,
    italic: italic ?? this.italic,
    colorArgb: colorArgb ?? this.colorArgb,
    align: align ?? this.align,
    tracking: tracking ?? this.tracking,
    kerning: kerning ?? this.kerning,
    baselineShift: baselineShift ?? this.baselineShift,
    horizontalScale: horizontalScale ?? this.horizontalScale,
    verticalScale: verticalScale ?? this.verticalScale,
    lineHeight: lineHeight ?? this.lineHeight,
    ligatures: ligatures ?? this.ligatures,
    underline: underline ?? this.underline,
    strikethrough: strikethrough ?? this.strikethrough,
    x: x ?? this.x,
    y: y ?? this.y,
    boxWidth: boxWidth ?? this.boxWidth,
    boxHeight: boxHeight ?? this.boxHeight,
    overflow: overflow ?? this.overflow,
    spaceBefore: spaceBefore ?? this.spaceBefore,
    spaceAfter: spaceAfter ?? this.spaceAfter,
    firstLineIndent: firstLineIndent ?? this.firstLineIndent,
    startIndent: startIndent ?? this.startIndent,
    endIndent: endIndent ?? this.endIndent,
    hyphenation: hyphenation ?? this.hyphenation,
    direction: direction ?? this.direction,
    origin: origin ?? this.origin,
    pointOrigin: clearPointOrigin ? null : (pointOrigin ?? this.pointOrigin),
    characterRuns: characterRuns ?? this.characterRuns,
    paragraphRuns: paragraphRuns ?? this.paragraphRuns,
    pathLayerId: clearPath ? null : (pathLayerId ?? this.pathLayerId),
    pathOffset: pathOffset ?? this.pathOffset,
    pathFlip: pathFlip ?? this.pathFlip,
    pathSpacing: pathSpacing ?? this.pathSpacing,
  );
}

/// Transformation affine d'un calque (`x' = a·x + c·y + e`, `y' = b·x + d·y + f`).
class LayerTransform {
  const LayerTransform({
    this.a = 1,
    this.b = 0,
    this.c = 0,
    this.d = 1,
    this.e = 0,
    this.f = 0,
  });

  final double a;
  final double b;
  final double c;
  final double d;
  final double e;
  final double f;

  static const identity = LayerTransform();

  /// Applique la transformation complète à un point (ancre).
  Offset applyPoint(Offset point) =>
      Offset(a * point.dx + c * point.dy + e, b * point.dx + d * point.dy + f);

  /// Applique uniquement la partie linéaire à un vecteur (poignée relative).
  Offset applyVector(Offset vector) =>
      Offset(a * vector.dx + c * vector.dy, b * vector.dx + d * vector.dy);

  /// Inverse la transformation sur un point, ou `null` si elle est dégénérée.
  Offset? inversePoint(Offset point) {
    final det = a * d - b * c;
    if (!det.isFinite || det.abs() < 1e-9) return null;
    final x = point.dx - e;
    final y = point.dy - f;
    final ix = (d * x - c * y) / det;
    final iy = (-b * x + a * y) / det;
    if (!ix.isFinite || !iy.isFinite) return null;
    return Offset(ix, iy);
  }
}

/// Instance d'un effet non destructif dans la pile d'un calque (M8).
///
/// `effectId` référence un `EffectSpec` du catalogue ; `id` identifie
/// l'instance et sert de propriétaire aux contrôles (`effect:<id>`).
class EffectInstance {
  EffectInstance({
    required this.id,
    required this.effectId,
    this.enabled = true,
  });

  final String id;
  final String effectId;
  bool enabled;

  EffectInstance copyWith({String? id, String? effectId, bool? enabled}) =>
      EffectInstance(
        id: id ?? this.id,
        effectId: effectId ?? this.effectId,
        enabled: enabled ?? this.enabled,
      );
}

/// Compose deux transformations : [left] est appliquée après [right].
LayerTransform composeLayerTransforms(
  LayerTransform left,
  LayerTransform right,
) => LayerTransform(
  a: left.a * right.a + left.c * right.b,
  b: left.b * right.a + left.d * right.b,
  c: left.a * right.c + left.c * right.d,
  d: left.b * right.c + left.d * right.d,
  e: left.a * right.e + left.c * right.f + left.e,
  f: left.b * right.e + left.d * right.f + left.f,
);

/// Vrai si le calque et tous ses groupes ancêtres sont visibles. Un calque
/// dont un ancêtre est masqué est effectivement masqué et ne doit pas être
/// ciblé par la sélection de calques.
bool isLayerEffectivelyVisible(List<PixelityLayer> layers, String layerId) {
  final index = layers.indexWhere((layer) => layer.id == layerId);
  if (index < 0) return false;
  if (!layers[index].visible) return false;
  var depth = layers[index].depth;
  var currentIndex = index;
  while (depth > 0) {
    var parent = currentIndex - 1;
    while (parent >= 0 && layers[parent].depth >= depth) {
      parent--;
    }
    if (parent < 0) break;
    if (!layers[parent].visible) return false;
    depth = layers[parent].depth;
    currentIndex = parent;
  }
  return true;
}

/// Transformation cumulée d'un calque dans le document (calque puis groupes
/// ancêtres), identique à `world_transform_of_layer` côté cœur Rust.
LayerTransform layerWorldTransform(List<PixelityLayer> layers, String layerId) {
  final index = layers.indexWhere((layer) => layer.id == layerId);
  if (index < 0) return LayerTransform.identity;
  var world = layers[index].transform;
  var depth = layers[index].depth;
  var currentIndex = index;
  while (depth > 0) {
    var parent = currentIndex - 1;
    while (parent >= 0 && layers[parent].depth >= depth) {
      parent--;
    }
    if (parent < 0) break;
    world = composeLayerTransforms(layers[parent].transform, world);
    depth = layers[parent].depth;
    currentIndex = parent;
  }
  return world;
}

class PixelityLayer {
  PixelityLayer({
    required this.id,
    required this.name,
    required this.kind,
    this.opacity = 1,
    this.fillOpacity = 1,
    this.blend = 'Normal',
    this.visible = true,
    this.locked = false,
    this.lockTransparency = false,
    this.lockPosition = false,
    this.hasMask = false,
    this.clipping = false,
    this.maskDensity = 1,
    this.maskFeather = 0,
    this.maskInverted = false,
    this.maskLinked = true,
    this.maskDisabled = false,
    this.depth = 0,
    this.subtitle,
    this.expanded = true,
    this.transform = LayerTransform.identity,
    this.vector,
    this.text,
    this.styles,
    this.fill,
    this.vectorMask,
    this.effects = const [],
    this.boundsX = 0,
    this.boundsY = 0,
    this.width = 0,
    this.height = 0,
  });

  final String id;
  String name;
  final LayerKind kind;
  double opacity;
  double fillOpacity;
  String blend;
  bool visible;
  bool locked;
  bool lockTransparency;
  bool lockPosition;
  bool hasMask;
  bool clipping;
  double maskDensity;
  double maskFeather;
  bool maskInverted;
  bool maskLinked;
  bool maskDisabled;
  final int depth;
  String? subtitle;
  bool expanded;
  LayerTransform transform;
  VectorData? vector;
  TextData? text;
  LayerStyleData? styles;

  /// Contenu d'un calque de remplissage (couleur unie ou dégradé).
  FillData? fill;

  /// Masque vectoriel attaché au calque.
  VectorData? vectorMask;

  /// Pile ordonnée d'effets non destructifs appliqués au calque (M8).
  List<EffectInstance> effects;

  /// Abscisse de la boîte englobante locale du contenu.
  int boundsX;

  /// Ordonnée de la boîte englobante locale du contenu.
  int boundsY;

  /// Largeur de la boîte englobante du contenu (0 pour un calque vide).
  int width;

  /// Hauteur de la boîte englobante du contenu (0 pour un calque vide).
  int height;

  bool get isGroup => kind == LayerKind.group;
}

class PixelityDocument {
  PixelityDocument({
    required this.name,
    required this.width,
    required this.height,
    this.resolution = 72,
    this.colorSpace = 'sRGB',
    this.bitDepth = 8,
    this.dirty = false,
    this.seed = 1,
    this.fileLocation,
  });

  String name;
  final int width;
  final int height;
  final double resolution;
  String colorSpace;
  final int bitDepth;
  bool dirty;
  final int seed;

  /// URI SAF ou chemin système du fichier `.pixelity` enregistré. Nul tant
  /// que le projet est temporaire et conservé dans le stockage interne.
  String? fileLocation;

  /// Vrai si le projet n'est pas encore enregistré dans le système de fichiers.
  bool get temporary => fileLocation == null;

  String get sizeLabel => '$width × $height px';
}

class NewDocumentSpec {
  const NewDocumentSpec({
    required this.name,
    required this.width,
    required this.height,
    this.resolution = 72,
    this.colorSpace = 'sRGB',
    this.bitDepth = 8,
    this.background = 'Transparent',
  });

  final String name;
  final int width;
  final int height;
  final double resolution;
  final String colorSpace;
  final int bitDepth;
  final String background;
}

class DocumentPreset {
  const DocumentPreset(
    this.name,
    this.width,
    this.height,
    this.resolution,
    this.category,
  );
  final String name;
  final int width;
  final int height;
  final double resolution;
  final String category;
}

class HistoryEntry {
  HistoryEntry(this.label, {this.icon = Icons.circle});
  final String label;
  final IconData icon;
}

class ToolSpec {
  const ToolSpec({
    required this.id,
    required this.name,
    required this.group,
    required this.icon,
    this.options = const [],
    this.shortcut,
  });

  final String id;
  final String name;
  final String group;
  final IconData icon;
  final List<ControlSpec> options;
  final String? shortcut;
}

class BrushSpec {
  const BrushSpec({
    required this.name,
    required this.family,
    this.size = 40,
    this.hardness = 0.7,
    this.opacity = 1,
    this.flow = 0.8,
    this.smoothing = 0.2,
    this.spacing = 0.08,
  });

  final String name;
  final String family;
  final double size;
  final double hardness;
  final double opacity;
  final double flow;
  final double smoothing;
  final double spacing;
}

class ExportFormat {
  const ExportFormat(
    this.id,
    this.name,
    this.extension, {
    this.experimental = false,
  });

  final String id;
  final String name;
  final String extension;
  final bool experimental;
}

class ExportPreset {
  const ExportPreset(this.name, this.width);

  final String name;
  final int width;
}

class RecentDocument {
  const RecentDocument(
    this.name,
    this.size,
    this.age,
    this.seed, {
    this.location,
    this.temporary = true,
  });
  final String name;
  final String size;
  final String age;
  final int seed;

  /// URI SAF ou chemin système pour un projet enregistré.
  final String? location;

  /// Vrai pour un projet temporaire conservé dans le stockage interne.
  final bool temporary;
}
