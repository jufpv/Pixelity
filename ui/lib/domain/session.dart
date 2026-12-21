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
abstract class PixelitySession extends ChangeNotifier {
  /// Notifications de frames du viewport (découplées de l'état UI).
  Listenable get canvasFrameListenable => this;

  /// Notifications d'état intermédiaire pendant un geste interactif (trait,
  /// gomme, retouche ou transformation live) sans reconstruction de l'écran.
  Listenable get liveStateListenable => this;

  // --- document -----------------------------------------------------------
  PixelityDocument? get document;
  List<PixelityLayer> get layers;
  PixelityLayer? get selectedLayer;

  Set<String>? _selectedLayerGroup;
  bool _layersDeselected = false;

  /// Vrai quand l'utilisateur a explicitement désélectionné tous les calques.
  bool get layerSelectionCleared => _layersDeselected;

  /// Réinitialise l'état « aucun calque sélectionné » après une sélection
  /// explicite (utilisé aussi par les sessions adossées au cœur).
  void markLayerSelectionSelected() {
    _layersDeselected = false;
  }

  /// Désélectionne tous les calques.
  void clearLayerSelection() {
    _selectedLayerGroup = null;
    _layersDeselected = true;
    notifyListeners();
  }

  /// Identifiants des calques actuellement sélectionnés. La sélection simple
  /// contient le calque principal ; l'outil de sélection de calque peut en
  /// sélectionner plusieurs au lasso rectangulaire.
  Set<String> get selectedLayerIds {
    if (_layersDeselected) return const {};
    final current = selectedLayer?.id;
    final group = _selectedLayerGroup;
    if (group == null || group.isEmpty) {
      return current == null ? const {} : {current};
    }
    final valid = <String>{
      for (final layer in layers)
        if (group.contains(layer.id)) layer.id,
    };
    if (valid.isEmpty) return current == null ? const {} : {current};
    return valid;
  }

  /// Efface la sélection multiple (retour à la sélection simple).
  void clearLayerSelectionGroup() {
    _selectedLayerGroup = null;
    _layersDeselected = false;
  }

  /// Sélectionne un ensemble de calques. Le calque principal reste celui
  /// demandé, sinon le calque déjà sélectionné s'il en fait partie, sinon le
  /// premier de l'ensemble.
  void selectLayers(Iterable<String> ids, {String? primary}) {
    final requested = ids.toSet();
    final valid = <String>{
      for (final layer in layers)
        if (requested.contains(layer.id)) layer.id,
    };
    if (valid.isEmpty) {
      clearLayerSelection();
      return;
    }
    final currentId = selectedLayer?.id;
    final nextPrimary = primary != null && valid.contains(primary)
        ? primary
        : (currentId != null && valid.contains(currentId)
              ? currentId
              : (valid.isEmpty ? null : valid.first));
    if (nextPrimary != null && nextPrimary != currentId) {
      selectLayer(nextPrimary);
    }
    _selectedLayerGroup = valid.length > 1 ? valid : null;
    notifyListeners();
  }

  /// Identifiants des calques enfants d'un groupe (descendants par
  /// profondeur). Par défaut seuls les calques de contenu sont retournés :
  /// un groupe n'est jamais une cible d'outil.
  Set<String> descendantLayerIds(String groupId, {bool includeGroups = false}) {
    final layers = this.layers;
    final index = layers.indexWhere((layer) => layer.id == groupId);
    if (index < 0 || !layers[index].isGroup) return const {};
    final baseDepth = layers[index].depth;
    final ids = <String>{};
    for (var i = index + 1; i < layers.length; i++) {
      final layer = layers[i];
      if (layer.depth <= baseDepth) break;
      if (includeGroups || !layer.isGroup) ids.add(layer.id);
    }
    return ids;
  }

