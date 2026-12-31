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
/// Contrat pur de session côté interface.
///
/// Implémenté par [PixelitySessionBase] (valeurs par défaut et état partagé),
/// dont héritent `FfiSession` (cœur Rust) et les doubles de test. Aucun état
/// métier ni comportement par défaut n'est porté par ce contrat.
abstract class PixelitySession extends ChangeNotifier {
  /// Notifications de frames du viewport (découplées de l'état UI).
  Listenable get canvasFrameListenable;

  /// Notifications d'état intermédiaire pendant un geste interactif (trait,
  /// gomme, retouche ou transformation live) sans reconstruction de l'écran.
  Listenable get liveStateListenable;

  // --- document -----------------------------------------------------------
  PixelityDocument? get document;

  List<PixelityLayer> get layers;

  PixelityLayer? get selectedLayer;

  /// Vrai quand l'utilisateur a explicitement désélectionné tous les calques.
  bool get layerSelectionCleared;

  /// Réinitialise l'état « aucun calque sélectionné » après une sélection
  /// explicite (utilisé aussi par les sessions adossées au cœur).
  void markLayerSelectionSelected();

  /// Désélectionne tous les calques.
  void clearLayerSelection();

  /// Identifiants des calques actuellement sélectionnés. La sélection simple
  /// contient le calque principal ; l'outil de sélection de calque peut en
  /// sélectionner plusieurs au lasso rectangulaire.
  Set<String> get selectedLayerIds;

  /// Efface la sélection multiple (retour à la sélection simple).
  void clearLayerSelectionGroup();

  /// Sélectionne un ensemble de calques. Le calque principal reste celui
  /// demandé, sinon le calque déjà sélectionné s'il en fait partie, sinon le
  /// premier de l'ensemble.
  void selectLayers(Iterable<String> ids, {String? primary});

  /// Identifiants des calques enfants d'un groupe (descendants par
  /// profondeur). Par défaut seuls les calques de contenu sont retournés :
  /// un groupe n'est jamais une cible d'outil.
  Set<String> descendantLayerIds(String groupId, {bool includeGroups = false});

  /// Sélectionne « normalement » tous les calques enfants d'un groupe :
  /// le groupe n'est pas la cible, ce sont ses enfants qui sont sélectionnés
  /// et modifiables par les outils.
  void selectGroupChildren(String groupId);

  /// Nombre de calques sélectionnés (0 ou 1 avec la sélection simple, ou
  /// davantage après un lasso de calques ou la sélection d'un groupe).
  int get selectedLayerCount;

  /// Vrai si exactement un calque de contenu peut être rogné.
  bool get canCropSelectedLayer;

  List<RecentDocument> get recents;

  void createDocument(NewDocumentSpec spec);

  /// Crée un document et attend que l'état de session soit publié.
  Future<void> createDocumentAsync(NewDocumentSpec spec);

  void openRecent(RecentDocument recent);

  /// Ouvre un document récent et attend que l'état de session soit publié.
  ///
  /// Un récent enregistré est relu depuis son emplacement système ; un récent
  /// temporaire est restauré depuis le stockage interne.
  Future<void> openRecentAsync(RecentDocument recent);

  /// Associe le document courant à un emplacement système (`null` pour un
  /// projet temporaire non enregistré) et met à jour les récents.
  Future<void> setDocumentLocation(String? location);

  /// Renomme le document courant et son entrée récente.
  Future<void> renameDocument(String name);

  /// Ferme le document courant et supprime son entrée récente s'il est
  /// temporaire.
  Future<void> discardDocument();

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

  /// Change l'opacité de remplissage d'un calque.
  void setLayerFillOpacity(String id, double value);

  /// Active ou désactive l'écrêtage d'un calque au calque inférieur.
  void setLayerClipping(String id, bool clipping);

  /// Remplace les paramètres du masque bitmap d'un calque.
  void setLayerMaskSettings(
    String id, {
    double density,
    double feather,
    bool inverted,
    bool linked,
    bool disabled,
  });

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
  Future<Uint8List?> layerThumbnail(String layerId, {int size = 128});

  /// Vignette PNG carrée d'un projet récent (archive réelle en cache ou état
  /// courant). Nul pour un récent de démonstration sans archive.
  Future<Uint8List?> recentThumbnail(String name, {int size = 128});

  // --- descripteurs -------------------------------------------------------
  num numberValue(String ownerId, ControlSpec control);

  String choiceValue(String ownerId, ControlSpec control);

  void setNumber(String ownerId, String controlId, num value);

  void setChoice(String ownerId, String controlId, String value);

  void resetOwner(String ownerId);

  /// Applique atomiquement des dérogations de contrôles à [ownerId].
  ///
  /// Les identifiants de [remove] sont supprimés d'abord, puis [numbers] et
  /// [choices] sont écrits. Les contrôles non mentionnés sont conservés : les
  /// éditeurs PSD structurés (courbes à points variables) peuvent ainsi retirer
  /// les clés obsolètes sans réinitialiser les contrôles standard.
  void setControls(
    String ownerId, {
    Map<String, num> numbers = const {},
    Map<String, String> choices = const {},
    Iterable<String> remove = const [],
  });

