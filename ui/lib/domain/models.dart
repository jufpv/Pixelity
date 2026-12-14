import 'package:material_ui/material_ui.dart';

import 'controls.dart';

/// Modèles de l'interface. Ils reflètent le contrat du futur cœur Rust
/// (`imagin-core`) : noms indépendants, aucune structure propriétaire.

enum LayerKind { raster, group, text, vector, adjustment, video }

extension LayerKindX on LayerKind {
  String get label => switch (this) {
        LayerKind.raster => 'Pixel',
        LayerKind.group => 'Groupe',
        LayerKind.text => 'Texte',
        LayerKind.vector => 'Vecteur',
        LayerKind.adjustment => 'Réglage',
        LayerKind.video => 'Vidéo',
      };

  IconData get icon => switch (this) {
        LayerKind.raster => Icons.image_outlined,
        LayerKind.group => Icons.folder_outlined,
        LayerKind.text => Icons.title,
        LayerKind.vector => Icons.category_outlined,
        LayerKind.adjustment => Icons.tune,
        LayerKind.video => Icons.movie_outlined,
      };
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
    this.clipped = false,
    this.depth = 0,
    this.subtitle,
    this.adjustmentIds = const [],
    this.expanded = true,
  });

  final String id;
  String name;
  final LayerKind kind;
  double opacity;
  String blend;
  bool visible;
  bool locked;
  bool hasMask;
  bool clipped;
  final int depth;
  String? subtitle;
  List<String> adjustmentIds;
  bool expanded;

  bool get isGroup => kind == LayerKind.group;
}

class ImaginDocument {
  ImaginDocument({
    required this.id,
    required this.name,
    required this.width,
    required this.height,
    this.resolution = 72,
    this.colorSpace = 'sRGB',
    this.bitDepth = 8,
    this.dirty = false,
    DateTime? modified,
    this.seed = 1,
  }) : modified = modified ?? DateTime.now();

  final String id;
  String name;
  final int width;
  final int height;
  final double resolution;
  final String colorSpace;
  final int bitDepth;
  bool dirty;
  DateTime modified;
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
  const ExportFormat(this.id, this.name, this.extension, {this.mime = '', this.experimental = false});
  final String id;
  final String name;
  final String extension;
  final String mime;
  final bool experimental;
}

class ExportPreset {
  const ExportPreset(this.name, this.width, this.height);
  final String name;
  final int width;
  final int height;
}

class RecentDocument {
  const RecentDocument(this.name, this.size, this.age, this.seed);
  final String name;
  final String size;
  final String age;
  final int seed;
}
