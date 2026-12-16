import 'package:material_ui/material_ui.dart';

import 'controls.dart';

/// Modèles de l'interface. Ils reflètent le contrat du futur cœur Rust
/// (`imagin-core`) : noms indépendants, aucune structure propriétaire.

enum LayerKind { raster, group, text, vector, adjustment }

// ---------------------------------------------------------------------------
// Modèle vectoriel, texte et styles de calque (M7)
// ---------------------------------------------------------------------------

/// Point flottant en pixels du document.
class VectorPointData {
  const VectorPointData(this.x, this.y);
  final double x;
  final double y;
  VectorPointData add(VectorPointData other) => VectorPointData(x + other.x, y + other.y);
  VectorPointData sub(VectorPointData other) => VectorPointData(x - other.x, y - other.y);
  VectorPointData scale(double f) => VectorPointData(x * f, y * f);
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
  }) =>
      PathNodeData(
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

  ShapeGeometryData copyWith({double? x, double? y, double? width, double? height, double? cornerRadius, int? sides, double? innerRatio}) =>
      ShapeGeometryData(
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
  })  : kind = 'linear',
        colorArgb = 0,
        center = null,
        radius = 0;
  const FillData.radial({
    required this.center,
    required this.radius,
    required this.stops,
  })  : kind = 'radial',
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

/// Contour d'un tracé vectoriel.
class PathStrokeData {
  const PathStrokeData({
    required this.colorArgb,
    required this.width,
    this.cap = 'butt',
    this.join = 'miter',
    this.dash = const [],
  });
  final int colorArgb;
  final double width;
  final String cap;
  final String join;
  final List<double> dash;
}

/// Données d'un calque vectoriel.
class VectorData {
  const VectorData({
    this.shape,
    this.path = const VectorPathData([]),
    this.fill,
    this.stroke,
    this.fillRule = 'nonzero',
  });
  final ShapeGeometryData? shape;
  final VectorPathData path;
  final FillData? fill;
  final PathStrokeData? stroke;
  final String fillRule;

  VectorData copyWith({
    ShapeGeometryData? shape,
    VectorPathData? path,
    FillData? fill,
    PathStrokeData? stroke,
    String? fillRule,
    bool clearShape = false,
  }) =>
      VectorData(
        shape: clearShape ? null : (shape ?? this.shape),
        path: path ?? this.path,
        fill: fill ?? this.fill,
        stroke: stroke ?? this.stroke,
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
}

/// Style de calque non destructif.
class LayerStyleData {
  const LayerStyleData({this.stroke, this.shadows = const [], this.fill});
  final StyleStrokeData? stroke;
  final List<DropShadowData> shadows;
  final FillData? fill;

  bool get isEmpty => stroke == null && shadows.isEmpty && fill == null;
}

/// Paramètres d'un calque texte.
class TextData {
  const TextData({
    this.content = 'Texte',
    this.fontFamily = 'Inter',
    this.fontSize = 48,
    this.fontWeight = 400,
    this.colorArgb = 0xFFFFFFFF,
    this.align = 'left',
    this.tracking = 0,
    this.lineHeight = 1.2,
    this.ligatures = true,
    this.x = 0,
    this.y = 0,
    this.maxWidth,
    this.pathLayerId,
    this.pathOffset = 0,
    this.pathFlip = false,
    this.pathSpacing = 0,
  });

  final String content;
  final String fontFamily;
  final double fontSize;
  final int fontWeight;
  final int colorArgb;
  final String align;
  final double tracking;
  final double lineHeight;
  final bool ligatures;
  final double x;
  final double y;
  final double? maxWidth;
  final String? pathLayerId;
  final double pathOffset;
  final bool pathFlip;
  final double pathSpacing;

  TextData copyWith({
    String? content,
    String? fontFamily,
    double? fontSize,
    int? fontWeight,
    int? colorArgb,
    String? align,
    double? tracking,
    double? lineHeight,
    bool? ligatures,
    double? x,
    double? y,
    double? maxWidth,
    String? pathLayerId,
    double? pathOffset,
    bool? pathFlip,
    double? pathSpacing,
    bool clearPath = false,
  }) =>
      TextData(
        content: content ?? this.content,
        fontFamily: fontFamily ?? this.fontFamily,
        fontSize: fontSize ?? this.fontSize,
        fontWeight: fontWeight ?? this.fontWeight,
        colorArgb: colorArgb ?? this.colorArgb,
        align: align ?? this.align,
        tracking: tracking ?? this.tracking,
        lineHeight: lineHeight ?? this.lineHeight,
        ligatures: ligatures ?? this.ligatures,
        x: x ?? this.x,
        y: y ?? this.y,
        maxWidth: maxWidth ?? this.maxWidth,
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
  Offset applyPoint(Offset point) => Offset(
        a * point.dx + c * point.dy + e,
        b * point.dx + d * point.dy + f,
      );

  /// Applique uniquement la partie linéaire à un vecteur (poignée relative).
  Offset applyVector(Offset vector) => Offset(
        a * vector.dx + c * vector.dy,
        b * vector.dx + d * vector.dy,
      );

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

class ImaginLayer {
  ImaginLayer({
    required this.id,
    required this.name,
    required this.kind,
    this.opacity = 1,
    this.blend = 'Normal',
    this.visible = true,
    this.locked = false,
    this.hasMask = false,
    this.depth = 0,
    this.subtitle,
    this.expanded = true,
    this.transform = LayerTransform.identity,
    this.vector,
    this.text,
    this.styles,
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
  String blend;
  bool visible;
  bool locked;
  bool hasMask;
  final int depth;
  String? subtitle;
  bool expanded;
  LayerTransform transform;
  VectorData? vector;
  TextData? text;
  LayerStyleData? styles;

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

class ImaginDocument {
  ImaginDocument({
    required this.name,
    required this.width,
    required this.height,
    this.resolution = 72,
    this.colorSpace = 'sRGB',
    this.bitDepth = 8,
    this.dirty = false,
    this.seed = 1,
  });

  String name;
  final int width;
  final int height;
  final double resolution;
  String colorSpace;
  final int bitDepth;
  bool dirty;
  final int seed;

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
  const DocumentPreset(this.name, this.width, this.height, this.resolution, this.category);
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
    this.opensPanel = true,
  });

  final String id;
  final String name;
  final String group;
  final IconData icon;
  final List<ControlSpec> options;
  final String? shortcut;

  /// Vrai si sélectionner l'outil ouvre son volet de réglages. Certains outils
  /// purement gestuels (la Main par exemple) n'ont aucun panneau.
  final bool opensPanel;
}

class BrushSpec {
  const BrushSpec({
    required this.name,
    required this.family,
    this.size = 40,
    this.hardness = 0.7,
    this.opacity = 1,
    this.flow = 0.8,
    this.spacing = 0.08,
  });

  final String name;
  final String family;
  final double size;
  final double hardness;
  final double opacity;
  final double flow;
  final double spacing;
}

class ShapeSpec {
  const ShapeSpec(this.name, this.icon);
  final String name;
  final IconData icon;
}

class ExportFormat {
  const ExportFormat(this.id, this.name, this.extension, {this.experimental = false});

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
  const RecentDocument(this.name, this.size, this.age, this.seed);
  final String name;
  final String size;
  final String age;
  final int seed;
}