  /// Supprime une dérogation ciblée sans toucher aux autres contrôles.
  void removeControl(String ownerId, String controlId);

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
  });

  /// Vrai si l'aperçu contourne les réglages (comparaison avant/après M5).
  bool get previewBypass;

  /// Active ou désactive le contournement des réglages (avant/après).
  void setPreviewBypass(bool enabled);

  /// Change le profil colorimétrique du document (M5).
  void setDocumentProfile(String profile);

  /// Calcule l'histogramme de l'image composée (M5), nul si indisponible.
  Future<HistogramData?> computeHistogram();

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
  /// Encode réellement le document dans le format demandé (M6).
  Future<ExportArtifact?> exportDocumentFile(ExportSettings settings);

  /// Sérialise le document courant au format natif `.pixelity` (M6).
  Future<Uint8List?> saveNativeDocument();

  /// Ouvre des octets bruts : conteneur `.pixelity` (ou `.imgn` legacy converti),
  /// PSD (convertisseur P3), SVG ou image (JPEG/PNG/WebP/TIFF/HEIC).
  ///
  /// [allowPsdDestructive] autorise les conversions destructives d'un PSD en
  /// politique de compatibilité visuelle après confirmation utilisateur.
  Future<bool> openDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
    bool allowPsdDestructive = true,
  });

  /// Analyse un PSD sans modifier la session et retourne son rapport d'import.
  Future<PsdImportReport?> inspectPsdImport(
    Uint8List bytes, {
    required String name,
    String policy = 'visual',
  });

  /// Importe explicitement un PSD avec la politique demandée.
  Future<PsdImportReport?> importPsdDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
    String policy = 'visual',
    bool allowDestructive = false,
  });

  /// Dernier rapport d'import PSD produit dans la session, s'il existe.
  PsdImportReport? get lastImportReport;

  /// Importe un fichier dans le document courant : image (JPEG, PNG…) en
  /// calque pixel, SVG en calque vectoriel. Retourne `false` si le format
  /// n'est pas pris en charge ou sans document ouvert.
  Future<bool> importLayerBytes(Uint8List bytes, {required String name});

  /// Configure le répertoire de stockage et d'autosave (M6).
  Future<void> configureStorage(String directory);

  /// Reprend l'autosave WAL s'il existe (M6).
  Future<bool> recoverAutosave();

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
  bool get usesRustCore;

  /// Diagnostic du moteur de rendu (M9) : backend actif (CPU/GPU), repli
  /// automatique, raison et capacités. Par défaut, CPU sans GPU compilé.
  RendererDiagnostics get rendererDiagnostics;

  /// Vrai si le viewport est rendu par le backend GPU actif.
  bool get usesGpuRenderer;

  /// Vrai si la session exige le chemin GPU zéro-copie direct et interdit
  /// tout repli readback/CPU pour le viewport (mode strict Android).
  ///
  /// Faux sur les hôtes de test et les plateformes desktop, où le transport
  /// readback reste autorisé.
  bool get requiresDirectViewport;

  /// Vrai si la session peut présenter le viewport sur une surface native
  /// zéro-copie (GPU Android avec surface attachée).
  bool get supportsDirectViewport;

  /// Échec de démarrage bloquant, non nul quand la session n'a pas pu être
  /// ouverte dans les conditions requises (GPU/zéro-copie indisponibles).
  /// L'application affiche alors un écran d'erreur dédié et ne doit jamais
  /// utiliser cette session comme repli fonctionnel.
  StartupFailure? get startupFailure;

  /// Dernière frame composée par le cœur (M3), nulle pour le double local ou
  /// tant que la première frame n'est pas arrivée.
  CanvasFrame? get canvasFrame;

  /// Demande une frame du canevas au cœur.
  ///
  /// Sans effet pour le double local (`MockSession`), qui continue d'afficher
  /// l'illustration procédurale.
  Future<void> requestViewport(CanvasViewportRequest request);

  /// Attache une surface native zéro-copie au renderer de la session.
  ///
  /// Retourne `false` si indisponible ou non GPU (hors mode strict, le canevas
  /// conserve alors le transport readback).
  Future<bool> attachViewportSurface({
    required int surfaceId,
    required int width,
    required int height,
  });

  /// Reconfigure la surface native attachée après un redimensionnement.
  Future<bool> resizeViewportSurface({required int width, required int height});

  /// Détache la surface native zéro-copie.
  Future<void> detachViewportSurface();

  /// Présente directement une frame sur la surface native si possible.
  ///
  /// Retourne `true` si la frame a été écrite et présentée sans readback ;
  /// `false` demande le repli [requestViewport] hors mode strict.
  Future<bool> presentViewport(CanvasViewportRequest request);

  // --- outils M4 (sélection, peinture, recadrage, transformation) ---------
  /// Révision de contenu du cœur (change à chaque rendu invalidé, y compris
  /// pendant un geste sans nouvelle entrée d'historique).
  int get contentRevision;

  /// Sélection active (bornes et couverture), nulle s'il n'y en a pas.
  SelectionSummary? get selection;

  /// Vrai si une sélection active existe.
  bool get hasSelection;

  /// Recadrage non destructif actif, s'il y en a un.
  CropState? get crop;

  void selectRectangle({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  });

  void selectEllipse({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  });

  void selectLasso({
    required List<CanvasPoint> points,
    double smooth = 0,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  });

  void selectPolygon({
    required List<CanvasPoint> points,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  });

  void magicWand({
    required double x,
    required double y,
    double tolerance = 15,
    bool contiguous = true,
    bool sampleAll = false,
    double feather = 0,
    String mode = 'Nouveau',
  });

  void colorRangeSelect({
    required double x,
    required double y,
    double range = 30,
    double smoothness = 20,
    bool sampleAll = false,
    String mode = 'Nouveau',
  });

  /// Démarre une sélection par couleur interactive : la forme est calculée et
  /// prévisualisée immédiatement, puis recalculée à chaque mise à jour de
  /// tolérance. Aucune entrée d'historique n'est créée avant la validation.
  void beginColorSelection({
    required double x,
    required double y,
    double tolerance = 0,
    String mode = 'Nouveau',
  });

  /// Met à jour la tolérance et la prévisualisation de la sélection couleur.
  void updateColorSelection(double tolerance);

  /// Valide la sélection couleur en cours (une seule entrée d'historique).
  void endColorSelection(double tolerance);

  /// Annule la prévisualisation de sélection couleur et restaure la sélection
  /// précédente.
  void cancelColorSelection();

  void invertSelection();

  void featherSelection(double radius);

  void growSelection(int radius);

  void shrinkSelection(int radius);

  void clearSelection();

  void maskFromSelection(String layerId);

  void beginStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  });

  void updateStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  });

  void endStroke();

  void cancelStroke();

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
  });

  /// Démarre un remplissage interactif : la prévisualisation est appliquée
  /// immédiatement, puis recalculée à chaque mise à jour de tolérance depuis
  /// le calque d'origine. Une seule entrée d'historique est créée à la fin.
  void beginFloodFill({
    required double x,
    required double y,
    double tolerance = 0,
    bool contiguous = true,
    bool sampleAll = false,
  });

  /// Met à jour la tolérance et la prévisualisation du remplissage en cours.
  void updateFloodFill(double tolerance);

  /// Valide le remplissage interactif en cours.
  void endFloodFill(double tolerance);

  /// Annule le remplissage interactif et restaure le calque d'origine.
  void cancelFloodFill();

  void applyCrop({
    required double x,
    required double y,
    required double width,
    required double height,
    double angleDegrees = 0,
  });

  void clearCrop();

  /// Redimensionne le canevas du document courant sans mettre à l'échelle les
  /// calques.
  void resizeCanvas({required int width, required int height});

  /// Rogne le calque sélectionné via un masque rectangulaire, sans modifier
  /// les dimensions du document.
  void cropLayers({
    required double x,
    required double y,
    required double width,
    required double height,
  });

  void setLayerTransform(String id, LayerTransform transform);

  /// Applique en une seule transaction les transformations de plusieurs
  /// calques (sélection multiple ou groupe).
  void setLayersTransform(Map<String, LayerTransform> transforms);

  /// Démarre le redimensionnement interactif de la boîte d'un calque texte.
  void beginTextFrameResize(String id);

  /// Met à jour la boîte texte pendant le geste de redimensionnement.
  void updateTextFrameResize(
    String id, {
    required double x,
    required double y,
    required double width,
    required double height,
  });

  /// Termine le redimensionnement interactif de la boîte texte.
  void endTextFrameResize();

  /// Annule le redimensionnement interactif de la boîte texte.
  void cancelTextFrameResize();

  /// Démarre un déplacement interactif (un seul geste d'historique).
  void beginLayerTransform(String id);

  /// Démarre un déplacement groupé de plusieurs calques (même geste et même
  /// entrée d'historique).
  void beginLayersTransform(Iterable<String> ids);

  /// Met à jour le déplacement cumulé depuis le début du geste (pixels
  /// affichés) ; `dx`/`dy` sont cumulés, pas incrémentaux.
  void updateLayerTransform(String id, double dx, double dy);

  /// Termine le déplacement interactif.
  void endLayerTransform();

  /// Annule le déplacement interactif et restaure la transformation initiale.
  void cancelLayerTransform();

  void translateLayer(String id, double dx, double dy);

  void flipLayer(String id, {required bool horizontal});

  void rotateLayer(String id, double degrees);

  void resetLayerTransform(String id);

  // --- déformation par grille 3×3 ----------------------------------------
  /// Démarre (ou poursuit) une déformation par grille 3×3 du calque raster.
  void beginLayerWarp(String layerId);

  /// Met à jour l'aperçu de la grille : neuf points document ligne par ligne
  /// (haut-gauche → bas-droite).
  void updateLayerWarp(String layerId, List<Offset> points);

  /// Termine le glissement courant sans valider : la grille reste active.
  void endLayerWarpDrag();

  /// Valide la déformation en cours en une seule entrée d'historique.
  void commitLayerWarp();

  /// Annule la déformation en cours et restaure le calque d'origine.
  void cancelLayerWarp();

  /// Exécute une action déclarée par un descripteur d'outil (inverser la
  /// sélection, miroir, réinitialiser le canevas…).
  void runToolAction(String ownerId, String controlId);

  // --- vecteur, texte et styles de calque (M7) ----------------------------
  /// Ajoute un calque vectoriel (forme ou tracé) au-dessus du calque
  /// sélectionné et le sélectionne.
  void addVectorLayer(VectorData data, {String? name});

  /// Applique un remplissage (couleur unie ou dégradé local) au calque.
  void setVectorFill(String layerId, FillData? fill);

  /// Applique un contour (couleur unie ou dégradé local) au calque.
  void setVectorStroke(String layerId, PathStrokeData? stroke);

  /// Ajoute une forme (coordonnées document) comme sous-tracé d'un calque.
  ///
  /// Les dégradés éventuels de [fill]/[stroke] sont exprimés dans le repère
  /// document et convertis dans le repère local du calque par le cœur.
  void appendShapeToVectorLayer(
    String layerId,
    ShapeGeometryData shape, {
    FillData? fill,
    PathStrokeData? stroke,
  });

  /// Démarre une édition de nœuds coalescée (une seule entrée d'historique).
  void beginNodeEdit(String layerId);

  /// Met à jour le glissement de nœud/poignée en cours (coordonnées locales).
  void updateNodeDrag(
    String layerId,
    int subpath,
    int node,
    String part,
    double x,
    double y,
  );

  /// Termine l'édition de nœuds en cours.
  void endNodeEdit();

  /// Annule l'édition de nœuds en cours sans historique.
  void cancelNodeEdit();

  /// Supprime un nœud d'un calque vectoriel.
  void deleteNode(String layerId, int subpath, int node);

  /// Insère un nœud au milieu du segment qui suit [node].
  void insertNode(String layerId, int subpath, int node);

  /// Fait tourner un nœud entre coin, lisse symétrique et poignées
  /// indépendantes.
  void setNodeSmooth(String layerId, int subpath, int node);

  /// Positionne précisément l'ancre d'un nœud en coordonnées locales du
  /// calque.
  void setNodePosition(
    String layerId,
    int subpath,
    int node,
    double x,
    double y,
  );

  /// Convertit un coin droit en arrondi (deux nœuds tangents) avec le rayon
  /// donné en pixels locaux.
  void roundNodeCorner(String layerId, int subpath, int node, double radius);

  /// Vrai quand la prévisualisation canvas du dégradé de remplissage doit
  /// être visible (popup couleur affiché en mode dégradé).
  bool get shapeGradientOverlayVisible;

  void setShapeGradientOverlayVisible(bool visible);

  /// Index de la puce de dégradé sélectionnée dans le sélecteur de couleur.
  int get shapeGradientSelectedStop;

  void setShapeGradientSelectedStop(int index);

  ShapeFillGradientData? get shapeStrokeGradient;

  void clearShapeStrokeGradient();

  /// Cible du dégradé visualisé sur le canvas (`fill` ou `stroke`).
  String get shapeGradientOverlayTarget;

  void setShapeGradientOverlayTarget(String target);

  /// Active ou met à jour le dégradé de contour de l'outil Forme et l'applique
  /// au trait du calque vecteur actif s'il existe.
  void setShapeStrokeGradient(ShapeFillGradientData? gradient);

  /// Réapplique le dégradé de contour actif après un changement d'épaisseur.
  void applyShapeStrokeGradientWithWidth(double width, {int? colorArgb});

  /// Dégradé actif de l'outil Forme (remplissage des nouvelles formes et du
  /// calque vecteur sélectionné), ou `null` pour une couleur unie.
  ShapeFillGradientData? get shapeFillGradient;

  /// Efface le dégradé de l'outil Forme (retour à une couleur unie).
  void clearShapeFillGradient();

  /// Active ou met à jour le remplissage dégradé de l'outil Forme et l'applique
  /// au calque vecteur actif s'il y en a un.
  void setShapeFillGradient(ShapeFillGradientData? gradient);

  /// Dégradé actif de l'outil Plume (tracés créés et calque vecteur
  /// sélectionné), ou `null` pour une couleur unie.
  ShapeFillGradientData? get penFillGradient;

  /// Efface le dégradé de remplissage de l'outil Plume.
  void clearPenFillGradient();

  /// Active ou met à jour le remplissage dégradé de l'outil Plume et
  /// l'applique au calque vecteur actif s'il y en a un.
  void setPenFillGradient(ShapeFillGradientData? gradient);

  ShapeFillGradientData? get penStrokeGradient;

  void clearPenStrokeGradient();

  /// Active ou met à jour le dégradé de contour de l'outil Plume et l'applique
  /// au trait du calque vecteur actif s'il existe.
  void setPenStrokeGradient(ShapeFillGradientData? gradient);

  /// Réapplique le dégradé de contour de la Plume après un changement
  /// d'épaisseur.
  void applyPenStrokeGradientWithWidth(double width, {int? colorArgb});

  /// Applique une opération booléenne entre deux calques vectoriels : le
  /// calque `baseId` reçoit le résultat, `otherId` est retiré.
  void booleanVectorLayers(String baseId, String otherId, String operation);

  /// Ajoute un calque texte et le sélectionne.
  void addTextLayer(TextData data);

  /// Met à jour le contenu et/ou le style d'un calque texte.
  void updateTextLayer(String id, TextData data);

  /// Convertit un calque texte en calque vectoriel (contour des glyphes).
  void convertTextToVector(String id);

  /// Convertit des calques non Pixel en calques Pixel (« Tramer »).
  void tramerLayers(Iterable<String> ids);

  /// Ajoute un calque de remplissage (couleur unie ou dégradé) avec un
  /// masque vectoriel optionnel.
  void addFillLayer(FillData fill, {VectorData? vectorMask, String? name});

  /// Définit ou efface le remplissage d'un calque `Fill`.
  void setLayerFill(String layerId, FillData? fill);

  /// Définit ou efface le masque vectoriel d'un calque.
  void setLayerVectorMask(String layerId, VectorData? mask);

  /// Définit ou efface le style non destructif d'un calque.
  void setLayerStyle(String id, LayerStyleData? style);

  // --- actions automatiques classiques (M8) -------------------------------
  /// Dernier message d'erreur affichable par une action automatique, ou `null`.
  String? get lastErrorMessage;

  /// Amélioration automatique (AIM-03) : réglages M5 non destructifs en une
  /// seule entrée d'historique. Renvoie `false` si l'action est refusée.
  Future<bool> autoEnhance({double strength = 0.7, bool preserveTone = true});

  /// Suppression de fond automatique (AIM-02) : masque doux éditable sur le
  /// calque raster cible (`layerId` nul = calque sélectionné).
  Future<bool> removeBackground({
    String? layerId,
    double tolerance = 0.1,
    bool edgeRefine = true,
    double feather = 1,
    bool sampleAll = false,
  });

  /// Recadrage et redressement automatiques (AIM-05) non destructifs.
  /// `angleDegrees` nul détecte l'horizon automatiquement.
  Future<bool> autoCrop({
    double? angleDegrees,
    bool autoCrop = true,
    String ratio = 'Libre',
  });

  /// Super-résolution classique (AIM-01) du document courant.
  Future<bool> superResolution({
    double factor = 2,
    bool denoise = true,
    bool face = true,
    String engine = 'Local (recommandé)',
  });

  // --- effets non destructifs (M8) ----------------------------------------
  /// Ajoute un effet du catalogue à la pile d'un calque. Les contrôles de
  /// l'instance sont exposés sous le propriétaire `effect:<instanceId>`.
  void addEffect(String layerId, String effectId);

  /// Retire une instance d'effet de la pile d'un calque.
  void removeEffect(String layerId, String instanceId);

  /// Active ou désactive une instance d'effet sans la retirer.
  void toggleEffect(String layerId, String instanceId);

  /// Déplace une instance d'effet dans la pile (`delta` négatif = monter).
  void moveEffect(String layerId, String instanceId, int delta);

  /// Rastérise (aplatit) la pile d'effets d'un calque de façon annulable.
  void rasterizeEffects(String layerId);
}

