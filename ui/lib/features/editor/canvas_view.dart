import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart'
    show TargetPlatform, defaultTargetPlatform, listEquals;
import 'package:flutter/scheduler.dart' show SchedulerBinding, SchedulerPhase;
import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/controls.dart';
import '../../domain/model_digest.dart';
import '../../domain/models.dart';
import '../../data/frame_compare.dart';
import '../../data/frame_transport.dart';
import '../../data/zero_copy_surface.dart';
import '../../domain/session.dart';
import 'bottom_pen_controls.dart';
import 'canvas_controller.dart';
import 'bottom_tool_pill.dart';
import 'canvas_zoom.dart';
import 'frame_pixels.dart';
import 'tolerance_gesture.dart';
import 'vector_tools.dart';
import 'warp_tool_controller.dart';

typedef _ViewportGeometry = CanvasViewportGeometry;

/// Surface de canevas.
///
/// Le contenu est soit l'illustration procédurale de M1 (double local, tests,
/// web), soit la dernière frame RGBA composée par le cœur Rust (M3) quand la
/// session en expose une. Avec une frame du cœur, les réglages sont déjà
/// appliqués par Rust : aucun filtre de couleur Dart n'est superposé. Le filtre
/// reste réservé au repli procédural (double local, tests, premier rendu). La
/// grille, les repères et la sélection sont peints au-dessus.
class CanvasPane extends StatefulWidget {
  const CanvasPane({
    super.key,
    required this.session,
    required this.zoom,
    this.cropValidation,
    this.loading = false,
    this.frameReady,
    this.penDraftController,
    this.warpController,
  });

  final PixelitySession session;
  final CanvasZoom zoom;
  final ValueNotifier<int>? cropValidation;

  /// Vrai pendant le chargement d'un projet : le canevas est masqué et une
  /// roue de chargement est affichée à la place de l'illustration par défaut.
  final bool loading;

  /// Notifié dès qu'une frame (readback ou surface directe) est réellement
  /// affichable pour le document courant, afin de lever l'écran de chargement.
  final ValueNotifier<bool>? frameReady;

  /// Contrôleur partagé de l'ébauche de Plume. Fourni par l'écran éditeur
  /// pour que Fermer/Terminer vivent dans la pilule standard du bas ; nul
  /// lorsque le canevas est utilisé seul (les actions restent alors dans une
  /// pilule flottante locale).
  final PenDraftController? penDraftController;

  /// Mode et demandes de réinitialisation de la déformation par grille.
  final WarpToolController? warpController;

  @override
  State<CanvasPane> createState() => _CanvasPaneState();
}

class _CanvasPaneState extends State<CanvasPane> {
  static const double _ruler = 22;

  /// Anti-rebond des demandes de viewport pendant un pan ou un zoom.
  static const Duration _viewportDebounce = Duration(milliseconds: 90);

  /// Marge pré-rendue autour de la zone visible, en fraction de la dimension
  /// visible écran de chaque côté (1 = 100 % de marge de chaque côté).
  static const double _overscanFraction = 1.0;

  /// Anti-rebond court pour les réglages, le profil et avant/après (M5) :
  /// les curseurs doivent rafraîchir la frame quasiment en direct.
  static const Duration _adjustmentDebounce = Duration(milliseconds: 16);

  /// Anti-rebond court pendant un trait (60 Hz max).
  static const Duration _strokeDebounce = Duration(milliseconds: 16);

  /// Plus grand côté d'une frame demandée au cœur, en pixels écran.
  static const int _maxFrameSide = 2048;

  /// Plafond réduit pendant un geste interactif (trait ou déplacement de
  /// calque Disposition) : la frame est rééchantillonnée plus vite, puis une
  /// frame pleine résolution est demandée au relâchement.
  static const int _maxStrokeFrameSide = 1024;

  /// Budget de pixels de la frame de travail pendant un trait : le coût GPU,
  /// readback et transfert reste borné même sur écran très défini/fort zoom.
  static const double _maxStrokeFramePixels = 320000;

  /// Plafond plus agressif pendant le déplacement d'un calque Disposition :
  /// la frame de travail reste fluide (512 px max / 262 144 px), la pleine
  /// résolution est restaurée au relâchement.
  static const int _maxDragFrameSide = 512;
  static const double _maxDragFramePixels = 262144;

  Offset _pan = Offset.zero;

  /// Vrai pendant une mise à jour de pincement qui va elle-même déclencher le
  /// rebuild : l'écouteur de zoom évite alors un `setState` redondant.
  bool _pinchUpdating = false;

  /// Dernier facteur de zoom construit, pour ignorer les notifications qui ne
  /// changent pas l'échelle affichée (ex. publication de `fitScale`).
  double? _builtZoomFactor;

  /// Géométrie différée pendant un pincement : aucune demande de viewport
  /// n'est envoyée tant que les doigts sont posés, pour ne pas reconfigurer
  /// la surface native sous le geste.
  _ViewportGeometry? _pinchDeferredGeometry;

  /// Image RGBA décodée de la dernière frame fournie par le cœur (M3).
  ///
  /// Nulle tant qu'aucune frame n'est arrivée : l'illustration procédurale
  /// reste alors affichée (double local, tests, premier rendu).
  ui.Image? _frameImage;

  /// Image décodée de la zone accumulée mise à jour depuis [_frameImage].
  ///
  /// Pendant un trait, les frames partielles sont décodées en petites images
  /// patchées dessinées par-dessus l'image de base : aucun décodage plein
  /// cadre n'est nécessaire à chaque échantillon.
  ui.Image? _framePatchImage;

  /// Région (en pixels de la frame) couverte par [_framePatchImage].
  Rect? _framePatchPixelRect;

  /// Vrai tant qu'un décodage plein cadre est en vol (aucun patch possible
  /// avant qu'il ne devienne la nouvelle image de base).
  bool _fullDecodePending = false;

  /// Révision de la frame affichée ; 0 tant qu'aucune frame n'est appliquée.
  int _frameRevision = 0;

  /// Dernière frame décodée, pour éviter de redécoder le même objet.
  CanvasFrame? _displayedFrame;

  /// Dernière frame dont le décodage a été lancé (pas encore appliquée).
  ///
  /// Évite qu'une notification de frame et le retour de `requestViewport`
  /// lancent deux décodages du même tampon avant que le premier ne soit
  /// appliqué.
  CanvasFrame? _queuedFrame;

  /// Numéro du décodage courant : les réponses obsolètes sont ignorées.
  int _decodeSerial = 0;

  /// Surface native zéro-copie active (Android) ; `null` → aucun chemin
  /// direct actif (transport readback hors mode strict).
  ZeroCopyCanvasSurface? _directSurface;
  bool _directSurfacePending = false;
  bool _directSurfaceAttempted = false;

  /// Vrai si la dernière frame a été présentée sur la surface native ; sinon
  /// l'image readback reste affichée hors mode strict (ou l'écran d'erreur
  /// strict est affiché si la surface est indisponible).
  bool _directFramePresented = false;

  /// Géométrie de la dernière frame présentée sur la surface native.
  ///
  /// Sa destination reste ancrée à ce viewport jusqu'à la présentation
  /// suivante : pendant un pan/zoom, la texture ne peut pas être étirée dans
  /// la nouvelle zone visible avant que Rust ait composé la frame correspondante.
  _ViewportGeometry? _directFrameGeometry;

  /// Géométrie de la frame directe rendue, en attente de `surface.present()`.
  _ViewportGeometry? _stagedDirectGeometry;

  /// Mode strict (Android) : erreur bloquante quand la surface zéro-copie est
  /// indisponible. Aucun repli readback n'est alors autorisé.
  bool _directUnavailable = false;
  String _directFailureReason = 'présentation directe refusée';

  /// Nombre de tentatives de recréation de la surface directe en mode strict.
  int _directRecoveryAttempts = 0;

  /// Une seule présentation directe en vol ; les demandes suivantes sont
  /// écrasées (latest-wins) et rejouées dès la fin de la présentation courante.
  bool _directPresentInFlight = false;
  _ViewportGeometry? _queuedDirectGeometry;

  /// Réveille la boucle de rendu direct dès qu'une géométrie plus récente
  /// arrive pendant l'affichage d'une frame Flutter (pipeline double tampon).
  Completer<void>? _directGeometrySignal;

  /// Identité du document (nom, taille, graine) et empreinte du contenu.
  String? _docId;
  String _contentSignature = '';

  /// Empreinte des réglages/profil/avant-après, pour distinguer une commande
  /// de réglage d'un pan/zoom dans le choix de l'anti-rebond.
  String _adjustmentState = '';
  int _lastContentRevision = 0;

  /// Dernière demande réellement envoyée (géométrie + révision connue).
  _ViewportGeometry? _lastRequestedGeometry;
  String? _lastRequestedKey;

  /// Demande en attente d'anti-rebond.
  _ViewportGeometry? _pendingGeometry;
  String? _pendingKey;
  Timer? _viewportTimer;
  Duration _pendingDelay = Duration.zero;

  /// Vrai quand un callback de vsync est déjà armé pour envoyer la demande.
  /// Un seul envoi de frame au maximum par frame Flutter.
  bool _frameDispatchScheduled = false;

  /// Vrai quand un dispatch direct (hors scène Flutter) est déjà planifié.
  /// En présentation directe, on ne réveille pas Flutter pour exécuter le
  /// post-frame : la frame Rust est présentée puis `scheduleFrame` réveille
  /// Flutter une seule fois pour afficher la nouvelle texture.
  bool _directDispatchScheduled = false;

  /// Vrai quand le contenu a changé sans que la géométrie bouge : la prochaine
  /// demande doit alors partir même si la clé existe déjà.
  bool _contentChanged = false;

  // --- outils M4 : géométrie et gestes ------------------------------------
  final CanvasController _canvas = CanvasController();

  _ViewportGeometry? get _currentGeometry => _canvas.currentGeometry;
  set _currentGeometry(_ViewportGeometry? value) =>
      _canvas.currentGeometry = value;
  Offset get _displayOrigin => _canvas.displayOrigin;
  double get _displayScale => _canvas.displayScale;
  Size get _viewportSize => _canvas.viewportSize;

  /// Pointeurs actifs (identifiant → position locale au canevas).
  final Map<int, Offset> _pointers = {};
  int? _singlePointer;
  Offset? _lastPointerPos;
  bool _panning = false;
  bool _pinching = false;
  double _pinchLastDistance = 1;
  Offset _pinchLastFocal = Offset.zero;
  bool _pointerMoved = false;

  String _pointerTool = '';
  bool _strokeActive = false;

  // Outil Remplissage : le clic applique une tolérance de 100 % ; l'appui
  // suivi d'un glissement règle la tolérance selon la distance radiale au
  // centroïde (point d'appui) et met à jour un aperçu en direct.
  final ToleranceGesture _fillGesture = ToleranceGesture();
  String _fillOwnerId = 'tool:fill';

  // Outil Sélection, forme Couleur : même geste que le remplissage
  // (appui-glissement avec aperçu live, relâchement pour valider).
  final ToleranceGesture _colorSelectionGesture = ToleranceGesture();

  // Aperçus locaux des gestes en cours (coordonnées document).
  Offset? _draftStart;
  Offset? _draftCurrent;
  Offset? _layerBandStart;
  Offset? _layerBandCurrent;
  Rect? _cropFrame;
  String? _lastCropRatio;
  _CropHandle? _cropDragHandle;
  Rect? _cropDragStartRect;
  Offset? _cropDragStartDoc;
  Offset? _arrangeStart;
  String? _arrangeLayerId;
  String? _textFrameResizeId;
  String? _lastArrangeMode;
  String? _lastDrawMode;
  String? _lastSelectShape;
  String? _lastSelectionKey;
  Offset _arrangeDelta = Offset.zero;
  _ArrangeHandle? _arrangeHandle;
  Rect? _arrangeStartBounds;
  Rect? _arrangeSnapBounds;
  double? _snapGuideX;
  double? _snapGuideY;
  Rect? _textFramePreview;
  LayerTransform _arrangeStartTransform = LayerTransform.identity;
  LayerTransform? _arrangePreviewTransform;
  List<String> _arrangeMultiIds = const [];
  Map<String, LayerTransform> _arrangeBaseTransforms = const {};
  Offset? _hoverDoc;
  String? _lastToolId;
  int _lastHistoryIndex = -1;
  int _lastHistoryLength = 0;

  // --- déformation par grille 3×3 -----------------------------------------
  List<Offset>? _warpPoints;
  String? _warpLayerId;
  int? _warpHandleIndex;
  List<Offset>? _warpStartPoints;
  int _warpResetToken = 0;

  // --- outils M7 : vecteur et texte --------------------------------------
  Offset? _shapeDraftStart;
  Offset? _shapeDraftCurrent;

  List<PathNodeData> _penDraft = [];
  Offset? _penDownDoc;
  bool _penPendingClose = false;
  Duration _lastPenTapAt = Duration.zero;
  Offset? _lastPenTapPos;

  // Édition de texte directement dans le canevas.
  final TextEditingController _inlineTextController = TextEditingController();
  final FocusNode _inlineTextFocus = FocusNode();
  String? _inlineEditingLayerId;

  /// Nœud en cours de glissement : simple aperçu local (aucune copie de
  /// `VectorData` par déplacement ou par paint). Le cœur reste propriétaire
  /// de la géométrie et de l'historique.
  _NodeDragOverride? _nodeDragOverride;
  String? _nodesDragLayerId;
  _NodeHit? _nodeDragHit;
  Offset? _nodeDragDownDoc;
  bool _nodeDragStarted = false;
  bool _nodeEditActive = false;
  Duration _lastNodeTapAt = Duration.zero;
  Offset? _lastNodeTapPos;
  NodeRef? _lastNodeTapRef;

  String? _lastSelectedLayerId;
  String _lastSelectedLayerIdsKey = '';
  VectorData? _lastSelectedVector;
  String? _lastSelectedTextFrameKey;
  Rect? _lastDrawOutlineBounds;
  bool _lastShapeGradientOverlayVisible = false;
  int _lastShapeGradientSelectedStop = 0;

  void _attachSessionListeners(PixelitySession session) {
    session.addListener(_onSessionChanged);
    if (!identical(session.canvasFrameListenable, session)) {
      session.canvasFrameListenable.addListener(_onFrameAvailable);
    }
    if (!identical(session.liveStateListenable, session)) {
      session.liveStateListenable.addListener(_onSessionChanged);
    }
  }

  void _detachSessionListeners(PixelitySession session) {
    session.removeListener(_onSessionChanged);
    if (!identical(session.canvasFrameListenable, session)) {
      session.canvasFrameListenable.removeListener(_onFrameAvailable);
    }
    if (!identical(session.liveStateListenable, session)) {
      session.liveStateListenable.removeListener(_onSessionChanged);
    }
  }

  void _onFrameAvailable() {
    if (!mounted) return;
    _consumeFrame();
  }

  bool get _requiresDirectViewport => widget.session.requiresDirectViewport;

  void _onZoomChanged() {
    if (!mounted || _pinchUpdating) return;
    if (_builtZoomFactor == widget.zoom.factor) return;
    setState(() {});
  }

