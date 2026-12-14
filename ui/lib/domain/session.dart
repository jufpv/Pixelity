import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';

import 'controls.dart';
import 'models.dart';

/// Contrat de session côté interface.
///
/// Implémenté par `FfiSession` (cœur Rust via `flutter_rust_bridge`) en
/// production et par `MockSession` comme double de test. Les deux partagent la
/// même surface, les mêmes événements et les mêmes modèles (voir
/// docs/ARCHITECTURE.md §5–6).
abstract class ImaginSession extends ChangeNotifier {
  // --- document -----------------------------------------------------------
  ImaginDocument? get document;
  List<ImaginLayer> get layers;
  ImaginLayer? get selectedLayer;
  List<RecentDocument> get recents;

  void createDocument(NewDocumentSpec spec);
  void openRecent(RecentDocument recent);
  void closeDocument();

  // --- outils -------------------------------------------------------------
  String get activeToolId;
  ToolSpec get activeTool;
  void selectTool(String id);

  // --- vue ----------------------------------------------------------------
  bool get showRulers;
  bool get showGrid;
  bool get showGuides;
  bool get snapEnabled;
  void toggleRulers();
  void toggleGrid();
  void toggleGuides();
  void toggleSnap();

  String get workspace;
  void setWorkspace(String name);

  // --- calques ------------------------------------------------------------
  void selectLayer(String id);
  void toggleLayerVisibility(String id);
  void toggleLayerLock(String id);
  void toggleLayerExpanded(String id);
  void setLayerOpacity(String id, double value);
  void setLayerBlend(String id, String mode);
  void renameLayer(String id, String name);
  void addLayer({LayerKind kind, String name});
  void duplicateLayer(String id);
  void deleteLayer(String id);
  void addGroup(String name);
  void addMask(String id);
  void moveLayer(String id, int delta);

  // --- descripteurs -------------------------------------------------------
  num numberValue(String ownerId, ControlSpec control);
  String choiceValue(String ownerId, ControlSpec control);
  void setNumber(String ownerId, String controlId, num value);
  void setChoice(String ownerId, String controlId, String value);
  void resetOwner(String ownerId);

  // --- réglages appliqués -------------------------------------------------
  List<AppliedAdjustment> get appliedAdjustments;
  void applyAdjustment(AdjustmentSpec spec);
  void removeAdjustment(String instanceId);
  void toggleAdjustment(String instanceId);

  // --- historique ---------------------------------------------------------
  List<HistoryEntry> get history;
  int get historyIndex;
  bool get canUndo;
  bool get canRedo;
  void undo();
  void redo();
  void jumpHistory(int index);
  void pushHistory(String label, IconData icon);

  // --- export / réglages --------------------------------------------------
  Future<String> exportDocument(ExportSettings settings);

  bool get autosave;
  int get autosaveSeconds;
  int get undoDepth;
  String get language;
  String get themeName;
  String get interpolation;
  bool get brushCursor;
  String get toolRailSide;
  bool get compactPanels;

  void setAutosave(bool value);
  void setAutosaveSeconds(int seconds);
  void setUndoDepth(int depth);
  void setLanguage(String language);
  void setThemeName(String themeName);
  void setInterpolation(String value);
  void setBrushCursor(bool value);
  void setToolRailSide(String side);
  void setCompactPanels(bool value);

  /// Aperçu du canevas fourni par le cœur (filtres légers en attendant le
  /// moteur de rendu de M3).
  CanvasPreview get preview;

  /// Vrai si la session est adossée au cœur Rust, faux pour le double local.
  ///
  /// Sert aux diagnostics et aux libellés d'interface ; aucune logique métier
  /// ne doit en dépendre.
  bool get usesRustCore => false;

  /// Dernière frame composée par le cœur (M3), nulle pour le double local ou
  /// tant que la première frame n'est pas arrivée.
  CanvasFrame? get canvasFrame => null;

  /// Demande une frame du canevas au cœur.
  ///
  /// Sans effet pour le double local (`MockSession`), qui continue d'afficher
  /// l'illustration procédurale.
  Future<void> requestViewport(CanvasViewportRequest request) async {}
}

/// Frame RGBA8 sRGB non prémultiplié fournie par le cœur.
class CanvasFrame {
  const CanvasFrame({
    required this.width,
    required this.height,
    required this.pixels,
    required this.revision,
  });

  final int width;
  final int height;
  final Uint8List pixels;
  final int revision;

  /// Vrai si la frame contient des pixels exploitables.
  bool get isValid => width > 0 && height > 0 && pixels.length == width * height * 4;
}

/// Fenêtre du document demandée au moteur de rendu.
class CanvasViewportRequest {
  const CanvasViewportRequest({
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    required this.outWidth,
    required this.outHeight,
  });

  final double x;
  final double y;
  final double width;
  final double height;
  final int outWidth;
  final int outHeight;
}

/// Aperçu provisoire : seuls quelques réglages sont traduits en filtre.
class CanvasPreview {
  const CanvasPreview({
    this.exposure = 0,
    this.contrast = 0,
    this.saturation = 0,
    this.temperature = 0,
  });

  final double exposure;
  final double contrast;
  final double saturation;
  final double temperature;

  bool get isNeutral =>
      exposure == 0 && contrast == 0 && saturation == 0 && temperature == 0;
}

class AppliedAdjustment {
  AppliedAdjustment(this.instanceId, this.spec, {this.enabled = true});
  final String instanceId;
  final AdjustmentSpec spec;
  bool enabled;
}

class ExportSettings {
  ExportSettings({
    this.format = 'png',
    this.quality = 0.9,
    this.scale = 1,
    this.profile = 'sRGB',
    this.keepMetadata = true,
    this.transparent = true,
  });

  final String format;
  final double quality;
  final double scale;
  final String profile;
  final bool keepMetadata;
  final bool transparent;

  String get summary {
    final pct = (scale * 100).round();
    return '${format.toUpperCase()} · qualité ${(quality * 100).round()} % · '
        '${pct == 100 ? 'taille d\'origine' : '$pct %'} · $profile';
  }
}