/// Implémentations par défaut et état partagé des sessions.
///
/// Regroupe les comportements neutres (no-op, valeurs par défaut) ainsi que
/// l'état métier commun aux implémentations : sélection multiple de calques et
/// dégradés de l'outil Forme.
abstract class PixelitySessionBase extends PixelitySession {
  /// Notifications de frames du viewport (découplées de l'état UI).
  @override
  Listenable get canvasFrameListenable => this;

  /// Notifications d'état intermédiaire pendant un geste interactif (trait,
  /// gomme, retouche ou transformation live) sans reconstruction de l'écran.
  @override
  Listenable get liveStateListenable => this;

  // --- document -----------------------------------------------------------
  @override
  PixelityDocument? get document;

  @override
  List<PixelityLayer> get layers;

  @override
  PixelityLayer? get selectedLayer;

  Set<String>? _selectedLayerGroup;

  bool _layersDeselected = false;

  /// Vrai quand l'utilisateur a explicitement désélectionné tous les calques.
  @override
  bool get layerSelectionCleared => _layersDeselected;

  /// Réinitialise l'état « aucun calque sélectionné » après une sélection
  /// explicite (utilisé aussi par les sessions adossées au cœur).
  @override
  void markLayerSelectionSelected() {
    _layersDeselected = false;
  }