  /// Sélectionne « normalement » tous les calques enfants d'un groupe :
  /// le groupe n'est pas la cible, ce sont ses enfants qui sont sélectionnés
  /// et modifiables par les outils.
  void selectGroupChildren(String groupId) {
    final ids = descendantLayerIds(groupId);
    if (ids.isEmpty) return;
    final byId = {for (final layer in layers) layer.id: layer};
    final currentId = selectedLayer?.id;
    String? primary;
    if (currentId != null && ids.contains(currentId)) {
      primary = currentId;
    } else {
      // Préfère un calque raster visible et déverrouillé pour les outils de
      // peinture, sinon le premier calque de contenu non-réglage.
      for (final layer in layers) {
        if (!ids.contains(layer.id)) continue;
        if (layer.kind == LayerKind.raster &&
            layer.visible &&
            !layer.locked &&
            byId.containsKey(layer.id)) {
          primary = layer.id;
          break;
        }
      }
      primary ??= ids.firstWhere(
        (id) => byId[id]?.kind != LayerKind.adjustment,
        orElse: () => ids.first,
      );
    }
    selectLayers(ids, primary: primary);
  }

  /// Nombre de calques sélectionnés (0 ou 1 avec la sélection simple, ou
  /// davantage après un lasso de calques ou la sélection d'un groupe).
  int get selectedLayerCount => selectedLayerIds.length;

  /// Vrai si exactement un calque de contenu peut être rogné.
  bool get canCropSelectedLayer {
    if (selectedLayerCount != 1) return false;
    final layer = selectedLayer;
    if (layer == null) return false;
    return layer.kind == LayerKind.raster ||
        layer.kind == LayerKind.vector ||
        layer.kind == LayerKind.text;
  }

  List<RecentDocument> get recents;

  void createDocument(NewDocumentSpec spec);

  /// Crée un document et attend que l'état de session soit publié.
  Future<void> createDocumentAsync(NewDocumentSpec spec) async {
    createDocument(spec);
  }

  void openRecent(RecentDocument recent);

  /// Ouvre un document récent et attend que l'état de session soit publié.
  ///
  /// Le double local reste synchrone ; la session Rust sérialise la commande
  /// et aligne son cache avant de compléter, ce qui permet à l'éditeur de
  /// masquer le canevas pendant le chargement.
  Future<void> openRecentAsync(RecentDocument recent) async {
    openRecent(recent);
  }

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

  /// Duplique plusieurs calques (sélection simple ou multiple) en une seule
  /// intention d'historique.
  void duplicateLayers(Iterable<String> ids);
  void deleteLayer(String id);

  /// Supprime plusieurs calques (sélection simple ou multiple) en une seule
  /// intention d'historique.
  void deleteLayers(Iterable<String> ids);
  void addGroup(String name);
  void groupLayer(String id);

  /// Regroupe plusieurs calques (sélection simple ou multiple) dans un même
  /// groupe.
  void groupLayers(Iterable<String> ids);

  /// Définit la visibilité (Masquer/Afficher) de plusieurs calques.
  void setLayersVisibility(Iterable<String> ids, bool visible);
  void addMask(String id);
  void moveLayer(String id, int delta);

  /// Fusionne géométriquement les sous-tracés d'un calque vectoriel.
  void mergeVectorPaths(String id);

  /// Rend une vignette PNG légère d'un calque isolé, calculée de façon
  /// différée (le moteur Rust la produit à basse résolution depuis la source ;
  /// le double local fournit un motif de test). Retourne `null` si le calque
  /// n'a pas de contenu affichable.
  Future<Uint8List?> layerThumbnail(String layerId, {int size = 128}) async =>
      null;

  /// Vignette PNG carrée d'un projet récent (archive réelle en cache ou état
  /// courant). Nul pour un récent de démonstration sans archive.
  Future<Uint8List?> recentThumbnail(String name, {int size = 128}) async =>
      null;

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

  /// Applique un réglage en fixant immédiatement des dérogations de contrôles
  /// (M5 : évite un aller-retour brouillon → instance appliquée).
  void applyAdjustmentWithControls(
    AdjustmentSpec spec, {
    Map<String, num> numbers = const {},
    Map<String, String> choices = const {},
  }) {
    applyAdjustment(spec);
  }

  /// Vrai si l'aperçu contourne les réglages (comparaison avant/après M5).
  bool get previewBypass => false;

  /// Active ou désactive le contournement des réglages (avant/après).
  void setPreviewBypass(bool enabled) {}

  /// Change le profil colorimétrique du document (M5).
  void setDocumentProfile(String profile) {}

