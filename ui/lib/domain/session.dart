import 'package:material_ui/material_ui.dart';

import 'controls.dart';
import 'models.dart';

/// Contrat de session côté interface.
///
/// En M1 il est implémenté par `MockSession` (données locales). En M2, il sera
/// implémenté par l'adaptateur `flutter_rust_bridge` sans modifier les écrans :
/// même surface, mêmes événements (voir docs/ARCHITECTURE.md §6).
abstract class ImaginSession extends ChangeNotifier {
  // --- document -----------------------------------------------------------
  ImaginDocument? get document;
  List<ImaginLayer> get layers;
  ImaginLayer? get selectedLayer;
  List<RecentDocument> get recents;

  void createDocument(NewDocumentSpec spec);
  void openRecent(RecentDocument recent);
  void closeDocument();
  void renameDocument(String name);
  void setDocumentDirty(bool dirty);

  // --- outils -------------------------------------------------------------
  String get activeToolId;
  ToolSpec get activeTool;
  void selectTool(String id);

  // --- vue ----------------------------------------------------------------
  double get zoom;
  void setZoom(double zoom);
  void zoomIn();
  void zoomOut();
  void fitScreen();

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
  bool ownerIsModified(String ownerId);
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

  /// Aperçu du canevas avant le branchement du moteur de rendu (M2).
  CanvasPreview get preview;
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