  /// Désélectionne tous les calques.
  @override
  void clearLayerSelection() {
    _selectedLayerGroup = null;
    _layersDeselected = true;
    notifyListeners();
  }

  /// Identifiants des calques actuellement sélectionnés. La sélection simple
  /// contient le calque principal ; l'outil de sélection de calque peut en
  /// sélectionner plusieurs au lasso rectangulaire.
  @override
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
  @override
  void clearLayerSelectionGroup() {
    _selectedLayerGroup = null;
    _layersDeselected = false;
  }

  /// Sélectionne un ensemble de calques. Le calque principal reste celui
  /// demandé, sinon le calque déjà sélectionné s'il en fait partie, sinon le
  /// premier de l'ensemble.
  @override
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
  @override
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
  @override
  void selectGroupChildren(String groupId) {
    final all = descendantLayerIds(groupId);
    if (all.isEmpty) return;
    final currentLayers = layers;
    // Les calques masqués (directement ou via un groupe ancêtre) sont exclus
    // de la sélection de calques.
    final ids = <String>{
      for (final id in all)
        if (isLayerEffectivelyVisible(currentLayers, id)) id,
    };
    if (ids.isEmpty) {
      clearLayerSelection();
      return;
    }
    final byId = {for (final layer in currentLayers) layer.id: layer};
    final currentId = selectedLayer?.id;
    String? primary;
    if (currentId != null && ids.contains(currentId)) {
      primary = currentId;
    } else {
      // Préfère un calque raster visible et déverrouillé pour les outils de
      // peinture, sinon le premier calque de contenu non-réglage.
      for (final layer in currentLayers) {
        if (!ids.contains(layer.id)) continue;
        if (layer.kind == LayerKind.raster &&
            isLayerEffectivelyVisible(currentLayers, layer.id) &&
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
  @override
  int get selectedLayerCount => selectedLayerIds.length;

  /// Vrai si exactement un calque de contenu peut être rogné.
  @override
  bool get canCropSelectedLayer {
    if (selectedLayerCount != 1) return false;
    final layer = selectedLayer;
    if (layer == null) return false;
    return layer.kind == LayerKind.raster || layer.kind == LayerKind.vector;
  }

  @override
  List<RecentDocument> get recents;

  @override
  void createDocument(NewDocumentSpec spec);

  /// Crée un document et attend que l'état de session soit publié.
  @override
  Future<void> createDocumentAsync(NewDocumentSpec spec) async {
    createDocument(spec);
  }

  @override
  void openRecent(RecentDocument recent);

  /// Ouvre un document récent et attend que l'état de session soit publié.
  ///
  /// Le double local reste synchrone ; la session Rust sérialise la commande
  /// et aligne son cache avant de compléter, ce qui permet à l'éditeur de
  /// masquer le canevas pendant le chargement.
  @override
  Future<void> openRecentAsync(RecentDocument recent) async {
    openRecent(recent);
  }

  @override
  Future<void> setDocumentLocation(String? location) async {}

  @override
  Future<void> renameDocument(String name) async {
    final document = this.document;
    if (document == null) return;
    document.name = name;
    notifyListeners();
  }

  @override
  Future<void> discardDocument() async => closeDocument();

  @override
  void closeDocument();

  // --- outils -------------------------------------------------------------
  @override
  String get activeToolId;

  @override
  ToolSpec get activeTool;

  @override
  void selectTool(String id);

  // --- vue ----------------------------------------------------------------
  @override
  bool get showRulers;

  @override
  bool get showGrid;

  @override
  bool get showGuides;

  @override
  bool get snapEnabled;

  @override
  void toggleRulers();

  @override
  void toggleGrid();

  @override
  void toggleGuides();

  @override
  void toggleSnap();

  @override
  String get workspace;

  @override
  void setWorkspace(String name);

  // --- calques ------------------------------------------------------------
  @override
  void selectLayer(String id);

  @override
  void toggleLayerVisibility(String id);

  @override
  void toggleLayerLock(String id);

  @override
  void toggleLayerExpanded(String id);

  @override
  void setLayerOpacity(String id, double value);

  @override
  void setLayerBlend(String id, String mode);

  @override
  void setLayerFillOpacity(String id, double value);

  @override
  void setLayerClipping(String id, bool clipping);

  @override
  void setLayerMaskSettings(
    String id, {
    double density = 1,
    double feather = 0,
    bool inverted = false,
    bool linked = true,
    bool disabled = false,
  });

  @override
  void renameLayer(String id, String name);

  @override
  void addLayer({LayerKind kind, String name});

  @override
  void duplicateLayer(String id);

  /// Duplique plusieurs calques (sélection simple ou multiple) en une seule
  /// intention d'historique.
  @override
  void duplicateLayers(Iterable<String> ids);

  @override
  void deleteLayer(String id);

  /// Supprime plusieurs calques (sélection simple ou multiple) en une seule
  /// intention d'historique.
  @override
  void deleteLayers(Iterable<String> ids);

  @override
  void addGroup(String name);

  @override
  void groupLayer(String id);

  /// Regroupe plusieurs calques (sélection simple ou multiple) dans un même
  /// groupe.
  @override
  void groupLayers(Iterable<String> ids);

  /// Définit la visibilité (Masquer/Afficher) de plusieurs calques.
  @override
  void setLayersVisibility(Iterable<String> ids, bool visible);

  @override
  void addMask(String id);

  @override
  void moveLayer(String id, int delta);

  /// Fusionne géométriquement les sous-tracés d'un calque vectoriel.
  @override
  void mergeVectorPaths(String id);

  /// Rend une vignette PNG légère d'un calque isolé, calculée de façon
  /// différée (le moteur Rust la produit à basse résolution depuis la source ;
  /// le double local fournit un motif de test). Retourne `null` si le calque
  /// n'a pas de contenu affichable.
  @override
  Future<Uint8List?> layerThumbnail(String layerId, {int size = 128}) async =>
      null;

  /// Vignette PNG carrée d'un projet récent (archive réelle en cache ou état
  /// courant). Nul pour un récent de démonstration sans archive.
  @override
  Future<Uint8List?> recentThumbnail(String name, {int size = 128}) async =>
      null;

  // --- descripteurs -------------------------------------------------------
  @override
  num numberValue(String ownerId, ControlSpec control);

  @override
  String choiceValue(String ownerId, ControlSpec control);

  @override
  void setNumber(String ownerId, String controlId, num value);

  @override
  void setChoice(String ownerId, String controlId, String value);

  @override
  void resetOwner(String ownerId);

  @override
  void setControls(
    String ownerId, {
    Map<String, num> numbers = const {},
    Map<String, String> choices = const {},
    Iterable<String> remove = const [],
  }) {}

  @override
  void removeControl(String ownerId, String controlId) {}

  // --- réglages appliqués -------------------------------------------------
  @override
  List<AppliedAdjustment> get appliedAdjustments;

  @override
  void applyAdjustment(AdjustmentSpec spec);

  @override
  void removeAdjustment(String instanceId);

  @override
  void toggleAdjustment(String instanceId);

  /// Applique un réglage en fixant immédiatement des dérogations de contrôles
  /// (M5 : évite un aller-retour brouillon → instance appliquée).
  @override
  void applyAdjustmentWithControls(
    AdjustmentSpec spec, {
    Map<String, num> numbers = const {},
    Map<String, String> choices = const {},
  }) {
    applyAdjustment(spec);
  }

  /// Vrai si l'aperçu contourne les réglages (comparaison avant/après M5).
  @override
  bool get previewBypass => false;

  /// Active ou désactive le contournement des réglages (avant/après).
  @override
  void setPreviewBypass(bool enabled) {}

  /// Change le profil colorimétrique du document (M5).
  @override
  void setDocumentProfile(String profile) {}

  /// Calcule l'histogramme de l'image composée (M5), nul si indisponible.
  @override
  Future<HistogramData?> computeHistogram() async => null;

  // --- historique ---------------------------------------------------------
  @override
  List<HistoryEntry> get history;

  @override
  int get historyIndex;

  @override
  bool get canUndo;

  @override
  bool get canRedo;

  @override
  void undo();

  @override
  void redo();

  @override
  void jumpHistory(int index);

  @override
  void pushHistory(String label, IconData icon);

  // --- export / réglages --------------------------------------------------
  /// Encode réellement le document dans le format demandé (M6).
  @override
  Future<ExportArtifact?> exportDocumentFile(ExportSettings settings) async =>
      null;

  /// Sérialise le document courant au format natif `.pixelity` (M6).
  @override
  Future<Uint8List?> saveNativeDocument() async => null;

  /// Ouvre des octets bruts : conteneur `.pixelity` (ou `.imgn` legacy converti),
  /// PSD, SVG ou image (JPEG/PNG/WebP/TIFF/HEIC).
  @override
  Future<bool> openDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
    bool allowPsdDestructive = true,
  }) async => false;

  @override
  Future<PsdImportReport?> inspectPsdImport(
    Uint8List bytes, {
    required String name,
    String policy = 'visual',
  }) async => null;

  @override
  Future<PsdImportReport?> importPsdDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
    String policy = 'visual',
    bool allowDestructive = false,
  }) async => null;

