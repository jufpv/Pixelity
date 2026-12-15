import 'package:material_ui/material_ui.dart';

import 'controls.dart';

/// Modèles de l'interface. Ils reflètent le contrat du futur cœur Rust
/// (`imagin-core`) : noms indépendants, aucune structure propriétaire.

enum LayerKind { raster, group, text, adjustment }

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
    this.angle = 0,
    this.scatter = 0,
    this.wet = 0,
    this.icon = Icons.brush,
  });

  final String name;
  final String family;
  final double size;
  final double hardness;
  final double opacity;
  final double flow;
  final double spacing;
  final double angle;
  final double scatter;
  final double wet;
  final IconData icon;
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