  /// Calcule l'histogramme de l'image composée (M5), nul si indisponible.
  Future<HistogramData?> computeHistogram() async => null;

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

  /// Encode réellement le document dans le format demandé (M6).
  Future<ExportArtifact?> exportDocumentFile(ExportSettings settings) async =>
      null;

  /// Sérialise le document courant au format natif `.imgn` (M6).
  Future<Uint8List?> saveNativeDocument() async => null;

  /// Ouvre des octets bruts : conteneur `.imgn` ou image (JPEG/PNG/WebP/TIFF/HEIC).
  Future<bool> openDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
  }) async => false;

  /// Importe un fichier dans le document courant : image (JPEG, PNG…) en
  /// calque pixel, SVG en calque vectoriel. Retourne `false` si le format
  /// n'est pas pris en charge ou sans document ouvert.
  Future<bool> importLayerBytes(
    Uint8List bytes, {
    required String name,
  }) async => false;

  /// Configure le répertoire de stockage et d'autosave (M6).
  Future<void> configureStorage(String directory) async {}

  /// Reprend l'autosave WAL s'il existe (M6).
  Future<bool> recoverAutosave() async => false;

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

  /// Diagnostic du moteur de rendu (M9) : backend actif (CPU/GPU), repli
  /// automatique, raison et capacités. Par défaut, CPU sans GPU compilé.
  RendererDiagnostics get rendererDiagnostics => const RendererDiagnostics();

  /// Vrai si le viewport est rendu par le backend GPU actif.
  bool get usesGpuRenderer => rendererDiagnostics.isGpu;

  /// Vrai si la session exige le chemin GPU zéro-copie direct et interdit
  /// tout repli readback/CPU pour le viewport (mode strict Android).
  ///
  /// Faux sur les hôtes de test et les plateformes desktop, où le transport
  /// readback reste autorisé.
  bool get requiresDirectViewport => false;

  /// Vrai si la session peut présenter le viewport sur une surface native
  /// zéro-copie (GPU Android avec surface attachée).
  bool get supportsDirectViewport => false;

  /// Échec de démarrage bloquant, non nul quand la session n'a pas pu être
  /// ouverte dans les conditions requises (GPU/zéro-copie indisponibles).
  /// L'application affiche alors un écran d'erreur dédié et ne doit jamais
  /// utiliser cette session comme repli fonctionnel.
  StartupFailure? get startupFailure => null;

  /// Dernière frame composée par le cœur (M3), nulle pour le double local ou
  /// tant que la première frame n'est pas arrivée.
  CanvasFrame? get canvasFrame => null;

  /// Demande une frame du canevas au cœur.
  ///
  /// Sans effet pour le double local (`MockSession`), qui continue d'afficher
  /// l'illustration procédurale.
  Future<void> requestViewport(CanvasViewportRequest request) async {}

  /// Attache une surface native zéro-copie au renderer de la session.
  ///
  /// Retourne `false` si indisponible ou non GPU (hors mode strict, le canevas
  /// conserve alors le transport readback).
  Future<bool> attachViewportSurface({
    required int surfaceId,
    required int width,
    required int height,
  }) async => false;

  /// Reconfigure la surface native attachée après un redimensionnement.
  Future<bool> resizeViewportSurface({
    required int width,
    required int height,
  }) async => false;

  /// Détache la surface native zéro-copie.
  Future<void> detachViewportSurface() async {}

  /// Présente directement une frame sur la surface native si possible.
  ///
  /// Retourne `true` si la frame a été écrite et présentée sans readback ;
  /// `false` demande le repli [requestViewport] hors mode strict.
  Future<bool> presentViewport(CanvasViewportRequest request) async => false;

  // --- outils M4 (sélection, peinture, recadrage, transformation) ---------
  /// Révision de contenu du cœur (change à chaque rendu invalidé, y compris
  /// pendant un geste sans nouvelle entrée d'historique).
  int get contentRevision => 0;

  /// Sélection active (bornes et couverture), nulle s'il n'y en a pas.
  SelectionSummary? get selection => null;

  /// Vrai si une sélection active existe.
  bool get hasSelection => selection != null;

  /// Recadrage non destructif actif, s'il y en a un.
  CropState? get crop => null;

  void selectRectangle({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) {}
  void selectEllipse({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) {}
  void selectLasso({
    required List<CanvasPoint> points,
    double smooth = 0,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) {}
  void selectPolygon({
    required List<CanvasPoint> points,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) {}
  void magicWand({
    required double x,
    required double y,
    double tolerance = 15,
    bool contiguous = true,
    bool sampleAll = false,
    double feather = 0,
    String mode = 'Nouveau',
  }) {}
  void colorRangeSelect({
    required double x,
    required double y,
    double range = 30,
    double smoothness = 20,
    bool sampleAll = false,
    String mode = 'Nouveau',
  }) {}

  /// Démarre une sélection par couleur interactive : la forme est calculée et
  /// prévisualisée immédiatement, puis recalculée à chaque mise à jour de
  /// tolérance. Aucune entrée d'historique n'est créée avant la validation.
  void beginColorSelection({
    required double x,
    required double y,
    double tolerance = 0,
    String mode = 'Nouveau',
  }) {}

  /// Met à jour la tolérance et la prévisualisation de la sélection couleur.
  void updateColorSelection(double tolerance) {}

  /// Valide la sélection couleur en cours (une seule entrée d'historique).
  void endColorSelection(double tolerance) {}

  /// Annule la prévisualisation de sélection couleur et restaure la sélection
  /// précédente.
  void cancelColorSelection() {}

  void invertSelection() {}
  void featherSelection(double radius) {}
  void growSelection(int radius) {}
  void shrinkSelection(int radius) {}
  void clearSelection() {}
  void maskFromSelection(String layerId) {}

  void beginStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {}
  void updateStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {}
  void endStroke() {}
  void cancelStroke() {}

  /// Remplit au point document `x`, `y` avec la couleur, l'opacité, la
  /// contiguïté et l'échantillonnage `tool:fill` courants. La tolérance est
  /// fournie explicitement (0..100) : un clic utilise 100 %, un glissement
  /// utilise la valeur ajustée pendant le geste.
  void floodFill({
    required double x,
    required double y,
    double tolerance = 12,
    bool contiguous = true,
    bool sampleAll = false,
  }) {}

  /// Démarre un remplissage interactif : la prévisualisation est appliquée
  /// immédiatement, puis recalculée à chaque mise à jour de tolérance depuis
  /// le calque d'origine. Une seule entrée d'historique est créée à la fin.
  void beginFloodFill({
    required double x,
    required double y,
    double tolerance = 0,
    bool contiguous = true,
    bool sampleAll = false,
  }) {}

  /// Met à jour la tolérance et la prévisualisation du remplissage en cours.
  void updateFloodFill(double tolerance) {}

  /// Valide le remplissage interactif en cours.
  void endFloodFill(double tolerance) {}

  /// Annule le remplissage interactif et restaure le calque d'origine.
  void cancelFloodFill() {}

  void applyCrop({
    required double x,
    required double y,
    required double width,
    required double height,
    double angleDegrees = 0,
  }) {}
  void clearCrop() {}

  /// Rogne le calque sélectionné via un masque rectangulaire, sans modifier
  /// les dimensions du document.
  void cropLayers({
    required double x,
    required double y,
    required double width,
    required double height,
  }) {}

  void setLayerTransform(String id, LayerTransform transform) {}

  /// Démarre un déplacement interactif (un seul geste d'historique).
  void beginLayerTransform(String id) {}

  /// Démarre un déplacement groupé de plusieurs calques (même geste et même
  /// entrée d'historique).
  void beginLayersTransform(Iterable<String> ids) {
    final list = ids.toList();
    if (list.isEmpty) return;
    beginLayerTransform(list.first);
  }

  /// Met à jour le déplacement cumulé depuis le début du geste (pixels
  /// affichés) ; `dx`/`dy` sont cumulés, pas incrémentaux.
  void updateLayerTransform(String id, double dx, double dy) {}

  /// Termine le déplacement interactif.
  void endLayerTransform() {}

  /// Annule le déplacement interactif et restaure la transformation initiale.
  void cancelLayerTransform() {}
  void translateLayer(String id, double dx, double dy) {}
  void flipLayer(String id, {required bool horizontal}) {}
  void rotateLayer(String id, double degrees) {}
  void resetLayerTransform(String id) {}

  // --- déformation par grille 3×3 ----------------------------------------
  /// Démarre (ou poursuit) une déformation par grille 3×3 du calque raster.
  void beginLayerWarp(String layerId) {}

  /// Met à jour l'aperçu de la grille : neuf points document ligne par ligne
  /// (haut-gauche → bas-droite).
  void updateLayerWarp(String layerId, List<Offset> points) {}

  /// Termine le glissement courant sans valider : la grille reste active.
  void endLayerWarpDrag() {}

  /// Valide la déformation en cours en une seule entrée d'historique.
  void commitLayerWarp() {}

  /// Annule la déformation en cours et restaure le calque d'origine.
  void cancelLayerWarp() {}

  /// Exécute une action déclarée par un descripteur d'outil (inverser la
  /// sélection, miroir, réinitialiser le canevas…).
  void runToolAction(String ownerId, String controlId) {}

  // --- vecteur, texte et styles de calque (M7) ----------------------------
  /// Ajoute un calque vectoriel (forme ou tracé) au-dessus du calque
  /// sélectionné et le sélectionne.
  void addVectorLayer(VectorData data, {String? name}) {}

  /// Applique un remplissage (couleur unie ou dégradé local) au calque.
  void setVectorFill(String layerId, FillData? fill) {}

  /// Applique un contour (couleur unie ou dégradé local) au calque.
  void setVectorStroke(String layerId, PathStrokeData? stroke) {}

  /// Ajoute une forme (coordonnées document) comme sous-tracé d'un calque.
  ///
  /// Les dégradés éventuels de [fill]/[stroke] sont exprimés dans le repère
  /// document et convertis dans le repère local du calque par le cœur.
  void appendShapeToVectorLayer(
    String layerId,
    ShapeGeometryData shape, {
    FillData? fill,
    PathStrokeData? stroke,
  }) {}

  /// Démarre une édition de nœuds coalescée (une seule entrée d'historique).
  void beginNodeEdit(String layerId) {}

  /// Met à jour le glissement de nœud/poignée en cours (coordonnées locales).
  void updateNodeDrag(
    String layerId,
    int subpath,
    int node,
    String part,
    double x,
    double y,
  ) {}

  /// Termine l'édition de nœuds en cours.
  void endNodeEdit() {}

  /// Annule l'édition de nœuds en cours sans historique.
  void cancelNodeEdit() {}

  /// Supprime un nœud d'un calque vectoriel.
  void deleteNode(String layerId, int subpath, int node) {}

  /// Insère un nœud au milieu du segment qui suit [node].
  void insertNode(String layerId, int subpath, int node) {}

  /// Bascule un nœud entre lisse et angulaire.
  void setNodeSmooth(String layerId, int subpath, int node) {}

  ShapeFillGradientData? _shapeFillGradient;
  ShapeFillGradientData? _shapeStrokeGradient;
  bool _shapeGradientOverlayVisible = false;
  int _shapeGradientSelectedStop = 0;

  /// Vrai quand la prévisualisation canvas du dégradé de remplissage doit
  /// être visible (popup couleur affiché en mode dégradé).
  bool get shapeGradientOverlayVisible => _shapeGradientOverlayVisible;

  void setShapeGradientOverlayVisible(bool visible) {
    if (_shapeGradientOverlayVisible == visible) return;
    _shapeGradientOverlayVisible = visible;
    notifyListeners();
  }

  /// Index de la puce de dégradé sélectionnée dans le sélecteur de couleur.
  int get shapeGradientSelectedStop => _shapeGradientSelectedStop;

  void setShapeGradientSelectedStop(int index) {
    final next = index < 0 ? 0 : index;
    if (_shapeGradientSelectedStop == next) return;
    _shapeGradientSelectedStop = next;
    notifyListeners();
  }

  ShapeFillGradientData? get shapeStrokeGradient => _shapeStrokeGradient;

  void clearShapeStrokeGradient() {
    _shapeStrokeGradient = null;
  }

  String _shapeGradientOverlayTarget = 'fill';

  /// Cible du dégradé visualisé sur le canvas (`fill` ou `stroke`).
  String get shapeGradientOverlayTarget => _shapeGradientOverlayTarget;

  void setShapeGradientOverlayTarget(String target) {
    if (_shapeGradientOverlayTarget == target) return;
    _shapeGradientOverlayTarget = target;
    notifyListeners();
  }

  /// Active ou met à jour le dégradé de contour de l'outil Forme et l'applique
  /// au trait du calque vecteur actif s'il existe.
  void setShapeStrokeGradient(ShapeFillGradientData? gradient) {
    _shapeStrokeGradient = gradient;
    if (gradient != null) _applyShapeStrokeGradient(gradient);
    notifyListeners();
  }

  void _applyShapeStrokeGradient(
    ShapeFillGradientData gradient, {
    double? width,
    int? colorArgb,
  }) {
    final layer = selectedLayer;
    if (layer == null ||
        layer.kind != LayerKind.vector ||
        layer.vector == null) {
      return;
    }
    final data = layer.vector!;
    final existing = data.stroke;
    if (existing == null && (width == null || width <= 0)) return;
    final strokeWidth = width ?? existing!.width;
    if (strokeWidth <= 0) return;
    final bounds = vectorDataBounds(data);
    final stroke = PathStrokeData(
      colorArgb: colorArgb ?? existing?.colorArgb ?? 0xFFF2E6D8,
      width: strokeWidth,
      cap: existing?.cap ?? 'round',
      join: existing?.join ?? 'round',
      dash: existing?.dash ?? const [],
      gradient: gradient.toFillData(bounds),
    );
    setVectorStroke(layer.id, stroke);
  }

  /// Réapplique le dégradé de contour actif après un changement d'épaisseur.
  void applyShapeStrokeGradientWithWidth(double width, {int? colorArgb}) {
    final gradient = _shapeStrokeGradient;
    if (gradient == null || width <= 0) return;
    _applyShapeStrokeGradient(gradient, width: width, colorArgb: colorArgb);
  }

  /// Dégradé actif de l'outil Forme (remplissage des nouvelles formes et du
  /// calque vecteur sélectionné), ou `null` pour une couleur unie.
  ShapeFillGradientData? get shapeFillGradient => _shapeFillGradient;

  /// Efface le dégradé de l'outil Forme (retour à une couleur unie).
  void clearShapeFillGradient() {
    _shapeFillGradient = null;
  }

  /// Active ou met à jour le remplissage dégradé de l'outil Forme et l'applique
  /// au calque vecteur actif s'il y en a un.
  void setShapeFillGradient(ShapeFillGradientData? gradient) {
    _shapeFillGradient = gradient;
    if (gradient != null) {
      final layer = selectedLayer;
      if (layer != null &&
          layer.kind == LayerKind.vector &&
          layer.vector != null) {
        final data = layer.vector!;
        setVectorFill(layer.id, gradient.toFillData(vectorDataBounds(data)));
      }
    }
    notifyListeners();
  }

  /// Applique une opération booléenne entre deux calques vectoriels : le
  /// calque `baseId` reçoit le résultat, `otherId` est retiré.
  void booleanVectorLayers(String baseId, String otherId, String operation) {}

  /// Ajoute un calque texte et le sélectionne.
  void addTextLayer(TextData data) {}

  /// Met à jour le contenu et/ou le style d'un calque texte.
  void updateTextLayer(String id, TextData data) {}

  /// Convertit un calque texte en calque vectoriel (contour des glyphes).
  void convertTextToVector(String id) {}

  /// Définit ou efface le style non destructif d'un calque.
  void setLayerStyle(String id, LayerStyleData? style) {}

  // --- actions automatiques classiques (M8) -------------------------------
  /// Dernier message d'erreur affichable par une action automatique, ou `null`.
  String? get lastErrorMessage => null;

  /// Amélioration automatique (AIM-03) : réglages M5 non destructifs en une
  /// seule entrée d'historique. Renvoie `false` si l'action est refusée.
  Future<bool> autoEnhance({
    double strength = 0.7,
    bool preserveTone = true,
  }) async => false;

  /// Suppression de fond automatique (AIM-02) : masque doux éditable sur le
  /// calque raster cible (`layerId` nul = calque sélectionné).
  Future<bool> removeBackground({
    String? layerId,
    double tolerance = 0.1,
    bool edgeRefine = true,
    double feather = 1,
    bool sampleAll = false,
  }) async => false;

  /// Recadrage et redressement automatiques (AIM-05) non destructifs.
  /// `angleDegrees` nul détecte l'horizon automatiquement.
  Future<bool> autoCrop({
    double? angleDegrees,
    bool autoCrop = true,
    String ratio = 'Libre',
  }) async => false;

  /// Super-résolution classique (AIM-01) du document courant.
  Future<bool> superResolution({
    double factor = 2,
    bool denoise = true,
    bool face = true,
    String engine = 'Local (recommandé)',
  }) async => false;

  // --- effets non destructifs (M8) ----------------------------------------
  /// Ajoute un effet du catalogue à la pile d'un calque. Les contrôles de
  /// l'instance sont exposés sous le propriétaire `effect:<instanceId>`.
  void addEffect(String layerId, String effectId) {}

  /// Retire une instance d'effet de la pile d'un calque.
  void removeEffect(String layerId, String instanceId) {}

  /// Active ou désactive une instance d'effet sans la retirer.
  void toggleEffect(String layerId, String instanceId) {}

  /// Déplace une instance d'effet dans la pile (`delta` négatif = monter).
  void moveEffect(String layerId, String instanceId, int delta) {}

  /// Rastérise (aplatit) la pile d'effets d'un calque de façon annulable.
  void rasterizeEffects(String layerId) {}
}

/// Description d'un démarrage refusé (strict GPU zéro-copie).
class StartupFailure {
  const StartupFailure({
    required this.title,
    required this.message,
    required this.reason,
    this.detail,
  });

  /// Titre court affiché sur l'écran bloquant.
  final String title;

  /// Explication principale destinée à l'utilisateur.
  final String message;

  /// Raison synthétique stable (diagnostics, journal).
  final String reason;

  /// Détail technique optionnel (diagnostics renderer/plugin, exception).
  final String? detail;

  @override
  String toString() =>
      'StartupFailure($reason${detail == null ? '' : ' : $detail'})';
}

/// Diagnostic du moteur de rendu exposé à l'interface et aux tests (M9).
///
/// Le CPU reste la vérité de l'export et du document ; `activeBackend == 'gpu'`
/// signifie uniquement que le viewport interactif utilise le chemin GPU.
class RendererDiagnostics {
  const RendererDiagnostics({
    this.activeBackend = 'cpu',
    this.preference = 'auto',
    this.gpuFeatureEnabled = false,
    this.gpuPlatformSupported = false,
    this.gpuAvailable = false,
    this.gpuAttempted = false,
    this.fallbackActive = false,
    this.fallbackReason,
    this.adapterName,
    this.deviceBackend,
    this.maxTextureDimension2D = 0,
    this.supportsCompute = false,
    this.supportsExternalSurface = false,
    this.zeroCopyAvailable = false,
  });

  /// Backend actif : `cpu`, `gpu` ou `null`.
  final String activeBackend;

  /// Préférence résolue : `auto`, `cpu` ou `gpu`.
  final String preference;

  /// La feature Cargo `gpu` est compilée dans la bibliothèque native.
  final bool gpuFeatureEnabled;

  /// La plateforme cible supporte un backend GPU natif.
  final bool gpuPlatformSupported;

  /// Un renderer GPU est initialisé et actif.
  final bool gpuAvailable;

  /// Une tentative d'initialisation GPU a été effectuée.
  final bool gpuAttempted;

  /// Le CPU est actif alors que le GPU était demandé ou attendu.
  final bool fallbackActive;

  /// Raison stable du repli ou de l'indisponibilité GPU.
  final String? fallbackReason;

  /// Adaptateur GPU (diagnostic).
  final String? adapterName;

  /// Backend graphique (`metal`, `vulkan`…).
  final String? deviceBackend;

  /// Dimension maximale de texture 2D (`0` si inconnue).
  final int maxTextureDimension2D;

  /// Passe compute disponible.
  final bool supportsCompute;

  /// Surface externe zéro-copie (Android) disponible.
  final bool supportsExternalSurface;

  /// Chemin zéro-copie Android activé sur cette plateforme.
  final bool zeroCopyAvailable;

  /// Vrai si le viewport est rendu par le GPU.
  bool get isGpu => activeBackend == 'gpu';

  /// Résumé court et affichable dans les préférences/diagnostics.
  String get summary {
    if (isGpu) {
      final device = deviceBackend ?? adapterName;
      return device == null
          ? 'GPU (viewport) · CPU (export)'
          : 'GPU $device (viewport) · CPU (export)';
    }
    if (fallbackActive && fallbackReason != null) {
      return 'CPU · repli GPU ($fallbackReason)';
    }
    if (preference == 'cpu') return 'CPU (forcé) · CPU (export)';
    return 'CPU · CPU (export)';
  }
}

/// Point flottant en coordonnées document.
class CanvasPoint {
  const CanvasPoint(this.x, this.y);
  final double x;
  final double y;
}

/// Résumé de la sélection active exposé par le cœur.
class SelectionSummary {
  const SelectionSummary({
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    required this.coverage,
    this.outlines = const [],
  });

  final double x;
  final double y;
  final double width;
  final double height;
  final double coverage;

  /// Contours fermés de la sélection (un polygone par contour), fidèles à la
  /// forme réelle (union, soustraction, trous). Vide pour les résumés sans
  /// contours : le tracé retombe alors sur la boîte englobante.
  final List<List<CanvasPoint>> outlines;
}

/// Recadrage non destructif actif (coordonnées source).
class CropState {
  const CropState({
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    required this.angleDegrees,
  });

  final double x;
  final double y;
  final int width;
  final int height;
  final double angleDegrees;
}

/// Frame RGBA8 sRGB non prémultiplié fournie par le cœur.
class CanvasFrame {
  const CanvasFrame({
    required this.width,
    required this.height,
    required this.pixels,
    required this.revision,
    this.viewport,
    this.updatedRegion,
  });

  final int width;
  final int height;
  final Uint8List pixels;
  final int revision;

  /// Région (en pixels de cette frame) mise à jour par un patch ; `null` pour
  /// une frame complète. Pour un patch, `pixels` ne contient que les pixels
  /// de cette région (largeur × hauteur × 4), sans reconstruction plein cadre.
  final Rect? updatedRegion;

  /// Fenêtre document réellement demandée pour cette frame (M6.2), afin de
  /// l'afficher à sa place exacte même si la vue a bougé entre-temps.
  final CanvasViewportRequest? viewport;

  /// Vrai si la frame contient des pixels exploitables (frame complète ou
  /// patch dont la taille correspond exactement à [updatedRegion]).
  bool get isValid {
    if (width <= 0 || height <= 0) return false;
    final region = updatedRegion;
    if (region == null) return pixels.length == width * height * 4;
    final regionWidth = region.width.round();
    final regionHeight = region.height.round();
    return regionWidth > 0 &&
        regionHeight > 0 &&
        pixels.length == regionWidth * regionHeight * 4;
  }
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

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is CanvasViewportRequest &&
          x == other.x &&
          y == other.y &&
          width == other.width &&
          height == other.height &&
          outWidth == other.outWidth &&
          outHeight == other.outHeight;

  @override
  int get hashCode => Object.hash(x, y, width, height, outWidth, outHeight);
}

/// Histogramme 256 classes par canal (M5).
class HistogramData {
  const HistogramData({
    required this.red,
    required this.green,
    required this.blue,
    required this.luma,
  });

  final List<int> red;
  final List<int> green;
  final List<int> blue;
  final List<int> luma;

  bool get isValid =>
      red.length == 256 &&
      green.length == 256 &&
      blue.length == 256 &&
      luma.length == 256;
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

/// Résultat binaire d'un export réel (M6).
class ExportArtifact {
  const ExportArtifact({
    required this.bytes,
    required this.fileName,
    required this.mimeType,
    required this.message,
    required this.width,
    required this.height,
  });

  final Uint8List bytes;
  final String fileName;
  final String mimeType;
  final String message;
  final int width;
  final int height;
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