  @override
  PsdImportReport? get lastImportReport => null;

  /// Importe un fichier dans le document courant : image (JPEG, PNG…) en
  /// calque pixel, SVG en calque vectoriel. Retourne `false` si le format
  /// n'est pas pris en charge ou sans document ouvert.
  @override
  Future<bool> importLayerBytes(
    Uint8List bytes, {
    required String name,
  }) async => false;

  /// Configure le répertoire de stockage et d'autosave (M6).
  @override
  Future<void> configureStorage(String directory) async {}

  /// Reprend l'autosave WAL s'il existe (M6).
  @override
  Future<bool> recoverAutosave() async => false;

  @override
  bool get autosave;

  @override
  int get autosaveSeconds;

  @override
  int get undoDepth;

  @override
  String get language;

  @override
  String get themeName;

  @override
  String get interpolation;

  @override
  bool get brushCursor;

  @override
  String get toolRailSide;

  @override
  bool get compactPanels;

  @override
  void setAutosave(bool value);

  @override
  void setAutosaveSeconds(int seconds);

  @override
  void setUndoDepth(int depth);

  @override
  void setLanguage(String language);

  @override
  void setThemeName(String themeName);

  @override
  void setInterpolation(String value);

  @override
  void setBrushCursor(bool value);

  @override
  void setToolRailSide(String side);

  @override
  void setCompactPanels(bool value);

  /// Aperçu du canevas fourni par le cœur (filtres légers en attendant le
  /// moteur de rendu de M3).
  @override
  CanvasPreview get preview;