  /// Reconstruit sans erreur si un `setState` survient pendant la phase de
  /// construction (le champ concerné est déjà à jour pour la frame en cours).
  void _rebuildIfMounted() {
    if (!mounted) return;
    if (SchedulerBinding.instance.schedulerPhase ==
        SchedulerPhase.persistentCallbacks) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) setState(() {});
      });
      return;
    }
    setState(() {});
  }

  void _setFrameReady(bool ready) {
    final notifier = widget.frameReady;
    if (notifier == null || notifier.value == ready) return;
    if (SchedulerBinding.instance.schedulerPhase ==
        SchedulerPhase.persistentCallbacks) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && notifier.value != ready) notifier.value = ready;
      });
      return;
    }
    notifier.value = ready;
  }

  /// Réinitialise les caches d'état dérivés de [session].
  void _adoptSessionState(PixelitySession session) {
    _docId = _docIdOf(session.document);
    _contentSignature = _contentSignatureOf(session);
    _adjustmentState = _adjustmentStateOf(session);
    _lastContentRevision = session.contentRevision;
    _lastToolId = session.activeToolId;
    _lastArrangeMode = session.activeToolId == 'arrange'
        ? _optionChoice(session, 'mode', 'Classique')
        : null;
    _lastDrawMode = session.activeToolId == 'draw'
        ? _optionChoice(session, 'mode', 'Peinture')
        : null;
    _lastSelectShape = session.activeToolId == catalog.selectToolId
        ? _optionChoice(session, 'shape', 'Rectangle')
        : null;
    _lastSelectionKey = _selectionSignature(session);
    _lastSelectedLayerId = session.selectedLayer?.id;
    _lastSelectedLayerIdsKey = _selectionIdsKey(session);
    _lastSelectedVector = session.selectedLayer?.vector;
    _lastSelectedTextFrameKey = _selectedTextFrameKey(session.selectedLayer);
    _lastShapeGradientOverlayVisible = session.shapeGradientOverlayVisible;
    _lastShapeGradientSelectedStop = session.shapeGradientSelectedStop;
    _lastHistoryIndex = session.historyIndex;
    _lastHistoryLength = session.history.length;
    _lastCropRatio = session.activeToolId == 'crop'
        ? _optionChoice(session, 'ratio', 'Libre')
        : null;
    _cropFrame = _initialCropFrame(session);
    _clearCropDraft();
    _warpPoints = null;
    _warpLayerId = null;
    _warpResetToken = widget.warpController?.resetToken ?? 0;
    _clearWarpGesture();
  }

  void _onWarpControllerChanged() {
    final controller = widget.warpController;
    if (controller == null) return;
    if (controller.resetToken == _warpResetToken) return;
    _warpResetToken = controller.resetToken;
    _warpPoints = null;
    _warpLayerId = null;
    _clearWarpGesture();
    if (_pointerTool == 'warp') _pointerTool = '';
    if (mounted) setState(() {});
  }

  @override
  void initState() {
    super.initState();
    _syncPenDraftController(widget.session);
    widget.zoom.addListener(_onZoomChanged);
    widget.warpController?.addListener(_onWarpControllerChanged);
    _attachSessionListeners(widget.session);
    widget.cropValidation?.addListener(_onCropValidationRequested);
    penShapeMode.addListener(_onPenModeChanged);
    _adoptSessionState(widget.session);
    _consumeFrame();
  }

  void _onPenModeChanged() {
    _shapeDraftStart = null;
    _shapeDraftCurrent = null;
    _penDraft = [];
    _penDownDoc = null;
    _penPendingClose = false;
    _lastPenTapAt = Duration.zero;
    _lastPenTapPos = null;
    selectedNodeRef.value = null;
    _syncPenDraftController(widget.session);
    if (_pointerTool == 'pen' ||
        _pointerTool == 'shape' ||
        _pointerTool == 'nodes') {
      _pointerTool = '';
    }
    if (mounted) setState(() {});
  }

  @override
  void didUpdateWidget(CanvasPane oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.zoom != widget.zoom) {
      oldWidget.zoom.removeListener(_onZoomChanged);
      widget.zoom.addListener(_onZoomChanged);
    }
    if (oldWidget.warpController != widget.warpController) {
      oldWidget.warpController?.removeListener(_onWarpControllerChanged);
      widget.warpController?.addListener(_onWarpControllerChanged);
      _warpResetToken = widget.warpController?.resetToken ?? 0;
      _warpPoints = null;
      _warpLayerId = null;
      _clearWarpGesture();
    }
    if (oldWidget.cropValidation != widget.cropValidation) {
      oldWidget.cropValidation?.removeListener(_onCropValidationRequested);
      widget.cropValidation?.addListener(_onCropValidationRequested);
    }
    if (oldWidget.session != widget.session) {
      _inlineEditingLayerId = null;
      _inlineTextFocus.unfocus();
      unawaited(_releaseDirectSurface(notify: false));
      _directSurfaceAttempted = false;
      _directUnavailable = false;
      _directRecoveryAttempts = 0;
      _pinchDeferredGeometry = null;
      _detachSessionListeners(oldWidget.session);
      _attachSessionListeners(widget.session);
      _adoptSessionState(widget.session);
      _discardFrame();
      _consumeFrame();
    }
  }

  @override
  void dispose() {
    widget.zoom.removeListener(_onZoomChanged);
    widget.warpController?.removeListener(_onWarpControllerChanged);
    _detachSessionListeners(widget.session);
    widget.cropValidation?.removeListener(_onCropValidationRequested);
    _viewportTimer?.cancel();
    _viewportTimer = null;
    _pendingGeometry = null;
    _pendingKey = null;
    _pinchDeferredGeometry = null;
    _queuedFrame = null;
    // Invalide les décodages en vol et libère l'image affichée.
    _decodeSerial++;
    if (_strokeActive) {
      _strokeActive = false;
      widget.session.cancelStroke();
    }
    if (_fillGesture.previewActive) {
      _fillGesture.previewActive = false;
      widget.session.cancelFloodFill();
    }
    if (_pointerTool == 'warp') {
      widget.session.endLayerWarpDrag();
    }
    _inlineTextController.dispose();
    _inlineTextFocus.dispose();
    _pointers.clear();
    _frameImage?.dispose();
    _frameImage = null;
    _framePatchImage?.dispose();
    _framePatchImage = null;
    _canvas.dispose();
    unawaited(_releaseDirectSurface(notify: false));
    super.dispose();
  }

  /// Efface l'état de présentation de la frame directe.
  void _clearDirectFrameState() {
    _directFramePresented = false;
    _directFrameGeometry = null;
    _stagedDirectGeometry = null;
  }

  /// Masque la frame directe présentée en reconstruisant si nécessaire.
  void _hideDirectFrame() {
    _setFrameReady(false);
    if (!mounted || !_directFramePresented) return;
    setState(() {
      _directFramePresented = false;
      _directFrameGeometry = null;
    });
  }

  /// Oublie les demandes directes en attente pour forcer une nouvelle trame.
  void _clearPendingDirectRequests() {
    _lastRequestedKey = null;
    _pendingKey = null;
    _pendingGeometry = null;
    _queuedDirectGeometry = null;
  }

  /// Libère la surface native zéro-copie et détache le renderer.
  Future<void> _releaseDirectSurface({bool notify = true}) async {
    final surface = _directSurface;
    _directSurface = null;
    _clearDirectFrameState();
    _queuedDirectGeometry = null;
    if (surface == null) return;
    try {
      await widget.session.detachViewportSurface();
    } catch (_) {}
    try {
      await surface.release();
    } catch (_) {}
    if (notify && mounted) setState(() {});
  }

  /// Signale l'indisponibilité du chemin direct en mode strict et planifie
  /// une unique tentative de recréation de la surface.
  void _markDirectUnavailable(String reason, {bool allowRetry = true}) {
    if (!_requiresDirectViewport) return;
    debugPrint('Rendu GPU zéro-copie indisponible : $reason');
    final changed = !_directUnavailable || _directFailureReason != reason;
    _directUnavailable = true;
    _directFailureReason = reason;
    _clearDirectFrameState();
    if (allowRetry && _directRecoveryAttempts < 1) {
      _directRecoveryAttempts++;
      _directSurfaceAttempted = false;
      _clearPendingDirectRequests();
    }
    if (changed) _rebuildIfMounted();
  }

  /// Relance manuellement l'attache/la présentation directe après une erreur
  /// stricte (par exemple après avoir retiré un réglage non pris en charge).
  void _retryDirectViewport() {
    if (!mounted || !_requiresDirectViewport) return;
    if (!_directSurfacePending) {
      _directSurfaceAttempted = false;
    }
    _directRecoveryAttempts = 0;
    _clearPendingDirectRequests();
    _directFailureReason = 'présentation directe refusée';
    setState(() {});
  }

  /// Tente d'attacher une surface native zéro-copie au renderer GPU.
  Future<void> _maybeAttachDirectSurface(_ViewportGeometry? geometry) async {
    if (geometry == null ||
        _directSurface != null ||
        _directSurfacePending ||
        _directSurfaceAttempted) {
      return;
    }
    if (!widget.session.supportsDirectViewport) {
      _directSurfaceAttempted = true;
      if (_requiresDirectViewport && !_directUnavailable) {
        _markDirectUnavailable('support direct absent', allowRetry: false);
      }
      return;
    }
    final session = widget.session;
    final strict = session.requiresDirectViewport;
    _directSurfaceAttempted = true;
    _directSurfacePending = true;
    ZeroCopyCanvasSurface? allocated;
    Future<void> releaseAllocated() async {
      final surface = allocated;
      allocated = null;
      if (surface == null) return;
      try {
        await surface.release();
      } catch (_) {}
    }

    try {
      final surface = await PlatformZeroCopySurface.instance
          .createCanvasSurface(
            width: geometry.outWidth,
            height: geometry.outHeight,
          );
      if (surface == null) {
        if (strict && mounted && widget.session == session) {
          _markDirectUnavailable('création de surface impossible');
        }
        return;
      }
      allocated = surface;
      if (!mounted || widget.session != session) {
        await releaseAllocated();
        return;
      }
      final attached = await session.attachViewportSurface(
        surfaceId: surface.textureId,
        width: surface.width,
        height: surface.height,
      );
      if (!attached) {
        await releaseAllocated();
        if (strict && mounted && widget.session == session) {
          _markDirectUnavailable('attachement de surface refusé');
        }
        return;
      }
      if (!mounted || widget.session != session) {
        await session.detachViewportSurface();
        await releaseAllocated();
        return;
      }
      _directSurface = surface;
      allocated = null;
      _clearDirectFrameState();
      final hadError = _directUnavailable;
      _directUnavailable = false;
      // Force une demande immédiate : la première frame sortira en zéro-copie.
      _lastRequestedKey = null;
      _contentChanged = true;
      final deferred = _queuedDirectGeometry;
      _queuedDirectGeometry = null;
      final pending = deferred ?? _pendingGeometry ?? geometry;
      if (hadError && mounted) _rebuildIfMounted();
      _scheduleFrameRequest(pending, delay: Duration.zero);
    } catch (error) {
      debugPrint('Surface zéro-copie indisponible : $error');
      await releaseAllocated();
      if (strict && mounted && widget.session == session) {
        _markDirectUnavailable('exception : $error');
      }
    } finally {
      _directSurfacePending = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final doc = session.document;
    if (doc == null) {
      return const Center(child: Text('Aucun document'));
    }

    return LayoutBuilder(
      builder: (context, constraints) {
        final rulerOffset = session.showRulers ? _ruler : 0.0;
        // La zone visible couvre tout l'écran, barre de navigation système
        // comprise : la frame et le cadrage incluent donc cette bande.
        final viewport = Size(
          math.max(1, constraints.maxWidth - rulerOffset),
          math.max(1, constraints.maxHeight - rulerOffset),
        );
        final fit = math.max(
          0.0001,
          math.min(
            (viewport.width - 56) / doc.width,
            (viewport.height - 56) / doc.height,
          ),
        );
        // Le fit est publié hors build pour l'indicateur de zoom de l'en-tête,
        // une seule fois par valeur.
        _canvas.publishFit(
          fit: fit,
          currentFit: widget.zoom.fitScale,
          onPublish: (value) {
            if (!mounted) return;
            if (widget.zoom.fitScale <= 0 ||
                (widget.zoom.fitScale - value).abs() >= 0.000001) {
              widget.zoom.setFit(value);
            }
          },
        );
        final zoomFactor = widget.zoom.factor;
        _builtZoomFactor = zoomFactor;
        final display = fit * zoomFactor;
        final canvasSize = Size(doc.width * display, doc.height * display);
        final origin = Offset(
          (viewport.width - canvasSize.width) / 2 + _pan.dx,
          (viewport.height - canvasSize.height) / 2 + _pan.dy,
        );

        // M3 : décrit la fenêtre visible, en coordonnées document. Les effets
        // de bord (surface directe, demande de frame) partent après la frame.
        _canvas
          ..displayOrigin = origin
          ..displayScale = display
          ..viewportSize = Size(constraints.maxWidth, constraints.maxHeight);

        final geometry = _geometryFor(
          doc: doc,
          origin: origin,
          display: display,
          canvasSize: canvasSize,
          viewport: viewport,
          devicePixelRatio: MediaQuery.devicePixelRatioOf(context),
        );
        _currentGeometry = geometry;
        if (geometry != null) {
          if (_pinching) {
            // Pincement actif : on garde la dernière géométrie pour la demande
            // post-geste, sans attacher/dimensionner de surface native.
            _pinchDeferredGeometry = geometry;
          } else {
            _canvas.schedulePostBuild(() {
              if (!mounted || widget.session != session) return;
              if (_directSurface == null &&
                  !_directSurfacePending &&
                  !_directSurfaceAttempted) {
                unawaited(_maybeAttachDirectSurface(geometry));
              }
              if (!_requiresDirectViewport || !_directUnavailable) {
                _scheduleFrameRequest(geometry);
              }
            });
          }
        }

        if (_requiresDirectViewport && _directUnavailable) {
          return _DirectViewportError(
            reason: _directFailureReason,
            onRetry: _retryDirectViewport,
          );
        }

        if (widget.loading) {
          return const _CanvasLoadingView();
        }

        // La frame couvre uniquement la portion visible du document (pas les
        // marges hors canevas). Sa destination est calculée depuis la fenêtre
        // réellement affichée (frame readback ou dernière frame directe
        // présentée) : si la vue a bougé depuis, la frame reste collée au
        // document au lieu d'être étirée dans la nouvelle zone visible
        // (déformation au débordement).
        final directTextureId =
            _directPresentationActive && _directFramePresented
            ? _directSurface!.textureId
            : null;
        final frameViewport = directTextureId != null
            ? null
            : _displayedFrame?.viewport;
        final frameRect = directTextureId != null
            ? _frameRectForGeometry(_directFrameGeometry ?? geometry, display)
            : (frameViewport != null
                  ? Rect.fromLTWH(
                      frameViewport.x * display,
                      frameViewport.y * display,
                      frameViewport.width * display,
                      frameViewport.height * display,
                    )
                  : _frameRectForGeometry(geometry, display));

        return Stack(
          children: [
            Positioned.fill(
              child: _buildGestureLayer(
                session: session,
                doc: doc,
                frameRect: frameRect,
                directTextureId: directTextureId,
                origin: origin,
                canvasSize: canvasSize,
                viewport: viewport,
              ),
            ),
            if (session.activeToolId == 'text' && _inlineEditingLayerId != null)
              _buildInlineTextEditor(session, origin, display),
            if (session.showRulers) ...[
              Positioned(
                top: 0,
                left: rulerOffset,
                right: 0,
                height: _ruler,
                child: RepaintBoundary(
                  child: CustomPaint(
                    painter: _RulerPainter(
                      horizontal: true,
                      origin: origin,
                      scale: display,
                      docLength: doc.width,
                    ),
                  ),
                ),
              ),
              Positioned(
                top: rulerOffset,
                left: 0,
                width: _ruler,
                height: viewport.height,
                child: RepaintBoundary(
                  child: CustomPaint(
                    painter: _RulerPainter(
                      horizontal: false,
                      origin: origin,
                      scale: display,
                      docLength: doc.height,
                    ),
                  ),
                ),
              ),
              Positioned(
                top: 0,
                left: 0,
                width: _ruler,
                height: _ruler,
                child: RepaintBoundary(
                  child: Container(
                    color: Pal.surface,
                    child: const Icon(
                      Icons.straighten,
                      size: 12,
                      color: Pal.textFaint,
                    ),
                  ),
                ),
              ),
            ],
            if (session.previewBypass)
              Positioned(
                top: rulerOffset + Gaps.m,
                left: rulerOffset + Gaps.m,
                child: IgnorePointer(
                  child: Semantics(
                    liveRegion: true,
                    label: 'Aperçu avant réglages actif',
                    child: Container(
                      key: const ValueKey('canvas-before-badge'),
                      padding: const EdgeInsets.symmetric(
                        horizontal: 10,
                        vertical: 6,
                      ),
                      decoration: BoxDecoration(
                        color: Pal.surfaceHigh.withValues(alpha: 0.92),
                        borderRadius: BorderRadius.circular(Radii.pill),
                        border: Border.all(
                          color: Pal.warn.withValues(alpha: 0.8),
                        ),
                        boxShadow: [
                          BoxShadow(
                            color: Colors.black.withValues(alpha: 0.35),
                            blurRadius: 10,
                            offset: const Offset(0, 3),
                          ),
                        ],
                      ),
                      child: const Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Icon(
                            Icons.visibility_outlined,
                            size: 14,
                            color: Pal.warn,
                          ),
                          SizedBox(width: 5),
                          Text(
                            'Avant',
                            style: TextStyle(
                              fontSize: 11.5,
                              fontWeight: FontWeight.w700,
                              color: Pal.warn,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            if (_fillGesture.dragStarted)
              ToleranceIndicatorOverlay(
                gesture: _fillGesture,
                keyPrefix: 'fill-tolerance',
                rulerOffset: rulerOffset,
              ),
            if (_colorSelectionGesture.dragStarted)
              ToleranceIndicatorOverlay(
                gesture: _colorSelectionGesture,
                keyPrefix: 'color-selection-tolerance',
                rulerOffset: rulerOffset,
              ),
            if (session.activeToolId == 'pen' &&
                !penShapeMode.value &&
                widget.penDraftController == null)
              _buildPenOverlayButtons(session),
          ],
        );
      },
    );
  }

  Widget _buildPenOverlayButtons(PixelitySession session) {
    final canValidate = _penDraft.length >= 2;
    final padding = MediaQuery.paddingOf(context);
    return Positioned.fill(
      child: Padding(
        padding: EdgeInsets.only(
          left: padding.left + 8 + 46 + 8,
          top: padding.top + 8 + 48 + 6,
          right: padding.right + 8,
          bottom: padding.bottom + 8,
        ),
        child: Align(
          alignment: Alignment.centerLeft,
          child: KeyedSubtree(
            key: const ValueKey('pen-bottom-pill'),
            child: BottomPill(
              key: const ValueKey('pen-validate-pill'),
              child: PenDraftActions(
                onValidate: canValidate
                    ? () => _finishPen(session, closed: false)
                    : null,
              ),
            ),
          ),
        ),
      ),
    );
  }

  void _syncPenDraftController(PixelitySession session) {
    final controller = widget.penDraftController;
    if (controller == null) return;
    final count = _penDraft.length;
    controller.sync(
      pointCount: count,
      onFinish: count > 0 ? () => _finishPen(session, closed: false) : null,
      onUndoLastPoint: count > 0 ? () => _undoLastPenPoint(session) : null,
    );
  }

  void _undoLastPenPoint(PixelitySession session) {
    if (_penDraft.isEmpty) return;
    _penDraft = _penDraft.sublist(0, _penDraft.length - 1);
    _penPendingClose = false;
    _penDownDoc = null;
    _lastPenTapAt = Duration.zero;
    _lastPenTapPos = null;
    _syncPenDraftController(session);
    if (mounted) setState(() {});
  }

  static Rect _frameRectForGeometry(
    _ViewportGeometry? geometry,
    double display,
  ) {
    if (geometry == null) return Rect.zero;
    return Rect.fromLTWH(
      geometry.x * display,
      geometry.y * display,
      geometry.width * display,
      geometry.height * display,
    );
  }

  static bool _sameGeometryViewport(
    _ViewportGeometry? a,
    _ViewportGeometry? b,
  ) {
    if (a == null || b == null) return false;
    return a.docId == b.docId &&
        a.x == b.x &&
        a.y == b.y &&
        a.width == b.width &&
        a.height == b.height;
  }

  // --- frames du cœur (M3) -------------------------------------------------

  /// Identité stable du document : un nouveau document invalide la frame.
  static String? _docIdOf(PixelityDocument? doc) {
    if (doc == null) return null;
    return '${doc.name}|${doc.width}x${doc.height}|${doc.seed}';
  }

  static String _adjustmentStateOf(PixelitySession session) =>
      '${session.document?.colorSpace ?? ''}|'
      '${session.previewBypass ? 1 : 0}';

  /// Empreinte des données qui modifient le rendu : dimensions effectives,
  /// révision de contenu du cœur (qui couvre calques, contenu, vue et
  /// historique restauré) et état M5 (profil, avant/après). Les événements
  /// sans effet visuel (sélection, outil, préférences) ne relancent pas de
  /// rendu.
  String _contentSignatureOf(PixelitySession session) {
    final doc = session.document;
    if (doc == null) return '';
    return '${doc.width}x${doc.height}:${session.contentRevision}:'
        '${_adjustmentStateOf(session)}';
  }

  /// Annule tout geste d'outil en cours et efface ses aperçus locaux.
  void _cancelActiveGesture(PixelitySession session, {bool resetWarp = false}) {
    if (_strokeActive) {
      session.cancelStroke();
      _strokeActive = false;
    }
    if (_pointerTool == 'fill' || _fillGesture.previewActive) {
      _cancelFillGesture(session);
    }
    if (_pointerTool == 'colorSelect' || _colorSelectionGesture.previewActive) {
      _cancelColorSelectionGesture(session);
    }
    _clearToolDrafts();
    if (resetWarp) {
      _warpPoints = null;
      _warpLayerId = null;
    }
  }

  void _onSessionChanged() {
    final session = widget.session;
    final toolId = session.activeToolId;
    final previousToolId = _lastToolId;
    if (_inlineEditingLayerId != null) {
      final selected = session.selectedLayer;
      if (toolId != 'text' ||
          selected == null ||
          selected.id != _inlineEditingLayerId ||
          selected.kind != LayerKind.text) {
        _inlineEditingLayerId = null;
        _inlineTextFocus.unfocus();
        if (mounted) setState(() {});
      } else {
        final content = selected.text?.content ?? '';
        if (_inlineTextController.text != content) {
          _inlineTextController.value = TextEditingValue(
            text: content,
            selection: TextSelection.collapsed(offset: content.length),
          );
        }
      }
    }
    var toolChanged = false;
    if (toolId != _lastToolId) {
      // Quitter le rognage sans validation annule le cadre en cours.
      _lastToolId = toolId;
      toolChanged = true;
      _cancelActiveGesture(session, resetWarp: true);
      _lastCropRatio = toolId == 'crop'
          ? _optionChoice(session, 'ratio', 'Libre')
          : null;
      _cropFrame = _initialCropFrame(session);
    }
    final arrangeMode = toolId == 'arrange'
        ? _optionChoice(session, 'mode', 'Classique')
        : null;
    final arrangeModeChanged = !toolChanged && arrangeMode != _lastArrangeMode;
    _lastArrangeMode = arrangeMode;
    if (arrangeModeChanged) {
      // Bascule Classique ↔ Déformation dans Disposition : mêmes nettoyages
      // qu'un changement d'outil pour ne pas conserver un geste en cours.
      _cancelActiveGesture(session, resetWarp: true);
    }
    final drawMode = toolId == 'draw'
        ? _optionChoice(session, 'mode', 'Peinture')
        : null;
    final drawModeChanged = !toolChanged && drawMode != _lastDrawMode;
    _lastDrawMode = drawMode;
    if (drawModeChanged) {
      // Changement de mode dans Dessin (ex. Remplissage → Peinture) : annule
      // le geste de remplissage ou de trait en cours avant de changer de
      // comportement.
      _cancelActiveGesture(session);
    }
    final selectShape = toolId == catalog.selectToolId
        ? _optionChoice(session, 'shape', 'Rectangle')
        : null;
    final selectShapeChanged = !toolChanged && selectShape != _lastSelectShape;
    _lastSelectShape = selectShape;
    if (selectShapeChanged) {
      // Rectangle ↔ Couleur : annule le geste de sélection en cours (tracé
      // rectangle ou aperçu couleur) avant de changer de forme.
      _cancelActiveGesture(session);
    }
    if (toolId == 'crop') {
      final ratioLabel = _optionChoice(session, 'ratio', 'Libre');
      if (ratioLabel != _lastCropRatio) {
        _lastCropRatio = ratioLabel;
        final doc = session.document;
        final bounds = _cropBounds(session);
        if (doc != null && bounds != null) {
          final current = _cropFrame;
          final base = current == null ? bounds : current.intersect(bounds);
          final safeBase = base.width >= 1 && base.height >= 1 ? base : bounds;
          _cropFrame = _fitCropFrameToRatio(
            safeBase,
            bounds,
            _cropRatio(session, doc),
          );
          if (mounted) setState(() {});
        }
      }
    }
    final selectedLayer = session.selectedLayer;
    final selectedVector = selectedLayer?.vector;
    final selectedTextFrameKey = _selectedTextFrameKey(selectedLayer);
    final selectedTextFrameChanged =
        selectedTextFrameKey != _lastSelectedTextFrameKey;
    final selectedLayerChanged = selectedLayer?.id != _lastSelectedLayerId;
    if (selectedLayerChanged) {
      _warpPoints = null;
      _warpLayerId = null;
      _clearWarpGesture();
      if (_pointerTool == 'warp') _pointerTool = '';
    }
    final historyIndex = session.historyIndex;
    final historyLength = session.history.length;
    if (historyIndex != _lastHistoryIndex ||
        historyLength != _lastHistoryLength) {
      _lastHistoryIndex = historyIndex;
      _lastHistoryLength = historyLength;
      if (_pointerTool != 'warp') {
        _warpPoints = null;
        _warpLayerId = null;
      }
    }
    final gradientOverlayChanged =
        _lastShapeGradientOverlayVisible !=
            session.shapeGradientOverlayVisible ||
        _lastShapeGradientSelectedStop != session.shapeGradientSelectedStop;
    final selectionIdsKey = _selectionIdsKey(session);
    final multiSelectionChanged = selectionIdsKey != _lastSelectedLayerIdsKey;
    final selectionChanged =
        selectedLayerChanged || !identical(selectedVector, _lastSelectedVector);
    final drawOutlineBounds = toolId == 'draw'
        ? _layerDocumentBounds(session, selectedLayer)
        : null;
    final drawOutlineChanged =
        toolId == 'draw' && drawOutlineBounds != _lastDrawOutlineBounds;
    _lastDrawOutlineBounds = drawOutlineBounds;
    final selectionKey = _selectionSignature(session);
    final pixelSelectionChanged = selectionKey != _lastSelectionKey;
    _lastSelectionKey = selectionKey;
    if (toolId == 'crop' && selectedLayerChanged) {
      _cropFrame = _initialCropFrame(session);
    }
    if (toolId == 'pen' && selectionChanged) {
      if (selectedLayer?.id != _lastSelectedLayerId) {
        selectedNodeRef.value = null;
        _nodeDragOverride = null;
        _nodeDragHit = null;
      } else if (_nodeDragHit == null) {
        _nodeDragOverride = null;
      }
    }
    _lastSelectedLayerId = selectedLayer?.id;
    _lastSelectedLayerIdsKey = selectionIdsKey;
    _lastSelectedVector = selectedVector;
    _lastSelectedTextFrameKey = selectedTextFrameKey;
    _lastShapeGradientOverlayVisible = session.shapeGradientOverlayVisible;
    _lastShapeGradientSelectedStop = session.shapeGradientSelectedStop;
    if (mounted &&
        (arrangeModeChanged ||
            drawModeChanged ||
            selectShapeChanged ||
            pixelSelectionChanged ||
            (toolChanged &&
                (previousToolId == 'pen' ||
                    toolId == 'pen' ||
                    previousToolId == 'warp' ||
                    toolId == 'warp' ||
                    _isM7Tool(toolId) ||
                    toolId == 'crop' ||
                    toolId == 'hand' ||
                    previousToolId == 'hand' ||
                    toolId == 'draw' ||
                    previousToolId == 'draw' ||
                    toolId == catalog.layerSelectToolId)) ||
            (_isWarpMode(session) && selectedLayerChanged) ||
            (toolId == 'pen' && (selectionChanged || gradientOverlayChanged)) ||
            (toolId == 'arrange' &&
                (selectionChanged ||
                    (!_textFrameResizeActive && selectedTextFrameChanged))) ||
            (toolId == catalog.layerSelectToolId &&
                (selectionChanged || multiSelectionChanged)) ||
            (toolId == 'hand' && (selectionChanged || multiSelectionChanged)) ||
            (toolId == 'text' && (selectionChanged || multiSelectionChanged)) ||
            (toolId == 'draw' &&
                (selectionChanged ||
                    multiSelectionChanged ||
                    drawOutlineChanged)) ||
            (toolId == 'text' && _inlineEditingLayerId != null) ||
            (toolId == 'crop' && selectedLayerChanged))) {
      setState(() {});
    }
    final docId = _docIdOf(session.document);

    if (docId != _docId) {
      // Nouveau document : la frame précédente n'a plus de sens, y compris
      // la texture native déjà présentée par le chemin zéro-copie.
      _adoptSessionState(session);
      _discardFrame();
      _clearDirectFrameState();
      _consumeFrame();
      if (mounted) setState(() {});
      return;
    }

    _consumeFrame();

    final signature = _contentSignatureOf(session);
    if (signature != _contentSignature) {
      _contentSignature = signature;
      final adjustmentState = _adjustmentStateOf(session);
      final adjustmentChanged = adjustmentState != _adjustmentState;
      final settingsChanged =
          adjustmentChanged || session.contentRevision != _lastContentRevision;
      _adjustmentState = adjustmentState;
      _lastContentRevision = session.contentRevision;
      if (adjustmentChanged && mounted) setState(() {});
      // Le contenu a changé : la frame courante ne satisfait plus la vue.
      _lastRequestedKey = null;
      _contentChanged = true;
      if (_requiresDirectViewport && _directUnavailable && !_pinching) {
        // L'état du document a changé (ex. annulation d'un réglage non pris
        // en charge) : on retente l'attache directe une fois, sans quitter
        // l'écran d'erreur tant que la présentation n'a pas réussi.
        _directSurfaceAttempted = false;
        _directRecoveryAttempts = 0;
        _rebuildIfMounted();
      }
      final geometry = _currentGeometry;
      if (geometry != null &&
          !(_requiresDirectViewport && _directUnavailable)) {
        final directActive = _directPresentationActive;
        final rustQuick = !_panning && !_pinching;
        final strokeDelay =
            rustQuick &&
            (_isBrushTool(session) ||
                _isRetouchTool(session) ||
                _isWarpGridTool(session) ||
                _isFillTool(session));
        // En présentation directe zéro-copie, la frame Rust est déjà sur le
        // GPU et `presentViewport` coalesce latest-wins : inutile d'attendre
        // un anti-rebond de 16 ms. Le chemin readback garde ses délais.
        final delay = directActive
            ? Duration.zero
            : (strokeDelay
                  ? _strokeDebounce
                  : (rustQuick && _arrangeLiveMove
                        ? Duration.zero
                        : (rustQuick && settingsChanged
                              ? _adjustmentDebounce
                              : _viewportDebounce)));
        _scheduleFrameRequest(geometry, delay: delay);
      }
    }
  }

  /// Décode la dernière frame publiée si elle est plus récente que l'affichée.
  void _consumeFrame() {
    // Mode strict : le readback/décodage CPU est interdit.
    if (_requiresDirectViewport) return;
    final frame = widget.session.canvasFrame;
    if (frame == null || !frame.isValid) return;
    if (identical(frame, _displayedFrame) || identical(frame, _queuedFrame)) {
      return;
    }
    // Une révision inférieure est obsolète ; une révision égale peut décrire
    // un autre viewport (pan/zoom) et doit donc être affichée. On évite en
    // revanche de relancer un décodage si révision, région et pixels sont
    // identiques à la frame affichée/en cours de décodage.
    if (frame.revision < _frameRevision) return;
    final displayed = _displayedFrame;
    if (displayed != null && sameCanvasFrame(frame, displayed)) return;
    final queued = _queuedFrame;
    if (queued != null && sameCanvasFrame(frame, queued)) return;
    final docId = _docIdOf(widget.session.document);
    if (docId == null) return;
    _queuedFrame = frame;
    _decodeFrame(frame, docId, _lastRequestedGeometry);
  }

  void _decodeFrame(
    CanvasFrame frame,
    String docId,
    _ViewportGeometry? requested,
  ) {
    if (_requiresDirectViewport) return;
    final serial = ++_decodeSerial;
    final premultiplied = isFramePremultiplied(frame);
    final region = frame.updatedRegion;
    if (region != null) {
      // Sans base plein cadre décodée (première frame en cours de décodage),
      // on ignore ce patch cumulé : le prochain patch ou la frame pleine du
      // relâchement contiendra de toute façon l'état courant.
      if (!_canPatchFrame(frame)) {
        if (identical(_queuedFrame, frame)) _queuedFrame = null;
        return;
      }
      final pixelRect = Rect.fromLTRB(
        region.left.floor().clamp(0, frame.width).toDouble(),
        region.top.floor().clamp(0, frame.height).toDouble(),
        region.right.ceil().clamp(0, frame.width).toDouble(),
        region.bottom.ceil().clamp(0, frame.height).toDouble(),
      );
      final patchWidth = pixelRect.width.round();
      final patchHeight = pixelRect.height.round();
      if (patchWidth > 0 &&
          patchHeight > 0 &&
          frame.pixels.length == patchWidth * patchHeight * 4) {
        // Le patch cumulé depuis la base est déjà croppé et prémultiplié côté
        // Rust sur GPU : décodage direct, sans recomposition plein tampon.
        final bytes = premultiplied
            ? frame.pixels
            : premultiplyRgba(frame.pixels);
        ui.decodeImageFromPixels(
          bytes,
          patchWidth,
          patchHeight,
          ui.PixelFormat.rgba8888,
          (image) {
            if (!mounted || serial != _decodeSerial || docId != _docId) {
              image.dispose();
              return;
            }
            if (frame.revision < _frameRevision) {
              image.dispose();
              return;
            }
            _applyPatch(image, frame, requested, pixelRect);
          },
        );
        return;
      }
    }
    _fullDecodePending = true;
    ui.decodeImageFromPixels(
      // Décodage direct du tampon FRB sur les frames GPU prémultipliées.
      premultiplied ? frame.pixels : premultiplyRgba(frame.pixels),
      frame.width,
      frame.height,
      ui.PixelFormat.rgba8888,
      (image) {
        // Réponse obsolète (décodage plus récent, document changé, widget
        // démonté) : on libère l'image sans l'afficher.
        if (!mounted || serial != _decodeSerial || docId != _docId) {
          image.dispose();
          return;
        }
        if (frame.revision < _frameRevision) {
          image.dispose();
          return;
        }
        _applyFrame(image, frame, requested);
      },
    );
  }

  bool _canPatchFrame(CanvasFrame frame) {
    if (_frameImage == null || _fullDecodePending) return false;
    final base = _displayedFrame;
    if (base == null) return false;
    return base.width == frame.width &&
        base.height == frame.height &&
        base.viewport == frame.viewport;
  }

  void _adoptFrame(CanvasFrame frame) {
    _frameRevision = frame.revision;
    _displayedFrame = frame;
  }

  void _syncRequestedKey(CanvasFrame frame, _ViewportGeometry? requested) {
    // La frame reçue satisfait la dernière demande : même sans changement de
    // géométrie, la clé de déduplication suit la nouvelle révision. Si une
    // autre demande a été envoyée entre-temps, elle reste à satisfaire.
    final docId = _docId;
    if (requested != null &&
        identical(requested, _lastRequestedGeometry) &&
        requested.docId == docId) {
      _lastRequestedKey = requested.keyWith(frame.revision);
    }
  }

  void _applyFrame(
    ui.Image image,
    CanvasFrame frame,
    _ViewportGeometry? requested,
  ) {
    final previous = _frameImage;
    final previousPatch = _framePatchImage;
    _fullDecodePending = false;
    _queuedFrame = null;
    setState(() {
      _frameImage = image;
      _framePatchImage = null;
      _framePatchPixelRect = null;
      _adoptFrame(frame);
    });
    _setFrameReady(true);
    _syncRequestedKey(frame, requested);
    if (previous != null) {
      // Laisse passer la frame en cours d'affichage avant de libérer l'image.
      WidgetsBinding.instance.addPostFrameCallback((_) => previous.dispose());
    }
    if (previousPatch != null) {
      WidgetsBinding.instance.addPostFrameCallback(
        (_) => previousPatch.dispose(),
      );
    }
  }

  void _applyPatch(
    ui.Image image,
    CanvasFrame frame,
    _ViewportGeometry? requested,
    Rect pixelRect,
  ) {
    final previousPatch = _framePatchImage;
    _queuedFrame = null;
    setState(() {
      _framePatchImage = image;
      _framePatchPixelRect = pixelRect;
      _adoptFrame(frame);
    });
    _setFrameReady(true);
    _syncRequestedKey(frame, requested);
    if (previousPatch != null) {
      WidgetsBinding.instance.addPostFrameCallback(
        (_) => previousPatch.dispose(),
      );
    }
  }

  void _discardFrame() {
    _setFrameReady(false);
    _viewportTimer?.cancel();
    _viewportTimer = null;
    _pendingKey = null;
    _pendingGeometry = null;
    _pinchDeferredGeometry = null;
    _pendingDelay = Duration.zero;
    _lastRequestedKey = null;
    _lastRequestedGeometry = null;
    _currentGeometry = null;
    _frameRevision = 0;
    _displayedFrame = null;
    _queuedFrame = null;
    _contentChanged = false;
    _decodeSerial++;
    _fullDecodePending = false;
    _framePatchPixelRect = null;
    final image = _frameImage;
    final patch = _framePatchImage;
    _frameImage = null;
    _framePatchImage = null;
    if (image != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) => image.dispose());
    }
    if (patch != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) => patch.dispose());
    }
  }

  /// Vrai pendant le redimensionnement interactif d'une boîte texte.
  bool get _textFrameResizeActive => _textFrameResizeId != null;

  /// Vrai pendant un geste Disposition qui modifie le document en direct
  /// (déplacement de calque ou redimensionnement de boîte texte).
  bool get _arrangeLiveMove =>
      _textFrameResizeActive ||
      (_pointerTool == 'arrange' &&
          _arrangeStart != null &&
          _arrangeDelta != Offset.zero);

  /// Vrai pendant un geste qui produit des frames de travail réduites :
  /// trait/retouche ou déplacement de calque Disposition en cours.
  bool get _workingFrameActive => _strokeActive || _arrangeLiveMove;

  /// Géométrie de la fenêtre visible, en coordonnées document et en pixels
  /// écran. Renvoie `null` si le document ou la vue est dégénéré.
  _ViewportGeometry? _geometryFor({
    required PixelityDocument doc,
    required Offset origin,
    required double display,
    required Size canvasSize,
    required Size viewport,
    required double devicePixelRatio,
  }) {
    final docId = _docIdOf(doc);
    if (docId == null || doc.width <= 0 || doc.height <= 0) return null;
    if (!display.isFinite || display <= 0) return null;
    if (!viewport.width.isFinite || viewport.width <= 0) return null;
    if (!viewport.height.isFinite || viewport.height <= 0) return null;

    // Intersection entre la surface du document et la fenêtre visible, en
    // coordonnées logiques de la surface. Demander toute la fenêtre (marges
    // incluses) transférait et décodait inutilement plusieurs mégapixels par
    // frame sur téléphone (4 à 5× trop de pixels autour d'un canevas 2:1).
    final left = math.max(0.0, -origin.dx);
    final top = math.max(0.0, -origin.dy);
    final right = math.min(canvasSize.width, viewport.width - origin.dx);
    final bottom = math.min(canvasSize.height, viewport.height - origin.dy);
    if (right <= left || bottom <= top) return null;

    // Pré-rendu d'une marge autour de la zone visible (limitée au document) :
    // pendant un pan/zoom, la portion qui entre à l'écran est déjà affichée
    // sans attendre la frame suivante. La marge vaut 100 % de la zone visible
    // de chaque côté (jusqu'à 3× la zone visible, plafonné à [_maxFrameSide]).
    // Pendant un trait ou un déplacement Disposition, on ne pan/zoom pas :
    // on ne demande que la zone visible et on plafonne la résolution de
    // travail à [_maxStrokeFrameSide] / [_maxStrokeFramePixels].
    // En présentation directe zéro-copie, la frame est peinte sur une surface
    // native attachée : changer ses dimensions reconfigure le swapchain wgpu
    // (`SurfaceProducer.setSize`) à chaque début/fin de geste. Les plafonds de
    // frame de travail sont réservés au transport readback/CPU ; avec une
    // surface directe active, la géométrie reste donc stable pendant les
    // gestes (seuls un vrai changement de viewport/rotation la fait varier).
    final directActive = _directPresentationActive;
    final working = !directActive && _workingFrameActive;
    final drag = !directActive && !_strokeActive && _arrangeLiveMove;
    final overscan = working ? 0.0 : _overscanFraction;
    final maxSide = drag
        ? _maxDragFrameSide
        : (working ? _maxStrokeFrameSide : _maxFrameSide);
    final marginX = (right - left) * overscan;
    final marginY = (bottom - top) * overscan;
    final requestLeft = math.max(0.0, left - marginX);
    final requestTop = math.max(0.0, top - marginY);
    final requestRight = math.min(canvasSize.width, right + marginX);
    final requestBottom = math.min(canvasSize.height, bottom + marginY);

    final x = requestLeft / display;
    final y = requestTop / display;
    final width = (requestRight - requestLeft) / display;
    final height = (requestBottom - requestTop) / display;
    if (!x.isFinite || !y.isFinite || !width.isFinite || !height.isFinite) {
      return null;
    }
    if (width <= 0 || height <= 0) return null;

    // Taille de sortie : pixels physiques de la zone pré-rendue (visible +
    // marge), bornée à [_maxFrameSide].
    final ratio = devicePixelRatio.isFinite && devicePixelRatio > 0
        ? devicePixelRatio
        : 1.0;
    var outWidth = (requestRight - requestLeft) * ratio;
    var outHeight = (requestBottom - requestTop) * ratio;
    if (working) {
      final budget = drag ? _maxDragFramePixels : _maxStrokeFramePixels;
      final pixels = outWidth * outHeight;
      if (pixels > budget) {
        final scale = math.sqrt(budget / pixels);
        outWidth *= scale;
        outHeight *= scale;
      }
    }
    final largest = math.max(outWidth, outHeight);
    if (largest > maxSide) {
      final scale = maxSide / largest;
      outWidth *= scale;
      outHeight *= scale;
    }
    final outPixelsW = math.max(1, math.min(maxSide, outWidth.round()));
    final outPixelsH = math.max(1, math.min(maxSide, outHeight.round()));

    return _ViewportGeometry(
      docId: docId,
      x: x,
      y: y,
      width: width,
      height: height,
      outWidth: outPixelsW,
      outHeight: outPixelsH,
    );
  }

  /// Demande une frame si la géométrie (ou la révision) a changé.
  ///
  /// La première demande part après la frame courante ; les suivantes sont
  /// regroupées par anti-rebond pour ne pas saturer le pont FFI. Un contenu
  /// modifié (déplacement de calque, réglage, trait) garde l'anti-rebond
  /// court même si une frame précédente se termine pendant le geste.
  bool get _directPresentationActive =>
      _directSurface != null && !_directSurface!.isReleased;

  void _scheduleFrameRequest(_ViewportGeometry geometry, {Duration? delay}) {
    if (_pinching) {
      // Aucune requête pendant un pincement actif : la texture déjà présentée
      // reste ancrée au document et la surface native n'est pas redimensionnée.
      _pinchDeferredGeometry = geometry;
      return;
    }
    final key = geometry.keyWith(_frameRevision);
    final effectiveDelay =
        delay ??
        (_contentChanged
            ? (_arrangeLiveMove ? Duration.zero : _adjustmentDebounce)
            : _viewportDebounce);
    final directActive = _directPresentationActive;
    // Même demande déjà programmée : on la garde (l'indicateur de contenu
    // décidera de l'envoyer), sans repousser l'anti-rebond. Un changement de
    // contenu peut en revanche raccourcir un anti-rebond de pan/zoom en cours.
    if (key == _pendingKey) {
      _pendingGeometry = geometry;
      if (_frameDispatchScheduled || _directDispatchScheduled) return;
      if (effectiveDelay == Duration.zero) {
        _viewportTimer?.cancel();
        _viewportTimer = null;
        _pendingDelay = Duration.zero;
        if (directActive) {
          _scheduleDirectFrameDispatch();
        } else {
          _scheduleFrameDispatch();
        }
      } else if (_viewportTimer != null && effectiveDelay < _pendingDelay) {
        _viewportTimer!.cancel();
        _viewportTimer = null;
        _armViewportTimer(effectiveDelay);
      }
      return;
    }
    if (!_contentChanged && key == _lastRequestedKey) return;

    _pendingGeometry = geometry;
    _pendingKey = key;
    _pendingDelay = effectiveDelay;
    _viewportTimer?.cancel();
    _viewportTimer = null;

    if (_lastRequestedGeometry == null || effectiveDelay == Duration.zero) {
      // Première demande et délai nul : envoi au prochain callback de vsync
      // (ou directement en surface native, sans réveiller Flutter pour un
      // callback post-frame inutile), toujours hors du build.
      if (directActive) {
        _scheduleDirectFrameDispatch();
      } else {
        _scheduleFrameDispatch();
      }
    } else {
      _armViewportTimer(effectiveDelay);
    }
  }

  void _armViewportTimer(Duration delay) {
    _pendingDelay = delay;
    _viewportTimer = Timer(delay, () {
      _viewportTimer = null;
      if (!mounted) return;
      if (_directPresentationActive) {
        _scheduleDirectFrameDispatch();
      } else {
        _scheduleFrameDispatch();
      }
    });
  }

  /// Dispatch direct : la demande FFI part dans un microtask (hors build),
  /// sans provoquer une frame Flutter vide. La frame Flutter suivante est
  /// réveillée uniquement par `surface.present()` une fois Rust présenté.
  void _scheduleDirectFrameDispatch() {
    if (_directDispatchScheduled) return;
    _directDispatchScheduled = true;
    scheduleMicrotask(() {
      _directDispatchScheduled = false;
      if (!mounted) return;
      _canvas.flushPendingPostBuild();
      if (!mounted) return;
      _dispatchFrameRequest();
    });
  }

  /// Arme un unique callback post-frame. Les demandes suivantes avant cette
  /// frame (y compris la géométrie recalculée par `build` pour un drag)
  /// écrasent la géométrie en attente : la dernière gagne, sans créer de timer
  /// ni de callback supplémentaire, et au plus une requête part par frame.
  void _scheduleFrameDispatch() {
    if (_frameDispatchScheduled) return;
    _frameDispatchScheduled = true;
    final binding = SchedulerBinding.instance;
    binding.addPostFrameCallback((_) {
      _frameDispatchScheduled = false;
      if (!mounted) return;
      _canvas.flushPendingPostBuild();
      if (!mounted) return;
      _dispatchFrameRequest();
    });
    // Hors frame (timer d'anti-rebond, notification de session), demander une
    // frame pour que le callback post-frame s'exécute même sans animation.
    if (!binding.hasScheduledFrame &&
        (binding.schedulerPhase == SchedulerPhase.idle ||
            binding.schedulerPhase == SchedulerPhase.postFrameCallbacks)) {
      binding.scheduleFrame();
    }
  }

  void _dispatchFrameRequest() {
    _viewportTimer?.cancel();
    _viewportTimer = null;
    _pendingDelay = Duration.zero;
    final geometry = _pendingGeometry;
    final key = _pendingKey;
    if (!mounted || geometry == null) return;
    _pendingGeometry = null;
    _pendingKey = null;
    if (_pinching) {
      _pinchDeferredGeometry = geometry;
      return;
    }
    // Une frame reçue entre-temps a déjà satisfait cette géométrie.
    if (!_contentChanged && key != null && key == _lastRequestedKey) return;
    _contentChanged = false;
    _lastRequestedGeometry = geometry;
    _lastRequestedKey = geometry.keyWith(_frameRevision);
    unawaited(_requestFrame(geometry));
  }

  /// Rend une frame dans la surface native (redimensionnement si besoin).
  /// Retourne `false` si le chemin direct est indisponible pour cette frame.
  Future<bool> _renderDirectFrame(_ViewportGeometry geometry) async {
    final surface = _directSurface;
    if (surface == null || surface.isReleased) return false;
    var ready = true;
    if (surface.width != geometry.outWidth ||
        surface.height != geometry.outHeight) {
      ready = await surface.resize(
        width: geometry.outWidth,
        height: geometry.outHeight,
      );
      if (ready) {
        ready = await widget.session.resizeViewportSurface(
          width: geometry.outWidth,
          height: geometry.outHeight,
        );
      }
    }
    if (!ready) {
      await _releaseDirectSurface();
      return false;
    }
    if (!mounted || !identical(_directSurface, surface)) return false;
    var presented = false;
    try {
      presented = await widget.session.presentViewport(geometry.toRequest());
    } catch (error) {
      debugPrint('Présentation directe échouée : $error');
      presented = false;
    }
    final ok = presented && mounted && identical(_directSurface, surface);
    if (ok) {
      // Mémorisée ici : la destination de la texture suit cette géométrie dès
      // que Flutter la présente, sans attendre un rebuild de session.
      _stagedDirectGeometry = geometry;
    }
    return ok;
  }

  /// Demande à Flutter d'afficher la frame qui vient d'être rendue dans la
  /// surface native, puis attend la fin de cette frame Flutter (consommation
  /// de la texture) avant d'en afficher une autre.
  Future<void> _displayDirectFrame() async {
    final surface = _directSurface;
    if (surface == null || surface.isReleased) return;
    final staged = _stagedDirectGeometry;
    final needsRebuild =
        !_directFramePresented ||
        (staged != null &&
            !_sameGeometryViewport(_directFrameGeometry, staged));
    try {
      await surface.present();
    } catch (error) {
      debugPrint('Présentation de la texture native ignorée : $error');
    }
    if (!mounted || !identical(_directSurface, surface) || surface.isReleased) {
      return;
    }
    if (staged != null) _directFrameGeometry = staged;
    if (needsRebuild) {
      setState(() => _directFramePresented = true);
    }
    _setFrameReady(true);
    final binding = SchedulerBinding.instance;
    if (binding.hasScheduledFrame) {
      await binding.endOfFrame;
    }
  }

  /// Boucle de présentation directe en pipeline double tampon : pendant que
  /// Flutter affiche la frame N, Rust compose déjà la frame N+1 dans le tampon
  /// suivant, puis `surface.present()` réveille Flutter pour la frame suivante.
  /// Évite à la fois la frame Flutter vide du post-frame et le blocage FIFO du
  /// swapchain quand plusieurs présentations seraient empilées.
  Future<void> _drainDirectFrames(_ViewportGeometry initial) async {
    _directPresentInFlight = true;
    Future<void>? displayFuture;
    _ViewportGeometry? next = initial;
    try {
      while (mounted) {
        final surface = _directSurface;
        if (surface == null || surface.isReleased) {
          if (displayFuture != null) {
            await displayFuture;
            displayFuture = null;
          }
          final pending = _queuedDirectGeometry ?? next;
          _queuedDirectGeometry = null;
          if (_requiresDirectViewport) {
            if (_directSurface != null) {
              await _releaseDirectSurface(notify: false);
            }
            if (mounted) _markDirectUnavailable('surface directe indisponible');
            break;
          }
          if (pending != null && mounted) {
            _hideDirectFrame();
            await widget.session.requestViewport(pending.toRequest());
            if (mounted) _consumeFrame();
          }
          break;
        }
        if (next == null) {
          next = _queuedDirectGeometry;
          _queuedDirectGeometry = null;
          if (next == null) {
            if (displayFuture == null) break;
            final signal = Completer<void>();
            _directGeometrySignal = signal;
            await Future.any<void>([displayFuture, signal.future]);
            if (identical(_directGeometrySignal, signal)) {
              _directGeometrySignal = null;
            }
            next = _queuedDirectGeometry;
            _queuedDirectGeometry = null;
            if (next == null) {
              await displayFuture;
              displayFuture = null;
              continue;
            }
          }
        }
        final current = next;
        next = null;
        final rendered = await _renderDirectFrame(current);
        if (!rendered) {
          if (displayFuture != null) {
            await displayFuture;
            displayFuture = null;
          }
          _hideDirectFrame();
          _stagedDirectGeometry = null;
          if (_requiresDirectViewport) {
            if (_directPresentationActive) {
              await _releaseDirectSurface(notify: false);
            }
            if (mounted) _markDirectUnavailable('présentation directe refusée');
            break;
          }
          await widget.session.requestViewport(current.toRequest());
          if (mounted) _consumeFrame();
          continue;
        }
        // Ne pas empiler surface.present() avant que la frame Flutter
        // précédente ait consommé sa texture.
        if (displayFuture != null) {
          await displayFuture;
          displayFuture = null;
        }
        if (!mounted || !_directPresentationActive) {
          next ??= current;
          continue;
        }
        displayFuture = _displayDirectFrame();
        next = _queuedDirectGeometry;
        _queuedDirectGeometry = null;
      }
    } finally {
      if (displayFuture != null) {
        try {
          await displayFuture;
        } catch (_) {}
      }
      _directGeometrySignal = null;
      _directPresentInFlight = false;
    }
    // Une géométrie a pu arriver pendant l'attente finale de la frame.
    final pending = _queuedDirectGeometry;
    _queuedDirectGeometry = null;
    if (pending != null && mounted) {
      await _requestFrame(pending);
    }
  }

  Future<void> _requestFrame(_ViewportGeometry geometry) async {
    try {
      if (_directPresentationActive) {
        if (_directPresentInFlight) {
          // Latest-wins : une seule présentation directe en vol.
          _queuedDirectGeometry = geometry;
          final signal = _directGeometrySignal;
          if (signal != null && !signal.isCompleted) signal.complete();
          return;
        }
        await _drainDirectFrames(geometry);
        return;
      }
      if (_requiresDirectViewport) {
        if (_directSurfacePending) {
          // Attache en cours : la géométrie sera demandée dès son succès.
          _queuedDirectGeometry = geometry;
          return;
        }
        if (_directSurface != null) {
          await _releaseDirectSurface(notify: false);
        }
        _hideDirectFrame();
        if (mounted) _markDirectUnavailable('surface directe non attachée');
        return;
      }
      _hideDirectFrame();
      await widget.session.requestViewport(geometry.toRequest());
    } catch (error) {
      debugPrint('Demande de viewport ignorée : $error');
    }
    // Certaines sessions publient la frame sans notifier : relis l'état.
    if (mounted) _consumeFrame();
  }

  // --- gestes d'outils M4 -------------------------------------------------

  /// Empreinte de la boîte du calque texte sélectionné : sert à rafraîchir le
  /// cadre/les poignées à la fin d'un redimensionnement sans reconstruire
  /// l'écran à chaque événement live pendant le geste.
  static String? _selectedTextFrameKey(PixelityLayer? layer) {
    if (layer == null || layer.kind != LayerKind.text || layer.text == null) {
      return null;
    }
    final data = layer.text!;
    return '${data.x}:${data.y}:${data.boxWidth}:${data.boxHeight}:'
        '${data.fontSize}:${data.content}';
  }

  /// Empreinte compacte de la sélection active pour redessiner son contour dès
  /// qu'elle change (y compris pendant l'aperçu live de la sélection couleur).
  static String? _selectionSignature(PixelitySession session) {
    final s = session.selection;
    if (s == null) return null;
    return '${s.x}:${s.y}:${s.width}:${s.height}:'
        '${s.coverage}:${s.outlines.length}';
  }

  /// Remplissage : outil historique `fill` ou mode `Remplissage` de Dessin.
  bool _isFillTool(PixelitySession session) {
    if (session.activeToolId == 'fill') return true;
    return session.activeToolId == 'draw' &&
        _optionChoice(session, 'mode', 'Peinture') == 'Remplissage';
  }

  /// Sélection de pixels, forme Couleur.
  bool _isColorSelectionShape(PixelitySession session) =>
      session.activeToolId == catalog.selectToolId &&
      _optionChoice(session, 'shape', 'Rectangle') == 'Couleur';

  bool _isBrushTool(PixelitySession session) =>
      session.activeToolId == 'draw' && !_isFillTool(session);

  String _fillToleranceOwner(PixelitySession session) =>
      session.activeToolId == 'draw' ? 'tool:draw' : 'tool:fill';

  /// Outils de retouche M8 : leurs gestes sont streamés directement au cœur
  /// (begin/update/end), comme le pinceau et la gomme.
  static const Set<String> _retouchToolIds = {'warp', 'patch', 'detailBrush'};

  /// Disposition — mode Déformation : grille/pinceau de warp intégré.
  bool _isWarpMode(PixelitySession session) {
    if (session.activeToolId == 'warp') return true;
    return session.activeToolId == 'arrange' &&
        _optionChoice(session, 'mode', 'Classique') == 'Déformation';
  }

  bool _isWarpGridTool(PixelitySession session) {
    if (!_isWarpMode(session)) return false;
    return widget.warpController?.isGrid ?? true;
  }

  bool _isRetouchTool(PixelitySession session) {
    if (_isWarpGridTool(session)) return false;
    if (session.activeToolId == 'arrange') return _isWarpMode(session);
    return _retouchToolIds.contains(session.activeToolId);
  }

  String _selectionIdsKey(PixelitySession session) {
    final ids = session.selectedLayerIds.toList()..sort();
    return ids.join(',');
  }

  bool _isSelectionTool(PixelitySession session) {
    final id = session.activeToolId;
    return id == catalog.selectToolId ||
        catalog.legacySelectionTools.containsKey(id);
  }

  String _selectionModeChoice(PixelitySession session) {
    final tool = catalog.toolById(catalog.selectToolId);
    if (tool != null) {
      for (final option in tool.options) {
        if (option.id == 'mode') {
          final value = session.choiceValue(
            'tool:${catalog.selectToolId}',
            option,
          );
          return value.isEmpty ? 'Nouveau' : value;
        }
      }
    }
    return 'Nouveau';
  }

  String _layerSelectionMode(PixelitySession session) {
    final tool = catalog.toolById(catalog.layerSelectToolId);
    if (tool != null) {
      for (final option in tool.options) {
        if (option.id == 'mode') {
          final value = session.choiceValue(
            'tool:${catalog.layerSelectToolId}',
            option,
          );
          return value.isEmpty ? 'Nouveau' : value;
        }
      }
    }
    return 'Nouveau';
  }

  /// Applique le mode courant de Sélection de calque (=, +, -) à la sélection
  /// issue d'un clic ou d'un lasso. [ids] sont les calques touchés.
  void _applyLayerSelection(
    PixelitySession session,
    Set<String> ids, {
    String? primary,
  }) {
    final mode = _layerSelectionMode(session);
    final current = session.selectedLayerIds;
    if (mode == 'Ajouter') {
      if (ids.isEmpty) return;
      final next = {...current, ...ids};
      session.selectLayers(next, primary: primary);
      return;
    }
    if (mode == 'Soustraire') {
      if (ids.isEmpty) return;
      final next = current.difference(ids);
      if (next.isEmpty) {
        session.clearLayerSelection();
      } else {
        session.selectLayers(next);
      }
      return;
    }
    if (ids.isEmpty) {
      session.clearLayerSelection();
    } else {
      session.selectLayers(ids, primary: primary);
    }
  }

  ControlSpec? _toolOption(PixelitySession session, String id) {
    for (final option in session.activeTool.options) {
      if (option.id == id) return option;
    }
    return null;
  }

  double _optionNumber(PixelitySession session, String id, double fallback) {
    final option = _toolOption(session, id);
    if (option == null) return fallback;
    final owner = 'tool:${session.activeToolId}';
    return session.numberValue(owner, option).toDouble();
  }

  bool _optionBool(PixelitySession session, String id, bool fallback) =>
      _optionNumber(session, id, fallback ? 1 : 0) > 0.5;

  String _optionChoice(PixelitySession session, String id, String fallback) {
    final option = _toolOption(session, id);
    if (option == null) return fallback;
    final owner = 'tool:${session.activeToolId}';
    final value = session.choiceValue(owner, option);
    return value.isEmpty ? fallback : value;
  }

  static bool _isM7Tool(String tool) => const {'pen', 'text'}.contains(tool);

  /// Couleur définie par l'outil actif pour le contrôle [id].
  int _colorOption(
    PixelitySession session,
    String id, {
    int fallback = catalog.defaultToolColor,
  }) {
    final option = _toolOption(session, id);
    if (option == null) return fallback;
    final owner = 'tool:${session.activeToolId}';
    return session.numberValue(owner, option).toInt();
  }

  /// Lit une option de style de forme dans l'état `tool:shape` (mode Formes
  /// de la Plume), avec les descripteurs de l'outil Plume.
  double _shapeNumberOption(
    PixelitySession session,
    String id,
    double fallback,
  ) {
    final control = shapeControlById(id);
    if (control == null) return fallback;
    return session.numberValue('tool:shape', control).toDouble();
  }

  int _shapeColorOption(PixelitySession session, String id) {
    final control = shapeControlById(id);
    if (control == null) return catalog.defaultToolColor;
    return session.numberValue('tool:shape', control).toInt();
  }

  ShapeDraftPreview? _shapeDraftPreview(PixelitySession session) {
    final start = _shapeDraftStart;
    final end = _shapeDraftCurrent;
    if (start == null || end == null) return null;
    return ShapeDraftPreview(
      kind: currentShapeKind,
      rect: Rect.fromPoints(start, end),
      fillArgb: _shapeColorOption(session, 'fill'),
      strokeArgb: _shapeColorOption(session, 'stroke'),
      strokeWidth: _shapeNumberOption(session, 'strokeWidth', 0),
    );
  }

  ({FillData? fill, PathStrokeData? stroke}) _penStyle(
    PixelitySession session,
    List<PathNodeData> nodes, {
    required bool closed,
  }) {
    final mode = _optionChoice(session, 'mode', 'Tracé');
    final isForm = mode == 'Forme';
    final fillColor = _colorOption(session, 'fill', fallback: 0);
    final strokeColor = _colorOption(session, 'stroke');
    final fillGradient = session.penFillGradient;
    final strokeGradient = session.penStrokeGradient;
    final hasFill = ((fillColor >> 24) & 0xFF) != 0 || fillGradient != null;
    final bounds =
        vectorPathBounds(
          VectorPathData([SubpathData(nodes: nodes, closed: closed)]),
        ) ??
        const Rect.fromLTWH(0, 0, 1, 1);
    FillData? fill;
    if (fillGradient != null) {
      fill = fillGradient.toFillData(bounds);
    } else if (isForm) {
      fill = FillData.solid(hasFill ? fillColor : strokeColor);
    } else if (hasFill) {
      fill = FillData.solid(fillColor);
    }
    final widthOption = _optionNumber(session, 'strokeWidth', 0).toDouble();
    double strokeWidth;
    if (isForm) {
      strokeWidth = widthOption;
    } else {
      strokeWidth = widthOption > 0 ? widthOption : 2.0;
    }
    final stroke = strokeWidth > 0
        ? PathStrokeData(
            colorArgb: strokeColor,
            width: strokeWidth,
            cap: 'round',
            join: 'round',
            gradient: strokeGradient?.toFillData(bounds),
          )
        : null;
    return (fill: fill, stroke: stroke);
  }

  VectorData? _selectedVector(PixelitySession session) {
    final layer = session.selectedLayer;
    if (layer == null || layer.kind != LayerKind.vector) return null;
    return layer.vector;
  }

  void _finishPen(PixelitySession session, {required bool closed}) {
    final nodes = List<PathNodeData>.of(_penDraft);
    if (nodes.length < 2) return;
    final path = VectorPathData([SubpathData(nodes: nodes, closed: closed)]);
    final style = _penStyle(session, nodes, closed: closed);
    session.addVectorLayer(
      VectorData(path: path, fill: style.fill, stroke: style.stroke),
    );
    selectedNodeRef.value = null;
    _penDraft = [];
    _penPendingClose = false;
    _penDownDoc = null;
    _lastPenTapAt = Duration.zero;
    _lastPenTapPos = null;
    _syncPenDraftController(session);
    if (mounted) setState(() {});
  }

  void _createShape(PixelitySession session) {
    final start = _shapeDraftStart;
    final end = _shapeDraftCurrent;
    _shapeDraftStart = null;
    _shapeDraftCurrent = null;
    if (start == null || end == null) return;
    final rect = Rect.fromPoints(start, end);
    if (rect.width < 2 && rect.height < 2) return;
    final width = math.max(2.0, rect.width);
    final height = math.max(2.0, rect.height);
    final geometry = ShapeGeometryData(
      kind: currentShapeKind,
      x: rect.left,
      y: rect.top,
      width: width,
      height: height,
    );
    final fillColor = _shapeColorOption(session, 'fill');
    final fillGradient = session.shapeFillGradient;
    final strokeGradient = session.shapeStrokeGradient;
    final strokeWidth = _shapeNumberOption(session, 'strokeWidth', 0);
    final stroke = strokeWidth > 0
        ? PathStrokeData(
            colorArgb: _shapeColorOption(session, 'stroke'),
            width: strokeWidth,
            cap: 'round',
            join: 'round',
            gradient: strokeGradient?.toFillData(
              Rect.fromLTWH(rect.left, rect.top, width, height),
            ),
          )
        : null;
    final shapeRect = Rect.fromLTWH(rect.left, rect.top, width, height);
    final fill = fillGradient != null
        ? fillGradient.toFillData(shapeRect)
        : FillData.solid(fillColor);
    var shapeName = 'Forme';
    for (final spec in vectorShapeLibrary) {
      if (spec.kind == geometry.kind) {
        shapeName = spec.label;
        break;
      }
    }
    // Une forme est un tracé vectoriel comme un autre : sa géométrie
    // paramétrique est convertie immédiatement en nœuds de tracé.
    session.addVectorLayer(
      VectorData(path: geometry.toPathData(), fill: fill, stroke: stroke),
      name: shapeName,
    );
  }

  /// Lit une option de l'outil Texte (même quand l'outil actif est Texte sur
  /// tracé) afin de créer un nouveau calque avec le style courant.
  TextData _textDataFromOptions(
    PixelitySession session, {
    required Offset position,
  }) {
    final tool = catalog.toolById('text');
    final options = tool?.options ?? const <ControlSpec>[];
    const owner = 'tool:text';
    String choice(String id, String fallback) {
      final control = controlById(options, id);
      if (control == null) return fallback;
      final value = session.choiceValue(owner, control);
      return value.isEmpty ? fallback : value;
    }

    double number(String id, double fallback) {
      final control = controlById(options, id);
      if (control == null) return fallback;
      return session.numberValue(owner, control).toDouble();
    }

    final weightLabel = choice('weight', 'Regular');
    final weight = switch (weightLabel.toLowerCase()) {
      'light' => 300,
      'medium' => 500,
      'semibold' => 600,
      'bold' => 700,
      'black' => 900,
      _ => 400,
    };
    final alignLabel = choice('align', 'Gauche');
    final align = switch (alignLabel.toLowerCase()) {
      'centré' || 'centre' || 'center' => 'center',
      'droite' || 'right' => 'right',
      'justifié' || 'justify' => 'justify',
      _ => 'left',
    };
    final colorControl = controlById(options, 'color');
    final colorArgb = colorControl == null
        ? catalog.defaultToolColor
        : session.numberValue(owner, colorControl).toInt();
    return TextData(
      content: 'Texte',
      fontFamily: choice('font', 'Inter'),
      fontSize: number('size', 48),
      fontWeight: weight,
      colorArgb: colorArgb,
      align: align,
      tracking: number('tracking', 0),
      lineHeight: number('lineHeight', 1.2),
      x: position.dx,
      y: position.dy,
      boxWidth: TextData.defaultBoxWidth,
      boxHeight: TextData.defaultBoxHeight,
      overflow: 'clip',
      origin: 'paragraph',
    );
  }

  void _createTextLayer(PixelitySession session, Offset position) {
    session.addTextLayer(_textDataFromOptions(session, position: position));
  }

  void _beginInlineTextEdit(
    PixelitySession session,
    String layerId, {
    required bool selectAll,
  }) {
    PixelityLayer? layer;
    for (final candidate in session.layers) {
      if (candidate.id == layerId) {
        layer = candidate;
        break;
      }
    }
    if (layer == null || layer.kind != LayerKind.text) return;
    final content = layer.text?.content ?? '';
    _inlineEditingLayerId = layerId;
    _inlineTextController.value = TextEditingValue(
      text: content,
      selection: selectAll
          ? TextSelection(baseOffset: 0, extentOffset: content.length)
          : TextSelection.collapsed(offset: content.length),
    );
    if (mounted) setState(() {});
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || _inlineEditingLayerId != layerId) return;
      _inlineTextFocus.requestFocus();
    });
  }

  void _endInlineTextEdit() {
    if (_inlineEditingLayerId == null) return;
    _inlineEditingLayerId = null;
    _inlineTextFocus.unfocus();
    if (mounted) setState(() {});
  }

  void _onInlineTextChanged(
    PixelitySession session,
    String layerId,
    String value,
  ) {
    if (_inlineEditingLayerId != layerId) return;
    PixelityLayer? layer;
    for (final candidate in session.layers) {
      if (candidate.id == layerId) {
        layer = candidate;
        break;
      }
    }
    if (layer == null || layer.kind != LayerKind.text) return;
    final data = layer.text ?? const TextData();
    if (data.content == value) return;
    session.updateTextLayer(layerId, data.copyWith(content: value));
  }

  FontWeight _inlineFontWeight(int weight) => switch (weight) {
    300 => FontWeight.w300,
    500 => FontWeight.w500,
    600 => FontWeight.w600,
    700 => FontWeight.w700,
    900 => FontWeight.w900,
    _ => FontWeight.w400,
  };

  Widget _buildInlineTextEditor(
    PixelitySession session,
    Offset origin,
    double display,
  ) {
    final layerId = _inlineEditingLayerId;
    if (layerId == null) return const SizedBox.shrink();
    PixelityLayer? layer;
    for (final candidate in session.layers) {
      if (candidate.id == layerId) {
        layer = candidate;
        break;
      }
    }
    if (layer == null || layer.kind != LayerKind.text) {
      return const SizedBox.shrink();
    }
    final data = layer.text ?? const TextData();
    final localLeft = data.x;
    final localTop = data.y;
    final fontSize = data.fontSize > 0 ? data.fontSize : 48.0;
    final width = data.boxWidth.isFinite && data.boxWidth > 0
        ? data.boxWidth
        : TextData.defaultBoxWidth;
    final height = data.boxHeight.isFinite && data.boxHeight > 0
        ? data.boxHeight
        : TextData.defaultBoxHeight;
    final world = layerWorldTransform(session.layers, layerId);
    final topLeft = world.applyPoint(Offset(localLeft, localTop));
    final screenTopLeft = origin + topLeft * display;
    final transform = Matrix4(
      world.a * display,
      world.b * display,
      0,
      0,
      world.c * display,
      world.d * display,
      0,
      0,
      0,
      0,
      1,
      0,
      0,
      0,
      0,
      1,
    );
    final textAlign = switch (data.align) {
      'center' => TextAlign.center,
      'right' => TextAlign.right,
      'justify' => TextAlign.justify,
      _ => TextAlign.left,
    };
    return Positioned(
      left: screenTopLeft.dx,
      top: screenTopLeft.dy,
      child: Transform(
        transform: transform,
        alignment: Alignment.topLeft,
        child: SizedBox(
          width: width,
          height: height,
          child: DecoratedBox(
            decoration: BoxDecoration(
              border: Border.all(
                color: Pal.accent,
                width: 1 / math.max(display, 0.01),
              ),
            ),
            child: KeyedSubtree(
              key: const ValueKey('canvas-text-editor'),
              child: TextField(
                key: const ValueKey('text-inline-field'),
                controller: _inlineTextController,
                focusNode: _inlineTextFocus,
                onChanged: (value) =>
                    _onInlineTextChanged(session, layerId, value),
                maxLines: null,
                expands: true,
                textAlign: textAlign,
                textAlignVertical: TextAlignVertical.top,
                style: TextStyle(
                  fontFamily: data.fontFamily,
                  fontSize: fontSize,
                  fontWeight: _inlineFontWeight(data.fontWeight),
                  fontStyle: data.italic ? FontStyle.italic : FontStyle.normal,
                  height: data.lineHeight,
                  letterSpacing: (data.tracking + data.kerning) * fontSize,
                  decoration: TextDecoration.combine([
                    if (data.underline) TextDecoration.underline,
                    if (data.strikethrough) TextDecoration.lineThrough,
                  ]),
                  color: Colors.transparent,
                ),
                cursorColor: Pal.accent,
                decoration: const InputDecoration(
                  isDense: true,
                  contentPadding: EdgeInsets.zero,
                  border: InputBorder.none,
                  enabledBorder: InputBorder.none,
                  focusedBorder: InputBorder.none,
                  filled: false,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  PixelityLayer? _hitTestTextLayer(PixelitySession session, Offset point) {
    final tolerance = 6 / _safeDisplayScale;
    for (final layer in session.layers) {
      if (layer.kind != LayerKind.text ||
          layer.isGroup ||
          !isLayerEffectivelyVisible(session.layers, layer.id) ||
          layer.locked) {
        continue;
      }
      final bounds = _layerContentBounds(session, layer);
      if (bounds == null) continue;
      final world = layerWorldTransform(session.layers, layer.id);
      final local = world.inversePoint(point);
      if (local != null && bounds.inflate(tolerance).contains(local)) {
        return layer;
      }
    }
    return null;
  }

  /// Boîte englobante locale du contenu du calque sélectionné, ou nulle si le
  /// calque est vide (taille par défaut nulle).
  Rect? _layerContentBounds(PixelitySession session, PixelityLayer? layer) {
    if (layer == null) return null;
    if (layer.kind == LayerKind.text && layer.text != null) {
      final data = layer.text!;
      final width = data.boxWidth.isFinite && data.boxWidth > 0
          ? data.boxWidth
          : TextData.defaultBoxWidth;
      final height = data.boxHeight.isFinite && data.boxHeight > 0
          ? data.boxHeight
          : TextData.defaultBoxHeight;
      return Rect.fromLTWH(data.x, data.y, width, height);
    }
    if (layer.width > 0 && layer.height > 0) {
      return Rect.fromLTWH(
        layer.boundsX.toDouble(),
        layer.boundsY.toDouble(),
        layer.width.toDouble(),
        layer.height.toDouble(),
      );
    }
    // Un document neuf à fond transparent n'a encore aucune tuile : son
    // calque unique vide reçoit un cadre plein canevas pour que Disposition
    // puisse le sélectionner, afficher ses poignées et le déplacer.
    if (layer.kind == LayerKind.raster && session.layers.length == 1) {
      final doc = session.document;
      if (doc != null && doc.width > 0 && doc.height > 0) {
        return Rect.fromLTWH(0, 0, doc.width.toDouble(), doc.height.toDouble());
      }
    }
    return null;
  }

  /// Emprise document (transformée) d'un calque pour le lasso de calques.
  ///
  /// Tient compte des transformations des groupes ancêtres. Pour un groupe,
  /// renvoie l'union des emprises visibles de ses descendants.
  Rect? _layerDocumentBounds(PixelitySession session, PixelityLayer? layer) {
    if (layer == null) return null;
    if (layer.isGroup) {
      if (!layer.visible) return null;
      final layers = session.layers;
      final index = layers.indexWhere((l) => l.id == layer.id);
      if (index < 0) return null;
      final baseDepth = layers[index].depth;
      Rect? union;
      for (var i = index + 1; i < layers.length; i++) {
        final child = layers[i];
        if (child.depth <= baseDepth) break;
        if (child.isGroup ||
            !isLayerEffectivelyVisible(session.layers, child.id)) {
          continue;
        }
        final bounds = _layerDocumentBounds(session, child);
        if (bounds == null || bounds.isEmpty) continue;
        union = union == null ? bounds : union.expandToInclude(bounds);
      }
      return union;
    }
    final bounds = _layerContentBounds(session, layer);
    if (bounds == null) return null;
    final world = layerWorldTransform(session.layers, layer.id);
    final corners = <Offset>[
      world.applyPoint(bounds.topLeft),
      world.applyPoint(bounds.topRight),
      world.applyPoint(bounds.bottomRight),
      world.applyPoint(bounds.bottomLeft),
    ];
    var minX = corners.first.dx;
    var maxX = corners.first.dx;
    var minY = corners.first.dy;
    var maxY = corners.first.dy;
    for (final point in corners.skip(1)) {
      if (point.dx < minX) minX = point.dx;
      if (point.dx > maxX) maxX = point.dx;
      if (point.dy < minY) minY = point.dy;
      if (point.dy > maxY) maxY = point.dy;
    }
    return Rect.fromLTRB(minX, minY, maxX, maxY);
  }

  /// Transformation cumulée des groupes ancêtres d'un calque (sans sa propre
  /// transformation). Identité pour un calque racine.
  LayerTransform _layerParentWorldTransform(
    PixelitySession session,
    String layerId,
  ) {
    final layers = session.layers;
    final index = layers.indexWhere((layer) => layer.id == layerId);
    if (index < 0) return LayerTransform.identity;
    final ancestors = <LayerTransform>[];
    var depth = layers[index].depth;
    var currentIndex = index;
    while (depth > 0) {
      var parent = currentIndex - 1;
      while (parent >= 0 && layers[parent].depth >= depth) {
        parent--;
      }
      if (parent < 0) break;
      ancestors.add(layers[parent].transform);
      depth = layers[parent].depth;
      currentIndex = parent;
    }
    var world = LayerTransform.identity;
    for (final transform in ancestors.reversed) {
      world = _composeTransform(world, transform);
    }
    return world;
  }

  LayerTransform? _invertTransform(LayerTransform transform) {
    final det = transform.a * transform.d - transform.b * transform.c;
    if (!det.isFinite || det.abs() < 1e-9) return null;
    final ia = transform.d / det;
    final ib = -transform.b / det;
    final ic = -transform.c / det;
    final id = transform.a / det;
    final ie = -(ia * transform.e + ic * transform.f);
    final ifv = -(ib * transform.e + id * transform.f);
    return LayerTransform(a: ia, b: ib, c: ic, d: id, e: ie, f: ifv);
  }

  /// Convertit une transformation exprimée dans le repère document en
  /// transformation locale au calque (retire les transformations ancêtres).
  LayerTransform? _worldTransformToLocal(
    PixelitySession session,
    String layerId,
    LayerTransform world,
  ) {
    final parent = _layerParentWorldTransform(session, layerId);
    final inverse = _invertTransform(parent);
    if (inverse == null) return null;
    return _composeTransform(inverse, world);
  }

  bool _hasSelectedAncestor(
    PixelitySession session,
    PixelityLayer layer,
    Set<String> selectedIds,
  ) {
    final layers = session.layers;
    final index = layers.indexWhere((l) => l.id == layer.id);
    if (index < 0) return false;
    var depth = layer.depth;
    var currentIndex = index;
    while (depth > 0) {
      var parent = currentIndex - 1;
      while (parent >= 0 && layers[parent].depth >= depth) {
        parent--;
      }
      if (parent < 0) break;
      if (selectedIds.contains(layers[parent].id)) return true;
      depth = layers[parent].depth;
      currentIndex = parent;
    }
    return false;
  }

  /// Calques racines de la sélection courante (un descendant dont un ancêtre
  /// est aussi sélectionné n'est pas transformé deux fois), filtrés sur ceux
  /// réellement déplaçables/redimensionnables.
  List<PixelityLayer> _arrangeSelectionLayers(PixelitySession session) {
    final selectedIds = session.selectedLayerIds;
    if (selectedIds.isEmpty) return const [];
    final result = <PixelityLayer>[];
    for (final layer in session.layers) {
      if (!selectedIds.contains(layer.id)) continue;
      if (_hasSelectedAncestor(session, layer, selectedIds)) continue;
      if (!isLayerEffectivelyVisible(session.layers, layer.id) ||
          layer.locked) {
        continue;
      }
      final bounds = _layerDocumentBounds(session, layer);
      if (bounds == null || bounds.isEmpty) continue;
      result.add(layer);
    }
    return result;
  }

  /// Calque visible non verrouillé le plus haut sous [point] (document).
  PixelityLayer? _hitTestArrangeLayer(PixelitySession session, Offset point) {
    final tolerance = 6 / _safeDisplayScale;
    for (final layer in session.layers) {
      if (layer.isGroup ||
          layer.locked ||
          !isLayerEffectivelyVisible(session.layers, layer.id)) {
        continue;
      }
      final bounds = _layerContentBounds(session, layer);
      if (bounds == null) continue;
      final world = layerWorldTransform(session.layers, layer.id);
      final local = world.inversePoint(point);
      if (local == null) continue;
      if (bounds.inflate(tolerance).contains(local)) return layer;
    }
    return null;
  }

  _ArrangeHandle? _hitTestArrangeHandle(
    PixelitySession session,
    Offset point, {
    bool includeRotate = true,
  }) {
    final layer = session.selectedLayer;
    if (layer == null ||
        layer.locked ||
        !isLayerEffectivelyVisible(session.layers, layer.id)) {
      return null;
    }
    final bounds = _layerContentBounds(session, layer);
    if (bounds == null) return null;
    return _hitTestArrangeHandleOn(
      bounds,
      layerWorldTransform(session.layers, layer.id),
      point,
      includeRotate: includeRotate,
    );
  }

  _ArrangeHandle? _hitTestArrangeHandleOn(
    Rect bounds,
    LayerTransform transform,
    Offset point, {
    bool includeRotate = true,
  }) {
    final scale = _safeDisplayScale;
    final tolerance = 20 / scale;
    final rotationTolerance = 15 / scale;
    final topLeft = transform.applyPoint(bounds.topLeft);
    final topRight = transform.applyPoint(bounds.topRight);
    final bottomRight = transform.applyPoint(bounds.bottomRight);
    final bottomLeft = transform.applyPoint(bounds.bottomLeft);
    final topMid = (topLeft + topRight) / 2;
    final center = (topLeft + bottomRight) / 2;
    final outward = topMid - center;
    final rotationHandle = outward.distance > 0
        ? topMid + outward / outward.distance * (18 / scale)
        : topMid + Offset(0, -18 / scale);
    if (includeRotate &&
        (point - rotationHandle).distance <= rotationTolerance) {
      return _ArrangeHandle.rotate;
    }
    final corners = <(_ArrangeHandle, Offset)>[
      (_ArrangeHandle.topLeft, topLeft),
      (_ArrangeHandle.topRight, topRight),
      (_ArrangeHandle.bottomRight, bottomRight),
      (_ArrangeHandle.bottomLeft, bottomLeft),
    ];
    for (final (handle, position) in corners) {
      if ((point - position).distance <= tolerance) return handle;
    }
    final edges = <(_ArrangeHandle, Offset)>[
      (_ArrangeHandle.top, topMid),
      (_ArrangeHandle.right, (topRight + bottomRight) / 2),
      (_ArrangeHandle.bottom, (bottomLeft + bottomRight) / 2),
      (_ArrangeHandle.left, (topLeft + bottomLeft) / 2),
    ];
    for (final (handle, position) in edges) {
      if ((point - position).distance <= tolerance) return handle;
    }
    return null;
  }

  LayerTransform _composeTransform(LayerTransform left, LayerTransform right) =>
      LayerTransform(
        a: left.a * right.a + left.c * right.b,
        b: left.b * right.a + left.d * right.b,
        c: left.a * right.c + left.c * right.d,
        d: left.b * right.c + left.d * right.d,
        e: left.a * right.e + left.c * right.f + left.e,
        f: left.b * right.e + left.d * right.f + left.f,
      );

  ({double delta, double? guide}) _snapEdgeToTargets(
    double edge,
    Iterable<double> targets,
    double threshold,
  ) {
    var bestDistance = threshold + 1;
    var bestDelta = 0.0;
    double? guide;
    for (final target in targets) {
      if (!target.isFinite) continue;
      final delta = target - edge;
      final distance = delta.abs();
      if (distance <= threshold && distance < bestDistance) {
        bestDistance = distance;
        bestDelta = delta;
        guide = target;
      }
    }
    return (delta: bestDelta, guide: guide);
  }

  ({Set<double> xs, Set<double> ys}) _snapTargets(
    PixelitySession session,
    Set<String> excludedIds,
  ) {
    final doc = session.document;
    if (doc == null) return (xs: <double>{}, ys: <double>{});
    final width = doc.width.toDouble();
    final height = doc.height.toDouble();
    final xs = <double>{0, width / 2, width / 3, width * 2 / 3, width};
    final ys = <double>{0, height / 2, height / 3, height * 2 / 3, height};
    for (final layer in session.layers) {
      if (excludedIds.contains(layer.id) ||
          !isLayerEffectivelyVisible(session.layers, layer.id)) {
        continue;
      }
      final bounds = _layerDocumentBounds(session, layer);
      if (bounds == null || bounds.isEmpty) continue;
      xs.addAll([bounds.left, bounds.center.dx, bounds.right]);
      ys.addAll([bounds.top, bounds.center.dy, bounds.bottom]);
    }
    return (xs: xs, ys: ys);
  }

  /// Cibles d'aimantation pour le glissement d'un nœud vectoriel : repères du
  /// document, bords/centres des autres calques et ancres des tracés visibles
  /// (hors ancre en cours de déplacement).
  ({Set<double> xs, Set<double> ys}) _nodeSnapTargets(
    PixelitySession session,
    String layerId,
    NodeRef dragged,
  ) {
    final base = _snapTargets(session, {layerId});
    final xs = <double>{...base.xs};
    final ys = <double>{...base.ys};
    final layers = session.layers;
    for (final layer in layers) {
      if (layer.kind != LayerKind.vector || layer.vector == null) continue;
      if (!isLayerEffectivelyVisible(layers, layer.id)) continue;
      final world = layerWorldTransform(layers, layer.id);
      final subpaths = layer.vector!.path.subpaths;
      for (var s = 0; s < subpaths.length; s++) {
        final nodes = subpaths[s].nodes;
        for (var n = 0; n < nodes.length; n++) {
          if (layer.id == layerId &&
              s == dragged.subpathIndex &&
              n == dragged.nodeIndex) {
            continue;
          }
          final point = world.applyPoint(
            Offset(nodes[n].point.x, nodes[n].point.y),
          );
          if (point.dx.isFinite) xs.add(point.dx);
          if (point.dy.isFinite) ys.add(point.dy);
        }
      }
    }
    return (xs: xs, ys: ys);
  }

  Rect? _boundsUnionForIds(PixelitySession session, Iterable<String> ids) {
    Rect? union;
    for (final layer in session.layers) {
      if (!ids.contains(layer.id)) continue;
      final bounds = _layerDocumentBounds(session, layer);
      if (bounds == null || bounds.isEmpty) continue;
      union = union == null
          ? bounds
          : Rect.fromLTRB(
              math.min(union.left, bounds.left),
              math.min(union.top, bounds.top),
              math.max(union.right, bounds.right),
              math.max(union.bottom, bounds.bottom),
            );
    }
    return union;
  }

  ({Offset delta, double? guideX, double? guideY}) _snapMoveDelta(
    PixelitySession session,
    Rect startBounds,
    Offset delta,
    Set<String> excludedIds,
  ) {
    if (!session.snapEnabled || session.document == null) {
      return (delta: delta, guideX: null, guideY: null);
    }
    final threshold = 9 / _safeDisplayScale;
    final targets = _snapTargets(session, excludedIds);
    var dx = delta.dx;
    var dy = delta.dy;
    double? guideX;
    double? guideY;
    final xEdges = [
      startBounds.left + delta.dx,
      startBounds.center.dx + delta.dx,
      startBounds.right + delta.dx,
    ];
    var bestX = threshold + 1;
    for (final edge in xEdges) {
      final snapped = _snapEdgeToTargets(edge, targets.xs, threshold);
      if (snapped.guide != null) {
        final distance = snapped.delta.abs();
        if (distance < bestX) {
          bestX = distance;
          dx = delta.dx + snapped.delta;
          guideX = snapped.guide;
        }
      }
    }
    final yEdges = [
      startBounds.top + delta.dy,
      startBounds.center.dy + delta.dy,
      startBounds.bottom + delta.dy,
    ];
    var bestY = threshold + 1;
    for (final edge in yEdges) {
      final snapped = _snapEdgeToTargets(edge, targets.ys, threshold);
      if (snapped.guide != null) {
        final distance = snapped.delta.abs();
        if (distance < bestY) {
          bestY = distance;
          dy = delta.dy + snapped.delta;
          guideY = snapped.guide;
        }
      }
    }
    return (delta: Offset(dx, dy), guideX: guideX, guideY: guideY);
  }

  /// Rectangle document d'une boîte locale pour une transformation
  /// axis-aligned (sans rotation ni cisaillement).
  Rect _axisAlignedTransformRect(LayerTransform transform, Rect bounds) {
    final topLeft = transform.applyPoint(bounds.topLeft);
    final bottomRight = transform.applyPoint(bounds.bottomRight);
    return Rect.fromLTRB(
      math.min(topLeft.dx, bottomRight.dx),
      math.min(topLeft.dy, bottomRight.dy),
      math.max(topLeft.dx, bottomRight.dx),
      math.max(topLeft.dy, bottomRight.dy),
    );
  }

  ({Rect rect, double? guideX, double? guideY}) _snapTextFrameRect(
    PixelitySession session,
    Rect localRect,
    LayerTransform transform,
    _ArrangeHandle? handle,
  ) {
    final doc = session.document;
    if (!session.snapEnabled ||
        doc == null ||
        handle == null ||
        handle == _ArrangeHandle.move ||
        handle == _ArrangeHandle.rotate ||
        transform.b.abs() > 1e-6 ||
        transform.c.abs() > 1e-6 ||
        !transform.a.isFinite ||
        !transform.d.isFinite ||
        transform.a <= 1e-6 ||
        transform.d <= 1e-6) {
      return (rect: localRect, guideX: null, guideY: null);
    }
    final threshold = 9 / _safeDisplayScale;
    final targets = _snapTargets(session, {?_textFrameResizeId});
    var left = transform.a * localRect.left + transform.e;
    var top = transform.d * localRect.top + transform.f;
    var right = transform.a * localRect.right + transform.e;
    var bottom = transform.d * localRect.bottom + transform.f;
    double? guideX;
    double? guideY;
    final movesLeft =
        handle == _ArrangeHandle.left ||
        handle == _ArrangeHandle.topLeft ||
        handle == _ArrangeHandle.bottomLeft;
    final movesRight =
        handle == _ArrangeHandle.right ||
        handle == _ArrangeHandle.topRight ||
        handle == _ArrangeHandle.bottomRight;
    final movesTop =
        handle == _ArrangeHandle.top ||
        handle == _ArrangeHandle.topLeft ||
        handle == _ArrangeHandle.topRight;
    final movesBottom =
        handle == _ArrangeHandle.bottom ||
        handle == _ArrangeHandle.bottomLeft ||
        handle == _ArrangeHandle.bottomRight;
    if (movesLeft) {
      final snapped = _snapEdgeToTargets(left, targets.xs, threshold);
      if (snapped.guide != null) {
        left += snapped.delta;
        guideX = snapped.guide;
      }
    } else if (movesRight) {
      final snapped = _snapEdgeToTargets(right, targets.xs, threshold);
      if (snapped.guide != null) {
        right += snapped.delta;
        guideX = snapped.guide;
      }
    }
    if (movesTop) {
      final snapped = _snapEdgeToTargets(top, targets.ys, threshold);
      if (snapped.guide != null) {
        top += snapped.delta;
        guideY = snapped.guide;
      }
    } else if (movesBottom) {
      final snapped = _snapEdgeToTargets(bottom, targets.ys, threshold);
      if (snapped.guide != null) {
        bottom += snapped.delta;
        guideY = snapped.guide;
      }
    }
    final snappedRect = Rect.fromLTRB(
      (left - transform.e) / transform.a,
      (top - transform.f) / transform.d,
      (right - transform.e) / transform.a,
      (bottom - transform.f) / transform.d,
    );
    return (
      rect: Rect.fromLTWH(
        snappedRect.left,
        snappedRect.top,
        math.max(1.0, snappedRect.width),
        math.max(1.0, snappedRect.height),
      ),
      guideX: guideX,
      guideY: guideY,
    );
  }

  /// Aimante le redimensionnement d'un calque (hors boîte texte) sur les
  /// bords/centres du document et des autres calques visibles.
  ///
  /// Les transformations pivotées ou cisaillées ne sont pas aimantées : les
  /// guides sont exprimés dans le repère du document.
  ({LayerTransform transform, double? guideX, double? guideY})
  _snapArrangeResizeTransform(
    PixelitySession session,
    LayerTransform preview,
    LayerTransform startTransform,
    Rect localBounds,
    _ArrangeHandle handle,
  ) {
    final unchanged = (transform: preview, guideX: null, guideY: null);
    if (!session.snapEnabled ||
        session.document == null ||
        localBounds.isEmpty ||
        handle == _ArrangeHandle.move ||
        handle == _ArrangeHandle.rotate ||
        startTransform.b.abs() > 1e-6 ||
        startTransform.c.abs() > 1e-6 ||
        preview.b.abs() > 1e-6 ||
        preview.c.abs() > 1e-6 ||
        startTransform.a.abs() <= 1e-6 ||
        startTransform.d.abs() <= 1e-6) {
      return unchanged;
    }
    final threshold = 9 / _safeDisplayScale;
    final excluded = _arrangeMultiIds.isNotEmpty
        ? _arrangeMultiIds.toSet()
        : {?_arrangeLayerId};
    final targets = _snapTargets(session, excluded);
    final previewRect = _axisAlignedTransformRect(preview, localBounds);
    final movesLeft =
        handle == _ArrangeHandle.left ||
        handle == _ArrangeHandle.topLeft ||
        handle == _ArrangeHandle.bottomLeft;
    final movesRight =
        handle == _ArrangeHandle.right ||
        handle == _ArrangeHandle.topRight ||
        handle == _ArrangeHandle.bottomRight;
    final movesTop =
        handle == _ArrangeHandle.top ||
        handle == _ArrangeHandle.topLeft ||
        handle == _ArrangeHandle.topRight;
    final movesBottom =
        handle == _ArrangeHandle.bottom ||
        handle == _ArrangeHandle.bottomLeft ||
        handle == _ArrangeHandle.bottomRight;
    double? targetX;
    double? targetY;
    double? guideX;
    double? guideY;
    var distanceX = double.infinity;
    var distanceY = double.infinity;
    if (movesLeft) {
      final snapped = _snapEdgeToTargets(
        previewRect.left,
        targets.xs,
        threshold,
      );
      if (snapped.guide != null) {
        targetX = snapped.guide;
        guideX = snapped.guide;
        distanceX = snapped.delta.abs();
      }
    } else if (movesRight) {
      final snapped = _snapEdgeToTargets(
        previewRect.right,
        targets.xs,
        threshold,
      );
      if (snapped.guide != null) {
        targetX = snapped.guide;
        guideX = snapped.guide;
        distanceX = snapped.delta.abs();
      }
    }
    if (movesTop) {
      final snapped = _snapEdgeToTargets(
        previewRect.top,
        targets.ys,
        threshold,
      );
      if (snapped.guide != null) {
        targetY = snapped.guide;
        guideY = snapped.guide;
        distanceY = snapped.delta.abs();
      }
    } else if (movesBottom) {
      final snapped = _snapEdgeToTargets(
        previewRect.bottom,
        targets.ys,
        threshold,
      );
      if (snapped.guide != null) {
        targetY = snapped.guide;
        guideY = snapped.guide;
        distanceY = snapped.delta.abs();
      }
    }
    if (targetX == null && targetY == null) return unchanged;

    final bounds = localBounds;
    final isCorner =
        handle == _ArrangeHandle.topLeft ||
        handle == _ArrangeHandle.topRight ||
        handle == _ArrangeHandle.bottomRight ||
        handle == _ArrangeHandle.bottomLeft;
    late final Offset anchorLocal;
    late final Offset handleLocal;
    switch (handle) {
      case _ArrangeHandle.topLeft:
        handleLocal = bounds.topLeft;
        anchorLocal = bounds.bottomRight;
      case _ArrangeHandle.topRight:
        handleLocal = bounds.topRight;
        anchorLocal = bounds.bottomLeft;
      case _ArrangeHandle.bottomRight:
        handleLocal = bounds.bottomRight;
        anchorLocal = bounds.topLeft;
      case _ArrangeHandle.bottomLeft:
        handleLocal = bounds.bottomLeft;
        anchorLocal = bounds.topRight;
      case _ArrangeHandle.top:
        handleLocal = bounds.topCenter;
        anchorLocal = bounds.bottomCenter;
      case _ArrangeHandle.right:
        handleLocal = bounds.centerRight;
        anchorLocal = bounds.centerLeft;
      case _ArrangeHandle.bottom:
        handleLocal = bounds.bottomCenter;
        anchorLocal = bounds.topCenter;
      case _ArrangeHandle.left:
        handleLocal = bounds.centerLeft;
        anchorLocal = bounds.centerRight;
      case _ArrangeHandle.move:
      case _ArrangeHandle.rotate:
        return unchanged;
    }
    double? factorForX(double docX) {
      final local = startTransform.inversePoint(Offset(docX, 0));
      final denominator = handleLocal.dx - anchorLocal.dx;
      if (local == null || denominator.abs() <= 1e-9) return null;
      return ((local.dx - anchorLocal.dx) / denominator)
          .clamp(0.02, 100.0)
          .toDouble();
    }

    double? factorForY(double docY) {
      final local = startTransform.inversePoint(Offset(0, docY));
      final denominator = handleLocal.dy - anchorLocal.dy;
      if (local == null || denominator.abs() <= 1e-9) return null;
      return ((local.dy - anchorLocal.dy) / denominator)
          .clamp(0.02, 100.0)
          .toDouble();
    }

    final factorX = targetX == null ? null : factorForX(targetX);
    final factorY = targetY == null ? null : factorForY(targetY);
    var scaleX = 1.0;
    var scaleY = 1.0;
    double? snappedGuideX;
    double? snappedGuideY;
    if (isCorner) {
      if (factorX != null && factorY != null) {
        if (distanceX <= distanceY) {
          scaleX = factorX;
          scaleY = factorX;
          snappedGuideX = guideX;
        } else {
          scaleX = factorY;
          scaleY = factorY;
          snappedGuideY = guideY;
        }
      } else if (factorX != null) {
        scaleX = factorX;
        scaleY = factorX;
        snappedGuideX = guideX;
      } else if (factorY != null) {
        scaleX = factorY;
        scaleY = factorY;
        snappedGuideY = guideY;
      } else {
        return unchanged;
      }
    } else {
      if (factorX != null) {
        scaleX = factorX;
        snappedGuideX = guideX;
      }
      if (factorY != null) {
        scaleY = factorY;
        snappedGuideY = guideY;
      }
      if (snappedGuideX == null && snappedGuideY == null) return unchanged;
    }
    final localScale = LayerTransform(
      a: scaleX,
      d: scaleY,
      e: anchorLocal.dx * (1 - scaleX),
      f: anchorLocal.dy * (1 - scaleY),
    );
    return (
      transform: _composeTransform(startTransform, localScale),
      guideX: snappedGuideX,
      guideY: snappedGuideY,
    );
  }

  ({double scaleX, double scaleY, Offset anchorLocal})? _arrangeScaleForPoint(
    Offset point, {
    bool uniformCorners = true,
  }) {
    final handle = _arrangeHandle;
    final bounds = _arrangeStartBounds;
    final startTransform = _arrangeStartTransform;
    if (handle == null ||
        handle == _ArrangeHandle.move ||
        handle == _ArrangeHandle.rotate ||
        bounds == null ||
        bounds.isEmpty) {
      return null;
    }
    final localPoint = startTransform.inversePoint(point);
    if (localPoint == null) return null;

    late final Offset handleLocal;
    late final Offset anchorLocal;
    final isCorner =
        handle == _ArrangeHandle.topLeft ||
        handle == _ArrangeHandle.topRight ||
        handle == _ArrangeHandle.bottomRight ||
        handle == _ArrangeHandle.bottomLeft;
    switch (handle) {
      case _ArrangeHandle.topLeft:
        handleLocal = bounds.topLeft;
        anchorLocal = bounds.bottomRight;
      case _ArrangeHandle.topRight:
        handleLocal = bounds.topRight;
        anchorLocal = bounds.bottomLeft;
      case _ArrangeHandle.bottomRight:
        handleLocal = bounds.bottomRight;
        anchorLocal = bounds.topLeft;
      case _ArrangeHandle.bottomLeft:
        handleLocal = bounds.bottomLeft;
        anchorLocal = bounds.topRight;
      case _ArrangeHandle.top:
        handleLocal = bounds.topCenter;
        anchorLocal = bounds.bottomCenter;
      case _ArrangeHandle.right:
        handleLocal = bounds.centerRight;
        anchorLocal = bounds.centerLeft;
      case _ArrangeHandle.bottom:
        handleLocal = bounds.bottomCenter;
        anchorLocal = bounds.topCenter;
      case _ArrangeHandle.left:
        handleLocal = bounds.centerLeft;
        anchorLocal = bounds.centerRight;
      case _ArrangeHandle.move:
      case _ArrangeHandle.rotate:
        return null;
    }

    var scaleX = 1.0;
    var scaleY = 1.0;
    if (isCorner) {
      if (uniformCorners) {
        final handleVector = handleLocal - anchorLocal;
        final pointerVector = localPoint - anchorLocal;
        final denominator = handleVector.distanceSquared;
        if (denominator <= 1e-9) return null;
        final factor =
            ((pointerVector.dx * handleVector.dx +
                        pointerVector.dy * handleVector.dy) /
                    denominator)
                .clamp(0.02, 100.0)
                .toDouble();
        scaleX = factor;
        scaleY = factor;
      } else {
        final denominatorX = handleLocal.dx - anchorLocal.dx;
        final denominatorY = handleLocal.dy - anchorLocal.dy;
        if (denominatorX.abs() <= 1e-9 || denominatorY.abs() <= 1e-9) {
          return null;
        }
        scaleX = ((localPoint.dx - anchorLocal.dx) / denominatorX)
            .clamp(0.02, 100.0)
            .toDouble();
        scaleY = ((localPoint.dy - anchorLocal.dy) / denominatorY)
            .clamp(0.02, 100.0)
            .toDouble();
      }
    } else if (handle == _ArrangeHandle.left ||
        handle == _ArrangeHandle.right) {
      final denominator = handleLocal.dx - anchorLocal.dx;
      if (denominator.abs() <= 1e-9) return null;
      scaleX = ((localPoint.dx - anchorLocal.dx) / denominator)
          .clamp(0.02, 100.0)
          .toDouble();
    } else {
      final denominator = handleLocal.dy - anchorLocal.dy;
      if (denominator.abs() <= 1e-9) return null;
      scaleY = ((localPoint.dy - anchorLocal.dy) / denominator)
          .clamp(0.02, 100.0)
          .toDouble();
    }
    return (scaleX: scaleX, scaleY: scaleY, anchorLocal: anchorLocal);
  }

  LayerTransform? _arrangeTransformForPoint(Offset point) {
    final handle = _arrangeHandle;
    final bounds = _arrangeStartBounds;
    final startTransform = _arrangeStartTransform;
    final startDoc = _arrangeStart;
    if (handle == null ||
        handle == _ArrangeHandle.move ||
        bounds == null ||
        bounds.isEmpty ||
        startDoc == null) {
      return null;
    }
    if (handle == _ArrangeHandle.rotate) {
      final centerLocal = bounds.center;
      final centerDoc = startTransform.applyPoint(centerLocal);
      final startAngle = math.atan2(
        startDoc.dy - centerDoc.dy,
        startDoc.dx - centerDoc.dx,
      );
      final currentAngle = math.atan2(
        point.dy - centerDoc.dy,
        point.dx - centerDoc.dx,
      );
      final delta = currentAngle - startAngle;
      final cos = math.cos(delta);
      final sin = math.sin(delta);
      final linear = LayerTransform(a: cos, b: sin, c: -sin, d: cos);
      // Rotation rigide dans le repère du document, appliquée APRÈS la
      // transformation existante : une déformation (échelle non uniforme)
      // conserve ainsi ses angles et ses proportions.
      final aroundCenterDoc = _composeTransform(
        LayerTransform(e: centerDoc.dx, f: centerDoc.dy),
        _composeTransform(
          linear,
          LayerTransform(e: -centerDoc.dx, f: -centerDoc.dy),
        ),
      );
      return _composeTransform(aroundCenterDoc, startTransform);
    }
    final scaled = _arrangeScaleForPoint(point);
    if (scaled == null) return null;
    final localScale = LayerTransform(
      a: scaled.scaleX,
      d: scaled.scaleY,
      e: scaled.anchorLocal.dx * (1 - scaled.scaleX),
      f: scaled.anchorLocal.dy * (1 - scaled.scaleY),
    );
    return _composeTransform(startTransform, localScale);
  }

  /// Redimensionnement d'une boîte texte : modifie la zone (largeur, hauteur
  /// et coin haut-gauche) dans le repère local, sans toucher à la
  /// transformation ni à la taille des glyphes.
  Rect? _arrangeTextFrameForPoint(PixelitySession session, Offset point) {
    final bounds = _arrangeStartBounds;
    if (bounds == null || bounds.isEmpty) return null;
    // Les coins d'une boîte texte redimensionnent largeur et hauteur librement.
    final scaled = _arrangeScaleForPoint(point, uniformCorners: false);
    if (scaled == null) return null;
    final anchor = scaled.anchorLocal;
    final left = anchor.dx + (bounds.left - anchor.dx) * scaled.scaleX;
    final top = anchor.dy + (bounds.top - anchor.dy) * scaled.scaleY;
    final width = (bounds.width * scaled.scaleX).clamp(1.0, 100000.0);
    final height = (bounds.height * scaled.scaleY).clamp(1.0, 100000.0);
    final raw = Rect.fromLTWH(left, top, width.toDouble(), height.toDouble());
    final snapped = _snapTextFrameRect(
      session,
      raw,
      _arrangeStartTransform,
      _arrangeHandle,
    );
    _snapGuideX = snapped.guideX;
    _snapGuideY = snapped.guideY;
    return snapped.rect;
  }

  double get _safeDisplayScale => math.max(_displayScale, 1e-6);

  Offset _toDoc(Offset local) => Offset(
    (local.dx - _displayOrigin.dx) / _displayScale,
    (local.dy - _displayOrigin.dy) / _displayScale,
  );

  Offset _clampDoc(Offset point, PixelityDocument doc) => Offset(
    point.dx.clamp(0.0, doc.width.toDouble()),
    point.dy.clamp(0.0, doc.height.toDouble()),
  );

  bool _insideDoc(Offset point, PixelityDocument doc) =>
      point.dx >= 0 &&
      point.dy >= 0 &&
      point.dx <= doc.width &&
      point.dy <= doc.height;

  double _pressureOf(PointerEvent event) {
    if (event.kind != ui.PointerDeviceKind.stylus) return 1.0;
    final maxPressure = event.pressureMax > 0 ? event.pressureMax : 1.0;
    final normalized = event.pressure / maxPressure;
    return normalized > 0 ? normalized.clamp(0.05, 1.0) : 1.0;
  }

  Rect? _draftRect() {
    final start = _draftStart;
    final current = _draftCurrent;
    if (start == null || current == null) return null;
    return Rect.fromPoints(start, current);
  }

  Rect? _layerBandRect() {
    final start = _layerBandStart;
    final current = _layerBandCurrent;
    if (start == null || current == null) return null;
    return Rect.fromPoints(start, current);
  }

  Rect? _fullCropRect(PixelityDocument? doc) {
    if (doc == null) return null;
    return Rect.fromLTWH(0, 0, doc.width.toDouble(), doc.height.toDouble());
  }

  /// Emprise du calque sélectionné dans le repère du document (bornes locales
  /// transformées, sans limite au canevas : un calque flexible peut dépasser
  /// le document). Sert de cadre initial et de limite infranchissable au
  /// rognage.
  Rect? _cropBounds(PixelitySession session) {
    final doc = session.document;
    final full = _fullCropRect(doc);
    if (doc == null || full == null || !session.canCropSelectedLayer) {
      return null;
    }
    final layer = session.selectedLayer;
    final local = _layerContentBounds(session, layer);
    // Calque vide : on retombe sur le canevas pour conserver un cadre utilisable.
    if (layer == null || local == null) return full;
    final transform = layer.transform;
    final corners = <Offset>[
      transform.applyPoint(local.topLeft),
      transform.applyPoint(local.topRight),
      transform.applyPoint(local.bottomRight),
      transform.applyPoint(local.bottomLeft),
    ];
    var minX = corners.first.dx;
    var minY = corners.first.dy;
    var maxX = corners.first.dx;
    var maxY = corners.first.dy;
    for (final corner in corners.skip(1)) {
      minX = math.min(minX, corner.dx);
      minY = math.min(minY, corner.dy);
      maxX = math.max(maxX, corner.dx);
      maxY = math.max(maxY, corner.dy);
    }
    final world = Rect.fromLTRB(minX, minY, maxX, maxY);
    if (world.width < 1 || world.height < 1) return full;
    return world;
  }

  Rect? _initialCropFrame(PixelitySession session) {
    if (session.activeToolId != 'crop') return null;
    final doc = session.document;
    final bounds = _cropBounds(session);
    if (doc == null || bounds == null) return null;
    return _fitCropFrameToRatio(bounds, bounds, _cropRatio(session, doc));
  }

  /// Ajuste [base] au ratio demandé sans sortir de [full], centre préservé.
  Rect _fitCropFrameToRatio(Rect base, Rect full, double? ratio) {
    final clamped = base.intersect(full);
    final source = clamped.width >= 1 && clamped.height >= 1 ? clamped : full;
    if (ratio == null || ratio <= 0) return source;
    var width = source.width;
    var height = width / ratio;
    if (height > source.height) {
      height = source.height;
      width = height * ratio;
    }
    final center = source.center;
    final left = (center.dx - width / 2)
        .clamp(full.left, full.right - width)
        .toDouble();
    final top = (center.dy - height / 2)
        .clamp(full.top, full.bottom - height)
        .toDouble();
    return Rect.fromLTWH(left, top, width, height);
  }

  double? _cropRatio(PixelitySession session, PixelityDocument doc) {
    final label = _optionChoice(session, 'ratio', 'Libre');
    return switch (label) {
      'Original' => doc.width / math.max(1, doc.height),
      '1:1' => 1.0,
      '4:3' => 4 / 3,
      '3:2' => 3 / 2,
      '16:9' => 16 / 9,
      '9:16' => 9 / 16,
      _ => null,
    };
  }

  _CropHandle? _hitCropHandle(Rect frame, Offset point) {
    final tolerance = 18 / _safeDisplayScale;
    final corners = <(_CropHandle, Offset)>[
      (_CropHandle.topLeft, frame.topLeft),
      (_CropHandle.topRight, frame.topRight),
      (_CropHandle.bottomRight, frame.bottomRight),
      (_CropHandle.bottomLeft, frame.bottomLeft),
    ];
    for (final (handle, center) in corners) {
      if ((point - center).distance <= tolerance) return handle;
    }
    if (point.dx >= frame.left - tolerance &&
        point.dx <= frame.right + tolerance) {
      if ((point.dy - frame.top).abs() <= tolerance) return _CropHandle.top;
      if ((point.dy - frame.bottom).abs() <= tolerance) {
        return _CropHandle.bottom;
      }
    }
    if (point.dy >= frame.top - tolerance &&
        point.dy <= frame.bottom + tolerance) {
      if ((point.dx - frame.left).abs() <= tolerance) return _CropHandle.left;
      if ((point.dx - frame.right).abs() <= tolerance) {
        return _CropHandle.right;
      }
    }
    if (frame.contains(point)) return _CropHandle.move;
    return null;
  }

  void _updateCropDrag(
    PixelitySession session,
    PixelityDocument doc,
    Offset point,
  ) {
    final startRect = _cropDragStartRect;
    final startPoint = _cropDragStartDoc;
    final handle = _cropDragHandle;
    final bounds = _cropBounds(session);
    if (startRect == null ||
        startPoint == null ||
        handle == null ||
        bounds == null) {
      return;
    }
    final p = Offset(
      point.dx.clamp(bounds.left, bounds.right).toDouble(),
      point.dy.clamp(bounds.top, bounds.bottom).toDouble(),
    );
    final Rect next;
    if (handle == _CropHandle.move) {
      final delta = p - startPoint;
      final dx = delta.dx
          .clamp(bounds.left - startRect.left, bounds.right - startRect.right)
          .toDouble();
      final dy = delta.dy
          .clamp(bounds.top - startRect.top, bounds.bottom - startRect.bottom)
          .toDouble();
      next = startRect.shift(Offset(dx, dy));
    } else {
      next = _resizeCropRect(
        startRect,
        handle,
        p,
        bounds,
        _cropRatio(session, doc),
      );
    }
    setState(() => _cropFrame = next);
  }

  Rect _resizeCropRect(
    Rect start,
    _CropHandle handle,
    Offset p,
    Rect full,
    double? ratio,
  ) {
    final minW = math.min(8.0, full.width);
    final minH = math.min(8.0, full.height);

    bool leftSide() =>
        handle == _CropHandle.left ||
        handle == _CropHandle.topLeft ||
        handle == _CropHandle.bottomLeft;
    bool rightSide() =>
        handle == _CropHandle.right ||
        handle == _CropHandle.topRight ||
        handle == _CropHandle.bottomRight;
    bool topSide() =>
        handle == _CropHandle.top ||
        handle == _CropHandle.topLeft ||
        handle == _CropHandle.topRight;
    bool bottomSide() =>
        handle == _CropHandle.bottom ||
        handle == _CropHandle.bottomLeft ||
        handle == _CropHandle.bottomRight;

    final isCorner = (leftSide() || rightSide()) && (topSide() || bottomSide());
    final anchorX = leftSide()
        ? start.right
        : (rightSide() ? start.left : start.center.dx);
    final anchorY = topSide()
        ? start.bottom
        : (bottomSide() ? start.top : start.center.dy);

    if (isCorner) {
      final maxW = leftSide() ? anchorX - full.left : full.right - anchorX;
      final maxH = topSide() ? anchorY - full.top : full.bottom - anchorY;
      var w = (p.dx - anchorX).abs().clamp(minW, maxW).toDouble();
      var h = (p.dy - anchorY).abs().clamp(minH, maxH).toDouble();
      if (ratio != null && ratio > 0) {
        if (w / h > ratio) {
          h = w / ratio;
        } else {
          w = h * ratio;
        }
        final minRatioW = math.max(minW, minH * ratio);
        if (w < minRatioW) {
          w = minRatioW;
          h = w / ratio;
        }
        if (w > maxW) {
          w = maxW;
          h = w / ratio;
        }
        if (h > maxH) {
          h = maxH;
          w = h * ratio;
        }
      }
      final left = leftSide() ? anchorX - w : anchorX;
      final right = rightSide() ? anchorX + w : anchorX;
      final top = topSide() ? anchorY - h : anchorY;
      final bottom = bottomSide() ? anchorY + h : anchorY;
      return Rect.fromLTRB(left, top, right, bottom);
    }

    // Poignées de bord : le côté opposé reste fixe et l'autre axe est centré.
    if (leftSide() || rightSide()) {
      final maxW = leftSide() ? anchorX - full.left : full.right - anchorX;
      var w = (p.dx - anchorX).abs().clamp(minW, maxW).toDouble();
      var h = start.height;
      if (ratio != null && ratio > 0) {
        h = w / ratio;
        final maxH = 2.0 * math.min(anchorY - full.top, full.bottom - anchorY);
        if (h > maxH) {
          h = maxH;
          w = h * ratio;
        }
        if (h < minH) {
          h = minH;
          w = h * ratio;
          if (w > maxW) {
            w = maxW;
            h = w / ratio;
          }
        }
      }
      final left = leftSide() ? anchorX - w : anchorX;
      final right = rightSide() ? anchorX + w : anchorX;
      final top = ratio != null ? anchorY - h / 2 : start.top;
      final bottom = ratio != null ? anchorY + h / 2 : start.bottom;
      return Rect.fromLTRB(left, top, right, bottom);
    }

    final maxH = topSide() ? anchorY - full.top : full.bottom - anchorY;
    var h = (p.dy - anchorY).abs().clamp(minH, maxH).toDouble();
    var w = start.width;
    if (ratio != null && ratio > 0) {
      w = h * ratio;
      final maxW = 2.0 * math.min(anchorX - full.left, full.right - anchorX);
      if (w > maxW) {
        w = maxW;
        h = w / ratio;
      }
      if (w < minW) {
        w = minW;
        h = w / ratio;
        if (h > maxH) {
          h = maxH;
          w = h * ratio;
        }
      }
    }
    final top = topSide() ? anchorY - h : anchorY;
    final bottom = bottomSide() ? anchorY + h : anchorY;
    final left = ratio != null ? anchorX - w / 2 : start.left;
    final right = ratio != null ? anchorX + w / 2 : start.right;
    return Rect.fromLTRB(left, top, right, bottom);
  }

  void _clearCropDraft() {
    _cropDragHandle = null;
    _cropDragStartRect = null;
    _cropDragStartDoc = null;
  }

  // --- déformation par grille 3×3 -----------------------------------------

  /// Grille initiale régulière 3×3 sur le contenu du calque actif, exprimée en
  /// coordonnées document (ordre ligne par ligne, haut-gauche → bas-droite).
  List<Offset>? _initialWarpPoints(PixelitySession session) {
    final layer = session.selectedLayer;
    if (layer == null ||
        layer.kind != LayerKind.raster ||
        !isLayerEffectivelyVisible(session.layers, layer.id) ||
        layer.locked) {
      return null;
    }
    final local = _layerContentBounds(session, layer);
    if (local == null || local.width < 1 || local.height < 1) return null;
    final world = layerWorldTransform(session.layers, layer.id);
    return [
      for (var row = 0; row < 3; row++)
        for (var col = 0; col < 3; col++)
          world.applyPoint(
            Offset(
              local.left + local.width * col / 2,
              local.top + local.height * row / 2,
            ),
          ),
    ];
  }

  /// Grille bilinéaire définie par les quatre coins [points] (indices 0, 2, 6,
  /// 8) ; les points intermédiaires sont interpolés.
  List<Offset> _warpBaseGridFromCorners(List<Offset> points) {
    final tl = points[0];
    final tr = points[2];
    final bl = points[6];
    final br = points[8];
    Offset bilinear(double u, double v) {
      final top = tl * (1 - u) + tr * u;
      final bottom = bl * (1 - u) + br * u;
      return top * (1 - v) + bottom * v;
    }

    return [
      for (var row = 0; row < 3; row++)
        for (var col = 0; col < 3; col++) bilinear(col / 2, row / 2),
    ];
  }

  List<Offset> _moveWarpHandle(
    List<Offset> start,
    int handle,
    Offset target,
    PixelityDocument doc,
  ) {
    final clamped = _clampDoc(target, doc);
    final next = List<Offset>.of(start);
    const corners = {0, 2, 6, 8};
    if (corners.contains(handle)) {
      final oldBase = _warpBaseGridFromCorners(start);
      final withCorner = List<Offset>.of(start)..[handle] = clamped;
      final newBase = _warpBaseGridFromCorners(withCorner);
      for (var i = 0; i < next.length; i++) {
        next[i] = start[i] + (newBase[i] - oldBase[i]);
      }
    } else {
      next[handle] = clamped;
    }
    return next;
  }

  int? _hitTestWarpHandle(List<Offset> points, Offset point) {
    final tolerance = 24 / _safeDisplayScale;
    int? best;
    var bestDistance = double.infinity;
    for (var i = 0; i < points.length; i++) {
      final distance = (points[i] - point).distance;
      final limit = i == 4 ? tolerance * 1.15 : tolerance;
      if (distance <= limit && distance < bestDistance) {
        bestDistance = distance;
        best = i;
      }
    }
    return best;
  }

  void _clearWarpGesture() {
    _warpHandleIndex = null;
    _warpStartPoints = null;
  }

  void _startWarpGridPointer(
    PixelitySession session,
    PixelityDocument doc,
    Offset point,
  ) {
    final layer = session.selectedLayer;
    if (layer == null ||
        layer.kind != LayerKind.raster ||
        !isLayerEffectivelyVisible(session.layers, layer.id) ||
        layer.locked) {
      _panning = true;
      _pointerTool = 'view';
      return;
    }
    if (_warpPoints == null || _warpLayerId != layer.id) {
      _warpPoints = _initialWarpPoints(session);
      _warpLayerId = layer.id;
    }
    final points = _warpPoints;
    if (points == null || points.length != 9) {
      _panning = true;
      _pointerTool = 'view';
      return;
    }
    final hit = _hitTestWarpHandle(points, point);
    if (hit == null) {
      // Hors poignées : le glissement reste un pan de la vue.
      _panning = true;
      _pointerTool = 'view';
      return;
    }
    _pointerTool = 'warp';
    _warpHandleIndex = hit;
    _warpStartPoints = List<Offset>.of(points);
    session.beginLayerWarp(layer.id);
    if (mounted) setState(() {});
  }

  void _moveWarpGridPointer(
    PixelitySession session,
    PixelityDocument doc,
    Offset point, {
    bool notifyCore = true,
  }) {
    final start = _warpStartPoints;
    final handle = _warpHandleIndex;
    final layer = session.selectedLayer;
    if (start == null || handle == null || layer == null) return;
    final next = _moveWarpHandle(start, handle, point, doc);
    final changed =
        _warpPoints == null ||
        _warpPoints!.length != next.length ||
        next.indexed.any((entry) => entry.$2 != _warpPoints![entry.$1]);
    if (!changed) return;
    _warpPoints = next;
    _warpLayerId = layer.id;
    if (notifyCore) session.updateLayerWarp(layer.id, next);
    if (mounted) setState(() {});
  }

  void _cancelWarpGridGesture(PixelitySession session) {
    final start = _warpStartPoints;
    final layer = session.selectedLayer;
    if (start != null && layer != null) {
      _warpPoints = List<Offset>.of(start);
      session.updateLayerWarp(layer.id, start);
    }
    session.endLayerWarpDrag();
  }

  void _finishCropDrag() {
    _clearCropDraft();
    _pointerTool = '';
  }

  void _onCropValidationRequested() {
    final session = widget.session;
    if (session.activeToolId != 'crop') return;
    _validateCropFrame(session);
  }

  /// Applique le cadre de rognage courant au calque sélectionné puis quitte l'outil.
  void _validateCropFrame(PixelitySession session) {
    final frame = _cropFrame;
    final bounds = _cropBounds(session);
    _clearCropDraft();
    _pointerTool = '';
    if (frame != null &&
        bounds != null &&
        frame.width >= 1 &&
        frame.height >= 1) {
      final differs =
          (frame.left - bounds.left).abs() >= 0.01 ||
          (frame.top - bounds.top).abs() >= 0.01 ||
          (frame.right - bounds.right).abs() >= 0.01 ||
          (frame.bottom - bounds.bottom).abs() >= 0.01;
      if (differs && session.canCropSelectedLayer) {
        session.cropLayers(
          x: frame.left,
          y: frame.top,
          width: frame.width,
          height: frame.height,
        );
      }
    }
    _cropFrame = null;
    session.selectTool('hand');
    if (mounted) setState(() {});
  }

  Widget _buildGestureLayer({
    required PixelitySession session,
    required PixelityDocument doc,
    required Rect frameRect,
    required int? directTextureId,
    required Offset origin,
    required Size canvasSize,
    required Size viewport,
  }) {
    final selectedLayer = session.selectedLayer;
    final textPreview = _textFramePreview;
    final selectedBounds =
        _textFrameResizeId != null &&
            selectedLayer?.id == _textFrameResizeId &&
            textPreview != null
        ? textPreview
        : _layerContentBounds(session, selectedLayer);
    // Le damier est dans un RepaintBoundary : son canvas n'hérite pas du clip
    // écran, il faut lui passer explicitement la portion visible de la surface.
    final surfaceVisibleRect = Rect.fromLTWH(
      -origin.dx,
      -origin.dy,
      _viewportSize.width,
      _viewportSize.height,
    ).intersect(Offset.zero & canvasSize);
    const shadowMargin = 64.0;
    final surfaceEdgesOffscreen =
        origin.dx <= -shadowMargin &&
        origin.dy <= -shadowMargin &&
        origin.dx + canvasSize.width >= viewport.width + shadowMargin &&
        origin.dy + canvasSize.height >= viewport.height + shadowMargin;
    final draftRect = _draftRect();
    final layerBandRect = _layerBandRect();
    final textToolHandles =
        session.activeToolId == 'text' &&
        selectedLayer?.kind == LayerKind.text &&
        session.selectedLayerIds.length <= 1 &&
        selectedLayer!.visible &&
        !selectedLayer.locked;
    final selectedLayerOutlines = <Rect>[];
    if (session.activeToolId == catalog.layerSelectToolId ||
        session.activeToolId == 'hand' ||
        (session.activeToolId == 'text' && !textToolHandles) ||
        session.activeToolId == 'draw' ||
        session.selectedLayerIds.length > 1) {
      for (final layer in session.layers) {
        if (!session.selectedLayerIds.contains(layer.id)) continue;
        final bounds = _layerDocumentBounds(session, layer);
        if (bounds != null) selectedLayerOutlines.add(bounds);
      }
    }
    final gradientOverlay = _gradientOverlayFor(session, selectedLayer);
    final cropFrame = session.activeToolId == 'crop'
        ? (_cropFrame ?? _initialCropFrame(session))
        : null;
    final warpPoints = _isWarpGridTool(session)
        ? (_warpPoints ?? _initialWarpPoints(session))
        : null;
    final brushCursor =
        session.brushCursor &&
            (_isBrushTool(session) || _isRetouchTool(session))
        ? _hoverDoc
        : null;
    final arrangeTool =
        session.activeToolId == 'arrange' && !_isWarpMode(session);
    final singleGroupSelected =
        session.selectedLayerIds.length == 1 &&
        (selectedLayer?.isGroup ?? false);
    final multiArrange =
        arrangeTool &&
        (session.selectedLayerIds.length > 1 || singleGroupSelected);
    final multiArrangeIds = multiArrange
        ? [for (final layer in _arrangeSelectionLayers(session)) layer.id]
        : const <String>[];
    final multiArrangeBounds = multiArrange
        ? (_arrangeStartBounds ??
              (multiArrangeIds.isEmpty
                  ? null
                  : _boundsUnionForIds(session, multiArrangeIds)))
        : null;
    final singleArrangeHandles =
        arrangeTool &&
        !multiArrange &&
        session.selectedLayerIds.length <= 1 &&
        selectedLayer != null &&
        !selectedLayer.locked &&
        selectedLayer.visible &&
        selectedBounds != null;
    final multiArrangeHandles =
        arrangeTool &&
        multiArrange &&
        multiArrangeBounds != null &&
        !multiArrangeBounds.isEmpty;
    final textHandles =
        textToolHandles && !selectedLayer.locked && selectedBounds != null;
    final handles = singleArrangeHandles || multiArrangeHandles || textHandles;
    final Rect? handleBounds = multiArrangeHandles
        ? multiArrangeBounds
        : selectedBounds;
    final LayerTransform singleWorld = selectedLayer == null
        ? LayerTransform.identity
        : layerWorldTransform(session.layers, selectedLayer.id);
    final LayerTransform handleTransform = multiArrangeHandles
        ? (_arrangePreviewTransform ?? LayerTransform.identity)
        : (arrangeTool && _arrangePreviewTransform != null
              ? _arrangePreviewTransform!
              : singleWorld);
    final shapeDraft = penShapeMode.value ? _shapeDraftPreview(session) : null;
    final penDraftNodes = _penDraft.isEmpty
        ? null
        : List<PathNodeData>.of(_penDraft);
    final nodeEditing =
        session.activeToolId == 'pen' &&
        !penShapeMode.value &&
        _penDraft.isEmpty;
    final nodeVector = nodeEditing ? _selectedVector(session) : null;
    final selection = session.selection;
    // N'instancie l'overlay que s'il a réellement quelque chose à peindre : à
    // fort zoom son CustomPaint couvre tout le document et son relayout/repaint
    // à chaque tick de pincement coûte cher pour un contenu vide.
    final overlayNeeded =
        session.showGrid ||
        session.showGuides ||
        selection != null ||
        draftRect != null ||
        layerBandRect != null ||
        selectedLayerOutlines.isNotEmpty ||
        cropFrame != null ||
        (warpPoints != null && warpPoints.length == 9) ||
        brushCursor != null ||
        (handles && handleBounds != null && !handleBounds.isEmpty) ||
        shapeDraft != null ||
        (penDraftNodes != null && penDraftNodes.isNotEmpty) ||
        (nodeEditing && nodeVector != null);
    final Widget? overlay = overlayNeeded
        ? IgnorePointer(
            child: RepaintBoundary(
              child: CustomPaint(
                key: const ValueKey('canvas-overlay'),
                painter: _OverlayPainter(
                  showGrid: session.showGrid,
                  showGuides: session.showGuides,
                  selection: selection,
                  draftRect: draftRect,
                  layerBandRect: layerBandRect,
                  selectedLayerOutlines: selectedLayerOutlines,
                  cropFrame: cropFrame,
                  brushCursor: brushCursor,
                  brushRadiusDoc: _optionNumber(session, 'size', 40) / 2,
                  docWidth: doc.width.toDouble(),
                  docHeight: doc.height.toDouble(),
                  handles: handles,
                  showRotateHandle: session.activeToolId != 'text',
                  snapGuideX: _snapGuideX,
                  snapGuideY: _snapGuideY,
                  handleBounds: handleBounds,
                  handleTransform: handleTransform,
                  shapeDraft: shapeDraft,
                  penDraftNodes: penDraftNodes,
                  nodeEditing: nodeEditing,
                  nodeVector: nodeVector,
                  nodeTransform: selectedLayer == null
                      ? LayerTransform.identity
                      : layerWorldTransform(session.layers, selectedLayer.id),
                  showNodeHandles: _optionBool(session, 'showHandles', true),
                  selectedNode: selectedNodeRef.value,
                  nodeDragOverride: _nodeDragOverride,
                  warpPoints: warpPoints,
                  warpActiveHandle: _warpHandleIndex,
                  accent: Pal.accent,
                ),
              ),
            ),
          )
        : null;
    final surface = ClipRect(
      child: Stack(
        children: [
          const Positioned.fill(
            child: RepaintBoundary(child: _CanvasBackdrop()),
          ),
          Positioned(
            left: origin.dx,
            top: origin.dy,
            width: canvasSize.width,
            height: canvasSize.height,
            child: _CanvasSurface(
              doc: doc,
              image: _frameImage,
              frameRect: frameRect,
              directTextureId: directTextureId,
              patchImage: _framePatchImage,
              patchPixelRect: _framePatchPixelRect,
              showDecoration: !surfaceEdgesOffscreen,
              visibleRect: surfaceVisibleRect,
            ),
          ),
          // L'overlay (cadre et poignées Disposition, sélections, aperçus) vit
          // hors du ClipRect du document afin de rester visible même quand le
          // calque ou son cadre déborde de l'espace de travail.
          if (overlay != null)
            Positioned(
              left: origin.dx,
              top: origin.dy,
              width: canvasSize.width,
              height: canvasSize.height,
              child: overlay,
            ),
          if (gradientOverlay != null)
            Positioned(
              left: origin.dx,
              top: origin.dy,
              width: canvasSize.width,
              height: canvasSize.height,
              child: IgnorePointer(
                child: RepaintBoundary(
                  child: CustomPaint(
                    key: const ValueKey('canvas-gradient-overlay'),
                    painter: _GradientOverlayPainter(
                      overlay: gradientOverlay,
                      docWidth: doc.width.toDouble(),
                      docHeight: doc.height.toDouble(),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );

    return GestureDetector(
      onDoubleTap: _handleDoubleTap,
      child: Listener(
        behavior: HitTestBehavior.opaque,
        onPointerDown: _onPointerDown,
        onPointerMove: _onPointerMove,
        onPointerUp: (event) => _onPointerUp(event, cancelled: false),
        onPointerCancel: (event) => _onPointerUp(event, cancelled: true),
        onPointerHover: (event) {
          final active = widget.session;
          // S'il est désactivé, le survol n'a aucun effet visuel et ne doit pas
          // reconstruire le canevas à chaque événement.
          if (!active.brushCursor) return;
          if (!_isBrushTool(active) && !_isRetouchTool(active)) return;
          final doc = active.document;
          if (doc == null) return;
          final point = _toDoc(event.localPosition);
          final hover = _insideDoc(point, doc) ? point : null;
          if (hover != _hoverDoc) {
            setState(() {
              _hoverDoc = hover;
            });
          }
        },
        child: surface,
      ),
    );
  }

  void _handleDoubleTap() {
    final session = widget.session;
    final tool = session.activeToolId;
    if (_isBrushTool(session)) return;
    if (_isRetouchTool(session)) return;
    if (_isWarpGridTool(session)) return;
    if (_isM7Tool(tool)) return;
    if (_isSelectionTool(session)) return;
    if (_isFillTool(session)) return;
    if (const {'wand', 'crop', 'arrange', 'fill'}.contains(tool)) {
      return;
    }
    if (tool == catalog.layerSelectToolId) return;
    setState(() => _pan = Offset.zero);
    widget.zoom.fitToScreen();
  }

  void _clearArrangeGesture() {
    _arrangeStart = null;
    _arrangeLayerId = null;
    _textFrameResizeId = null;
    _textFramePreview = null;
    _arrangeDelta = Offset.zero;
    _arrangeHandle = null;
    _arrangeStartBounds = null;
    _arrangeSnapBounds = null;
    _snapGuideX = null;
    _snapGuideY = null;
    _arrangeStartTransform = LayerTransform.identity;
    _arrangePreviewTransform = null;
    _arrangeMultiIds = const [];
    _arrangeBaseTransforms = const {};
  }

  void _clearFillGesture() {
    _fillGesture.reset();
  }

  void _cancelFillGesture(PixelitySession session) {
    if (_fillGesture.previewActive) {
      session.cancelFloodFill();
      _fillGesture.previewActive = false;
    }
    if (_fillGesture.dragStarted &&
        _fillGesture.tolerance != _fillGesture.startTolerance) {
      session.setNumber(_fillOwnerId, 'tolerance', _fillGesture.startTolerance);
    }
    _clearFillGesture();
  }

  void _clearColorSelectionGesture() {
    _colorSelectionGesture.reset();
  }

  void _cancelColorSelectionGesture(PixelitySession session) {
    if (_colorSelectionGesture.previewActive) {
      session.cancelColorSelection();
      _colorSelectionGesture.previewActive = false;
    }
    _clearColorSelectionGesture();
  }

  void _clearToolDrafts() {
    _draftStart = null;
    _draftCurrent = null;
    _layerBandStart = null;
    _layerBandCurrent = null;
    _clearCropDraft();
    _clearArrangeGesture();
    _clearWarpGesture();
    _shapeDraftStart = null;
    _shapeDraftCurrent = null;
    _penDraft = [];
    _penDownDoc = null;
    _penPendingClose = false;
    _lastPenTapAt = Duration.zero;
    _lastPenTapPos = null;
    widget.penDraftController?.clear();
    if (_nodeEditActive) {
      widget.session.cancelNodeEdit();
      _nodeEditActive = false;
    }
    _nodeDragOverride = null;
    _nodesDragLayerId = null;
    _nodeDragHit = null;
    _nodeDragDownDoc = null;
    _nodeDragStarted = false;
    _lastNodeTapAt = Duration.zero;
    _lastNodeTapPos = null;
    _lastNodeTapRef = null;
    selectedNodeRef.value = null;
    _clearFillGesture();
    _clearColorSelectionGesture();
    _pointerTool = '';
  }

  void _cancelActiveTool() {
    final session = widget.session;
    if (_strokeActive) {
      session.cancelStroke();
      _strokeActive = false;
    }
    if (_pointerTool == 'fill' || _fillGesture.previewActive) {
      _cancelFillGesture(session);
    }
    if (_pointerTool == 'colorSelect' || _colorSelectionGesture.previewActive) {
      _cancelColorSelectionGesture(session);
    }
    if (_textFrameResizeId != null) {
      session.cancelTextFrameResize();
      _textFrameResizeId = null;
    } else if (_pointerTool == 'arrange' &&
        _arrangeLayerId != null &&
        _arrangeHandle == _ArrangeHandle.move) {
      session.cancelLayerTransform();
    }
    if (_pointerTool == 'crop' &&
        _cropDragHandle != null &&
        _cropDragStartRect != null) {
      _cropFrame = _cropDragStartRect;
    }
    if (_pointerTool == 'nodes' && _nodeEditActive) {
      session.cancelNodeEdit();
      _nodeEditActive = false;
    }
    if (_pointerTool == 'warp') {
      _cancelWarpGridGesture(session);
    }
    _clearToolDrafts();
    if (mounted) setState(() {});
  }

  void _onPointerDown(PointerDownEvent event) {
    final session = widget.session;
    final doc = session.document;
    if (doc == null) return;
    _pointers[event.pointer] = event.localPosition;
    if (_pointers.length == 1) {
      _singlePointer = event.pointer;
      _lastPointerPos = event.localPosition;
      _pointerMoved = false;
      final tool = session.activeToolId;
      if (tool == 'hand' || tool == 'zoom') {
        _panning = true;
        _pointerTool = 'view';
        return;
      }
      _panning = false;
      _startToolPointer(event, doc);
    } else if (_pointers.length == 2) {
      if (_singlePointer != null) {
        _cancelActiveTool();
        _singlePointer = null;
      }
      _panning = false;
      _pinching = true;
      _startPinch();
    }
  }

  void _startPinch() {
    final iterator = _pointers.values.iterator;
    if (!iterator.moveNext()) return;
    final first = iterator.current;
    if (!iterator.moveNext()) return;
    final second = iterator.current;
    _pinchLastDistance = (first - second).distance;
    _pinchLastFocal = (first + second) / 2;
    // Gèle toute demande de viewport en attente (pan précédent compris) jusqu'à
    // la fin du pincement : pas de timer qui se déclencherait sous les doigts.
    _viewportTimer?.cancel();
    _viewportTimer = null;
    _pendingGeometry = null;
    _pendingKey = null;
    _pendingDelay = Duration.zero;
    _pinchDeferredGeometry = null;
  }

  void _startToolPointer(PointerDownEvent event, PixelityDocument doc) {
    final session = widget.session;
    final tool = session.activeToolId;
    final point = _toDoc(event.localPosition);
    if (_isWarpGridTool(session)) {
      _startWarpGridPointer(session, doc, point);
      return;
    }
    if (_isBrushTool(session) || _isRetouchTool(session)) {
      _pointerTool = 'stroke';
      _strokeActive = true;
      _hoverDoc = point;
      final pressure = _pressureOf(event);
      // Chaque échantillon part au cœur, qui maintient l'état du geste
      // jusqu'à endStroke (ou cancelStroke).
      session.beginStroke(
        x: point.dx,
        y: point.dy,
        pressure: pressure,
        tiltX: 0,
        tiltY: 0,
      );
      if (mounted) setState(() {});
      return;
    }
    if (_isFillTool(session)) {
      _pointerTool = 'fill';
      _fillOwnerId = _fillToleranceOwner(session);
      _fillGesture.seedDoc = point;
      _fillGesture.dragStartLocal = event.localPosition;
      _fillGesture.dragCurrentLocal = event.localPosition;
      final tolerance = _optionNumber(
        session,
        'tolerance',
        12,
      ).clamp(0.0, 100.0).toDouble();
      _fillGesture.startTolerance = tolerance;
      _fillGesture.tolerance = 0;
      _fillGesture.dragStarted = false;
      _fillGesture.previewActive = false;
      return;
    }
    if (tool == 'crop') {
      final frame = _cropFrame ?? _initialCropFrame(session);
      final clamped = _clampDoc(point, doc);
      final handle = frame == null ? null : _hitCropHandle(frame, clamped);
      if (frame == null || handle == null) return;
      _cropFrame = frame;
      _pointerTool = 'crop';
      _cropDragHandle = handle;
      _cropDragStartRect = frame;
      _cropDragStartDoc = clamped;
      if (mounted) setState(() {});
      return;
    }
    if (_isColorSelectionShape(session)) {
      _pointerTool = 'colorSelect';
      _colorSelectionGesture.seedDoc = point;
      _colorSelectionGesture.dragStartLocal = event.localPosition;
      _colorSelectionGesture.dragCurrentLocal = event.localPosition;
      _colorSelectionGesture.tolerance = 0;
      _colorSelectionGesture.dragStarted = false;
      _colorSelectionGesture.previewActive = false;
      return;
    }
    if (tool == catalog.selectToolId ||
        catalog.legacySelectionTools.containsKey(tool)) {
      _pointerTool = 'selectRect';
      _draftStart = _clampDoc(point, doc);
      _draftCurrent = _draftStart;
      if (mounted) setState(() {});
      return;
    }
    if (tool == catalog.layerSelectToolId) {
      // Le lasso reste dans le repère document sans être borné au canevas :
      // le cadre peut être tracé et rester visible hors de l'espace de travail.
      _pointerTool = 'layerSelect';
      _layerBandStart = point;
      _layerBandCurrent = point;
      if (mounted) setState(() {});
      return;
    }
    if (tool == 'arrange') {
      final selectedIds = session.selectedLayerIds;
      final selectedLayer = session.selectedLayer;
      final groupedSelection =
          selectedIds.length == 1 && (selectedLayer?.isGroup ?? false);
      if (selectedIds.length > 1 || groupedSelection) {
        final tolerance = 6 / _safeDisplayScale;
        final selectedLayers = [
          for (final layer in session.layers)
            if (selectedIds.contains(layer.id)) layer,
        ];
        final movableLayers = _arrangeSelectionLayers(session);
        final movableIds = [for (final layer in movableLayers) layer.id];
        final unionBounds = movableIds.isEmpty
            ? null
            : _boundsUnionForIds(session, movableIds);
        if (unionBounds != null) {
          final multiHandle = _hitTestArrangeHandleOn(
            unionBounds,
            LayerTransform.identity,
            point,
          );
          if (multiHandle != null) {
            _pointerTool = 'arrange';
            _arrangeStart = point;
            _arrangeDelta = Offset.zero;
            _arrangeLayerId = null;
            _arrangeHandle = multiHandle;
            _arrangeStartBounds = unionBounds;
            _arrangeStartTransform = LayerTransform.identity;
            _arrangeSnapBounds = unionBounds;
            _arrangeMultiIds = List<String>.of(movableIds);
            _arrangeBaseTransforms = {
              for (final layer in movableLayers) layer.id: layer.transform,
            };
            _snapGuideX = null;
            _snapGuideY = null;
            _arrangePreviewTransform = null;
            if (mounted) setState(() {});
            return;
          }
        }
        var hitsSelection = false;
        for (final layer in selectedLayers) {
          if (!isLayerEffectivelyVisible(session.layers, layer.id)) continue;
          if (layer.isGroup) {
            final bounds = _layerDocumentBounds(session, layer);
            if (bounds != null && bounds.inflate(tolerance).contains(point)) {
              hitsSelection = true;
              break;
            }
            continue;
          }
          final bounds = _layerContentBounds(session, layer);
          if (bounds == null) continue;
          final world = layerWorldTransform(session.layers, layer.id);
          final local = world.inversePoint(point);
          if (local != null && bounds.inflate(tolerance).contains(local)) {
            hitsSelection = true;
            break;
          }
        }
        if (!hitsSelection || movableIds.isEmpty) {
          _pointerTool = '';
          return;
        }
        final primary = session.selectedLayer;
        final anchor = primary != null && movableIds.contains(primary.id)
            ? primary
            : movableLayers.first;
        _pointerTool = 'arrange';
        _arrangeStart = point;
        _arrangeDelta = Offset.zero;
        _arrangeLayerId = anchor.id;
        _arrangeHandle = _ArrangeHandle.move;
        _arrangeStartBounds = unionBounds;
        _arrangeStartTransform = LayerTransform.identity;
        _arrangeSnapBounds = unionBounds;
        _arrangeMultiIds = const [];
        _arrangeBaseTransforms = const {};
        _arrangePreviewTransform = null;
        session.beginLayersTransform(movableIds);
        if (mounted) setState(() {});
        return;
      }
      final selected = selectedLayer;
      final selectedBounds = _layerContentBounds(session, selected);
      final selectedWorld = selected == null
          ? LayerTransform.identity
          : layerWorldTransform(session.layers, selected.id);
      final handle = _hitTestArrangeHandle(session, point);
      if (handle != null && selected != null && selectedBounds != null) {
        _pointerTool = 'arrange';
        _arrangeStart = point;
        _arrangeDelta = Offset.zero;
        _arrangeLayerId = selected.id;
        _arrangeHandle = handle;
        _arrangeStartBounds = selectedBounds;
        _arrangeStartTransform = selectedWorld;
        _arrangeSnapBounds = _layerDocumentBounds(session, selected);
        _snapGuideX = null;
        _snapGuideY = null;
        _arrangePreviewTransform = null;
        _arrangeMultiIds = const [];
        _arrangeBaseTransforms = const {};
        if (selected.kind == LayerKind.text &&
            handle != _ArrangeHandle.move &&
            handle != _ArrangeHandle.rotate) {
          _textFrameResizeId = selected.id;
          _textFramePreview = selectedBounds;
          session.beginTextFrameResize(selected.id);
        } else if (handle == _ArrangeHandle.move) {
          session.beginLayerTransform(selected.id);
        }
        if (mounted) setState(() {});
        return;
      }
      // Disposition n'agit que sur la sélection courante : un clic sur un
      // autre calque ne change ni la sélection ni la transformation. Un
      // appui dans le corps du calque déjà sélectionné le déplace.
      if (selected != null &&
          selectedBounds != null &&
          selected.visible &&
          !selected.locked) {
        final local = selectedWorld.inversePoint(point);
        final tolerance = 6 / _safeDisplayScale;
        if (local != null &&
            selectedBounds.inflate(tolerance).contains(local)) {
          _pointerTool = 'arrange';
          _arrangeStart = point;
          _arrangeDelta = Offset.zero;
          _arrangeLayerId = selected.id;
          _arrangeHandle = _ArrangeHandle.move;
          _arrangeStartBounds = selectedBounds;
          _arrangeStartTransform = selectedWorld;
          _arrangeSnapBounds = _layerDocumentBounds(session, selected);
          _snapGuideX = null;
          _snapGuideY = null;
          _arrangePreviewTransform = null;
          _arrangeMultiIds = const [];
          _arrangeBaseTransforms = const {};
          session.beginLayerTransform(selected.id);
          if (mounted) setState(() {});
          return;
        }
      }
      _pointerTool = '';
      return;
    }
    if (tool == 'wand') {
      _pointerTool = 'click';
      return;
    }
    if (tool == 'pen') {
      if (penShapeMode.value) {
        _pointerTool = 'shape';
        _shapeDraftStart = _clampDoc(point, doc);
        _shapeDraftCurrent = _shapeDraftStart;
        if (mounted) setState(() {});
        return;
      }
      // Sans ébauche en cours, un appui sur une ancre/poignée du tracé
      // sélectionné édite le nœud ; sinon la Plume continue de dessiner.
      if (_penDraft.isEmpty) {
        final hit = _hitTestNode(session, point);
        if (hit != null) {
          _pointerTool = 'nodes';
          _nodeDragHit = hit;
          _nodeDragDownDoc = point;
          _nodeDragStarted = false;
          _nodeDragOverride = null;
          _snapGuideX = null;
          _snapGuideY = null;
          selectedNodeRef.value = hit.ref;
          _nodesDragLayerId = session.selectedLayer?.id;
          if (mounted) setState(() {});
          return;
        }
      }
      _pointerTool = 'pen';
      selectedNodeRef.value = null;
      final clamped = _clampDoc(point, doc);
      _penDownDoc = clamped;
      _penPendingClose = false;
      if (_penDraft.length >= 2) {
        final first = _penDraft.first.point;
        final closeRadius = 12 / _safeDisplayScale;
        if ((Offset(first.x, first.y) - clamped).distance <= closeRadius) {
          _penPendingClose = true;
          if (mounted) setState(() {});
          return;
        }
      }
      _penDraft = [
        ..._penDraft,
        PathNodeData(point: VectorPointData(clamped.dx, clamped.dy)),
      ];
      _syncPenDraftController(session);
      if (mounted) setState(() {});
      return;
    }
    if (tool == 'text') {
      final selected = session.selectedLayer;
      final selectedBounds = _layerContentBounds(session, selected);
      if (selected != null &&
          selected.kind == LayerKind.text &&
          selected.visible &&
          !selected.locked &&
          session.selectedLayerIds.length <= 1 &&
          selectedBounds != null) {
        // Un appui à l'intérieur de la zone continue d'éditer le texte ; les
        // poignées ne prennent la main que sur le cadre ou à l'extérieur.
        final interiorPadding = 8 / _safeDisplayScale;
        final selectedWorld = layerWorldTransform(session.layers, selected.id);
        final local = selectedWorld.inversePoint(point);
        final insideText =
            local != null &&
            selectedBounds.width > interiorPadding * 2 &&
            selectedBounds.height > interiorPadding * 2 &&
            selectedBounds.deflate(interiorPadding).contains(local);
        final handle = insideText
            ? null
            : _hitTestArrangeHandle(session, point, includeRotate: false);
        if (handle != null && handle != _ArrangeHandle.move) {
          _endInlineTextEdit();
          _pointerTool = 'arrange';
          _arrangeStart = point;
          _arrangeDelta = Offset.zero;
          _arrangeLayerId = selected.id;
          _arrangeHandle = handle;
          _arrangeStartBounds = selectedBounds;
          _arrangeStartTransform = selectedWorld;
          _arrangeSnapBounds = _layerDocumentBounds(session, selected);
          _snapGuideX = null;
          _snapGuideY = null;
          _arrangePreviewTransform = null;
          _textFrameResizeId = selected.id;
          _textFramePreview = selectedBounds;
          session.beginTextFrameResize(selected.id);
          if (mounted) setState(() {});
          return;
        }
      }
      _pointerTool = tool;
      return;
    }
    // Outils sans interaction M4 (texte, vecteur, retouche avancée…) : le
    // glissement à un doigt reste un pan de la vue. Les outils de retouche M8
    // sont traités plus haut comme des gestes streamés vers le cœur.
    _panning = true;
    _pointerTool = 'view';
  }

  _NodeHit? _hitTestNode(PixelitySession session, Offset docPoint) {
    final layer = session.selectedLayer;
    if (layer == null || layer.kind != LayerKind.vector) return null;
    final data = layer.vector;
    if (data == null) return null;
    final transform = layerWorldTransform(session.layers, layer.id);
    final scale = _safeDisplayScale;
    final anchorRadius = 14 / scale;
    final handleRadius = 12 / scale;
    final showHandles = _optionBool(session, 'showHandles', true);
    _NodeHit? best;
    for (var s = 0; s < data.path.subpaths.length; s++) {
      final nodes = data.path.subpaths[s].nodes;
      for (var n = 0; n < nodes.length; n++) {
        final node = nodes[n];
        final localPoint = Offset(node.point.x, node.point.y);
        final p = transform.applyPoint(localPoint);
        final anchorDistance = (p - docPoint).distance;
        if (anchorDistance <= anchorRadius) {
          final score = anchorDistance / anchorRadius;
          if (best == null || score < best.score) {
            best = _NodeHit(
              kind: _NodeHitKind.anchor,
              ref: NodeRef(s, n),
              score: score,
            );
          }
        }
        if (showHandles) {
          final out = node.outHandle;
          if (out != null) {
            final h = transform.applyPoint(
              Offset(node.point.x + out.x, node.point.y + out.y),
            );
            final d = (h - docPoint).distance;
            if (d <= handleRadius) {
              final score = d / handleRadius;
              if (best == null || score < best.score) {
                best = _NodeHit(
                  kind: _NodeHitKind.outHandle,
                  ref: NodeRef(s, n),
                  score: score,
                );
              }
            }
          }
          final inn = node.inHandle;
          if (inn != null) {
            final h = transform.applyPoint(
              Offset(node.point.x + inn.x, node.point.y + inn.y),
            );
            final d = (h - docPoint).distance;
            if (d <= handleRadius) {
              final score = d / handleRadius;
              if (best == null || score < best.score) {
                best = _NodeHit(
                  kind: _NodeHitKind.inHandle,
                  ref: NodeRef(s, n),
                  score: score,
                );
              }
            }
          }
        }
      }
    }
    return best;
  }

  void _movePenDraft(PixelityDocument doc, Offset point) {
    if (_penPendingClose || _penDraft.isEmpty) return;
    final current = _clampDoc(point, doc);
    final index = _penDraft.length - 1;
    final node = _penDraft[index];
    final base = Offset(node.point.x, node.point.y);
    final delta = current - base;
    final nodes = List<PathNodeData>.of(_penDraft);
    if (delta.distance >= 0.25 / _safeDisplayScale) {
      nodes[index] = PathNodeData(
        point: node.point,
        inHandle: VectorPointData(-delta.dx, -delta.dy),
        outHandle: VectorPointData(delta.dx, delta.dy),
        smooth: true,
      );
    } else {
      nodes[index] = PathNodeData(point: node.point);
    }
    _penDraft = nodes;
    if (mounted) setState(() {});
  }

  void _moveNodeDrag(
    PixelitySession session,
    PixelityDocument doc,
    Offset point,
  ) {
    final hit = _nodeDragHit;
    final layerId = _nodesDragLayerId;
    if (hit == null || layerId == null) return;
    // Tant que le pointeur reste dans la tolérance de clic, on sélectionne
    // sans déplacer le nœud. Le glissement ne démarre qu'au-delà du seuil.
    if (!_nodeDragStarted) {
      final down = _nodeDragDownDoc;
      if (down == null) return;
      final threshold = 4.0 / _safeDisplayScale;
      if ((point - down).distance < threshold) return;
      _nodeDragStarted = true;
    }
    PixelityLayer? layer;
    for (final item in session.layers) {
      if (item.id == layerId) {
        layer = item;
        break;
      }
    }
    if (layer == null ||
        layer.kind != LayerKind.vector ||
        layer.vector == null) {
      return;
    }
    if (!_nodeEditActive) {
      session.beginNodeEdit(layerId);
      _nodeEditActive = true;
    }
    final worldTransform = layerWorldTransform(session.layers, layerId);
    var localPoint = worldTransform.inversePoint(point) ?? point;
    double? guideX;
    double? guideY;
    if (session.snapEnabled && session.document != null) {
      final worldPoint = worldTransform.applyPoint(localPoint);
      final targets = _nodeSnapTargets(session, layerId, hit.ref);
      final threshold = 9 / _safeDisplayScale;
      final snappedX = _snapEdgeToTargets(worldPoint.dx, targets.xs, threshold);
      final snappedY = _snapEdgeToTargets(worldPoint.dy, targets.ys, threshold);
      if (snappedX.guide != null || snappedY.guide != null) {
        final snappedWorld = Offset(
          worldPoint.dx + snappedX.delta,
          worldPoint.dy + snappedY.delta,
        );
        localPoint = worldTransform.inversePoint(snappedWorld) ?? localPoint;
        guideX = snappedX.guide;
        guideY = snappedY.guide;
      }
    }
    _snapGuideX = guideX;
    _snapGuideY = guideY;
    final part = switch (hit.kind) {
      _NodeHitKind.anchor => 'anchor',
      _NodeHitKind.inHandle => 'inHandle',
      _NodeHitKind.outHandle => 'outHandle',
    };
    _nodeDragOverride = _NodeDragOverride(
      layerId: layerId,
      ref: hit.ref,
      kind: hit.kind,
      local: localPoint,
    );
    // Latest-wins côté FfiSession : aucun snapshot ni copie complète par
    // pointeur, le rendu local s'appuie sur cet aperçu léger.
    session.updateNodeDrag(
      layerId,
      hit.ref.subpathIndex,
      hit.ref.nodeIndex,
      part,
      localPoint.dx,
      localPoint.dy,
    );
    if (mounted) setState(() {});
  }

  void _toggleNodeSmooth(PixelitySession session, NodeRef ref) {
    final layer = session.selectedLayer;
    if (layer == null || layer.kind != LayerKind.vector) return;
    if (layer.vector == null) return;
    session.setNodeSmooth(layer.id, ref.subpathIndex, ref.nodeIndex);
    _nodeDragOverride = null;
  }

  void _onPointerMove(PointerMoveEvent event) {
    if (!_pointers.containsKey(event.pointer)) return;
    _pointers[event.pointer] = event.localPosition;
    if (_pointers.length >= 2 && _pinching) {
      final iterator = _pointers.values.iterator;
      iterator.moveNext();
      final first = iterator.current;
      iterator.moveNext();
      final second = iterator.current;
      final focal = (first + second) / 2;
      final distance = (first - second).distance;
      final ratio = _pinchLastDistance <= 0
          ? 1.0
          : distance / _pinchLastDistance;
      final before = widget.zoom.factor;
      _pinchUpdating = true;
      try {
        widget.zoom.zoomBy(ratio);
      } finally {
        _pinchUpdating = false;
      }
      final after = widget.zoom.factor;
      final zoomChanged = after != before;
      final applied = before == 0 ? 1.0 : after / before;
      final delta = focal - _pinchLastFocal;
      if (zoomChanged || delta != Offset.zero) {
        final center = Offset(
          _viewportSize.width / 2,
          _viewportSize.height / 2,
        );
        final nextPan = panAfterZoom(
          pan: _pan,
          focal: focal,
          center: center,
          ratio: applied,
          delta: delta,
        );
        // Un seul setState pour le zoom et le pan (l'écouteur de zoom est
        // neutralisé pendant la mise à jour du geste).
        setState(() {
          _pan = nextPan;
        });
      }
      _pinchLastDistance = distance;
      _pinchLastFocal = focal;
      return;
    }
    if (event.pointer != _singlePointer) return;
    final previous = _lastPointerPos ?? event.localPosition;
    final delta = event.localPosition - previous;
    _lastPointerPos = event.localPosition;
    if (delta.distanceSquared > 0) _pointerMoved = true;
    final session = widget.session;
    final doc = session.document;
    if (doc == null) return;
    if (_panning) {
      setState(() => _pan += delta);
      return;
    }
    final point = _toDoc(event.localPosition);
    if (_pointerTool == 'warp') {
      _moveWarpGridPointer(session, doc, point);
      return;
    }
    if (_pointerTool == 'stroke') {
      if (_strokeActive) {
        final pressure = _pressureOf(event);
        _hoverDoc = point;
        session.updateStroke(
          x: point.dx,
          y: point.dy,
          pressure: pressure,
          tiltX: 0,
          tiltY: 0,
        );
      }
      return;
    }
    if (_pointerTool == 'selectRect') {
      setState(() => _draftCurrent = _clampDoc(point, doc));
      return;
    }
    if (_pointerTool == 'layerSelect') {
      setState(() => _layerBandCurrent = point);
      return;
    }
    if (_pointerTool == 'crop') {
      _updateCropDrag(session, doc, point);
      return;
    }
    if (_pointerTool == 'arrange') {
      final textFrameId = _textFrameResizeId;
      if (textFrameId != null) {
        final next = _arrangeTextFrameForPoint(session, point);
        if (next != null) {
          // Aperçu local immédiat du cadre et des poignées : le geste reste
          // fluide même si le rendu du texte dans le cœur arrive avec un
          // cycle de retard.
          if (mounted) setState(() => _textFramePreview = next);
          session.updateTextFrameResize(
            textFrameId,
            x: next.left,
            y: next.top,
            width: next.width,
            height: next.height,
          );
        }
        return;
      }
      final handle = _arrangeHandle;
      if (handle == null || handle == _ArrangeHandle.move) {
        final start = _arrangeStart ?? point;
        var next = point - start;
        final snapBounds = _arrangeSnapBounds ?? _arrangeStartBounds;
        if (session.snapEnabled && snapBounds != null && !snapBounds.isEmpty) {
          final selectedIds = session.selectedLayerIds.isEmpty
              ? {?_arrangeLayerId}
              : session.selectedLayerIds;
          final snapped = _snapMoveDelta(
            session,
            snapBounds,
            next,
            selectedIds,
          );
          next = snapped.delta;
          _snapGuideX = snapped.guideX;
          _snapGuideY = snapped.guideY;
        } else {
          _snapGuideX = null;
          _snapGuideY = null;
        }
        // Mise à jour locale immédiate du cadre et des poignées : le geste
        // reste réactif même si la frame du cœur (GPU, ou repli CPU hors mode
        // strict) arrive avec un cycle de retard. La transformation est publiée
        // au cœur en parallèle, puis le snapshot/frame prend le relais.
        _arrangeDelta = next;
        _arrangePreviewTransform = _composeTransform(
          LayerTransform(e: next.dx, f: next.dy),
          _arrangeStartTransform,
        );
        if (mounted) setState(() {});
        final id = _arrangeLayerId;
        if (id != null) {
          session.updateLayerTransform(id, next.dx, next.dy);
        }
      } else {
        final rawNext = _arrangeTransformForPoint(point);
        if (rawNext != null) {
          final bounds = _arrangeStartBounds;
          var next = rawNext;
          double? guideX;
          double? guideY;
          if (bounds != null && !bounds.isEmpty) {
            final snapped = _snapArrangeResizeTransform(
              session,
              rawNext,
              _arrangeStartTransform,
              bounds,
              handle,
            );
            next = snapped.transform;
            guideX = snapped.guideX;
            guideY = snapped.guideY;
          }
          _snapGuideX = guideX;
          _snapGuideY = guideY;
          setState(() => _arrangePreviewTransform = next);
        }
      }
      return;
    }
    if (_pointerTool == 'shape') {
      setState(() => _shapeDraftCurrent = _clampDoc(point, doc));
      return;
    }
    if (_pointerTool == 'pen') {
      _movePenDraft(doc, point);
      return;
    }
    if (_pointerTool == 'nodes') {
      _moveNodeDrag(session, doc, point);
    }
    if (_pointerTool == 'fill') {
      final start = _fillGesture.dragStartLocal;
      if (start == null) return;
      _fillGesture.dragCurrentLocal = event.localPosition;
      final distance = (event.localPosition - start).distance;
      if (!_fillGesture.dragStarted) {
        if (distance < 4) return;
        _fillGesture.dragStarted = true;
        _fillGesture.tolerance = _fillGesture.toleranceFor(distance);
        final seed = _fillGesture.seedDoc;
        session.setNumber(_fillOwnerId, 'tolerance', _fillGesture.tolerance);
        if (seed != null && _insideDoc(seed, doc)) {
          session.beginFloodFill(
            x: seed.dx,
            y: seed.dy,
            tolerance: _fillGesture.tolerance,
            contiguous: true,
            sampleAll: false,
          );
          _fillGesture.previewActive = true;
        }
        if (mounted) setState(() {});
        return;
      }
      final tolerance = _fillGesture.toleranceFor(distance);
      if (tolerance != _fillGesture.tolerance) {
        _fillGesture.tolerance = tolerance;
        session.setNumber(_fillOwnerId, 'tolerance', tolerance);
        if (_fillGesture.previewActive) {
          session.updateFloodFill(tolerance);
        }
      }
      if (mounted) setState(() {});
    }
    if (_pointerTool == 'colorSelect') {
      final start = _colorSelectionGesture.dragStartLocal;
      if (start == null) return;
      _colorSelectionGesture.dragCurrentLocal = event.localPosition;
      final distance = (event.localPosition - start).distance;
      if (!_colorSelectionGesture.dragStarted) {
        if (distance < 4) return;
        _colorSelectionGesture.dragStarted = true;
        _colorSelectionGesture.tolerance = _colorSelectionGesture.toleranceFor(
          distance,
        );
        final seed = _colorSelectionGesture.seedDoc;
        if (seed != null && _insideDoc(seed, doc)) {
          session.beginColorSelection(
            x: seed.dx,
            y: seed.dy,
            tolerance: _colorSelectionGesture.tolerance,
            mode: _selectionModeChoice(session),
          );
          _colorSelectionGesture.previewActive = true;
        }
        if (mounted) setState(() {});
        return;
      }
      final tolerance = _colorSelectionGesture.toleranceFor(distance);
      if (tolerance != _colorSelectionGesture.tolerance) {
        _colorSelectionGesture.tolerance = tolerance;
        if (_colorSelectionGesture.previewActive) {
          session.updateColorSelection(tolerance);
        }
      }
      if (mounted) setState(() {});
    }
  }

  void _onPointerUp(PointerEvent event, {required bool cancelled}) {
    if (!_pointers.containsKey(event.pointer)) return;
    _pointers.remove(event.pointer);
    final session = widget.session;
    final doc = session.document;
    if (_pinching) {
      if (_pointers.length < 2) {
        _pinching = false;
        _singlePointer = null;
        _lastPointerPos = null;
        _panning = false;
        final geometry = _currentGeometry ?? _pinchDeferredGeometry;
        _pinchDeferredGeometry = null;
        if (geometry != null &&
            mounted &&
            !(_requiresDirectViewport && _directUnavailable)) {
          // Reprend après le geste avec l'anti-rebond de pan/zoom : une seule
          // demande, sur la géométrie finale, une fois les doigts levés.
          _scheduleFrameRequest(
            geometry,
            delay: _contentChanged ? _adjustmentDebounce : _viewportDebounce,
          );
        }
      }
      return;
    }
    if (event.pointer != _singlePointer) return;
    final tool = _pointerTool;
    final moved = _pointerMoved;
    _singlePointer = null;
    _lastPointerPos = null;
    _panning = false;
    if (doc == null) {
      _clearFillGesture();
      _pointerTool = '';
      return;
    }
    if (cancelled) {
      _cancelActiveTool();
      return;
    }
    final point = _toDoc(event.localPosition);
    if (tool == 'stroke') {
      if (_strokeActive) {
        final pressure = _pressureOf(event);
        session.updateStroke(
          x: point.dx,
          y: point.dy,
          pressure: pressure,
          tiltX: 0,
          tiltY: 0,
        );
        session.endStroke();
        _strokeActive = false;
        // Revenir à la géométrie pleine résolution + marge de pré-rendu.
        if (mounted) setState(() {});
      }
    } else if (tool == 'warp') {
      _moveWarpGridPointer(session, doc, point);
      session.endLayerWarpDrag();
      _clearWarpGesture();
      if (mounted) setState(() {});
    } else if (tool == 'selectRect') {
      final start = _draftStart;
      final end = _draftCurrent ?? point;
      if (start != null) {
        final rect = Rect.fromPoints(start, end);
        if (rect.width >= 1 && rect.height >= 1) {
          session.selectRectangle(
            x: rect.left,
            y: rect.top,
            width: rect.width,
            height: rect.height,
            mode: _selectionModeChoice(session),
          );
        }
      }
      _draftStart = null;
      _draftCurrent = null;
    } else if (tool == 'layerSelect') {
      final start = _layerBandStart;
      final end = _layerBandCurrent ?? point;
      _layerBandStart = null;
      _layerBandCurrent = null;
      if (start != null) {
        final rect = Rect.fromPoints(start, end);
        final minDrag = 3 / _safeDisplayScale;
        final isBand =
            moved && (rect.width >= minDrag || rect.height >= minDrag);
        if (isBand) {
          final ids = <String>{};
          for (final layer in session.layers) {
            if (layer.isGroup ||
                layer.locked ||
                !isLayerEffectivelyVisible(session.layers, layer.id)) {
              continue;
            }
            final bounds = _layerDocumentBounds(session, layer);
            if (bounds != null && rect.overlaps(bounds)) ids.add(layer.id);
          }
          _applyLayerSelection(session, ids);
        } else {
          final target = _hitTestArrangeLayer(session, start);
          _applyLayerSelection(
            session,
            target == null ? const {} : {target.id},
            primary: target?.id,
          );
        }
      }
    } else if (tool == 'crop') {
      _finishCropDrag();
    } else if (tool == 'arrange') {
      final textFrameId = _textFrameResizeId;
      if (textFrameId != null) {
        session.endTextFrameResize();
        _clearArrangeGesture();
        _pointerTool = '';
        if (mounted) setState(() {});
        final geometry = _currentGeometry;
        if (geometry != null) {
          // Force une frame après le geste : la dernière mise à jour du cœur
          // peut avoir été coalescée avec la fin du geste.
          _lastRequestedKey = null;
          _contentChanged = true;
          _scheduleFrameRequest(geometry, delay: Duration.zero);
        }
        return;
      }
      final id = _arrangeLayerId ?? session.selectedLayer?.id;
      final handle = _arrangeHandle;
      final preview = _arrangePreviewTransform;
      final multiIds = List<String>.of(_arrangeMultiIds);
      if (multiIds.isNotEmpty &&
          handle != null &&
          handle != _ArrangeHandle.move) {
        if (moved && preview != null) {
          final updates = <String, LayerTransform>{};
          for (final layerId in multiIds) {
            final base =
                _arrangeBaseTransforms[layerId] ??
                session.layers
                    .where((layer) => layer.id == layerId)
                    .map((layer) => layer.transform)
                    .firstOrNull;
            if (base != null) {
              final parentWorld = _layerParentWorldTransform(session, layerId);
              final worldBase = _composeTransform(parentWorld, base);
              final worldNext = _composeTransform(preview, worldBase);
              final inverseParent = _invertTransform(parentWorld);
              if (inverseParent != null) {
                updates[layerId] = _composeTransform(inverseParent, worldNext);
              }
            }
          }
          if (updates.isNotEmpty) {
            session.setLayersTransform(updates);
          }
        }
      } else if (id != null) {
        if (handle == null || handle == _ArrangeHandle.move) {
          if (_arrangeDelta.distance > 0.01) {
            session.updateLayerTransform(
              id,
              _arrangeDelta.dx,
              _arrangeDelta.dy,
            );
          }
          // Termine toujours le geste actif, même après un simple appui sans
          // déplacement (le cœur ignore proprement un geste sans historique).
          session.endLayerTransform();
        } else if (moved && preview != null) {
          final local = _worldTransformToLocal(session, id, preview);
          if (local != null) {
            session.setLayerTransform(id, local);
          }
        }
      }
      _clearArrangeGesture();
    } else if (tool == 'fill') {
      final seed = _fillGesture.seedDoc;
      final dragged = _fillGesture.dragStarted;
      final tolerance = _fillGesture.tolerance;
      final preview = _fillGesture.previewActive;
      _clearFillGesture();
      if (dragged) {
        if (preview) session.endFloodFill(tolerance);
      } else if (seed != null && _insideDoc(seed, doc)) {
        session.floodFill(
          x: seed.dx,
          y: seed.dy,
          tolerance: 100.0,
          contiguous: true,
          sampleAll: false,
        );
      }
    } else if (tool == 'colorSelect') {
      final seed = _colorSelectionGesture.seedDoc;
      final dragged = _colorSelectionGesture.dragStarted;
      final tolerance = _colorSelectionGesture.tolerance;
      final preview = _colorSelectionGesture.previewActive;
      final mode = _selectionModeChoice(session);
      _clearColorSelectionGesture();
      if (dragged) {
        if (preview) session.endColorSelection(tolerance);
      } else if (seed != null && _insideDoc(seed, doc)) {
        session.magicWand(
          x: seed.dx,
          y: seed.dy,
          tolerance: 100.0,
          contiguous: true,
          sampleAll: false,
          feather: 0,
          mode: mode,
        );
      }
    } else if (tool == 'click') {
      _handleCanvasClick(session, doc, point, moved);
    } else if (tool == 'shape') {
      _createShape(session);
    } else if (tool == 'pen') {
      _handlePenPointerUp(session, doc, point, moved, event.timeStamp);
    } else if (tool == 'nodes') {
      _handleNodesPointerUp(session, point, event.timeStamp);
    } else if (tool == 'text') {
      if (!moved) {
        if (!_insideDoc(point, doc)) {
          _endInlineTextEdit();
        } else {
          final existing = _hitTestTextLayer(session, point);
          if (_inlineEditingLayerId != null) {
            if (existing != null && existing.id != _inlineEditingLayerId) {
              if (session.selectedLayer?.id != existing.id) {
                session.selectLayer(existing.id);
              }
              _beginInlineTextEdit(session, existing.id, selectAll: false);
            } else {
              _endInlineTextEdit();
            }
          } else if (existing != null) {
            if (session.selectedLayer?.id != existing.id) {
              session.selectLayer(existing.id);
            }
            _beginInlineTextEdit(session, existing.id, selectAll: false);
          } else {
            _createTextLayer(session, _clampDoc(point, doc));
            final createdId = session.selectedLayer?.id;
            if (createdId != null) {
              _beginInlineTextEdit(session, createdId, selectAll: true);
            }
          }
        }
      }
    }
    _pointerTool = '';
    if (mounted) setState(() {});
  }

  void _handlePenPointerUp(
    PixelitySession session,
    PixelityDocument doc,
    Offset point,
    bool moved,
    Duration timestamp,
  ) {
    if (_penPendingClose) {
      _penPendingClose = false;
      final wasMoved = moved;
      _penDownDoc = null;
      if (!wasMoved) _finishPen(session, closed: true);
      return;
    }
    final downDoc = _penDownDoc ?? _clampDoc(point, doc);
    _penDownDoc = null;
    if (!moved) {
      final scale = _safeDisplayScale;
      final isDoubleTap =
          _lastPenTapPos != null &&
          timestamp - _lastPenTapAt < const Duration(milliseconds: 320) &&
          (downDoc - _lastPenTapPos!).distance <= 18 / scale;
      if (isDoubleTap) {
        if (_penDraft.isNotEmpty) {
          _penDraft = _penDraft.sublist(0, _penDraft.length - 1);
          _syncPenDraftController(session);
        }
        _lastPenTapAt = Duration.zero;
        _lastPenTapPos = null;
        _finishPen(session, closed: false);
        return;
      }
      _lastPenTapAt = timestamp;
      _lastPenTapPos = downDoc;
    } else {
      _lastPenTapAt = Duration.zero;
      _lastPenTapPos = null;
    }
  }

  void _handleNodesPointerUp(
    PixelitySession session,
    Offset point,
    Duration timestamp,
  ) {
    final hit = _nodeDragHit;
    final dragged = _nodeDragStarted;
    _nodeDragHit = null;
    _nodesDragLayerId = null;
    _nodeDragDownDoc = null;
    _nodeDragStarted = false;
    _snapGuideX = null;
    _snapGuideY = null;
    if (_nodeEditActive) {
      session.endNodeEdit();
      _nodeEditActive = false;
    }
    if (!dragged) {
      if (hit != null && hit.kind == _NodeHitKind.anchor) {
        final scale = _safeDisplayScale;
        final isDoubleTap =
            _lastNodeTapRef == hit.ref &&
            _lastNodeTapPos != null &&
            timestamp - _lastNodeTapAt < const Duration(milliseconds: 320) &&
            (_lastNodeTapPos! - point).distance <= 20 / scale;
        if (isDoubleTap) {
          _toggleNodeSmooth(session, hit.ref);
          selectedNodeRef.value = hit.ref;
          _lastNodeTapAt = Duration.zero;
          _lastNodeTapPos = null;
          _lastNodeTapRef = null;
        } else {
          selectedNodeRef.value = hit.ref;
          _lastNodeTapAt = timestamp;
          _lastNodeTapPos = point;
          _lastNodeTapRef = hit.ref;
        }
      } else if (hit != null) {
        selectedNodeRef.value = hit.ref;
        _lastNodeTapAt = Duration.zero;
        _lastNodeTapPos = null;
        _lastNodeTapRef = null;
      } else {
        selectedNodeRef.value = null;
        _lastNodeTapAt = Duration.zero;
        _lastNodeTapPos = null;
        _lastNodeTapRef = null;
      }
    } else {
      if (hit != null) selectedNodeRef.value = hit.ref;
      _lastNodeTapAt = Duration.zero;
      _lastNodeTapPos = null;
      _lastNodeTapRef = null;
    }
  }

  void _handleCanvasClick(
    PixelitySession session,
    PixelityDocument doc,
    Offset point,
    bool moved,
  ) {
    if (moved || !_insideDoc(point, doc)) return;
    final tool = session.activeToolId;
    if (tool == 'wand') {
      session.magicWand(
        x: point.dx,
        y: point.dy,
        tolerance: _optionNumber(session, 'tolerance', 15),
        contiguous: _optionBool(session, 'contiguous', true),
        sampleAll: _optionBool(session, 'sampleAll', false),
        feather: _optionNumber(session, 'feather', 0),
        mode: _optionChoice(session, 'mode', 'Nouveau'),
      );
    }
  }
}

/// Fenêtre visible du document demandée au cœur (M3).
///
/// La clé de déduplication inclut la révision : une frame reçue ne relance pas
/// de demande tant que la géométrie n'a pas changé.
class _CanvasLoadingView extends StatelessWidget {
  const _CanvasLoadingView();

  @override
  Widget build(BuildContext context) {
    return const Stack(
      fit: StackFit.expand,
      children: [
        RepaintBoundary(child: _CanvasBackdrop()),
        Center(
          child: SizedBox(
            width: 36,
            height: 36,
            child: CircularProgressIndicator(
              key: ValueKey('canvas-loading-indicator'),
              strokeWidth: 3,
              color: Pal.accent,
            ),
          ),
        ),
      ],
    );
  }
}

class _CanvasBackdrop extends StatelessWidget {
  const _CanvasBackdrop();

  @override
  Widget build(BuildContext context) {
    return Container(
      decoration: const BoxDecoration(
        gradient: RadialGradient(
          center: Alignment(0, -0.2),
          radius: 1.1,
          colors: [Color(0xFF14161D), Pal.canvasEdge],
        ),
      ),
    );
  }
}

/// Erreur bloquante du mode strict : le canevas exige le rendu GPU zéro-copie
/// et aucun repli readback/CPU n'est autorisé.
class _DirectViewportError extends StatelessWidget {
  const _DirectViewportError({required this.reason, required this.onRetry});

  final String reason;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    return ColoredBox(
      key: const ValueKey('canvas-direct-error'),
      color: Pal.bg,
      child: Center(
        child: Padding(
          padding: const EdgeInsets.all(Gaps.l),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(Icons.error_outline, size: 32, color: Pal.warn),
              const SizedBox(height: Gaps.m),
              const Text(
                'Rendu GPU zéro-copie indisponible',
                textAlign: TextAlign.center,
                style: TextStyle(
                  fontSize: 14,
                  fontWeight: FontWeight.w700,
                  color: Pal.text,
                ),
              ),
              const SizedBox(height: Gaps.s),
              const Text(
                'Aucun repli CPU/readback n\'est autorisé sur cet appareil.',
                textAlign: TextAlign.center,
                style: TextStyle(fontSize: 12, color: Pal.textDim),
              ),
              const SizedBox(height: Gaps.s),
              Text(
                'Raison : $reason',
                textAlign: TextAlign.center,
                style: const TextStyle(fontSize: 11, color: Pal.textFaint),
              ),
              const SizedBox(height: Gaps.m),
              OutlinedButton.icon(
                key: const ValueKey('canvas-direct-retry'),
                onPressed: onRetry,
                icon: const Icon(Icons.refresh, size: 16),
                label: const Text('Réessayer'),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _CanvasSurface extends StatelessWidget {
  const _CanvasSurface({
    required this.doc,
    required this.image,
    required this.frameRect,
    required this.directTextureId,
    required this.patchImage,
    required this.patchPixelRect,
    this.showDecoration = true,
    required this.visibleRect,
  });

  final PixelityDocument doc;

  /// Frame composée par le cœur ; `null` tant qu'aucune frame n'est arrivée.
  final ui.Image? image;

  /// Rectangle de destination de la frame, dans le repère de la surface.
  final Rect? frameRect;

  /// Identifiant de texture Flutter zéro-copie ; `null` → image readback.
  final int? directTextureId;

  /// Petite image décodée de la zone modifiée, dessinée par-dessus [image].
  final ui.Image? patchImage;

  /// Région de la frame (en pixels) couverte par [patchImage].
  final Rect? patchPixelRect;

  /// Vrai si l'ombre et la bordure du document peuvent être visibles ; à fort
  /// zoom, les bords hors écran ne sont pas peints.
  final bool showDecoration;

  /// Portion visible de la surface en coordonnées locales, pour borner le
  /// damier sans dépendre du clip d'un RepaintBoundary.
  final Rect visibleRect;

  @override
  Widget build(BuildContext context) {
    final directId = directTextureId;
    final Widget frameArt;
    if (directId != null) {
      final destination = frameRect ?? (Offset.zero & Size.zero);
      frameArt = Positioned.fromRect(
        rect: destination,
        child: RepaintBoundary(
          child: Texture(
            key: const ValueKey('canvas-native-texture'),
            textureId: directId,
            filterQuality: FilterQuality.medium,
          ),
        ),
      );
    } else if (image != null) {
      // Les réglages et le profil sont déjà rendus par Rust : aucun filtre de
      // couleur Dart n'est superposé à la frame.
      frameArt = RepaintBoundary(
        child: CustomPaint(
          key: const ValueKey('canvas-frame-image'),
          painter: _FramePainter(image!, frameRect, patchImage, patchPixelRect),
          isComplex: true,
          willChange: false,
        ),
      );
    } else {
      // Aucune frame disponible (chargement initial, tests sans cœur) : le
      // damier de transparence reste seul visible.
      frameArt = const SizedBox.expand();
    }

    // Sur Android, l'ombre portée floue (blurRadius 38) sur toute la surface
    // du document coûte un flou GPU à chaque repeint (pan/zoom/trait). On la
    // remplace par une simple bordure ; macOS/hôte conserve l'ombre.
    final content = ClipRect(
      child: Stack(
        fit: StackFit.expand,
        children: [
          // Damier de transparence : visible sous les pixels alpha 0 de la
          // frame (nouveau document transparent, calques vides, gomme).
          // En présentation directe zéro-copie, le shader d'affichage GPU
          // compose déjà le damier dans la frame : le peindre aussi côté
          // Flutter recréerait un chemin de milliers de cases à chaque
          // pan/zoom pour rien.
          if (directId == null)
            RepaintBoundary(
              child: CustomPaint(
                key: const ValueKey('canvas-checkerboard'),
                painter: _CheckerboardPainter(clip: visibleRect),
              ),
            ),
          frameArt,
        ],
      ),
    );
    // À fort zoom les bords du document sont hors écran : pas de bordure ni de
    // DecoratedBox à relayout/repaint à chaque tick de pincement.
    if (!showDecoration) return content;
    final android = defaultTargetPlatform == TargetPlatform.android;
    return DecoratedBox(
      decoration: BoxDecoration(
        boxShadow: android
            ? const []
            : [
                BoxShadow(
                  color: Colors.black.withValues(alpha: 0.55),
                  blurRadius: 38,
                  spreadRadius: 2,
                  offset: const Offset(0, 18),
                ),
              ],
        border: Border.all(color: Colors.black.withValues(alpha: 0.6)),
      ),
      child: content,
    );
  }
}

/// Damier de transparence du canevas (cases de 8 px logiques).
class _CheckerboardPainter extends CustomPainter {
  const _CheckerboardPainter({required this.clip});

  final Rect clip;

  static const double _cell = 8;
  static const Color _light = Color(0xFFE2E6EC);
  static const Color _dark = Color(0xFFC8CFDA);

  /// Peint le damier de transparence, limité à [clip].
  ///
  /// À fort zoom la surface du document dépasse largement l'écran : ne
  /// parcourir que la portion visible évite un coût quadratique en zoom.
  static void paintCheckerboard(Canvas canvas, Size size, Rect clip) {
    if (size.isEmpty) return;
    final bounds = clip.intersect(Offset.zero & size);
    if (bounds.isEmpty) return;
    canvas.save();
    canvas.clipRect(bounds);
    canvas.drawRect(bounds, Paint()..color = _dark);
    final light = Paint()..color = _light;
    final columns = (size.width / _cell).ceil();
    final rows = (size.height / _cell).ceil();
    final firstColumn = (bounds.left / _cell).floor().clamp(0, columns);
    final lastColumn = (bounds.right / _cell).ceil().clamp(0, columns);
    final firstRow = (bounds.top / _cell).floor().clamp(0, rows);
    final lastRow = (bounds.bottom / _cell).ceil().clamp(0, rows);
    final path = Path();
    for (var y = firstRow; y < lastRow; y++) {
      for (var x = firstColumn; x < lastColumn; x++) {
        if ((x + y).isEven) {
          path.addRect(Rect.fromLTWH(x * _cell, y * _cell, _cell, _cell));
        }
      }
    }
    canvas.drawPath(path, light);
    canvas.restore();
  }

  @override
  void paint(Canvas canvas, Size size) => paintCheckerboard(canvas, size, clip);

  @override
  bool shouldRepaint(_CheckerboardPainter oldDelegate) =>
      oldDelegate.clip != clip;
}

// ---------------------------------------------------------------------------
// Frame du cœur (M3)
// ---------------------------------------------------------------------------

/// Peint une frame RGBA composée par le cœur (coordonnées écran).
class _FramePainter extends CustomPainter {
  _FramePainter(this.image, this.destination, this.patchImage, this.patchRect);

  final ui.Image image;

  /// Rectangle occupé par la fenêtre demandée dans le repère de la surface.
  final Rect? destination;

  /// Mise à jour partielle décodée à superposer sur [image].
  final ui.Image? patchImage;

  /// Région de [patchImage] en pixels de la frame complète.
  final Rect? patchRect;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) return;
    final full = destination ?? (Offset.zero & size);
    final basePaint = Paint()..filterQuality = FilterQuality.medium;
    final source =
        Offset.zero & Size(image.width.toDouble(), image.height.toDouble());
    final patch = patchImage;
    final region = patchRect;
    if (patch == null ||
        region == null ||
        region.width <= 0 ||
        region.height <= 0) {
      canvas.drawImageRect(image, source, full, basePaint);
      return;
    }
    final sx = full.width / image.width;
    final sy = full.height / image.height;
    final target = Rect.fromLTWH(
      full.left + region.left * sx,
      full.top + region.top * sy,
      region.width * sx,
      region.height * sy,
    );
    // L'image de base est découpée autour du patch : le patch est ensuite
    // composé directement sur le fond (damier). Utiliser `BlendMode.src`
    // effacerait aussi le damier situé sous la frame dans la zone du patch.
    canvas.save();
    canvas.clipRect(target, clipOp: ui.ClipOp.difference, doAntiAlias: false);
    canvas.drawImageRect(image, source, full, basePaint);
    canvas.restore();
    canvas.drawImageRect(
      patch,
      Offset.zero & Size(patch.width.toDouble(), patch.height.toDouble()),
      target,
      Paint()..filterQuality = FilterQuality.medium,
    );
  }

  @override
  bool shouldRepaint(_FramePainter old) =>
      old.image != image ||
      old.destination != destination ||
      old.patchImage != patchImage ||
      old.patchRect != patchRect;
}

class _OverlayPainter extends CustomPainter {
  _OverlayPainter({
    required this.showGrid,
    required this.showGuides,
    required this.selection,
    required this.draftRect,
    this.layerBandRect,
    this.selectedLayerOutlines = const [],
    required this.cropFrame,
    required this.brushCursor,
    required this.brushRadiusDoc,
    required this.docWidth,
    required this.docHeight,
    required this.handles,
    this.showRotateHandle = true,
    this.snapGuideX,
    this.snapGuideY,
    required this.handleTransform,
    this.handleBounds,
    required this.accent,
    required this.shapeDraft,
    this.penDraftNodes,
    this.nodeEditing = false,
    this.nodeVector,
    this.nodeTransform = LayerTransform.identity,
    this.showNodeHandles = true,
    this.selectedNode,
    this.nodeDragOverride,
    this.warpPoints,
    this.warpActiveHandle,
  });

  final bool showGrid;
  final bool showGuides;
  final SelectionSummary? selection;
  final Rect? draftRect;
  final Rect? layerBandRect;
  final List<Rect> selectedLayerOutlines;
  final Rect? cropFrame;
  final Offset? brushCursor;
  final double brushRadiusDoc;
  final double docWidth;
  final double docHeight;
  final bool handles;
  final bool showRotateHandle;
  final double? snapGuideX;
  final double? snapGuideY;
  final LayerTransform handleTransform;
  final Rect? handleBounds;
  final Color accent;
  final ShapeDraftPreview? shapeDraft;
  final List<PathNodeData>? penDraftNodes;
  final bool nodeEditing;
  final VectorData? nodeVector;
  final LayerTransform nodeTransform;
  final bool showNodeHandles;
  final NodeRef? selectedNode;
  final _NodeDragOverride? nodeDragOverride;
  final List<Offset>? warpPoints;
  final int? warpActiveHandle;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    final sx = docWidth > 0 ? w / docWidth : 1.0;
    final sy = docHeight > 0 ? h / docHeight : 1.0;
    Rect mapRect(Rect rect) => Rect.fromLTWH(
      rect.left * sx,
      rect.top * sy,
      rect.width * sx,
      rect.height * sy,
    );
    Offset mapPoint(Offset point) => Offset(point.dx * sx, point.dy * sy);

    if (showGrid) {
      final grid = Paint()
        ..color = Colors.white.withValues(alpha: 0.07)
        ..strokeWidth = 0.7;
      const divisions = 12;
      for (var i = 1; i < divisions; i++) {
        canvas.drawLine(
          Offset(w * i / divisions, 0),
          Offset(w * i / divisions, h),
          grid,
        );
        canvas.drawLine(
          Offset(0, h * i / divisions),
          Offset(w, h * i / divisions),
          grid,
        );
      }
    }

    if (showGuides) {
      final guide = Paint()
        ..color = const Color(0xFF2DD4BF).withValues(alpha: 0.7)
        ..strokeWidth = 1;
      canvas.drawLine(Offset(w / 3, 0), Offset(w / 3, h), guide);
      canvas.drawLine(Offset(w * 2 / 3, 0), Offset(w * 2 / 3, h), guide);
      canvas.drawLine(Offset(0, h / 2), Offset(w, h / 2), guide);
    }
    final snapPaint = Paint()
      ..color = accent.withValues(alpha: 0.9)
      ..strokeWidth = 1.2;
    final snapX = snapGuideX;
    if (snapX != null && docWidth > 0) {
      final x = (snapX / docWidth) * w;
      canvas.drawLine(Offset(x, 0), Offset(x, h), snapPaint);
    }
    final snapY = snapGuideY;
    if (snapY != null && docHeight > 0) {
      final y = (snapY / docHeight) * h;
      canvas.drawLine(Offset(0, y), Offset(w, y), snapPaint);
    }

    final summary = selection;
    if (summary != null) {
      final outlinePath = Path();
      var hasContour = false;
      for (final contour in summary.outlines) {
        if (contour.length < 3) continue;
        hasContour = true;
        final first = mapPoint(Offset(contour.first.x, contour.first.y));
        outlinePath.moveTo(first.dx, first.dy);
        for (final point in contour.skip(1)) {
          final mapped = mapPoint(Offset(point.x, point.y));
          outlinePath.lineTo(mapped.dx, mapped.dy);
        }
        outlinePath.close();
      }
      if (hasContour) {
        _drawDashedPath(canvas, outlinePath, Colors.black, 4, offset: 4);
        _drawDashedPath(canvas, outlinePath, Colors.white, 4);
      } else {
        final rect = mapRect(
          Rect.fromLTWH(summary.x, summary.y, summary.width, summary.height),
        );
        _drawDashed(canvas, rect, Colors.black, 4, offset: 4);
        _drawDashed(canvas, rect, Colors.white, 4);
      }
    }

    final draft = draftRect;
    if (draft != null) {
      final rect = mapRect(draft);
      _drawDashed(canvas, rect, Colors.black, 4, offset: 4);
      _drawDashed(canvas, rect, Colors.white, 4);
    }

    const layerSelectionBlue = Color(0xFF3B82F6);
    if (selectedLayerOutlines.isNotEmpty) {
      final outline = Paint()
        ..color = layerSelectionBlue
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.6;
      for (final bounds in selectedLayerOutlines) {
        canvas.drawRect(mapRect(bounds), outline);
      }
    }
    final band = layerBandRect;
    if (band != null) {
      final rect = mapRect(band);
      canvas.drawRect(
        rect,
        Paint()..color = layerSelectionBlue.withValues(alpha: 0.16),
      );
      canvas.drawRect(
        rect,
        Paint()
          ..color = layerSelectionBlue
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.5,
      );
    }

    final crop = cropFrame;
    if (crop != null) {
      final rect = mapRect(crop);
      final outside = Path.combine(
        PathOperation.difference,
        Path()..addRect(Offset.zero & size),
        Path()..addRect(rect),
      );
      canvas.drawPath(
        outside,
        Paint()..color = Colors.black.withValues(alpha: 0.45),
      );
      canvas.drawRect(
        rect,
        Paint()
          ..color = accent
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.6,
      );
      final fill = Paint()..color = Colors.white;
      final stroke = Paint()
        ..color = accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.4;
      for (final point in <Offset>[
        rect.topLeft,
        rect.topCenter,
        rect.topRight,
        rect.centerRight,
        rect.bottomRight,
        rect.bottomCenter,
        rect.bottomLeft,
        rect.centerLeft,
      ]) {
        final handle = RRect.fromRectAndRadius(
          Rect.fromCenter(center: point, width: 9, height: 9),
          const Radius.circular(2),
        );
        canvas.drawRRect(handle, fill);
        canvas.drawRRect(handle, stroke);
      }
    }

    // --- grille de déformation 3×3 (4 coins, bords et centre) ------------
    final warp = warpPoints;
    if (warp != null && warp.length == 9) {
      Offset meshPoint(double u, double v) {
        final cu = u.clamp(0.0, 1.0).toDouble() * 2;
        final cv = v.clamp(0.0, 1.0).toDouble() * 2;
        var cellC = cu.floor();
        var cellR = cv.floor();
        if (cellC > 1) cellC = 1;
        if (cellR > 1) cellR = 1;
        final fu = (cu - cellC).clamp(0.0, 1.0).toDouble();
        final fv = (cv - cellR).clamp(0.0, 1.0).toDouble();
        final p00 = mapPoint(warp[cellR * 3 + cellC]);
        final p01 = mapPoint(warp[cellR * 3 + cellC + 1]);
        final p10 = mapPoint(warp[(cellR + 1) * 3 + cellC]);
        final p11 = mapPoint(warp[(cellR + 1) * 3 + cellC + 1]);
        final top = p00 * (1 - fu) + p01 * fu;
        final bottom = p10 * (1 - fu) + p11 * fu;
        return top * (1 - fv) + bottom * fv;
      }

      Offset meshPointLocal(double u, double v) => meshPoint(u, v);

      const samples = 16;
      final shadow = Paint()
        ..color = Colors.black.withValues(alpha: 0.5)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2.4
        ..strokeCap = StrokeCap.round;
      final inner = Paint()
        ..color = Colors.white.withValues(alpha: 0.72)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.1
        ..strokeCap = StrokeCap.round;
      final cellBoundary = Paint()
        ..color = accent.withValues(alpha: 0.9)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.4
        ..strokeCap = StrokeCap.round;
      final boundary = Paint()
        ..color = accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.8
        ..strokeCap = StrokeCap.round;
      final paths = <Path>[];
      for (var i = 0; i <= 4; i++) {
        final t = i / 4;
        final horizontal = Path()..moveTo(0, 0);
        final vertical = Path()..moveTo(0, 0);
        for (var s = 0; s <= samples; s++) {
          final k = s / samples;
          final ph = meshPointLocal(k, t);
          final pv = meshPointLocal(t, k);
          if (s == 0) {
            horizontal.moveTo(ph.dx, ph.dy);
            vertical.moveTo(pv.dx, pv.dy);
          } else {
            horizontal.lineTo(ph.dx, ph.dy);
            vertical.lineTo(pv.dx, pv.dy);
          }
        }
        paths.add(horizontal);
        paths.add(vertical);
      }
      for (var i = 0; i < paths.length; i++) {
        final isBoundary = i < 2 || i >= paths.length - 2;
        final isCellLine = i == 4 || i == 5;
        if (isBoundary) continue;
        canvas.drawPath(paths[i], shadow);
        canvas.drawPath(paths[i], isCellLine ? cellBoundary : inner);
      }
      for (var i = 0; i < paths.length; i++) {
        final isBoundary = i < 2 || i >= paths.length - 2;
        if (!isBoundary) continue;
        canvas.drawPath(paths[i], shadow);
        canvas.drawPath(paths[i], boundary);
      }

      final handleFill = Paint()..color = Colors.white;
      final handleBorder = Paint()
        ..color = accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.5;
      final activeFill = Paint()..color = accent;
      final activeBorder = Paint()
        ..color = Colors.white
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.6;
      for (var i = 0; i < warp.length; i++) {
        final p = mapPoint(warp[i]);
        final active = warpActiveHandle == i;
        final center = i == 4;
        final corner = i == 0 || i == 2 || i == 6 || i == 8;
        if (corner) {
          final rect = Rect.fromCenter(center: p, width: 12, height: 12);
          canvas.drawRRect(
            RRect.fromRectAndRadius(rect, const Radius.circular(3)),
            active ? activeFill : handleFill,
          );
          canvas.drawRRect(
            RRect.fromRectAndRadius(rect, const Radius.circular(3)),
            active ? activeBorder : handleBorder,
          );
        } else if (center) {
          canvas.drawCircle(p, 8, active ? activeFill : handleFill);
          canvas.drawCircle(p, 8, active ? activeBorder : handleBorder);
          canvas.drawCircle(
            p,
            2.5,
            Paint()..color = active ? Colors.white : accent,
          );
          final cross = Paint()
            ..color = active ? Colors.white : accent
            ..strokeWidth = 1.2;
          canvas.drawLine(
            p - const Offset(5, 0),
            p + const Offset(5, 0),
            cross,
          );
          canvas.drawLine(
            p - const Offset(0, 5),
            p + const Offset(0, 5),
            cross,
          );
        } else {
          canvas.drawCircle(p, 5.5, active ? activeFill : handleFill);
          canvas.drawCircle(p, 5.5, active ? activeBorder : handleBorder);
        }
      }
    }

    // --- aperçus vectoriels et édition de nœuds (M7) ----------------------
    final preview = shapeDraft;
    if (preview != null) {
      final scale = math.max(sx, 1e-6);
      final geometry = ShapeGeometryData(
        kind: preview.kind,
        x: preview.rect.left,
        y: preview.rect.top,
        width: preview.rect.width,
        height: preview.rect.height,
      );
      final path = buildShapePath(geometry);
      canvas.save();
      canvas.scale(sx, sy);
      if (preview.kind != 'line') {
        canvas.drawPath(
          path,
          Paint()..color = Color(preview.fillArgb).withValues(alpha: 0.38),
        );
      }
      final strokeWidth = preview.strokeWidth > 0
          ? preview.strokeWidth
          : (preview.kind == 'line' ? 2.0 : 1.5);
      canvas.drawPath(
        path,
        Paint()
          ..color = preview.strokeWidth > 0 ? Color(preview.strokeArgb) : accent
          ..style = PaintingStyle.stroke
          ..strokeWidth = strokeWidth / scale
          ..strokeJoin = StrokeJoin.round,
      );
      canvas.restore();
    }

    final penNodes = penDraftNodes;
    if (penNodes != null && penNodes.isNotEmpty) {
      final scale = math.max(sx, 1e-6);
      final path = buildSubpathPath(SubpathData(nodes: penNodes));
      canvas.save();
      canvas.scale(sx, sy);
      canvas.drawPath(
        path,
        Paint()
          ..color = accent
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2.0 / scale
          ..strokeCap = StrokeCap.round
          ..strokeJoin = StrokeJoin.round,
      );
      canvas.restore();
      final handleLine = Paint()
        ..color = accent.withValues(alpha: 0.7)
        ..strokeWidth = 1;
      final handleDot = Paint()..color = accent;
      final anchorFill = Paint()..color = Colors.white;
      final anchorBorder = Paint()
        ..color = accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.5;
      for (var i = 0; i < penNodes.length; i++) {
        final node = penNodes[i];
        final point = mapPoint(Offset(node.point.x, node.point.y));
        final out = node.outHandle;
        if (out != null) {
          final handle = mapPoint(
            Offset(node.point.x + out.x, node.point.y + out.y),
          );
          canvas.drawLine(point, handle, handleLine);
          canvas.drawCircle(handle, 3.2, handleDot);
        }
        final inn = node.inHandle;
        if (inn != null) {
          final handle = mapPoint(
            Offset(node.point.x + inn.x, node.point.y + inn.y),
          );
          canvas.drawLine(point, handle, handleLine);
          canvas.drawCircle(handle, 3.2, handleDot);
        }
        if (i == 0 && penNodes.length >= 2) {
          canvas.drawCircle(
            point,
            9,
            Paint()..color = accent.withValues(alpha: 0.25),
          );
          canvas.drawCircle(
            point,
            9,
            Paint()
              ..color = accent
              ..style = PaintingStyle.stroke
              ..strokeWidth = 1,
          );
        }
        final rect = Rect.fromCenter(center: point, width: 7, height: 7);
        canvas.drawRect(rect, anchorFill);
        canvas.drawRect(rect, anchorBorder);
      }
    }

    final vector = nodeVector;
    if (nodeEditing && vector != null) {
      final scale = math.max(sx, 1e-6);
      final override = nodeDragOverride;
      PathNodeData resolveNode(PathNodeData node, NodeRef ref) {
        if (override == null || override.ref != ref) return node;
        if (override.kind == _NodeHitKind.anchor) {
          return PathNodeData(
            point: VectorPointData(override.local.dx, override.local.dy),
            inHandle: node.inHandle,
            outHandle: node.outHandle,
            smooth: node.smooth,
          );
        }
        final dx = override.local.dx - node.point.x;
        final dy = override.local.dy - node.point.y;
        if (override.kind == _NodeHitKind.outHandle) {
          return PathNodeData(
            point: node.point,
            inHandle: node.smooth ? VectorPointData(-dx, -dy) : node.inHandle,
            outHandle: VectorPointData(dx, dy),
            smooth: node.smooth,
          );
        }
        return PathNodeData(
          point: node.point,
          inHandle: VectorPointData(dx, dy),
          outHandle: node.smooth ? VectorPointData(-dx, -dy) : node.outHandle,
          smooth: node.smooth,
        );
      }

      // Construit le tracé transformé directement en coordonnées document,
      // sans recopier `VectorData` ni ses sous-tracés à chaque paint.
      final path = Path();
      Offset mapLocal(VectorPointData p) =>
          nodeTransform.applyPoint(Offset(p.x, p.y));
      Offset mapHandle(VectorPointData? h) =>
          h == null ? Offset.zero : nodeTransform.applyVector(Offset(h.x, h.y));
      void appendSegment(PathNodeData from, PathNodeData to) {
        final p0 = mapLocal(from.point);
        final p3 = mapLocal(to.point);
        if (from.outHandle == null && to.inHandle == null) {
          path.lineTo(p3.dx, p3.dy);
          return;
        }
        final c1 = p0 + mapHandle(from.outHandle);
        final c2 = p3 + mapHandle(to.inHandle);
        path.cubicTo(c1.dx, c1.dy, c2.dx, c2.dy, p3.dx, p3.dy);
      }

      for (var si = 0; si < vector.path.subpaths.length; si++) {
        final subpath = vector.path.subpaths[si];
        if (subpath.nodes.isEmpty) continue;
        final resolved = [
          for (var ni = 0; ni < subpath.nodes.length; ni++)
            resolveNode(subpath.nodes[ni], NodeRef(si, ni)),
        ];
        final first = mapLocal(resolved.first.point);
        path.moveTo(first.dx, first.dy);
        for (var ni = 1; ni < resolved.length; ni++) {
          appendSegment(resolved[ni - 1], resolved[ni]);
        }
        if (subpath.closed && resolved.length > 1) {
          appendSegment(resolved.last, resolved.first);
          path.close();
        }
      }
      canvas.save();
      canvas.scale(sx, sy);
      canvas.drawPath(
        path,
        Paint()
          ..color = accent.withValues(alpha: 0.9)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.4 / scale
          ..strokeJoin = StrokeJoin.round,
      );
      canvas.restore();
      final handleLine = Paint()
        ..color = accent.withValues(alpha: 0.65)
        ..strokeWidth = 1;
      final selectedLine = Paint()
        ..color = accent
        ..strokeWidth = 1.4;
      final handleFill = Paint()..color = Colors.white;
      final handleBorder = Paint()
        ..color = accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.2;
      for (var si = 0; si < vector.path.subpaths.length; si++) {
        final subpath = vector.path.subpaths[si];
        for (var ni = 0; ni < subpath.nodes.length; ni++) {
          final ref = NodeRef(si, ni);
          final node = resolveNode(subpath.nodes[ni], ref);
          final selected = selectedNode == ref;
          final transformedAnchor = nodeTransform.applyPoint(
            Offset(node.point.x, node.point.y),
          );
          final point = mapPoint(transformedAnchor);
          if (showNodeHandles) {
            void drawHandle(VectorPointData? handle) {
              if (handle == null) return;
              final transformedHandle = nodeTransform.applyPoint(
                Offset(node.point.x + handle.x, node.point.y + handle.y),
              );
              final hp = mapPoint(transformedHandle);
              canvas.drawLine(point, hp, selected ? selectedLine : handleLine);
              final radius = selected ? 4.2 : 3.5;
              canvas.drawCircle(
                hp,
                radius,
                selected ? (Paint()..color = accent) : handleFill,
              );
              canvas.drawCircle(
                hp,
                radius,
                selected
                    ? (Paint()
                        ..color = Colors.white
                        ..style = PaintingStyle.stroke
                        ..strokeWidth = 1.2)
                    : handleBorder,
              );
            }

            drawHandle(node.inHandle);
            drawHandle(node.outHandle);
          }
          final size = selected ? 10.0 : 7.0;
          final rect = Rect.fromCenter(
            center: point,
            width: size,
            height: size,
          );
          canvas.drawRect(
            rect,
            Paint()..color = selected ? accent : Colors.white,
          );
          canvas.drawRect(
            rect,
            Paint()
              ..color = selected ? Colors.white : accent
              ..style = PaintingStyle.stroke
              ..strokeWidth = 1.5,
          );
        }
      }
    }

    final cursor = brushCursor;
    if (cursor != null) {
      final center = mapPoint(cursor);
      final radius = math.max(1.0, brushRadiusDoc * sx);
      final outline = Rect.fromCircle(center: center, radius: radius);
      canvas.drawOval(
        outline,
        Paint()
          ..color = Colors.black.withValues(alpha: 0.55)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2.4,
      );
      canvas.drawOval(
        outline,
        Paint()
          ..color = Colors.white.withValues(alpha: 0.9)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.2,
      );
    }

    final bounds = handleBounds;
    if (handles && bounds != null && !bounds.isEmpty) {
      final t = handleTransform;
      Offset mapDoc(Offset p) {
        final x = t.a * p.dx + t.c * p.dy + t.e;
        final y = t.b * p.dx + t.d * p.dy + t.f;
        return Offset(x * sx, y * sy);
      }

      final corners = [
        mapDoc(bounds.topLeft),
        mapDoc(bounds.topRight),
        mapDoc(bounds.bottomRight),
        mapDoc(bounds.bottomLeft),
      ];
      final path = Path()..moveTo(corners.first.dx, corners.first.dy);
      for (final point in corners.skip(1)) {
        path.lineTo(point.dx, point.dy);
      }
      path.close();
      final border = Paint()
        ..color = accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.4;
      canvas.drawPath(path, border);

      final handle = Paint()..color = Colors.white;
      final handleBorder = Paint()
        ..color = accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.2;
      final topMid = (corners[0] + corners[1]) / 2;
      final center = (corners[0] + corners[2]) / 2;
      if (showRotateHandle) {
        final outward = topMid - center;
        final length = outward.distance;
        final rot = length > 0
            ? topMid + outward / length * 18
            : Offset(topMid.dx, topMid.dy - 18);
        canvas.drawLine(topMid, rot, border);
        canvas.drawCircle(rot, 4.5, handle);
        canvas.drawCircle(rot, 4.5, handleBorder);
      }
      final points = <Offset>[
        ...corners,
        (corners[0] + corners[1]) / 2,
        (corners[1] + corners[2]) / 2,
        (corners[2] + corners[3]) / 2,
        (corners[3] + corners[0]) / 2,
      ];
      for (final p in points) {
        final r = Rect.fromCenter(center: p, width: 7, height: 7);
        canvas.drawRect(r, handle);
        canvas.drawRect(r, handleBorder);
      }
    }
  }

  void _drawDashed(
    Canvas canvas,
    Rect rect,
    Color color,
    double dash, {
    double offset = 0,
  }) {
    final paint = Paint()
      ..color = color.withValues(alpha: 0.9)
      ..strokeWidth = 1;

    void line(Offset a, Offset b) {
      final total = (b - a).distance;
      if (total <= 0) return;
      final dir = (b - a) / total;
      for (var d = offset; d < total; d += dash * 2) {
        final start = d.clamp(0.0, total);
        final end = math.min(d + dash, total);
        if (end > start) {
          canvas.drawLine(a + dir * start, a + dir * end, paint);
        }
      }
    }

    line(rect.topLeft, rect.topRight);
    line(rect.topRight, rect.bottomRight);
    line(rect.bottomRight, rect.bottomLeft);
    line(rect.bottomLeft, rect.topLeft);
  }

  void _drawDashedPath(
    Canvas canvas,
    Path path,
    Color color,
    double dash, {
    double offset = 0,
  }) {
    final paint = Paint()
      ..color = color.withValues(alpha: 0.9)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1;
    for (final metric in path.computeMetrics()) {
      final total = metric.length;
      if (total <= 0) continue;
      for (var d = offset; d < total; d += dash * 2) {
        final start = d.clamp(0.0, total);
        final end = math.min(d + dash, total);
        if (end > start) {
          canvas.drawPath(metric.extractPath(start, end), paint);
        }
      }
    }
  }

  static bool _sameSelection(SelectionSummary? a, SelectionSummary? b) {
    if (identical(a, b)) return true;
    if (a == null || b == null) return false;
    if (a.x != b.x ||
        a.y != b.y ||
        a.width != b.width ||
        a.height != b.height ||
        a.coverage != b.coverage ||
        a.outlines.length != b.outlines.length) {
      return false;
    }
    for (var i = 0; i < a.outlines.length; i++) {
      final left = a.outlines[i];
      final right = b.outlines[i];
      if (left.length != right.length) return false;
      for (var j = 0; j < left.length; j++) {
        if (left[j].x != right[j].x || left[j].y != right[j].y) {
          return false;
        }
      }
    }
    return true;
  }

  static bool _sameTransform(LayerTransform a, LayerTransform b) =>
      a.a == b.a &&
      a.b == b.b &&
      a.c == b.c &&
      a.d == b.d &&
      a.e == b.e &&
      a.f == b.f;

  @override
  bool shouldRepaint(_OverlayPainter old) =>
      old.showGrid != showGrid ||
      old.showGuides != showGuides ||
      !_sameSelection(old.selection, selection) ||
      old.draftRect != draftRect ||
      old.layerBandRect != layerBandRect ||
      !listEquals(old.selectedLayerOutlines, selectedLayerOutlines) ||
      old.cropFrame != cropFrame ||
      old.brushCursor != brushCursor ||
      old.brushRadiusDoc != brushRadiusDoc ||
      old.handles != handles ||
      old.showRotateHandle != showRotateHandle ||
      old.snapGuideX != snapGuideX ||
      old.snapGuideY != snapGuideY ||
      !_sameTransform(old.handleTransform, handleTransform) ||
      old.handleBounds != handleBounds ||
      old.shapeDraft != shapeDraft ||
      !listEquals(old.penDraftNodes, penDraftNodes) ||
      old.nodeEditing != nodeEditing ||
      !identical(old.nodeVector, nodeVector) ||
      !_sameTransform(old.nodeTransform, nodeTransform) ||
      old.showNodeHandles != showNodeHandles ||
      old.selectedNode != selectedNode ||
      old.nodeDragOverride != nodeDragOverride ||
      !listEquals(old.warpPoints, warpPoints) ||
      old.warpActiveHandle != warpActiveHandle;
}

class _RulerPainter extends CustomPainter {
  _RulerPainter({
    required this.horizontal,
    required this.origin,
    required this.scale,
    required this.docLength,
  });

  final bool horizontal;
  final Offset origin;
  final double scale;
  final int docLength;

  @override
  void paint(Canvas canvas, Size size) {
    final bg = Paint()..color = Pal.surface;
    canvas.drawRect(Offset.zero & size, bg);

    final axisLen = horizontal ? size.width : size.height;
    final step = _niceStep(64 / scale);
    final start = horizontal ? origin.dx : origin.dy;

    final tick = Paint()
      ..color = Pal.textFaint
      ..strokeWidth = 1;
    final major = Paint()
      ..color = Pal.textDim
      ..strokeWidth = 1;

    // Ne parcourt que les graduations visibles : à fort zoom le document
    // dépasse largement l'écran et itérer sur toute sa longueur à chaque tick
    // de pincement est inutile.
    final tickSpacing = step * scale;
    if (tickSpacing > 0 && tickSpacing.isFinite) {
      final firstIndex = math.max(0, ((-20 - start) / tickSpacing).floor());
      final docLastIndex = (docLength / step).floor();
      final lastIndex = math.min(
        docLastIndex,
        ((axisLen + 20 - start) / tickSpacing).ceil(),
      );
      for (var index = firstIndex; index <= lastIndex; index++) {
        final v = index * step;
        final pos = start + v * scale;
        final isMajor = index % 4 == 0;
        if (horizontal) {
          canvas.drawLine(
            Offset(pos, size.height - (isMajor ? 8 : 4)),
            Offset(pos, size.height),
            isMajor ? major : tick,
          );
          if (isMajor) {
            _label(canvas, _fmt(v), Offset(pos + 2, 1), size);
          }
        } else {
          canvas.drawLine(
            Offset(size.width - (isMajor ? 8 : 4), pos),
            Offset(size.width, pos),
            isMajor ? major : tick,
          );
          if (isMajor) {
            _label(canvas, _fmt(v), Offset(1, pos + 2), size, vertical: true);
          }
        }
      }
    }

    canvas.drawLine(
      horizontal ? Offset(0, size.height - 0.5) : Offset(size.width - 0.5, 0),
      horizontal
          ? Offset(size.width, size.height - 0.5)
          : Offset(size.width - 0.5, size.height),
      Paint()..color = Pal.border,
    );
  }

  void _label(
    Canvas canvas,
    String text,
    Offset at,
    Size size, {
    bool vertical = false,
  }) {
    final span = TextSpan(
      text: text,
      style: const TextStyle(
        fontSize: 8.5,
        color: Pal.textFaint,
        fontFeatures: [FontFeature.tabularFigures()],
      ),
    );
    final painter = TextPainter(text: span, textDirection: TextDirection.ltr)
      ..layout();
    if (vertical) {
      canvas.save();
      canvas.translate(at.dx + painter.height, at.dy + painter.width);
      canvas.rotate(-math.pi / 2);
      painter.paint(canvas, Offset.zero);
      canvas.restore();
    } else {
      painter.paint(canvas, at);
    }
  }

  String _fmt(double v) =>
      v >= 1000 ? '${(v / 1000).toStringAsFixed(1)}k' : v.round().toString();

  double _niceStep(double raw) {
    final exp = (math.log(raw) / math.ln10).floor();
    final mag = math.pow(10, exp).toDouble();
    for (final b in [1.0, 2.0, 5.0, 10.0]) {
      if (b * mag >= raw) return b * mag;
    }
    return 10 * mag;
  }

  @override
  bool shouldRepaint(_RulerPainter old) =>
      old.origin != origin ||
      old.scale != scale ||
      old.horizontal != horizontal ||
      old.docLength != docLength;
}

/// Bouton tactile superposé au canevas (actions de l'ébauche de plume).
_GradientOverlay? _gradientOverlayFor(
  PixelitySession session,
  PixelityLayer? layer,
) {
  if (!session.shapeGradientOverlayVisible) return null;
  if (session.activeToolId != 'pen') return null;
  if (layer == null || layer.kind != LayerKind.vector) return null;
  final strokeTarget = session.shapeGradientOverlayTarget == 'stroke';
  final fill = strokeTarget
      ? layer.vector?.stroke?.gradient
      : layer.vector?.fill;
  if (fill == null || fill.kind == 'solid' || fill.stops.isEmpty) return null;
  final spec = penShapeMode.value
      ? (strokeTarget ? session.shapeStrokeGradient : session.shapeFillGradient)
      : (strokeTarget ? session.penStrokeGradient : session.penFillGradient);
  var angle = spec?.angleDegrees ?? 0;
  if (fill.kind == 'linear' && fill.start != null && fill.end != null) {
    final dx = fill.end!.x - fill.start!.x;
    final dy = fill.end!.y - fill.start!.y;
    if (dx.isFinite && dy.isFinite && (dx != 0 || dy != 0)) {
      angle = math.atan2(dy, dx) * 180 / math.pi;
      if (angle < 0) angle += 360;
    }
  }
  final sortedStops = [...fill.stops]
    ..sort((a, b) => a.offset.compareTo(b.offset));
  return _GradientOverlay(
    fill: fill,
    sortedStops: sortedStops,
    transform: layer.transform,
    angleDegrees: angle,
    selectedStopIndex: session.shapeGradientSelectedStop,
  );
}

class _GradientOverlay {
  _GradientOverlay({
    required this.fill,
    required List<GradientStopData> sortedStops,
    required this.transform,
    required this.angleDegrees,
    required this.selectedStopIndex,
  }) : sortedStops = List.unmodifiable(sortedStops),
       fillDigestValue = fillDigest(fill);

  final FillData fill;
  final List<GradientStopData> sortedStops;
  final LayerTransform transform;
  final double angleDegrees;
  final int selectedStopIndex;
  final int fillDigestValue;
}

/// Visualise sur le canvas l'angle d'un dégradé de remplissage de forme et
/// ses arrêts colorés (poignées), sans intercepter les gestes.
class _GradientOverlayPainter extends CustomPainter {
  _GradientOverlayPainter({
    required this.overlay,
    required this.docWidth,
    required this.docHeight,
  });

  final _GradientOverlay overlay;
  final double docWidth;
  final double docHeight;

  @override
  void paint(Canvas canvas, Size size) {
    final sx = docWidth > 0 ? size.width / docWidth : 1.0;
    final sy = docHeight > 0 ? size.height / docHeight : 1.0;
    Offset mapDoc(Offset p) => Offset(p.dx * sx, p.dy * sy);
    Offset mapLocal(VectorPointData p) {
      final d = overlay.transform.applyPoint(Offset(p.x, p.y));
      return mapDoc(d);
    }

    final fill = overlay.fill;
    final stops = overlay.sortedStops;
    if (stops.isEmpty) return;

    if (fill.kind == 'linear' && fill.start != null && fill.end != null) {
      final a = mapLocal(fill.start!);
      final b = mapLocal(fill.end!);
      _drawSegment(canvas, a, b);
      _drawArrowHead(canvas, a, b);
      for (var i = 0; i < stops.length; i++) {
        final stop = stops[i];
        final t = stop.offset.clamp(0.0, 1.0).toDouble();
        final pos = Offset.lerp(a, b, t) ?? a;
        _drawHandle(
          canvas,
          pos,
          Color(stop.colorArgb),
          selected: i == overlay.selectedStopIndex,
        );
      }
      final mid = Offset.lerp(a, b, 0.5) ?? a;
      final v = b - a;
      final len = v.distance;
      final normal = len > 0
          ? Offset(-v.dy / len, v.dx / len)
          : const Offset(0, -1);
      _drawAngleBadge(canvas, mid + normal * 22, size);
      return;
    }

    if (fill.kind == 'radial') {
      final cLocal = fill.center ?? const VectorPointData(0, 0);
      final centerLocal = Offset(cLocal.x, cLocal.y);
      final rad = fill.radius.isFinite && fill.radius > 0 ? fill.radius : 1.0;
      final centerDoc = overlay.transform.applyPoint(centerLocal);
      final edgeDoc = overlay.transform.applyPoint(
        centerLocal + Offset(rad, 0),
      );
      final c = mapDoc(centerDoc);
      final e = mapDoc(edgeDoc);
      final radius = (e - c).distance;
      canvas.drawCircle(
        c,
        radius,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 4
          ..color = Colors.black.withValues(alpha: 0.35),
      );
      canvas.drawCircle(
        c,
        radius,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.6
          ..color = Colors.white.withValues(alpha: 0.9),
      );
      _drawSegment(canvas, c, e);
      for (var i = 0; i < stops.length; i++) {
        final stop = stops[i];
        final t = stop.offset.clamp(0.0, 1.0).toDouble();
        final pos = Offset.lerp(c, e, t) ?? c;
        _drawHandle(
          canvas,
          pos,
          Color(stop.colorArgb),
          selected: i == overlay.selectedStopIndex,
        );
      }
      _drawAngleBadge(canvas, c + Offset(0, -(radius + 16)), size);
    }
  }

  void _drawSegment(Canvas canvas, Offset a, Offset b) {
    if ((b - a).distance < 0.5) return;
    canvas.drawLine(
      a,
      b,
      Paint()
        ..color = Colors.black.withValues(alpha: 0.45)
        ..strokeWidth = 5
        ..strokeCap = StrokeCap.round,
    );
    canvas.drawLine(
      a,
      b,
      Paint()
        ..color = Colors.white.withValues(alpha: 0.95)
        ..strokeWidth = 2
        ..strokeCap = StrokeCap.round,
    );
  }

  void _drawArrowHead(Canvas canvas, Offset a, Offset b) {
    final v = b - a;
    final len = v.distance;
    if (len < 2) return;
    final dir = v / len;
    final normal = Offset(-dir.dy, dir.dx);
    final tip = b + dir * 14;
    final base = b + dir * 4;
    final p1 = base + normal * 5;
    final p2 = base - normal * 5;
    final shadow = Paint()
      ..color = Colors.black.withValues(alpha: 0.45)
      ..strokeWidth = 4
      ..strokeCap = StrokeCap.round;
    final stroke = Paint()
      ..color = Colors.white.withValues(alpha: 0.95)
      ..strokeWidth = 2
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(tip, p1, shadow);
    canvas.drawLine(tip, p2, shadow);
    canvas.drawLine(tip, p1, stroke);
    canvas.drawLine(tip, p2, stroke);
  }

  void _drawHandle(
    Canvas canvas,
    Offset pos,
    Color color, {
    required bool selected,
  }) {
    if (selected) {
      canvas.drawCircle(
        pos,
        16,
        Paint()..color = Pal.accent.withValues(alpha: 0.35),
      );
      canvas.drawCircle(
        pos,
        13.5,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2.4
          ..color = Pal.accent,
      );
    }
    final radius = selected ? 9.6 : 8.5;
    canvas.drawCircle(
      pos,
      radius + 2,
      Paint()..color = Colors.black.withValues(alpha: selected ? 0.45 : 0.35),
    );
    canvas.drawCircle(pos, radius, Paint()..color = color);
    canvas.drawCircle(
      pos,
      radius,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = selected ? 3.0 : 2.2
        ..color = Colors.white,
    );
  }

  void _drawAngleBadge(Canvas canvas, Offset anchor, Size size) {
    final text = '${overlay.angleDegrees.round()}°';
    final tp = TextPainter(
      text: TextSpan(
        text: text,
        style: const TextStyle(
          color: Colors.white,
          fontSize: 10.5,
          fontWeight: FontWeight.w700,
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    final width = tp.width + 12;
    final height = tp.height + 6;
    final cx = anchor.dx
        .clamp(width / 2, math.max(width / 2, size.width - width / 2))
        .toDouble();
    final cy = anchor.dy
        .clamp(height / 2, math.max(height / 2, size.height - height / 2))
        .toDouble();
    final rect = Rect.fromCenter(
      center: Offset(cx, cy),
      width: width,
      height: height,
    );
    final rr = RRect.fromRectAndRadius(rect, const Radius.circular(10));
    canvas.drawRRect(rr, Paint()..color = Colors.black.withValues(alpha: 0.62));
    canvas.drawRRect(
      rr,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..color = Colors.white.withValues(alpha: 0.28),
    );
    tp.paint(
      canvas,
      Offset(rect.center.dx - tp.width / 2, rect.center.dy - tp.height / 2),
    );
  }

  @override
  bool shouldRepaint(_GradientOverlayPainter old) =>
      old.overlay.fillDigestValue != overlay.fillDigestValue ||
      !_sameTransform(old.overlay.transform, overlay.transform) ||
      old.overlay.angleDegrees != overlay.angleDegrees ||
      old.overlay.selectedStopIndex != overlay.selectedStopIndex ||
      old.docWidth != docWidth ||
      old.docHeight != docHeight;

  static bool _sameTransform(LayerTransform a, LayerTransform b) =>
      a.a == b.a &&
      a.b == b.b &&
      a.c == b.c &&
      a.d == b.d &&
      a.e == b.e &&
      a.f == b.f;
}

enum _ArrangeHandle {
  move,
  topLeft,
  top,
  topRight,
  right,
  bottomRight,
  bottom,
  bottomLeft,
  left,
  rotate,
}

enum _CropHandle {
  move,
  topLeft,
  top,
  topRight,
  right,
  bottomRight,
  bottom,
  bottomLeft,
  left,
}

class _NodeDragOverride {
  const _NodeDragOverride({
    required this.layerId,
    required this.ref,
    required this.kind,
    required this.local,
  });

  final String layerId;
  final NodeRef ref;
  final _NodeHitKind kind;
  final Offset local;

  @override
  bool operator ==(Object other) =>
      other is _NodeDragOverride &&
      other.layerId == layerId &&
      other.ref == ref &&
      other.kind == kind &&
      other.local == local;

  @override
  int get hashCode => Object.hash(layerId, ref, kind, local);
}

enum _NodeHitKind { anchor, inHandle, outHandle }

class _NodeHit {
  const _NodeHit({required this.kind, required this.ref, required this.score});

  final _NodeHitKind kind;
  final NodeRef ref;
  final double score;
}