  /// Vrai si la session est adossée au cœur Rust, faux pour le double local.
  ///
  /// Sert aux diagnostics et aux libellés d'interface ; aucune logique métier
  /// ne doit en dépendre.
  @override
  bool get usesRustCore => false;

  /// Diagnostic du moteur de rendu (M9) : backend actif (CPU/GPU), repli
  /// automatique, raison et capacités. Par défaut, CPU sans GPU compilé.
  @override
  RendererDiagnostics get rendererDiagnostics => const RendererDiagnostics();

  /// Vrai si le viewport est rendu par le backend GPU actif.
  @override
  bool get usesGpuRenderer => rendererDiagnostics.isGpu;

  /// Vrai si la session exige le chemin GPU zéro-copie direct et interdit
  /// tout repli readback/CPU pour le viewport (mode strict Android).
  ///
  /// Faux sur les hôtes de test et les plateformes desktop, où le transport
  /// readback reste autorisé.
  @override
  bool get requiresDirectViewport => false;

  /// Vrai si la session peut présenter le viewport sur une surface native
  /// zéro-copie (GPU Android avec surface attachée).
  @override
  bool get supportsDirectViewport => false;

  /// Échec de démarrage bloquant, non nul quand la session n'a pas pu être
  /// ouverte dans les conditions requises (GPU/zéro-copie indisponibles).
  /// L'application affiche alors un écran d'erreur dédié et ne doit jamais
  /// utiliser cette session comme repli fonctionnel.
  @override
  StartupFailure? get startupFailure => null;

  /// Dernière frame composée par le cœur (M3), nulle pour le double local ou
  /// tant que la première frame n'est pas arrivée.
  @override
  CanvasFrame? get canvasFrame => null;

  /// Demande une frame du canevas au cœur.
  ///
  /// Sans effet pour le double local (`MockSession`), qui continue d'afficher
  /// l'illustration procédurale.
  @override
  Future<void> requestViewport(CanvasViewportRequest request) async {}

  /// Attache une surface native zéro-copie au renderer de la session.
  ///
  /// Retourne `false` si indisponible ou non GPU (hors mode strict, le canevas
  /// conserve alors le transport readback).
  @override
  Future<bool> attachViewportSurface({
    required int surfaceId,
    required int width,
    required int height,
  }) async => false;

  /// Reconfigure la surface native attachée après un redimensionnement.
  @override
  Future<bool> resizeViewportSurface({
    required int width,
    required int height,
  }) async => false;

  /// Détache la surface native zéro-copie.
  @override
  Future<void> detachViewportSurface() async {}

  /// Présente directement une frame sur la surface native si possible.
  ///
  /// Retourne `true` si la frame a été écrite et présentée sans readback ;
  /// `false` demande le repli [requestViewport] hors mode strict.
  @override
  Future<bool> presentViewport(CanvasViewportRequest request) async => false;

  // --- outils M4 (sélection, peinture, recadrage, transformation) ---------
  /// Révision de contenu du cœur (change à chaque rendu invalidé, y compris
  /// pendant un geste sans nouvelle entrée d'historique).
  @override
  int get contentRevision => 0;

  /// Sélection active (bornes et couverture), nulle s'il n'y en a pas.
  @override
  SelectionSummary? get selection => null;

  /// Vrai si une sélection active existe.
  @override
  bool get hasSelection => selection != null;

  /// Recadrage non destructif actif, s'il y en a un.
  @override
  CropState? get crop => null;

  @override
  void selectRectangle({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) {}

  @override
  void selectEllipse({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) {}

  @override
  void selectLasso({
    required List<CanvasPoint> points,
    double smooth = 0,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) {}

  @override
  void selectPolygon({
    required List<CanvasPoint> points,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) {}

  @override
  void magicWand({
    required double x,
    required double y,
    double tolerance = 15,
    bool contiguous = true,
    bool sampleAll = false,
    double feather = 0,
    String mode = 'Nouveau',
  }) {}

  @override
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
  @override
  void beginColorSelection({
    required double x,
    required double y,
    double tolerance = 0,
    String mode = 'Nouveau',
  }) {}

  /// Met à jour la tolérance et la prévisualisation de la sélection couleur.
  @override
  void updateColorSelection(double tolerance) {}

  /// Valide la sélection couleur en cours (une seule entrée d'historique).
  @override
  void endColorSelection(double tolerance) {}

  /// Annule la prévisualisation de sélection couleur et restaure la sélection
  /// précédente.
  @override
  void cancelColorSelection() {}

  @override
  void invertSelection() {}

  @override
  void featherSelection(double radius) {}

  @override
  void growSelection(int radius) {}

  @override
  void shrinkSelection(int radius) {}

  @override
  void clearSelection() {}

  @override
  void maskFromSelection(String layerId) {}

  @override
  void beginStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {}

  @override
  void updateStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {}

  @override
  void endStroke() {}

  @override
  void cancelStroke() {}

  /// Remplit au point document `x`, `y` avec la couleur, l'opacité, la
  /// contiguïté et l'échantillonnage `tool:fill` courants. La tolérance est
  /// fournie explicitement (0..100) : un clic utilise 100 %, un glissement
  /// utilise la valeur ajustée pendant le geste.
  @override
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
  @override
  void beginFloodFill({
    required double x,
    required double y,
    double tolerance = 0,
    bool contiguous = true,
    bool sampleAll = false,
  }) {}

  /// Met à jour la tolérance et la prévisualisation du remplissage en cours.
  @override
  void updateFloodFill(double tolerance) {}

  /// Valide le remplissage interactif en cours.
  @override
  void endFloodFill(double tolerance) {}

  /// Annule le remplissage interactif et restaure le calque d'origine.
  @override
  void cancelFloodFill() {}

  @override
  void applyCrop({
    required double x,
    required double y,
    required double width,
    required double height,
    double angleDegrees = 0,
  }) {}

  @override
  void clearCrop() {}

  /// Redimensionne le canevas du document courant sans mettre à l'échelle les
  /// calques.
  @override
  void resizeCanvas({required int width, required int height}) {}

  /// Rogne le calque sélectionné via un masque rectangulaire, sans modifier
  /// les dimensions du document.
  @override
  void cropLayers({
    required double x,
    required double y,
    required double width,
    required double height,
  }) {}

  @override
  void setLayerTransform(String id, LayerTransform transform) {}

  @override
  void setLayersTransform(Map<String, LayerTransform> transforms) {
    transforms.forEach(setLayerTransform);
  }

  @override
  void beginTextFrameResize(String id) {}

  /// Met à jour la boîte texte pendant le geste de redimensionnement.
  @override
  void updateTextFrameResize(
    String id, {
    required double x,
    required double y,
    required double width,
    required double height,
  }) {}

  /// Termine le redimensionnement interactif de la boîte texte.
  @override
  void endTextFrameResize() {}

  /// Annule le redimensionnement interactif de la boîte texte.
  @override
  void cancelTextFrameResize() {}

  /// Démarre un déplacement interactif (un seul geste d'historique).
  @override
  void beginLayerTransform(String id) {}

  /// Démarre un déplacement groupé de plusieurs calques (même geste et même
  /// entrée d'historique).
  @override
  void beginLayersTransform(Iterable<String> ids) {
    final list = ids.toList();
    if (list.isEmpty) return;
    beginLayerTransform(list.first);
  }

  /// Met à jour le déplacement cumulé depuis le début du geste (pixels
  /// affichés) ; `dx`/`dy` sont cumulés, pas incrémentaux.
  @override
  void updateLayerTransform(String id, double dx, double dy) {}

  /// Termine le déplacement interactif.
  @override
  void endLayerTransform() {}

  /// Annule le déplacement interactif et restaure la transformation initiale.
  @override
  void cancelLayerTransform() {}

  @override
  void translateLayer(String id, double dx, double dy) {}

  @override
  void flipLayer(String id, {required bool horizontal}) {}

  @override
  void rotateLayer(String id, double degrees) {}

  @override
  void resetLayerTransform(String id) {}

  // --- déformation par grille 3×3 ----------------------------------------
  /// Démarre (ou poursuit) une déformation par grille 3×3 du calque raster.
  @override
  void beginLayerWarp(String layerId) {}

  /// Met à jour l'aperçu de la grille : neuf points document ligne par ligne
  /// (haut-gauche → bas-droite).
  @override
  void updateLayerWarp(String layerId, List<Offset> points) {}

  /// Termine le glissement courant sans valider : la grille reste active.
  @override
  void endLayerWarpDrag() {}

  /// Valide la déformation en cours en une seule entrée d'historique.
  @override
  void commitLayerWarp() {}

  /// Annule la déformation en cours et restaure le calque d'origine.
  @override
  void cancelLayerWarp() {}

  /// Exécute une action déclarée par un descripteur d'outil (inverser la
  /// sélection, miroir, réinitialiser le canevas…).
  @override
  void runToolAction(String ownerId, String controlId) {}

  // --- vecteur, texte et styles de calque (M7) ----------------------------
  /// Ajoute un calque vectoriel (forme ou tracé) au-dessus du calque
  /// sélectionné et le sélectionne.
  @override
  void addVectorLayer(VectorData data, {String? name}) {}

  /// Applique un remplissage (couleur unie ou dégradé local) au calque.
  @override
  void setVectorFill(String layerId, FillData? fill) {}

  /// Applique un contour (couleur unie ou dégradé local) au calque.
  @override
  void setVectorStroke(String layerId, PathStrokeData? stroke) {}

  /// Ajoute une forme (coordonnées document) comme sous-tracé d'un calque.
  ///
  /// Les dégradés éventuels de [fill]/[stroke] sont exprimés dans le repère
  /// document et convertis dans le repère local du calque par le cœur.
  @override
  void appendShapeToVectorLayer(
    String layerId,
    ShapeGeometryData shape, {
    FillData? fill,
    PathStrokeData? stroke,
  }) {}

  /// Démarre une édition de nœuds coalescée (une seule entrée d'historique).
  @override
  void beginNodeEdit(String layerId) {}

  /// Met à jour le glissement de nœud/poignée en cours (coordonnées locales).
  @override
  void updateNodeDrag(
    String layerId,
    int subpath,
    int node,
    String part,
    double x,
    double y,
  ) {}

  /// Termine l'édition de nœuds en cours.
  @override
  void endNodeEdit() {}

  /// Annule l'édition de nœuds en cours sans historique.
  @override
  void cancelNodeEdit() {}

  /// Supprime un nœud d'un calque vectoriel.
  @override
  void deleteNode(String layerId, int subpath, int node) {}

  /// Insère un nœud au milieu du segment qui suit [node].
  @override
  void insertNode(String layerId, int subpath, int node) {}

  /// Fait tourner un nœud entre coin, lisse symétrique et poignées
  /// indépendantes.
  @override
  void setNodeSmooth(String layerId, int subpath, int node) {}

  /// Positionne précisément l'ancre d'un nœud en coordonnées locales.
  @override
  void setNodePosition(
    String layerId,
    int subpath,
    int node,
    double x,
    double y,
  ) {}

  /// Convertit un coin droit en arrondi (deux nœuds tangents).
  @override
  void roundNodeCorner(String layerId, int subpath, int node, double radius) {}

  ShapeFillGradientData? _shapeFillGradient;

  ShapeFillGradientData? _shapeStrokeGradient;

  ShapeFillGradientData? _penFillGradient;

  ShapeFillGradientData? _penStrokeGradient;

  bool _shapeGradientOverlayVisible = false;

  int _shapeGradientSelectedStop = 0;

  /// Vrai quand la prévisualisation canvas du dégradé de remplissage doit
  /// être visible (popup couleur affiché en mode dégradé).
  @override
  bool get shapeGradientOverlayVisible => _shapeGradientOverlayVisible;

  @override
  void setShapeGradientOverlayVisible(bool visible) {
    if (_shapeGradientOverlayVisible == visible) return;
    _shapeGradientOverlayVisible = visible;
    notifyListeners();
  }

  /// Index de la puce de dégradé sélectionnée dans le sélecteur de couleur.
  @override
  int get shapeGradientSelectedStop => _shapeGradientSelectedStop;

  @override
  void setShapeGradientSelectedStop(int index) {
    final next = index < 0 ? 0 : index;
    if (_shapeGradientSelectedStop == next) return;
    _shapeGradientSelectedStop = next;
    notifyListeners();
  }

  @override
  ShapeFillGradientData? get shapeStrokeGradient => _shapeStrokeGradient;

  @override
  void clearShapeStrokeGradient() {
    _shapeStrokeGradient = null;
  }

  String _shapeGradientOverlayTarget = 'fill';

  /// Cible du dégradé visualisé sur le canvas (`fill` ou `stroke`).
  @override
  String get shapeGradientOverlayTarget => _shapeGradientOverlayTarget;

  @override
  void setShapeGradientOverlayTarget(String target) {
    if (_shapeGradientOverlayTarget == target) return;
    _shapeGradientOverlayTarget = target;
    notifyListeners();
  }

  /// Active ou met à jour le dégradé de contour de l'outil Forme et l'applique
  /// au trait du calque vecteur actif s'il existe.
  @override
  void setShapeStrokeGradient(ShapeFillGradientData? gradient) {
    _shapeStrokeGradient = gradient;
    if (gradient != null) _applyStrokeGradient(gradient);
    notifyListeners();
  }

  void _applyStrokeGradient(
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
      opacity: existing?.opacity ?? 1.0,
    );
    setVectorStroke(layer.id, stroke);
  }

  /// Réapplique le dégradé de contour actif après un changement d'épaisseur.
  @override
  void applyShapeStrokeGradientWithWidth(double width, {int? colorArgb}) {
    final gradient = _shapeStrokeGradient;
    if (gradient == null || width <= 0) return;
    _applyStrokeGradient(gradient, width: width, colorArgb: colorArgb);
  }

  @override
  ShapeFillGradientData? get penStrokeGradient => _penStrokeGradient;

  @override
  void clearPenStrokeGradient() {
    _penStrokeGradient = null;
  }

  @override
  void setPenStrokeGradient(ShapeFillGradientData? gradient) {
    _penStrokeGradient = gradient;
    if (gradient != null) _applyStrokeGradient(gradient);
    notifyListeners();
  }

  @override
  void applyPenStrokeGradientWithWidth(double width, {int? colorArgb}) {
    final gradient = _penStrokeGradient;
    if (gradient == null || width <= 0) return;
    _applyStrokeGradient(gradient, width: width, colorArgb: colorArgb);
  }

  /// Dégradé actif de l'outil Forme (remplissage des nouvelles formes et du
  /// calque vecteur sélectionné), ou `null` pour une couleur unie.
  @override
  ShapeFillGradientData? get shapeFillGradient => _shapeFillGradient;

  /// Efface le dégradé de l'outil Forme (retour à une couleur unie).
  @override
  void clearShapeFillGradient() {
    _shapeFillGradient = null;
  }

  /// Active ou met à jour le remplissage dégradé de l'outil Forme et l'applique
  /// au calque vecteur actif s'il y en a un.
  @override
  void setShapeFillGradient(ShapeFillGradientData? gradient) {
    _shapeFillGradient = gradient;
    if (gradient != null) _applyFillGradient(gradient);
    notifyListeners();
  }

  void _applyFillGradient(ShapeFillGradientData gradient) {
    final layer = selectedLayer;
    if (layer == null ||
        layer.kind != LayerKind.vector ||
        layer.vector == null) {
      return;
    }
    final data = layer.vector!;
    setVectorFill(layer.id, gradient.toFillData(vectorDataBounds(data)));
  }

  @override
  ShapeFillGradientData? get penFillGradient => _penFillGradient;

  @override
  void clearPenFillGradient() {
    _penFillGradient = null;
  }

  @override
  void setPenFillGradient(ShapeFillGradientData? gradient) {
    _penFillGradient = gradient;
    if (gradient != null) _applyFillGradient(gradient);
    notifyListeners();
  }

  /// Applique une opération booléenne entre deux calques vectoriels : le
  /// calque `baseId` reçoit le résultat, `otherId` est retiré.
  @override
  void booleanVectorLayers(String baseId, String otherId, String operation) {}

  /// Ajoute un calque texte et le sélectionne.
  @override
  void addTextLayer(TextData data) {}

  /// Met à jour le contenu et/ou le style d'un calque texte.
  @override
  void updateTextLayer(String id, TextData data) {}

  /// Convertit un calque texte en calque vectoriel (contour des glyphes).
  @override
  void convertTextToVector(String id) {}

  /// Convertit des calques non Pixel en calques Pixel (« Tramer »).
  @override
  void tramerLayers(Iterable<String> ids) {}

  /// Ajoute un calque de remplissage (couleur unie ou dégradé) avec un
  /// masque vectoriel optionnel.
  @override
  void addFillLayer(FillData fill, {VectorData? vectorMask, String? name}) {}

  /// Définit ou efface le remplissage d'un calque `Fill`.
  @override
  void setLayerFill(String layerId, FillData? fill) {}

  /// Définit ou efface le masque vectoriel d'un calque.
  @override
  void setLayerVectorMask(String layerId, VectorData? mask) {}

  /// Définit ou efface le style non destructif d'un calque.
  @override
  void setLayerStyle(String id, LayerStyleData? style) {}

  // --- actions automatiques classiques (M8) -------------------------------
  /// Dernier message d'erreur affichable par une action automatique, ou `null`.
  @override
  String? get lastErrorMessage => null;

  /// Amélioration automatique (AIM-03) : réglages M5 non destructifs en une
  /// seule entrée d'historique. Renvoie `false` si l'action est refusée.
  @override
  Future<bool> autoEnhance({
    double strength = 0.7,
    bool preserveTone = true,
  }) async => false;

  /// Suppression de fond automatique (AIM-02) : masque doux éditable sur le
  /// calque raster cible (`layerId` nul = calque sélectionné).
  @override
  Future<bool> removeBackground({
    String? layerId,
    double tolerance = 0.1,
    bool edgeRefine = true,
    double feather = 1,
    bool sampleAll = false,
  }) async => false;

  /// Recadrage et redressement automatiques (AIM-05) non destructifs.
  /// `angleDegrees` nul détecte l'horizon automatiquement.
  @override
  Future<bool> autoCrop({
    double? angleDegrees,
    bool autoCrop = true,
    String ratio = 'Libre',
  }) async => false;

  /// Super-résolution classique (AIM-01) du document courant.
  @override
  Future<bool> superResolution({
    double factor = 2,
    bool denoise = true,
    bool face = true,
    String engine = 'Local (recommandé)',
  }) async => false;

  // --- effets non destructifs (M8) ----------------------------------------
  /// Ajoute un effet du catalogue à la pile d'un calque. Les contrôles de
  /// l'instance sont exposés sous le propriétaire `effect:<instanceId>`.
  @override
  void addEffect(String layerId, String effectId) {}

  /// Retire une instance d'effet de la pile d'un calque.
  @override
  void removeEffect(String layerId, String instanceId) {}

  /// Active ou désactive une instance d'effet sans la retirer.
  @override
  void toggleEffect(String layerId, String instanceId) {}

  /// Déplace une instance d'effet dans la pile (`delta` négatif = monter).
  @override
  void moveEffect(String layerId, String instanceId, int delta) {}

  /// Rastérise (aplatit) la pile d'effets d'un calque de façon annulable.
  @override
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
    this.warnings = const [],
  });

  final Uint8List bytes;
  final String fileName;
  final String mimeType;
  final String message;
  final int width;
  final int height;

  /// Avertissements de compatibilité (ex. calques aplatis en proxies PSD).
  final List<String> warnings;
}

/// Entrée d'un rapport d'import PSD (P3.2).
class PsdImportIssue {
  const PsdImportIssue({
    required this.feature,
    required this.layerName,
    required this.action,
    required this.message,
    required this.severity,
  });

  final String feature;
  final String layerName;
  final String action;
  final String message;
  final String severity;
}

/// Rapport d'import PSD affiché à l'utilisateur (P3.2).
class PsdImportReport {
  const PsdImportReport({
    required this.fileName,
    required this.version,
    required this.width,
    required this.height,
    required this.bitDepth,
    required this.colorMode,
    required this.layersRead,
    required this.groupsRead,
    required this.compositeUsed,
    required this.issues,
    required this.policy,
    required this.destructiveAllowed,
    required this.sourceIntact,
  });

  final String fileName;
  final int version;
  final int width;
  final int height;
  final int bitDepth;
  final int colorMode;
  final int layersRead;
  final int groupsRead;
  final bool compositeUsed;
  final List<PsdImportIssue> issues;
  final String policy;
  final bool destructiveAllowed;
  final bool sourceIntact;

  /// Vrai si une confirmation explicite est requise avant import.
  bool get requiresConfirmation => issues.any(
    (issue) =>
        issue.action == 'converted_destructive' ||
        issue.action == 'ignored' ||
        issue.action == 'unsupported',
  );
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
