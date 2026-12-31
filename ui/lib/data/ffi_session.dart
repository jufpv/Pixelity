import 'dart:async';
import 'dart:io' show Platform;
import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';

import '../core/file_names.dart';
import '../domain/catalog.dart' as catalog;
import '../domain/controls.dart';
import '../domain/models.dart';
import '../domain/session.dart';
import '../src/rust/api/dto.dart' as ffi;
import '../src/rust/api/engine.dart' as ffi;
import 'frame_compare.dart';
import 'frame_transport.dart';
import 'platform_io.dart';
import 'session_icons.dart';

/// Implémentation de [PixelitySession] adossée au cœur Rust via
/// `flutter_rust_bridge`.
///
/// Les commandes sont envoyées à l'acteur Rust et sérialisées dans une file de
/// `Future`s : l'ordre est garanti malgré le pool de threads du pont. Les
/// instantanés arrivent par un flux d'événements et remplacent le cache local.
class FfiSession extends PixelitySessionBase {
  FfiSession._(this._handle) {
    _setSnapshot(_handle.snapshot());
    _subscription = _handle.listen().listen(
      _onEvent,
      onError: (Object error, StackTrace stackTrace) {
        _lastError = error;
      },
    );
  }

  /// Ouvre une session Rust à l'état de démonstration de M1.
  static Future<FfiSession> create() async {
    final handle = await ffi.createSession();
    return FfiSession._(handle);
  }

  final ffi.SessionHandle _handle;
  late ffi.SessionSnapshotDto _snapshot;

  /// Cache des modèles dérivés de l'instantané courant. Il est invalidé à
  /// chaque remplacement de [_snapshot] (événement, flush ou adoption).
  _SessionViewCache? _viewCache;
  StreamSubscription<ffi.SessionEventDto>? _subscription;

  bool _hadSnapshot = false;
  bool _snapshotSelectionCleared = false;

  /// Remplace l'instantané courant et jette tous les modèles mis en cache.
  void _setSnapshot(ffi.SessionSnapshotDto snapshot) {
    if (_hadSnapshot) {
      final selected = snapshot.selectedLayer;
      if (selected == null || selected.isEmpty) {
        _snapshotSelectionCleared = true;
      } else if (layerSelectionCleared && _snapshotSelectionCleared) {
        markLayerSelectionSelected();
        _snapshotSelectionCleared = false;
      } else if (!layerSelectionCleared) {
        _snapshotSelectionCleared = false;
      }
    }
    _hadSnapshot = true;
    _snapshot = snapshot;
    _viewCache = null;
    _liveStrokeRevision = null;
  }

  /// Cache associé à l'instantané courant, créé paresseusement.
  _SessionViewCache get _view {
    final cached = _viewCache;
    if (cached != null && identical(cached.snapshot, _snapshot)) return cached;
    final created = _SessionViewCache(_snapshot);
    _viewCache = created;
    return created;
  }

  /// Canaux séparés : les frames et les transformations live ne doivent pas
  /// reconstruire tout l'écran (seul le canevas les écoute).
  final _Signal _frameSignal = _Signal();
  final _Signal _liveSignal = _Signal();

  /// Vrai entre begin et end/cancel d'un geste interactif (trait, gomme,
  /// retouche ou transformation de calque) : les événements de contenu
  /// intermédiaires restent dans le canal live, pas le notifier UI.
  bool _gestureActive = false;

  /// Jeton du geste courant : un nouveau begin incrémente l'époque pour qu'un
  /// end/cancel encore en file n'éteigne pas le geste suivant.
  int _gestureEpoch = 0;

  @override
  Listenable get canvasFrameListenable => _frameSignal;

  @override
  Listenable get liveStateListenable => _liveSignal;

  /// Dernière frame composée par le cœur (nulle tant qu'aucun viewport n'a été
  /// demandé ou que la session locale est utilisée).
  CanvasFrame? _frame;

  Future<void> _queue = Future<void>.value();
  CanvasViewportRequest? _pendingViewportRequest;
  bool _viewportInFlight = false;
  int _viewportRequestsDispatched = 0;
  int _viewportRequestsCoalesced = 0;
  Object? _lastError;
  PsdImportReport? _lastImportReport;
  bool _disposed = false;

  /// Diagnostics de coalescing : requêtes réellement envoyées au cœur et
  /// requêtes écrasées par une plus récente pendant qu'une frame était en vol.
  int get viewportRequestsDispatched => _viewportRequestsDispatched;
  int get viewportRequestsCoalesced => _viewportRequestsCoalesced;

  /// Dernière mise à jour de transformation en attente (coalescing des
  /// événements pointeur pendant un déplacement de calque).
  _PendingLayerTransform? _pendingLayerTransform;
  bool _transformDrainScheduled = false;
  _PendingTextFrameResize? _pendingTextFrameResize;
  bool _textFrameDrainScheduled = false;

  /// Dernière grille de déformation en attente (latest-wins) : les événements
  /// pointeur haute fréquence ne saturent ni la file FFI ni les recalculs.
  _PendingLayerWarp? _pendingLayerWarp;
  bool _warpDrainScheduled = false;
  int? _warpGestureEpoch;

  /// Dernier glissement de nœud en attente (latest-wins : les événements
  /// pointeur à haute fréquence ne saturent ni la file FFI ni les frames).
  _PendingNodeDrag? _pendingNodeDrag;
  bool _nodeDragDrainScheduled = false;

  /// Dernière tolérance de remplissage en attente (latest-wins) : les
  /// événements pointeur haute fréquence ne saturent ni la file FFI ni les
  /// recalculs de flood fill.
  double? _pendingFloodFillTolerance;
  bool _floodFillDrainScheduled = false;

  /// Dernière tolérance de sélection par couleur en attente (latest-wins) :
  /// un glissement ne doit pas empiler les recalculs de baguette magique.
  double? _pendingColorSelectionTolerance;
  bool _colorSelectionDrainScheduled = false;

  /// Échantillons de trait en attente : le pointeur peut produire plusieurs
  /// événements entre deux commandes FFI ; ils sont envoyés dans l'ordre par
  /// un seul drain de file, sans empiler un Future par événement.
  final List<_PendingStrokeSample> _pendingStrokeSamples = [];
  bool _strokeDrainScheduled = false;

  /// Révision locale pendant un trait : l'acteur ne publie pas de snapshot
  /// complet à chaque échantillon, mais le canevas doit voir la révision
  /// avancer pour demander la frame GPU suivante.
  int? _liveStrokeRevision;

  /// Dernière erreur typée ou technique observée, pour les tests et le journal.
  Object? get lastError => _lastError;

  @override
  RendererDiagnostics get rendererDiagnostics =>
      _mapRendererDiagnostics(_handle.rendererDiagnostics());

  bool _viewportSurfaceAttached = false;

  /// Sur Android, le viewport doit impérativement passer par le GPU et la
  /// présentation zéro-copie : aucun repli CPU/readback n'est autorisé.
  @override
  bool get requiresDirectViewport => Platform.isAndroid;

  @override
  bool get supportsDirectViewport =>
      !_disposed &&
      rendererDiagnostics.supportsExternalSurface &&
      rendererDiagnostics.isGpu;

  /// Descripteur lisible d'une erreur FFI (code, message, détail).
  static String _describeError(Object error) {
    if (error is ffi.PixelityError) {
      final detail = error.detail;
      return '${error.code}: ${error.message}'
          '${detail == null || detail.isEmpty ? '' : ' ($detail)'}';
    }
    return '$error';
  }

  static RendererDiagnostics _mapRendererDiagnostics(
    ffi.RendererDiagnosticsDto dto,
  ) => RendererDiagnostics(
    activeBackend: dto.activeBackend,
    preference: dto.preference,
    gpuFeatureEnabled: dto.gpuFeatureEnabled,
    gpuPlatformSupported: dto.gpuPlatformSupported,
    gpuAvailable: dto.gpuAvailable,
    gpuAttempted: dto.gpuAttempted,
    fallbackActive: dto.fallbackActive,
    fallbackReason: dto.fallbackReason,
    adapterName: dto.adapterName,
    deviceBackend: dto.deviceBackend,
    maxTextureDimension2D: dto.maxTextureDimension2D,
    supportsCompute: dto.supportsCompute,
    supportsExternalSurface: dto.supportsExternalSurface,
    zeroCopyAvailable: dto.zeroCopyAvailable,
  );

  @override
  bool get usesRustCore => true;

  /// Dernier instantané connu (utile aux diagnostics et aux tests).
  ffi.SessionSnapshotDto get snapshot => _snapshot;

  /// Attend que la file de commandes soit vidée puis aligne le cache sur
  /// l'instantané de l'acteur (les événements peuvent avoir été coalescés).
  ///
  /// Utilisé par les tests et les diagnostics ; l'interface, elle, se contente
  /// du flux d'événements et ne bloque jamais le thread UI.
  Future<void> flush() async {
    await _queue;
    if (_disposed) return;
    _adoptLatestSnapshot();
  }

  bool _adoptLatestSnapshot() {
    if (_disposed) return false;
    final latest = _handle.snapshot();
    if (latest.generation.toInt() < _snapshot.generation.toInt()) return false;
    _setSnapshot(latest);
    notifyListeners();
    return true;
  }

  /// Démarre un geste interactif : les événements de contenu suivants iront
  /// au canal live jusqu'à la fin du geste.
  void _beginGesture() {
    _gestureEpoch++;
    _gestureActive = true;
  }

  /// Clôt le geste [epoch] et publie une seule fois l'état final à l'UI.
  ///
  /// Si un geste plus récent a déjà commencé, on ne touche ni au drapeau ni à
  /// l'UI : son propre end/cancel publiera l'état final.
  void _endGesture(int epoch) {
    if (!_gestureActive || _gestureEpoch != epoch) return;
    _gestureActive = false;
    if (_disposed) return;
    if (!_adoptLatestSnapshot()) notifyListeners();
  }

  /// Sérialise la commande de fin d'un geste puis clôt le geste [epoch].
  void _enqueueGestureEnd(Future<void> Function() action) {
    final epoch = _gestureEpoch;
    unawaited(
      _enqueue(() async {
        try {
          await action();
        } finally {
          _endGesture(epoch);
        }
      }),
    );
  }

  void _onEvent(ffi.SessionEventDto event) {
    if (_disposed) return;
    final generation = event.generation.toInt();
    final currentGeneration = _snapshot.generation.toInt();
    // Les instantanés sont ordonnés par génération : ne jamais régresser si un
    // relevé synchrone plus récent a déjà été lu par `flush()`, et ne pas
    // notifier deux fois la même génération (ex. événement de fin de geste
    // arrivé après l'adoption de l'instantané final).
    if (generation <= currentGeneration) return;
    _setSnapshot(event.snapshot);
    if (_gestureActive && event.kind == ffi.EventKindDto.content) {
      _liveSignal.emit();
    } else {
      notifyListeners();
    }
  }

  /// Ajoute une action à la file sérialisée.
  ///
  /// Les erreurs sont capturées dans [lastError] : la file continue de
  /// fonctionner après une commande refusée par le cœur.
  Future<void> _enqueue(Future<void> Function() action) {
    final next = _queue.then((_) async {
      try {
        await action();
      } on ffi.PixelityError catch (error) {
        _lastError = error;
      } catch (error) {
        _lastError = error;
        debugPrint('Commande Rust refusée : $error');
      }
    });
    _queue = next;
    return next;
  }

  /// Exécute [action] dans la file et renvoie [fallback] si le cœur la refuse.
  Future<T> _enqueueResult<T>(
    Future<T> Function() action, {
    required T fallback,
    String? actionLabel,
  }) {
    final completer = Completer<T>();
    unawaited(
      _enqueue(() async {
        try {
          completer.complete(await action());
        } on ffi.PixelityError catch (error) {
          _lastError = error;
          if (actionLabel != null) {
            debugPrint(
              '$actionLabel refusé : ${error.code} — ${error.message}',
            );
          }
          completer.complete(fallback);
        } catch (error) {
          _lastError = error;
          final prefix = actionLabel ?? 'Commande Rust';
          debugPrint('$prefix indisponible : $error');
          completer.complete(fallback);
        }
      }),
    );
    return completer.future;
  }

  @override
  void dispose() {
    _disposed = true;
    _gestureActive = false;
    _viewCache = null;
    _pendingLayerTransform = null;
    _pendingTextFrameResize = null;
    _pendingLayerWarp = null;
    _warpGestureEpoch = null;
    _pendingNodeDrag = null;
    _pendingFloodFillTolerance = null;
    _pendingColorSelectionTolerance = null;
    _pendingStrokeSamples.clear();
    _liveStrokeRevision = null;
    _pendingViewportRequest = null;
    _viewportSurfaceAttached = false;
    final subscription = _subscription;
    _subscription = null;
    if (subscription != null) unawaited(subscription.cancel());
    _frameSignal.dispose();
    _liveSignal.dispose();
    _handle.shutdown();
    super.dispose();
  }

  // --- document -----------------------------------------------------------

  @override
  PixelityDocument? get document => _view.document;

  @override
  List<PixelityLayer> get layers => _view.layers;

  static PixelityLayer _toLayer(ffi.LayerDto layer) => PixelityLayer(
    id: layer.id,
    name: layer.name,
    kind: _toLayerKind(layer.kind),
    opacity: layer.opacity,
    fillOpacity: layer.fillOpacity,
    blend: layer.blend,
    visible: layer.visible,
    locked: layer.locked,
    lockTransparency: layer.lockTransparency,
    lockPosition: layer.lockPosition,
    hasMask: layer.hasMask,
    clipping: layer.clipping,
    maskDensity: layer.maskDensity,
    maskFeather: layer.maskFeather,
    maskInverted: layer.maskInverted,
    maskLinked: layer.maskLinked,
    maskDisabled: layer.maskDisabled,
    depth: layer.depth,
    subtitle: layer.subtitle,
    expanded: layer.expanded,
    transform: LayerTransform(
      a: layer.transform.a,
      b: layer.transform.b,
      c: layer.transform.c,
      d: layer.transform.d,
      e: layer.transform.e,
      f: layer.transform.f,
    ),
    vector: layer.vector == null ? null : _fromVectorData(layer.vector!),
    text: layer.text == null ? null : _fromTextData(layer.text!),
    styles: layer.styles == null ? null : _fromLayerStyle(layer.styles!),
    fill: layer.fill == null ? null : _fromFillDto(layer.fill!),
    vectorMask: layer.vectorMask == null
        ? null
        : _fromVectorData(layer.vectorMask!),
    effects: [
      for (final effect in layer.effects)
        EffectInstance(
          id: effect.id,
          effectId: effect.effectId,
          enabled: effect.enabled,
        ),
    ],
    boundsX: layer.boundsX,
    boundsY: layer.boundsY,
    width: layer.width,
    height: layer.height,
  );

  static LayerKind _toLayerKind(ffi.LayerKindDto kind) => switch (kind) {
    ffi.LayerKindDto.raster => LayerKind.raster,
    ffi.LayerKindDto.group => LayerKind.group,
    ffi.LayerKindDto.text => LayerKind.text,
    ffi.LayerKindDto.vector => LayerKind.vector,
    ffi.LayerKindDto.adjustment => LayerKind.adjustment,
    ffi.LayerKindDto.fill => LayerKind.fill,
  };

  static ffi.LayerKindDto _toLayerKindDto(LayerKind kind) => switch (kind) {
    LayerKind.raster => ffi.LayerKindDto.raster,
    LayerKind.group => ffi.LayerKindDto.group,
    LayerKind.text => ffi.LayerKindDto.text,
    LayerKind.vector => ffi.LayerKindDto.vector,
    LayerKind.adjustment => ffi.LayerKindDto.adjustment,
    LayerKind.fill => ffi.LayerKindDto.fill,
  };

  @override
  PixelityLayer? get selectedLayer =>
      layerSelectionCleared ? null : _view.selectedLayer;

  @override
  List<RecentDocument> get recents => _view.recents;

  static ffi.NewDocumentSpecDto _newDocumentSpecDto(NewDocumentSpec spec) =>
      ffi.NewDocumentSpecDto(
        name: spec.name,
        width: spec.width,
        height: spec.height,
        resolution: spec.resolution,
        colorSpace: spec.colorSpace,
        bitDepth: spec.bitDepth,
        background: spec.background,
      );

  @override
  void createDocument(NewDocumentSpec spec) => unawaited(
    _enqueue(() => _handle.createDocument(spec: _newDocumentSpecDto(spec))),
  );

  @override
  Future<void> createDocumentAsync(NewDocumentSpec spec) async {
    if (_disposed) return;
    await _enqueue(
      () => _handle.createDocument(spec: _newDocumentSpecDto(spec)),
    );
    if (!_disposed) _syncSnapshot();
  }

  static ffi.RecentDocumentDto _recentDto(RecentDocument recent) =>
      ffi.RecentDocumentDto(
        name: recent.name,
        size: recent.size,
        age: recent.age,
        seed: recent.seed,
        location: recent.location,
        temporary: recent.temporary,
      );

  @override
  void openRecent(RecentDocument recent) =>
      unawaited(_enqueue(() => _handle.openRecent(recent: _recentDto(recent))));

  @override
  Future<void> openRecentAsync(RecentDocument recent) async {
    if (_disposed) return;
    final location = recent.location;
    if (location != null && !recent.temporary) {
      final opened = await _enqueueResult<bool>(
        () async {
          final bytes = await PlatformIo.instance.readLocation(location);
          if (bytes == null || bytes.isEmpty) {
            throw StateError('Fichier récent introuvable ou illisible.');
          }
          await _handle.openDocumentBytesWithImportPolicy(
            bytes: bytes,
            fileName: '${recent.name}.pixelity',
            policy: 'visual',
            allowDestructive: true,
          );
          final fileName = await PlatformIo.instance.fileNameForLocation(
            location,
          );
          if (fileName != null && fileName.isNotEmpty) {
            await _handle.renameDocument(
              name: projectNameFromFileName(fileName),
            );
          }
          await _handle.setDocumentLocation(location: location);
          // Un projet rouvert depuis son fichier système ne doit pas laisser
          // dans le WAL l'archive sans emplacement qui le ferait passer pour
          // temporaire à la prochaine reprise.
          await _handle.resetAutosave();
          _syncSnapshot();
          return true;
        },
        fallback: false,
        actionLabel: 'Ouverture récente',
      );
      if (!opened) {
        throw StateError('Fichier récent introuvable ou illisible.');
      }
      return;
    }
    await _enqueue(() => _handle.openRecent(recent: _recentDto(recent)));
    if (!_disposed) _syncSnapshot();
  }

  @override
  Future<void> setDocumentLocation(String? location) async {
    if (_disposed) return;
    await _enqueue(() async {
      await _handle.setDocumentLocation(location: location);
      if (location != null) {
        // Évite qu'une archive sans emplacement reste dans le WAL après
        // l'association du projet à son fichier système.
        await _handle.resetAutosave();
      }
    });
    if (!_disposed) _syncSnapshot();
  }

  @override
  Future<void> renameDocument(String name) async {
    if (_disposed) return;
    await _enqueue(() => _handle.renameDocument(name: name));
    if (!_disposed) _syncSnapshot();
  }

  @override
  Future<void> discardDocument() async {
    if (_disposed) return;
    await _enqueue(_handle.discardDocument);
    if (!_disposed) _syncSnapshot();
  }

  @override
  void closeDocument() => unawaited(_enqueue(_handle.closeDocument));

  // --- outils -------------------------------------------------------------

  @override
  String get activeToolId => _view.activeToolId;

  @override
  ToolSpec get activeTool => _view.activeTool;

  @override
  void selectTool(String id) {
    final target = catalog.legacySelectionTools.containsKey(id)
        ? catalog.selectToolId
        : id;
    unawaited(_enqueue(() => _handle.selectTool(id: target)));
  }

  // --- vue ----------------------------------------------------------------

  @override
  bool get showRulers => _snapshot.showRulers;
  @override
  bool get showGrid => _snapshot.showGrid;
  @override
  bool get showGuides => _snapshot.showGuides;
  @override
  bool get snapEnabled => _snapshot.snapEnabled;

  @override
  void toggleRulers() => unawaited(_enqueue(_handle.toggleRulers));
  @override
  void toggleGrid() => unawaited(_enqueue(_handle.toggleGrid));
  @override
  void toggleGuides() => unawaited(_enqueue(_handle.toggleGuides));
  @override
  void toggleSnap() => unawaited(_enqueue(_handle.toggleSnap));

  @override
  String get workspace => _snapshot.workspace;

  @override
  void setWorkspace(String name) =>
      unawaited(_enqueue(() => _handle.setWorkspace(name: name)));

  // --- calques ------------------------------------------------------------

  @override
  void selectLayer(String id) {
    clearLayerSelectionGroup();
    unawaited(_enqueue(() => _handle.selectLayer(id: id)));
  }

  @override
  void clearLayerSelection() {
    super.clearLayerSelection();
    unawaited(_enqueue(() => _handle.selectLayer(id: '')));
  }

  @override
  void toggleLayerVisibility(String id) =>
      unawaited(_enqueue(() => _handle.toggleLayerVisibility(id: id)));

  @override
  void setLayersVisibility(Iterable<String> ids, bool visible) {
    final list = ids.toSet().toList();
    if (list.isEmpty) return;
    unawaited(
      _enqueue(() => _handle.setLayersVisibility(ids: list, visible: visible)),
    );
  }

  @override
  void toggleLayerLock(String id) =>
      unawaited(_enqueue(() => _handle.toggleLayerLock(id: id)));

  @override
  void toggleLayerExpanded(String id) =>
      unawaited(_enqueue(() => _handle.toggleLayerExpanded(id: id)));

  @override
  void setLayerOpacity(String id, double value) =>
      unawaited(_enqueue(() => _handle.setLayerOpacity(id: id, value: value)));

  @override
  void setLayerBlend(String id, String mode) =>
      unawaited(_enqueue(() => _handle.setLayerBlend(id: id, mode: mode)));

  @override
  void setLayerFillOpacity(String id, double value) => unawaited(
    _enqueue(() => _handle.setLayerFillOpacity(id: id, value: value)),
  );

  @override
  void setLayerClipping(String id, bool clipping) => unawaited(
    _enqueue(() => _handle.setLayerClipping(id: id, clipping: clipping)),
  );

  @override
  void setLayerMaskSettings(
    String id, {
    double density = 1,
    double feather = 0,
    bool inverted = false,
    bool linked = true,
    bool disabled = false,
  }) => unawaited(
    _enqueue(
      () => _handle.setLayerMaskSettings(
        id: id,
        density: density,
        feather: feather,
        inverted: inverted,
        linked: linked,
        disabled: disabled,
      ),
    ),
  );

  @override
  void renameLayer(String id, String name) =>
      unawaited(_enqueue(() => _handle.renameLayer(id: id, name: name)));

  @override
  void addLayer({LayerKind kind = LayerKind.raster, String name = 'Calque'}) =>
      unawaited(
        _enqueue(
          () => _handle.addLayer(kind: _toLayerKindDto(kind), name: name),
        ),
      );

  @override
  void duplicateLayer(String id) =>
      unawaited(_enqueue(() => _handle.duplicateLayer(id: id)));

  @override
  void duplicateLayers(Iterable<String> ids) {
    final list = ids.toSet().toList();
    if (list.isEmpty) return;
    clearLayerSelectionGroup();
    unawaited(_enqueue(() => _handle.duplicateLayers(ids: list)));
  }

  @override
  void deleteLayer(String id) =>
      unawaited(_enqueue(() => _handle.deleteLayer(id: id)));

  @override
  void deleteLayers(Iterable<String> ids) {
    final list = ids.toSet().toList();
    if (list.isEmpty) return;
    // La suppression laisse l'état « aucun calque sélectionné ».
    super.clearLayerSelection();
    unawaited(_enqueue(() => _handle.deleteLayers(ids: list)));
  }

  @override
  void addGroup(String name) =>
      unawaited(_enqueue(() => _handle.addGroup(name: name)));

  @override
  void groupLayer(String id) =>
      unawaited(_enqueue(() => _handle.groupLayer(id: id)));

  @override
  void groupLayers(Iterable<String> ids) {
    final list = ids.toSet().toList();
    if (list.isEmpty) return;
    clearLayerSelectionGroup();
    unawaited(_enqueue(() => _handle.groupLayers(ids: list)));
  }

  @override
  void addMask(String id) => unawaited(_enqueue(() => _handle.addMask(id: id)));

  @override
  void moveLayer(String id, int delta) =>
      unawaited(_enqueue(() => _handle.moveLayer(id: id, delta: delta)));

  @override
  void mergeVectorPaths(String id) =>
      unawaited(_enqueue(() => _handle.mergeVectorPaths(id: id)));

  @override
  Future<Uint8List?> recentThumbnail(String name, {int size = 128}) async {
    if (_disposed) return null;
    try {
      RecentDocument? recent;
      for (final item in recents) {
        if (item.name == name) {
          recent = item;
          break;
        }
      }
      final location = recent?.location;
      if (location != null && !recent!.temporary) {
        final bytes = await PlatformIo.instance.readLocation(location);
        if (bytes == null || bytes.isEmpty) return null;
        return await _enqueueResult<Uint8List?>(
          () async {
            final data = await _handle.archiveThumbnail(
              bytes: bytes,
              size: size,
            );
            return data.isEmpty ? null : data;
          },
          fallback: null,
          actionLabel: 'Vignette récente',
        );
      }
      final bytes = await _enqueueResult<Uint8List?>(
        () async {
          final data = await _handle.recentThumbnail(name: name, size: size);
          return data.isEmpty ? null : data;
        },
        fallback: null,
        actionLabel: 'Vignette récente',
      );
      return bytes;
    } catch (_) {
      return null;
    }
  }

  @override
  Future<Uint8List?> layerThumbnail(String layerId, {int size = 128}) async {
    if (_disposed) return null;
    try {
      // Rendu différé hors file de commandes : l'acteur ne sert que le modèle
      // du calque, le renderer CPU dédié produit la vignette en parallèle du
      // viewport et le cache de l'interface ne redemande qu'après stabilisation.
      final bytes = await _handle.layerThumbnail(id: layerId, size: size);
      if (bytes.isEmpty) return null;
      return bytes;
    } catch (_) {
      return null;
    }
  }

  // --- vecteur, texte et styles de calque (M7) ----------------------------

  @override
  void addVectorLayer(VectorData data, {String? name}) => unawaited(
    _enqueue(
      () => _handle.addVectorLayer(data: _toVectorDataDto(data), name: name),
    ),
  );

  @override
  void setVectorFill(String layerId, FillData? fill) => unawaited(
    _enqueue(
      () => _handle.setVectorFill(
        layerId: layerId,
        fill: fill == null ? null : _toFillDto(fill),
      ),
    ),
  );

  @override
  void setVectorStroke(String layerId, PathStrokeData? stroke) => unawaited(
    _enqueue(
      () => _handle.setVectorStroke(
        layerId: layerId,
        stroke: stroke == null ? null : _toPathStrokeDto(stroke),
      ),
    ),
  );

  @override
  void appendShapeToVectorLayer(
    String layerId,
    ShapeGeometryData shape, {
    FillData? fill,
    PathStrokeData? stroke,
  }) => unawaited(
    _enqueue(
      () => _handle.appendShapeToVectorLayer(
        layerId: layerId,
        shape: _toShapeGeometryDto(shape),
        fill: fill == null ? null : _toFillDto(fill),
        stroke: stroke == null ? null : _toPathStrokeDto(stroke),
      ),
    ),
  );

  @override
  void beginNodeEdit(String layerId) {
    _beginGesture();
    _pendingNodeDrag = null;
    unawaited(_enqueue(() => _handle.beginNodeEdit(layerId: layerId)));
  }

  @override
  void updateNodeDrag(
    String layerId,
    int subpath,
    int node,
    String part,
    double x,
    double y,
  ) {
    _pendingNodeDrag = _PendingNodeDrag(layerId, subpath, node, part, x, y);
    if (_nodeDragDrainScheduled) return;
    _nodeDragDrainScheduled = true;
    unawaited(
      _enqueue(() async {
        try {
          while (_pendingNodeDrag != null && !_disposed) {
            final pending = _pendingNodeDrag!;
            _pendingNodeDrag = null;
            await _handle.updateNodeDrag(
              layerId: pending.layerId,
              subpath: pending.subpath,
              node: pending.node,
              part_: pending.part,
              x: pending.x,
              y: pending.y,
            );
            if (!_disposed) _liveSignal.emit();
          }
        } finally {
          _nodeDragDrainScheduled = false;
        }
      }),
    );
  }

  Future<void> _flushPendingNodeDrag() async {
    final pending = _pendingNodeDrag;
    _pendingNodeDrag = null;
    if (pending == null || _disposed) return;
    await _handle.updateNodeDrag(
      layerId: pending.layerId,
      subpath: pending.subpath,
      node: pending.node,
      part_: pending.part,
      x: pending.x,
      y: pending.y,
    );
  }

  @override
  void endNodeEdit() {
    _enqueueGestureEnd(() async {
      await _flushPendingNodeDrag();
      await _handle.endNodeEdit();
    });
  }

  @override
  void cancelNodeEdit() {
    _pendingNodeDrag = null;
    _enqueueGestureEnd(_handle.cancelNodeEdit);
  }

  @override
  void deleteNode(String layerId, int subpath, int node) => unawaited(
    _enqueue(
      () => _handle.deleteNode(layerId: layerId, subpath: subpath, node: node),
    ),
  );

  @override
  void insertNode(String layerId, int subpath, int node) => unawaited(
    _enqueue(
      () => _handle.insertNode(layerId: layerId, subpath: subpath, node: node),
    ),
  );

  @override
  void setNodeSmooth(String layerId, int subpath, int node) => unawaited(
    _enqueue(
      () =>
          _handle.setNodeSmooth(layerId: layerId, subpath: subpath, node: node),
    ),
  );

  @override
  void setNodePosition(
    String layerId,
    int subpath,
    int node,
    double x,
    double y,
  ) => unawaited(
    _enqueue(
      () => _handle.setNodePosition(
        layerId: layerId,
        subpath: subpath,
        node: node,
        x: x,
        y: y,
      ),
    ),
  );

  @override
  void roundNodeCorner(String layerId, int subpath, int node, double radius) =>
      unawaited(
        _enqueue(
          () => _handle.roundNodeCorner(
            layerId: layerId,
            subpath: subpath,
            node: node,
            radius: radius,
          ),
        ),
      );

  @override
  void booleanVectorLayers(String baseId, String otherId, String operation) =>
      unawaited(
        _enqueue(
          () => _handle.booleanVectorLayers(
            baseId: baseId,
            otherId: otherId,
            operation: operation,
          ),
        ),
      );

  @override
  void addTextLayer(TextData data) => unawaited(
    _enqueue(() => _handle.addTextLayer(data: _toTextDataDto(data))),
  );

  @override
  void updateTextLayer(String id, TextData data) => unawaited(
    _enqueue(() => _handle.updateTextLayer(id: id, data: _toTextDataDto(data))),
  );

  @override
  void convertTextToVector(String id) =>
      unawaited(_enqueue(() => _handle.convertTextToVector(id: id)));

  @override
  void tramerLayers(Iterable<String> ids) =>
      unawaited(_enqueue(() => _handle.tramerLayers(layerIds: ids.toList())));

  @override
  void addFillLayer(FillData fill, {VectorData? vectorMask, String? name}) =>
      unawaited(
        _enqueue(
          () => _handle.addFillLayer(
            fill: _toFillDto(fill),
            vectorMask: vectorMask == null
                ? null
                : _toVectorDataDto(vectorMask),
            name: name,
          ),
        ),
      );

  @override
  void setLayerFill(String layerId, FillData? fill) => unawaited(
    _enqueue(
      () => _handle.setLayerFill(
        layerId: layerId,
        fill: fill == null ? null : _toFillDto(fill),
      ),
    ),
  );

  @override
  void setLayerVectorMask(String layerId, VectorData? mask) => unawaited(
    _enqueue(
      () => _handle.setLayerVectorMask(
        layerId: layerId,
        vectorMask: mask == null ? null : _toVectorDataDto(mask),
      ),
    ),
  );

  @override
  void setLayerStyle(String id, LayerStyleData? style) => unawaited(
    _enqueue(
      () => _handle.setLayerStyle(
        id: id,
        style: style == null ? null : _toLayerStyleDto(style),
      ),
    ),
  );

  static ffi.Vec2Dto _toVec2Dto(VectorPointData point) =>
      ffi.Vec2Dto(x: point.x, y: point.y);

  static VectorPointData _fromVec2(ffi.Vec2Dto point) =>
      VectorPointData(point.x, point.y);

  static ffi.PathNodeDto _toPathNodeDto(PathNodeData node) => ffi.PathNodeDto(
    point: _toVec2Dto(node.point),
    inHandle: node.inHandle == null ? null : _toVec2Dto(node.inHandle!),
    outHandle: node.outHandle == null ? null : _toVec2Dto(node.outHandle!),
    smooth: node.smooth,
  );

  static PathNodeData _fromPathNode(ffi.PathNodeDto node) => PathNodeData(
    point: _fromVec2(node.point),
    inHandle: node.inHandle == null ? null : _fromVec2(node.inHandle!),
    outHandle: node.outHandle == null ? null : _fromVec2(node.outHandle!),
    smooth: node.smooth,
  );

  static ffi.VectorPathDto _toVectorPathDto(VectorPathData path) =>
      ffi.VectorPathDto(
        subpaths: [
          for (final subpath in path.subpaths)
            ffi.SubpathDto(
              nodes: [for (final node in subpath.nodes) _toPathNodeDto(node)],
              closed: subpath.closed,
            ),
        ],
      );

  static VectorPathData _fromVectorPath(ffi.VectorPathDto path) =>
      VectorPathData([
        for (final subpath in path.subpaths)
          SubpathData(
            nodes: [for (final node in subpath.nodes) _fromPathNode(node)],
            closed: subpath.closed,
          ),
      ]);

  static ffi.ShapeGeometryDto _toShapeGeometryDto(ShapeGeometryData shape) =>
      ffi.ShapeGeometryDto(
        kind: shape.kind,
        x: shape.x,
        y: shape.y,
        width: shape.width,
        height: shape.height,
        cornerRadius: shape.cornerRadius,
        sides: shape.sides,
        innerRatio: shape.innerRatio,
      );

  static ShapeGeometryData _fromShapeGeometry(ffi.ShapeGeometryDto shape) =>
      ShapeGeometryData(
        kind: shape.kind,
        x: shape.x,
        y: shape.y,
        width: shape.width,
        height: shape.height,
        cornerRadius: shape.cornerRadius,
        sides: shape.sides,
        innerRatio: shape.innerRatio,
      );

  static ffi.FillDto _toFillDto(FillData fill) {
    final stops = [
      for (final stop in fill.stops)
        ffi.GradientStopDto(
          offset: stop.offset,
          colorArgb: stop.colorArgb & 0xFFFFFFFF,
        ),
    ];
    switch (fill.kind) {
      case 'linear':
        return ffi.FillDto(
          kind: 'linear',
          start: _toVec2Dto(fill.start ?? const VectorPointData(0, 0)),
          end: _toVec2Dto(fill.end ?? const VectorPointData(0, 0)),
          radius: 0,
          stops: stops,
        );
      case 'radial':
        return ffi.FillDto(
          kind: 'radial',
          center: _toVec2Dto(fill.center ?? const VectorPointData(0, 0)),
          radius: fill.radius,
          stops: stops,
        );
      default:
        return ffi.FillDto(
          kind: 'solid',
          colorArgb: fill.colorArgb & 0xFFFFFFFF,
          radius: 0,
          stops: const [],
        );
    }
  }

  static FillData _fromFillDto(ffi.FillDto fill) {
    final stops = [
      for (final stop in fill.stops)
        GradientStopData(stop.offset, stop.colorArgb),
    ];
    switch (fill.kind) {
      case 'linear':
        return FillData.linear(
          start: _fromVec2(fill.start ?? const ffi.Vec2Dto(x: 0, y: 0)),
          end: _fromVec2(fill.end ?? const ffi.Vec2Dto(x: 0, y: 0)),
          stops: stops,
        );
      case 'radial':
        return FillData.radial(
          center: _fromVec2(fill.center ?? const ffi.Vec2Dto(x: 0, y: 0)),
          radius: fill.radius,
          stops: stops,
        );
      default:
        return FillData.solid(fill.colorArgb ?? 0xFF000000);
    }
  }

  static ffi.PathStrokeDto _toPathStrokeDto(PathStrokeData stroke) =>
      ffi.PathStrokeDto(
        colorArgb: stroke.colorArgb & 0xFFFFFFFF,
        width: stroke.width,
        cap: stroke.cap,
        join: stroke.join,
        dash: Float32List.fromList(stroke.dash),
        gradient: stroke.gradient == null ? null : _toFillDto(stroke.gradient!),
        opacity: stroke.opacity,
      );

  static PathStrokeData _fromPathStrokeDto(ffi.PathStrokeDto stroke) =>
      PathStrokeData(
        colorArgb: stroke.colorArgb,
        width: stroke.width,
        cap: stroke.cap,
        join: stroke.join,
        dash: stroke.dash.toList(growable: false),
        gradient: stroke.gradient == null
            ? null
            : _fromFillDto(stroke.gradient!),
        opacity: stroke.opacity,
      );

  static ffi.VectorDataDto _toVectorDataDto(VectorData data) =>
      ffi.VectorDataDto(
        shape: data.shape == null ? null : _toShapeGeometryDto(data.shape!),
        path: _toVectorPathDto(data.path),
        fill: data.fill == null ? null : _toFillDto(data.fill!),
        stroke: data.stroke == null ? null : _toPathStrokeDto(data.stroke!),
        fills: [for (final fill in data.fills) _toFillDto(fill)],
        strokes: [for (final stroke in data.strokes) _toPathStrokeDto(stroke)],
        fillRule: data.fillRule,
      );

  static VectorData _fromVectorData(ffi.VectorDataDto data) => VectorData(
    shape: data.shape == null ? null : _fromShapeGeometry(data.shape!),
    path: _fromVectorPath(data.path),
    fill: data.fill == null ? null : _fromFillDto(data.fill!),
    stroke: data.stroke == null ? null : _fromPathStrokeDto(data.stroke!),
    fills: [for (final fill in data.fills) _fromFillDto(fill)],
    strokes: [for (final stroke in data.strokes) _fromPathStrokeDto(stroke)],
    fillRule: data.fillRule,
  );

  static ffi.TextCharacterStyleDto _toTextCharacterStyleDto(
    TextCharacterStyleData style,
  ) => ffi.TextCharacterStyleDto(
    fontFamily: style.fontFamily,
    fontSize: style.fontSize,
    fontWeight: style.fontWeight,
    italic: style.italic,
    colorArgb: style.colorArgb & 0xFFFFFFFF,
    tracking: style.tracking,
    kerning: style.kerning,
    baselineShift: style.baselineShift,
    horizontalScale: style.horizontalScale,
    verticalScale: style.verticalScale,
    ligatures: style.ligatures,
    underline: style.underline,
    strikethrough: style.strikethrough,
  );

  static TextCharacterStyleData _fromTextCharacterStyleDto(
    ffi.TextCharacterStyleDto style,
  ) => TextCharacterStyleData(
    fontFamily: style.fontFamily,
    fontSize: style.fontSize,
    fontWeight: style.fontWeight,
    italic: style.italic,
    colorArgb: style.colorArgb,
    tracking: style.tracking,
    kerning: style.kerning,
    baselineShift: style.baselineShift,
    horizontalScale: style.horizontalScale,
    verticalScale: style.verticalScale,
    ligatures: style.ligatures,
    underline: style.underline,
    strikethrough: style.strikethrough,
  );

  static ffi.TextParagraphStyleDto _toTextParagraphStyleDto(
    TextParagraphStyleData style,
  ) => ffi.TextParagraphStyleDto(
    align: style.align,
    lineHeight: style.lineHeight,
    spaceBefore: style.spaceBefore,
    spaceAfter: style.spaceAfter,
    firstLineIndent: style.firstLineIndent,
    startIndent: style.startIndent,
    endIndent: style.endIndent,
    hyphenation: style.hyphenation,
    direction: style.direction,
  );

  static TextParagraphStyleData _fromTextParagraphStyleDto(
    ffi.TextParagraphStyleDto style,
  ) => TextParagraphStyleData(
    align: style.align,
    lineHeight: style.lineHeight,
    spaceBefore: style.spaceBefore,
    spaceAfter: style.spaceAfter,
    firstLineIndent: style.firstLineIndent,
    startIndent: style.startIndent,
    endIndent: style.endIndent,
    hyphenation: style.hyphenation,
    direction: style.direction,
  );

  static ffi.TextDataDto _toTextDataDto(TextData data) => ffi.TextDataDto(
    content: data.content,
    fontFamily: data.fontFamily,
    fontSize: data.fontSize,
    fontWeight: data.fontWeight,
    colorArgb: data.colorArgb & 0xFFFFFFFF,
    align: data.align,
    tracking: data.tracking,
    lineHeight: data.lineHeight,
    ligatures: data.ligatures,
    x: data.x,
    y: data.y,
    boxWidth: data.boxWidth,
    boxHeight: data.boxHeight,
    overflow: data.overflow,
    italic: data.italic,
    kerning: data.kerning,
    baselineShift: data.baselineShift,
    horizontalScale: data.horizontalScale,
    verticalScale: data.verticalScale,
    underline: data.underline,
    strikethrough: data.strikethrough,
    spaceBefore: data.spaceBefore,
    spaceAfter: data.spaceAfter,
    firstLineIndent: data.firstLineIndent,
    startIndent: data.startIndent,
    endIndent: data.endIndent,
    hyphenation: data.hyphenation,
    direction: data.direction,
    origin: data.origin,
    pointOrigin: data.pointOrigin == null
        ? null
        : ffi.Vec2Dto(x: data.pointOrigin!.x, y: data.pointOrigin!.y),
    characterRuns: [
      for (final run in data.characterRuns)
        ffi.TextCharacterStyleRunDto(
          range: ffi.TextRangeDto(
            start: run.range.start,
            length: run.range.length,
          ),
          style: _toTextCharacterStyleDto(run.style),
        ),
    ],
    paragraphRuns: [
      for (final run in data.paragraphRuns)
        ffi.TextParagraphStyleRunDto(
          range: ffi.TextRangeDto(
            start: run.range.start,
            length: run.range.length,
          ),
          style: _toTextParagraphStyleDto(run.style),
        ),
    ],
    pathLayerId: data.pathLayerId,
    pathOffset: data.pathOffset,
    pathFlip: data.pathFlip,
    pathSpacing: data.pathSpacing,
  );

  static TextData _fromTextData(ffi.TextDataDto data) => TextData(
    content: data.content,
    fontFamily: data.fontFamily,
    fontSize: data.fontSize,
    fontWeight: data.fontWeight,
    colorArgb: data.colorArgb,
    align: data.align,
    tracking: data.tracking,
    lineHeight: data.lineHeight,
    ligatures: data.ligatures,
    x: data.x,
    y: data.y,
    boxWidth: data.boxWidth,
    boxHeight: data.boxHeight,
    overflow: data.overflow,
    italic: data.italic,
    kerning: data.kerning,
    baselineShift: data.baselineShift,
    horizontalScale: data.horizontalScale,
    verticalScale: data.verticalScale,
    underline: data.underline,
    strikethrough: data.strikethrough,
    spaceBefore: data.spaceBefore,
    spaceAfter: data.spaceAfter,
    firstLineIndent: data.firstLineIndent,
    startIndent: data.startIndent,
    endIndent: data.endIndent,
    hyphenation: data.hyphenation,
    direction: data.direction,
    origin: data.origin,
    pointOrigin: data.pointOrigin == null
        ? null
        : TextPointData(data.pointOrigin!.x, data.pointOrigin!.y),
    characterRuns: [
      for (final run in data.characterRuns)
        TextCharacterRunData(
          range: TextRangeData(
            start: run.range.start,
            length: run.range.length,
          ),
          style: _fromTextCharacterStyleDto(run.style),
        ),
    ],
    paragraphRuns: [
      for (final run in data.paragraphRuns)
        TextParagraphRunData(
          range: TextRangeData(
            start: run.range.start,
            length: run.range.length,
          ),
          style: _fromTextParagraphStyleDto(run.style),
        ),
    ],
    pathLayerId: data.pathLayerId,
    pathOffset: data.pathOffset,
    pathFlip: data.pathFlip,
    pathSpacing: data.pathSpacing,
  );

  static ffi.DropShadowDto _toDropShadowDto(DropShadowData shadow) =>
      ffi.DropShadowDto(
        colorArgb: shadow.colorArgb & 0xFFFFFFFF,
        offsetX: shadow.offsetX,
        offsetY: shadow.offsetY,
        blur: shadow.blur,
        spread: shadow.spread,
      );

  static DropShadowData _fromDropShadowDto(ffi.DropShadowDto shadow) =>
      DropShadowData(
        colorArgb: shadow.colorArgb,
        offsetX: shadow.offsetX,
        offsetY: shadow.offsetY,
        blur: shadow.blur,
        spread: shadow.spread,
      );

  static ffi.InnerShadowDto _toInnerShadowDto(InnerShadowData shadow) =>
      ffi.InnerShadowDto(
        colorArgb: shadow.colorArgb & 0xFFFFFFFF,
        offsetX: shadow.offsetX,
        offsetY: shadow.offsetY,
        blur: shadow.blur,
        spread: shadow.spread,
      );

  static InnerShadowData _fromInnerShadowDto(ffi.InnerShadowDto shadow) =>
      InnerShadowData(
        colorArgb: shadow.colorArgb,
        offsetX: shadow.offsetX,
        offsetY: shadow.offsetY,
        blur: shadow.blur,
        spread: shadow.spread,
      );

  static ffi.GlowDto _toGlowDto(GlowData glow) => ffi.GlowDto(
    colorArgb: glow.colorArgb & 0xFFFFFFFF,
    blur: glow.blur,
    spread: glow.spread,
  );

  static GlowData _fromGlowDto(ffi.GlowDto glow) =>
      GlowData(colorArgb: glow.colorArgb, blur: glow.blur, spread: glow.spread);

  static ffi.BevelDto _toBevelDto(BevelData bevel) => ffi.BevelDto(
    size: bevel.size,
    angleDegrees: bevel.angleDegrees,
    altitude: bevel.altitude,
    soften: bevel.soften,
    highlightColorArgb: bevel.highlightColorArgb & 0xFFFFFFFF,
    shadowColorArgb: bevel.shadowColorArgb & 0xFFFFFFFF,
  );

  static BevelData _fromBevelDto(ffi.BevelDto bevel) => BevelData(
    size: bevel.size,
    angleDegrees: bevel.angleDegrees,
    altitude: bevel.altitude,
    soften: bevel.soften,
    highlightColorArgb: bevel.highlightColorArgb,
    shadowColorArgb: bevel.shadowColorArgb,
  );

  static ffi.SatinDto _toSatinDto(SatinData satin) => ffi.SatinDto(
    colorArgb: satin.colorArgb & 0xFFFFFFFF,
    angleDegrees: satin.angleDegrees,
    distance: satin.distance,
    size: satin.size,
    blur: satin.blur,
  );

  static SatinData _fromSatinDto(ffi.SatinDto satin) => SatinData(
    colorArgb: satin.colorArgb,
    angleDegrees: satin.angleDegrees,
    distance: satin.distance,
    size: satin.size,
    blur: satin.blur,
  );

  static ffi.StyleStrokeDto _toStyleStrokeDto(StyleStrokeData stroke) =>
      ffi.StyleStrokeDto(
        colorArgb: stroke.colorArgb & 0xFFFFFFFF,
        width: stroke.width,
        position: stroke.position,
      );

  static StyleStrokeData _fromStyleStrokeDto(ffi.StyleStrokeDto stroke) =>
      StyleStrokeData(
        colorArgb: stroke.colorArgb,
        width: stroke.width,
        position: stroke.position,
      );

  static ffi.LayerStyleDto _toLayerStyleDto(
    LayerStyleData style,
  ) => ffi.LayerStyleDto(
    stroke: style.stroke == null ? null : _toStyleStrokeDto(style.stroke!),
    strokes: [for (final stroke in style.strokes) _toStyleStrokeDto(stroke)],
    shadows: [for (final shadow in style.shadows) _toDropShadowDto(shadow)],
    fill: style.fill == null ? null : _toFillDto(style.fill!),
    innerShadows: [
      for (final shadow in style.innerShadows) _toInnerShadowDto(shadow),
    ],
    outerGlow: style.outerGlow == null ? null : _toGlowDto(style.outerGlow!),
    innerGlow: style.innerGlow == null ? null : _toGlowDto(style.innerGlow!),
    bevel: style.bevel == null ? null : _toBevelDto(style.bevel!),
    satin: style.satin == null ? null : _toSatinDto(style.satin!),
  );

  static LayerStyleData _fromLayerStyle(
    ffi.LayerStyleDto style,
  ) => LayerStyleData(
    stroke: style.stroke == null ? null : _fromStyleStrokeDto(style.stroke!),
    strokes: [for (final stroke in style.strokes) _fromStyleStrokeDto(stroke)],
    shadows: [for (final shadow in style.shadows) _fromDropShadowDto(shadow)],
    fill: style.fill == null ? null : _fromFillDto(style.fill!),
    innerShadows: [
      for (final shadow in style.innerShadows) _fromInnerShadowDto(shadow),
    ],
    outerGlow: style.outerGlow == null ? null : _fromGlowDto(style.outerGlow!),
    innerGlow: style.innerGlow == null ? null : _fromGlowDto(style.innerGlow!),
    bevel: style.bevel == null ? null : _fromBevelDto(style.bevel!),
    satin: style.satin == null ? null : _fromSatinDto(style.satin!),
  );

  // --- descripteurs -------------------------------------------------------

  @override
  num numberValue(String ownerId, ControlSpec control) {
    final value = _view.numberOverrides[(ownerId, control.id)];
    if (value != null) return value;
    return control.defaultValue;
  }

  @override
  String choiceValue(String ownerId, ControlSpec control) {
    final value = _view.choiceOverrides[(ownerId, control.id)];
    if (value != null) return value;
    return control.defaultChoice;
  }

  @override
  void setNumber(String ownerId, String controlId, num value) {
    if (controlId == 'fill') {
      if (ownerId == 'tool:shape') {
        final hadGradient = shapeFillGradient != null;
        clearShapeFillGradient();
        if (hadGradient) notifyListeners();
      } else if (ownerId == 'tool:pen') {
        final hadGradient = penFillGradient != null;
        clearPenFillGradient();
        if (hadGradient) notifyListeners();
      }
    }
    if (controlId == 'stroke') {
      if (ownerId == 'tool:shape') {
        final hadGradient = shapeStrokeGradient != null;
        clearShapeStrokeGradient();
        if (hadGradient) notifyListeners();
      } else if (ownerId == 'tool:pen') {
        final hadGradient = penStrokeGradient != null;
        clearPenStrokeGradient();
        if (hadGradient) notifyListeners();
      }
    }
    unawaited(
      _enqueue(
        () => _handle.setNumber(
          ownerId: ownerId,
          controlId: controlId,
          value: value.toDouble(),
        ),
      ),
    );
    if (controlId == 'strokeWidth') {
      final width = value.toDouble();
      if (width > 0 && ownerId == 'tool:shape' && shapeStrokeGradient != null) {
        applyShapeStrokeGradientWithWidth(width);
      } else if (width > 0 &&
          ownerId == 'tool:pen' &&
          penStrokeGradient != null) {
        applyPenStrokeGradientWithWidth(width);
      }
    }
  }

  @override
  void setChoice(String ownerId, String controlId, String value) => unawaited(
    _enqueue(
      () => _handle.setChoice(
        ownerId: ownerId,
        controlId: controlId,
        value: value,
      ),
    ),
  );

  @override
  void resetOwner(String ownerId) =>
      unawaited(_enqueue(() => _handle.resetOwner(ownerId: ownerId)));

  @override
  void setControls(
    String ownerId, {
    Map<String, num> numbers = const {},
    Map<String, String> choices = const {},
    Iterable<String> remove = const [],
  }) => unawaited(
    _enqueue(
      () => _handle.setControls(
        ownerId: ownerId,
        numbers: [
          for (final entry in numbers.entries)
            ffi.ControlNumberDto(
              controlId: entry.key,
              value: entry.value.toDouble(),
            ),
        ],
        choices: [
          for (final entry in choices.entries)
            ffi.ControlChoiceDto(controlId: entry.key, value: entry.value),
        ],
        remove: remove.toList(growable: false),
      ),
    ),
  );

  @override
  void removeControl(String ownerId, String controlId) =>
      setControls(ownerId, remove: [controlId]);

  // --- réglages appliqués -------------------------------------------------

  @override
  List<AppliedAdjustment> get appliedAdjustments => _view.appliedAdjustments;

  static AdjustmentSpec _specFor(ffi.AdjustmentInfoDto info) {
    for (final spec in catalog.adjustments) {
      if (spec.id == info.id) return spec;
    }
    return AdjustmentSpec(
      id: info.id,
      name: info.name,
      category: info.category,
      controls: const [],
      summary: info.summary,
    );
  }

  @override
  void applyAdjustment(AdjustmentSpec spec) => unawaited(
    _enqueue(
      () => _handle.applyAdjustment(
        info: ffi.AdjustmentInfoDto(
          id: spec.id,
          name: spec.name,
          category: spec.category,
          summary: spec.summary,
        ),
      ),
    ),
  );

  @override
  void removeAdjustment(String instanceId) => unawaited(
    _enqueue(() => _handle.removeAdjustment(instanceId: instanceId)),
  );

  @override
  void toggleAdjustment(String instanceId) => unawaited(
    _enqueue(() => _handle.toggleAdjustment(instanceId: instanceId)),
  );

  @override
  void applyAdjustmentWithControls(
    AdjustmentSpec spec, {
    Map<String, num> numbers = const {},
    Map<String, String> choices = const {},
  }) => unawaited(
    _enqueue(
      () => _handle.applyAdjustmentWithControls(
        info: ffi.AdjustmentInfoDto(
          id: spec.id,
          name: spec.name,
          category: spec.category,
          summary: spec.summary,
        ),
        numbers: [
          for (final entry in numbers.entries)
            ffi.ControlNumberDto(
              controlId: entry.key,
              value: entry.value.toDouble(),
            ),
        ],
        choices: [
          for (final entry in choices.entries)
            ffi.ControlChoiceDto(controlId: entry.key, value: entry.value),
        ],
      ),
    ),
  );

  @override
  bool get previewBypass => _snapshot.previewBypass;

  @override
  void setPreviewBypass(bool enabled) =>
      unawaited(_enqueue(() => _handle.setPreviewBypass(enabled: enabled)));

  @override
  void setDocumentProfile(String profile) =>
      unawaited(_enqueue(() => _handle.setDocumentProfile(profile: profile)));

  @override
  Future<HistogramData?> computeHistogram() => _enqueueResult<HistogramData?>(
    () async {
      final histogram = await _handle.requestHistogram();
      return HistogramData(
        red: histogram.red.toList(growable: false),
        green: histogram.green.toList(growable: false),
        blue: histogram.blue.toList(growable: false),
        luma: histogram.luma.toList(growable: false),
      );
    },
    fallback: null,
    actionLabel: 'Histogramme',
  );

  // --- historique ---------------------------------------------------------

  /// Résout les icônes M7 absentes de la table de base sans modifier
  /// `session_icons.dart` (hors périmètre de ce lot).
  static IconData _historyIcon(String name) => switch (name) {
    'timeline' => Icons.timeline,
    'join_full' => Icons.join_full,
    'gesture' => Icons.gesture,
    'title' => Icons.title,
    'zoom_in' => Icons.zoom_in,
    _ => iconFromName(name),
  };

  @override
  List<HistoryEntry> get history => _view.history;

  @override
  int get historyIndex => _snapshot.historyIndex.toInt();
  @override
  bool get canUndo => _snapshot.canUndo;
  @override
  bool get canRedo => _snapshot.canRedo;

  @override
  void undo() => unawaited(_enqueue(_handle.undo));
  @override
  void redo() => unawaited(_enqueue(_handle.redo));

  @override
  void jumpHistory(int index) =>
      unawaited(_enqueue(() => _handle.jumpHistory(index: index)));

  @override
  void pushHistory(String label, IconData icon) => unawaited(
    _enqueue(() => _handle.pushHistory(label: label, icon: iconName(icon))),
  );

  // --- export -------------------------------------------------------------

  ffi.ExportSettingsDto _exportSettingsDto(ExportSettings settings) =>
      ffi.ExportSettingsDto(
        format: settings.format,
        quality: settings.quality,
        scale: settings.scale,
        profile: settings.profile,
        keepMetadata: settings.keepMetadata,
        transparent: settings.transparent,
      );

  @override
  Future<ExportArtifact?> exportDocumentFile(ExportSettings settings) =>
      _enqueueResult<ExportArtifact?>(
        () async {
          final file = await _handle.exportDocumentBytes(
            settings: _exportSettingsDto(settings),
          );
          return ExportArtifact(
            bytes: Uint8List.fromList(file.bytes),
            fileName: file.fileName,
            mimeType: file.mimeType,
            message: file.message,
            width: file.width,
            height: file.height,
            warnings: file.warnings,
          );
        },
        fallback: null,
        actionLabel: 'Export',
      );

  @override
  Future<Uint8List?> saveNativeDocument() => _enqueueResult<Uint8List?>(
    () async {
      final bytes = await _handle.saveNativeDocument();
      // Un enregistrement explicite réussi clôt le journal d'autosave :
      // une reprise ultérieure ne doit pas restaurer un état antérieur.
      await _handle.resetAutosave();
      return Uint8List.fromList(bytes);
    },
    fallback: null,
    actionLabel: 'Enregistrement',
  );

  void _syncSnapshot() {
    if (_disposed) return;
    _adoptLatestSnapshot();
  }

  @override
  PsdImportReport? get lastImportReport => _lastImportReport;

  PsdImportReport _mapPsdImportReport(ffi.PsdImportReportDto dto) =>
      PsdImportReport(
        fileName: dto.fileName,
        version: dto.version,
        width: dto.width,
        height: dto.height,
        bitDepth: dto.bitDepth,
        colorMode: dto.colorMode,
        layersRead: dto.layersRead,
        groupsRead: dto.groupsRead,
        compositeUsed: dto.compositeUsed,
        issues: [
          for (final issue in dto.issues)
            PsdImportIssue(
              feature: issue.feature,
              layerName: issue.layerName,
              action: issue.action,
              message: issue.message,
              severity: issue.severity,
            ),
        ],
        policy: dto.policy,
        destructiveAllowed: dto.destructiveAllowed,
        sourceIntact: dto.sourceIntact,
      );

  @override
  Future<bool> openDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
    bool allowPsdDestructive = true,
  }) => _enqueueResult<bool>(
    () async {
      await _handle.openDocumentBytesWithImportPolicy(
        bytes: bytes,
        fileName: name,
        policy: 'visual',
        allowDestructive: allowPsdDestructive,
      );
      _syncSnapshot();
      final report = _handle.lastImportReport();
      _lastImportReport = report == null ? null : _mapPsdImportReport(report);
      return true;
    },
    fallback: false,
    actionLabel: 'Ouverture',
  );

  @override
  Future<PsdImportReport?> inspectPsdImport(
    Uint8List bytes, {
    required String name,
    String policy = 'visual',
  }) => _enqueueResult<PsdImportReport?>(
    () async {
      final dto = await _handle.inspectPsdDocument(
        bytes: bytes,
        fileName: name,
        policy: policy,
      );
      return _mapPsdImportReport(dto);
    },
    fallback: null,
    actionLabel: 'Inspection PSD',
  );

  @override
  Future<PsdImportReport?> importPsdDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
    String policy = 'visual',
    bool allowDestructive = false,
  }) => _enqueueResult<PsdImportReport?>(
    () async {
      final dto = await _handle.importPsdDocument(
        bytes: bytes,
        fileName: name,
        policy: policy,
        allowDestructive: allowDestructive,
      );
      _syncSnapshot();
      final report = _mapPsdImportReport(dto);
      _lastImportReport = report;
      return report;
    },
    fallback: null,
    actionLabel: 'Import PSD',
  );

  @override
  Future<bool> importLayerBytes(Uint8List bytes, {required String name}) =>
      _enqueueResult<bool>(
        () async {
          await _handle.importLayer(bytes: bytes, fileName: name);
          _syncSnapshot();
          return true;
        },
        fallback: false,
        actionLabel: 'Import',
      );

  @override
  Future<void> configureStorage(String directory) async {
    await _enqueue(() => _handle.setStorageDir(directory: directory));
    _syncSnapshot();
  }

  @override
  Future<bool> recoverAutosave() => _enqueueResult<bool>(
    () async {
      final recovered = await _handle.recoverAutosave();
      if (recovered) _syncSnapshot();
      return recovered;
    },
    fallback: false,
    actionLabel: 'Autosave',
  );

  /// Force l'écriture de l'instantané d'autosave en attente (tests, arrêt
  /// explicite). Les commandes ordinaires ne paient jamais l'encodage WAL.
  Future<void> flushAutosave() => _enqueue(() => _handle.flushAutosave());

  // --- préférences --------------------------------------------------------

  ffi.PreferencesDto get _preferences => _snapshot.preferences;

  @override
  bool get autosave => _preferences.autosave;
  @override
  int get autosaveSeconds => _preferences.autosaveSeconds;
  @override
  int get undoDepth => _snapshot.undoDepth;
  @override
  String get language => _preferences.language;
  @override
  String get themeName => _preferences.themeName;
  @override
  String get interpolation => _preferences.interpolation;
  @override
  bool get brushCursor => _preferences.brushCursor;
  @override
  String get toolRailSide => _preferences.toolRailSide;
  @override
  bool get compactPanels => _preferences.compactPanels;

  @override
  void setAutosave(bool value) =>
      unawaited(_enqueue(() => _handle.setAutosave(value: value)));

  @override
  void setAutosaveSeconds(int seconds) =>
      unawaited(_enqueue(() => _handle.setAutosaveSeconds(seconds: seconds)));

  @override
  void setUndoDepth(int depth) =>
      unawaited(_enqueue(() => _handle.setUndoDepth(depth: depth)));

  @override
  void setLanguage(String language) =>
      unawaited(_enqueue(() => _handle.setLanguage(value: language)));

  @override
  void setThemeName(String themeName) =>
      unawaited(_enqueue(() => _handle.setThemeName(value: themeName)));

  @override
  void setInterpolation(String value) =>
      unawaited(_enqueue(() => _handle.setInterpolation(value: value)));

  @override
  void setBrushCursor(bool value) =>
      unawaited(_enqueue(() => _handle.setBrushCursor(value: value)));

  @override
  void setToolRailSide(String side) =>
      unawaited(_enqueue(() => _handle.setToolRailSide(value: side)));

  @override
  void setCompactPanels(bool value) =>
      unawaited(_enqueue(() => _handle.setCompactPanels(value: value)));

  // --- canevas ------------------------------------------------------------

  @override
  CanvasFrame? get canvasFrame => _frame;

  @override
  Future<bool> attachViewportSurface({
    required int surfaceId,
    required int width,
    required int height,
  }) async {
    // Flutter attribue le premier identifiant de texture à 0 : seul un
    // identifiant négatif est invalide.
    if (_disposed || surfaceId < 0 || width <= 0 || height <= 0) {
      _viewportSurfaceAttached = false;
      final error = StateError(
        'Surface viewport invalide (surfaceId=$surfaceId, ${width}x$height)',
      );
      _lastError = error;
      debugPrint('Attachement surface zéro-copie refusé : $error');
      return false;
    }
    try {
      final attached = await _handle.attachViewportSurface(
        surfaceId: BigInt.from(surfaceId),
        width: width,
        height: height,
      );
      _viewportSurfaceAttached = attached;
      if (!attached) {
        final error = StateError(
          'Attachement surface zéro-copie refusé par le cœur '
          '(surfaceId=$surfaceId, ${width}x$height)',
        );
        _lastError = error;
        debugPrint('$error');
      }
      return attached;
    } catch (error) {
      _lastError = error;
      _viewportSurfaceAttached = false;
      debugPrint(
        'Attachement surface zéro-copie échoué '
        '(surfaceId=$surfaceId) : ${_describeError(error)}',
      );
      return false;
    }
  }

  @override
  Future<bool> resizeViewportSurface({
    required int width,
    required int height,
  }) async {
    if (_disposed || !_viewportSurfaceAttached || width <= 0 || height <= 0) {
      return false;
    }
    try {
      final resized = await _handle.resizeViewportSurface(
        width: width,
        height: height,
      );
      if (!resized) {
        final error = StateError(
          'Redimensionnement surface zéro-copie refusé (${width}x$height)',
        );
        _lastError = error;
        debugPrint('$error');
      }
      return resized;
    } catch (error) {
      _lastError = error;
      debugPrint(
        'Redimensionnement surface zéro-copie échoué : ${_describeError(error)}',
      );
      return false;
    }
  }

  @override
  Future<void> detachViewportSurface() async {
    _viewportSurfaceAttached = false;
    if (_disposed) return;
    try {
      await _handle.detachViewportSurface();
    } catch (error) {
      _lastError = error;
      debugPrint(
        'Détachement surface zéro-copie échoué : ${_describeError(error)}',
      );
    }
  }

  @override
  Future<bool> presentViewport(CanvasViewportRequest request) async {
    if (_disposed || !_viewportSurfaceAttached) {
      final error = StateError(
        'Présentation directe impossible : aucune surface zéro-copie attachée',
      );
      _lastError = error;
      if (requiresDirectViewport) debugPrint('$error');
      return false;
    }
    try {
      final dto = ffi.ViewportRequestDto(
        x: request.x,
        y: request.y,
        width: request.width,
        height: request.height,
        outWidth: request.outWidth,
        outHeight: request.outHeight,
      );
      final signal = await _handle.presentViewport(request: dto);
      if (!signal.presented) {
        final reason = signal.fallbackReason ?? 'raison inconnue';
        final error = StateError('Présentation directe refusée : $reason');
        _lastError = error;
        debugPrint('Présentation zéro-copie refusée : $reason');
      }
      return signal.presented;
    } catch (error) {
      _lastError = error;
      debugPrint('Présentation zéro-copie échouée : ${_describeError(error)}');
      return false;
    }
  }

  /// Demande une frame du viewport au cœur.
  ///
  /// La demande passe par la même file que les commandes : la frame reflète
  /// toujours l'état laissé par les commandes précédentes. Les réponses plus
  /// anciennes que la frame courante sont ignorées et [notifyListeners] n'est
  /// appelé que si les pixels ont réellement changé. Une erreur de rendu est
  /// avalée : l'édition continue avec la frame précédente.
  @override
  Future<void> requestViewport(CanvasViewportRequest request) {
    // Mode strict Android : le readback CPU est interdit, même en secours.
    if (requiresDirectViewport) {
      final error = StateError(
        'Repli readback désactivé en mode GPU zéro-copie',
      );
      _lastError = error;
      debugPrint('$error');
      return Future<void>.error(error);
    }
    // Les frames ne passent pas par la file des commandes : une frame lente ne
    // doit jamais retarder les échantillons de pinceau suivants. Une seule
    // requête est en vol ; les suivantes sont coalescées sur la plus récente
    // (latest-wins) sans accumuler de file ni de timer.
    _pendingViewportRequest = request;
    if (_viewportInFlight) {
      _viewportRequestsCoalesced++;
      return Future<void>.value();
    }
    _viewportInFlight = true;
    return _drainViewportRequests();
  }

  Future<void> _drainViewportRequests() async {
    try {
      while (!_disposed && _pendingViewportRequest != null) {
        final request = _pendingViewportRequest!;
        _pendingViewportRequest = null;
        _viewportRequestsDispatched++;
        try {
          final frame = await _fetchViewportFrame(request);
          if (_disposed) return;
          final revision = frame.revision.toInt();
          final current = _frame;
          if (current != null && revision < current.revision) continue;
          final region = frame.region;
          // Le buffer FRB est déjà un Uint8List : aucune copie supplémentaire.
          final Uint8List pixels = frame.pixels;
          final Rect? updatedRegion = region == null
              ? null
              : Rect.fromLTWH(
                  region.x.toDouble(),
                  region.y.toDouble(),
                  region.width.toDouble(),
                  region.height.toDouble(),
                );
          final canvasFrame = CanvasFrame(
            width: frame.width,
            height: frame.height,
            pixels: pixels,
            revision: revision,
            viewport: request,
            updatedRegion: updatedRegion,
          );
          markFramePremultiplied(canvasFrame, frame.premultiplied);
          // Comparaison bon marché : la révision de contenu et les métadonnées
          // de transport suffisent à reconnaître une frame déjà publiée.
          if (current != null && sameCanvasFrame(canvasFrame, current)) {
            continue;
          }
          _frame = canvasFrame;
          _frameSignal.emit();
        } catch (error) {
          _lastError = error;
        }
      }
    } finally {
      _viewportInFlight = false;
      // Une requête a pu être déposée entre la condition et la remise à zéro.
      if (!_disposed && _pendingViewportRequest != null) {
        _viewportInFlight = true;
        unawaited(_drainViewportRequests());
      }
    }
  }

  /// Demande une frame, en redemandant une frame complète si le cœur renvoie
  /// une mise à jour partielle sans base compatible côté Dart.
  Future<ffi.FrameDto> _fetchViewportFrame(
    CanvasViewportRequest request,
  ) async {
    final dto = ffi.ViewportRequestDto(
      x: request.x,
      y: request.y,
      width: request.width,
      height: request.height,
      outWidth: request.outWidth,
      outHeight: request.outHeight,
    );
    for (var attempt = 0; attempt < 3; attempt++) {
      final frame = await _handle.requestViewport(request: dto);
      final region = frame.region;
      if (region == null) return frame;
      final current = _frame;
      if (current != null &&
          current.width == frame.width &&
          current.height == frame.height &&
          current.viewport == request &&
          isFramePremultiplied(current) == frame.premultiplied &&
          _regionFits(frame, region)) {
        return frame;
      }
      // La zone sale du cœur a été consommée : la requête suivante produit
      // une frame complète.
    }
    throw StateError('Frame partielle sans base compatible');
  }

  static bool _regionFits(ffi.FrameDto frame, ffi.RectDto region) {
    if (region.x < 0 ||
        region.y < 0 ||
        region.width <= 0 ||
        region.height <= 0 ||
        region.x + region.width > frame.width ||
        region.y + region.height > frame.height) {
      return false;
    }
    return frame.pixels.length == region.width * region.height * 4;
  }

  // --- outils M4 ----------------------------------------------------------

  @override
  int get contentRevision =>
      _liveStrokeRevision ?? _snapshot.renderRevision.toInt();

  void _bumpLiveStrokeRevision() {
    final current = _liveStrokeRevision ?? _snapshot.renderRevision.toInt();
    _liveStrokeRevision = current + 1;
  }

  @override
  SelectionSummary? get selection => _view.selection;

  @override
  CropState? get crop => _view.crop;

  static List<ffi.PointDto> _points(List<CanvasPoint> points) => [
    for (final point in points) ffi.PointDto(x: point.x, y: point.y),
  ];

  @override
  void selectRectangle({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) => unawaited(
    _enqueue(
      () => _handle.selectRectangle(
        x: x.round(),
        y: y.round(),
        width: width.round(),
        height: height.round(),
        feather: feather,
        mode: mode,
        antialias: antialias,
      ),
    ),
  );

  @override
  void selectEllipse({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) => unawaited(
    _enqueue(
      () => _handle.selectEllipse(
        x: x.round(),
        y: y.round(),
        width: width.round(),
        height: height.round(),
        feather: feather,
        mode: mode,
        antialias: antialias,
      ),
    ),
  );

  @override
  void selectLasso({
    required List<CanvasPoint> points,
    double smooth = 0,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) => unawaited(
    _enqueue(
      () => _handle.selectLasso(
        points: _points(points),
        smooth: smooth,
        feather: feather,
        mode: mode,
        antialias: antialias,
      ),
    ),
  );

  @override
  void selectPolygon({
    required List<CanvasPoint> points,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) => unawaited(
    _enqueue(
      () => _handle.selectPolygon(
        points: _points(points),
        feather: feather,
        mode: mode,
        antialias: antialias,
      ),
    ),
  );

  @override
  void magicWand({
    required double x,
    required double y,
    double tolerance = 15,
    bool contiguous = true,
    bool sampleAll = false,
    double feather = 0,
    String mode = 'Nouveau',
  }) => unawaited(
    _enqueue(
      () => _handle.magicWand(
        x: x.round(),
        y: y.round(),
        tolerance: tolerance,
        contiguous: contiguous,
        sampleAll: sampleAll,
        feather: feather,
        mode: mode,
      ),
    ),
  );

  @override
  void colorRangeSelect({
    required double x,
    required double y,
    double range = 30,
    double smoothness = 20,
    bool sampleAll = false,
    String mode = 'Nouveau',
  }) => unawaited(
    _enqueue(
      () => _handle.colorRangeSelect(
        x: x.round(),
        y: y.round(),
        range: range,
        smoothness: smoothness,
        sampleAll: sampleAll,
        mode: mode,
      ),
    ),
  );

  @override
  void beginColorSelection({
    required double x,
    required double y,
    double tolerance = 0,
    String mode = 'Nouveau',
  }) {
    _pendingColorSelectionTolerance = null;
    unawaited(
      _enqueue(
        () => _handle.beginColorSelection(
          x: x.round(),
          y: y.round(),
          tolerance: tolerance,
          mode: mode,
        ),
      ),
    );
  }

  @override
  void updateColorSelection(double tolerance) {
    _pendingColorSelectionTolerance = tolerance;
    if (_colorSelectionDrainScheduled) return;
    _colorSelectionDrainScheduled = true;
    unawaited(
      _enqueue(() async {
        try {
          while (_pendingColorSelectionTolerance != null && !_disposed) {
            final value = _pendingColorSelectionTolerance!;
            _pendingColorSelectionTolerance = null;
            await _handle.updateColorSelection(tolerance: value);
          }
        } finally {
          _colorSelectionDrainScheduled = false;
        }
      }),
    );
  }

  @override
  void endColorSelection(double tolerance) {
    _pendingColorSelectionTolerance = null;
    unawaited(_enqueue(() => _handle.endColorSelection(tolerance: tolerance)));
  }

  @override
  void cancelColorSelection() {
    _pendingColorSelectionTolerance = null;
    unawaited(_enqueue(_handle.cancelColorSelection));
  }

  @override
  void invertSelection() => unawaited(_enqueue(_handle.invertSelection));

  @override
  void featherSelection(double radius) =>
      unawaited(_enqueue(() => _handle.featherSelection(radius: radius)));

  @override
  void growSelection(int radius) =>
      unawaited(_enqueue(() => _handle.growSelection(radius: radius)));

  @override
  void shrinkSelection(int radius) =>
      unawaited(_enqueue(() => _handle.shrinkSelection(radius: radius)));

  @override
  void clearSelection() => unawaited(_enqueue(_handle.clearSelection));

  @override
  void maskFromSelection(String layerId) =>
      unawaited(_enqueue(() => _handle.maskFromSelection(layerId: layerId)));

  @override
  void addEffect(String layerId, String effectId) => unawaited(
    _enqueue(() => _handle.addEffect(layerId: layerId, effectId: effectId)),
  );

  @override
  void removeEffect(String layerId, String instanceId) => unawaited(
    _enqueue(
      () => _handle.removeEffect(layerId: layerId, instanceId: instanceId),
    ),
  );

  @override
  void toggleEffect(String layerId, String instanceId) => unawaited(
    _enqueue(
      () => _handle.toggleEffect(layerId: layerId, instanceId: instanceId),
    ),
  );

  @override
  void moveEffect(String layerId, String instanceId, int delta) => unawaited(
    _enqueue(
      () => _handle.moveEffect(
        layerId: layerId,
        instanceId: instanceId,
        delta: delta,
      ),
    ),
  );

  @override
  void rasterizeEffects(String layerId) =>
      unawaited(_enqueue(() => _handle.rasterizeEffects(layerId: layerId)));

  @override
  void beginStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {
    _pendingStrokeSamples.clear();
    _liveStrokeRevision = _snapshot.renderRevision.toInt();
    _beginGesture();
    unawaited(
      _enqueue(() async {
        await _handle.beginStroke(
          x: x,
          y: y,
          pressure: pressure,
          tiltX: tiltX,
          tiltY: tiltY,
        );
        if (_disposed) return;
        _bumpLiveStrokeRevision();
        _liveSignal.emit();
      }),
    );
  }

  @override
  void updateStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {
    _pendingStrokeSamples.add(
      _PendingStrokeSample(x, y, pressure, tiltX, tiltY),
    );
    if (_strokeDrainScheduled) return;
    _strokeDrainScheduled = true;
    unawaited(
      _enqueue(() async {
        try {
          while (_pendingStrokeSamples.isNotEmpty && !_disposed) {
            final sample = _pendingStrokeSamples.removeAt(0);
            await _handle.updateStroke(
              x: sample.x,
              y: sample.y,
              pressure: sample.pressure,
              tiltX: sample.tiltX,
              tiltY: sample.tiltY,
            );
            if (_disposed) return;
            _bumpLiveStrokeRevision();
            _liveSignal.emit();
          }
        } finally {
          _strokeDrainScheduled = false;
        }
      }),
    );
  }

  @override
  void endStroke() => _enqueueGestureEnd(_handle.endStroke);

  @override
  void cancelStroke() => _enqueueGestureEnd(_handle.cancelStroke);

  @override
  void floodFill({
    required double x,
    required double y,
    double tolerance = 12,
    bool contiguous = true,
    bool sampleAll = false,
  }) => unawaited(
    _enqueue(
      () => _handle.floodFill(
        x: x,
        y: y,
        tolerance: tolerance,
        contiguous: contiguous,
        sampleAll: sampleAll,
      ),
    ),
  );

  @override
  void beginFloodFill({
    required double x,
    required double y,
    double tolerance = 0,
    bool contiguous = true,
    bool sampleAll = false,
  }) {
    _beginGesture();
    _pendingFloodFillTolerance = null;
    unawaited(
      _enqueue(
        () => _handle.beginFloodFill(
          x: x,
          y: y,
          tolerance: tolerance,
          contiguous: contiguous,
          sampleAll: sampleAll,
        ),
      ),
    );
  }

  @override
  void updateFloodFill(double tolerance) {
    _pendingFloodFillTolerance = tolerance;
    if (_floodFillDrainScheduled) return;
    _floodFillDrainScheduled = true;
    unawaited(
      _enqueue(() async {
        try {
          while (_pendingFloodFillTolerance != null && !_disposed) {
            final value = _pendingFloodFillTolerance!;
            _pendingFloodFillTolerance = null;
            await _handle.updateFloodFill(tolerance: value);
            if (!_disposed) _liveSignal.emit();
          }
        } finally {
          _floodFillDrainScheduled = false;
        }
      }),
    );
  }

  @override
  void endFloodFill(double tolerance) {
    _pendingFloodFillTolerance = null;
    _enqueueGestureEnd(() => _handle.endFloodFill(tolerance: tolerance));
  }

  @override
  void cancelFloodFill() {
    _pendingFloodFillTolerance = null;
    _enqueueGestureEnd(_handle.cancelFloodFill);
  }

  @override
  void applyCrop({
    required double x,
    required double y,
    required double width,
    required double height,
    double angleDegrees = 0,
  }) => unawaited(
    _enqueue(
      () => _handle.applyCrop(
        x: x,
        y: y,
        width: width.round().clamp(1, 1 << 31),
        height: height.round().clamp(1, 1 << 31),
        angleDegrees: angleDegrees,
      ),
    ),
  );

  @override
  void clearCrop() => unawaited(_enqueue(_handle.clearCrop));

  @override
  void resizeCanvas({required int width, required int height}) => unawaited(
    _enqueue(() => _handle.resizeCanvas(width: width, height: height)),
  );

  @override
  void cropLayers({
    required double x,
    required double y,
    required double width,
    required double height,
  }) => unawaited(
    _enqueue(
      () => _handle.cropLayers(
        x: x,
        y: y,
        width: width.round().clamp(1, 1 << 31),
        height: height.round().clamp(1, 1 << 31),
      ),
    ),
  );

  static ffi.TransformDto _transformDto(LayerTransform transform) =>
      ffi.TransformDto(
        a: transform.a,
        b: transform.b,
        c: transform.c,
        d: transform.d,
        e: transform.e,
        f: transform.f,
      );

  @override
  void setLayerTransform(String id, LayerTransform transform) => unawaited(
    _enqueue(
      () => _handle.setLayerTransform(
        id: id,
        transform: _transformDto(transform),
      ),
    ),
  );

  @override
  void setLayersTransform(Map<String, LayerTransform> transforms) {
    if (transforms.isEmpty) return;
    final ids = transforms.keys.toList();
    final values = [for (final id in ids) _transformDto(transforms[id]!)];
    unawaited(
      _enqueue(() => _handle.setLayersTransform(ids: ids, transforms: values)),
    );
  }

  @override
  void beginLayerTransform(String id) {
    _beginGesture();
    _pendingLayerTransform = null;
    unawaited(_enqueue(() => _handle.beginLayerTransform(id: id)));
  }

  @override
  void beginLayersTransform(Iterable<String> ids) {
    final list = ids.toList();
    if (list.isEmpty) return;
    _beginGesture();
    _pendingLayerTransform = null;
    unawaited(_enqueue(() => _handle.beginLayersTransform(ids: list)));
  }

  /// Coalesce les mises à jour de déplacement : les événements pointeur
  /// peuvent arriver à 120 Hz, seule la dernière position cumulée compte.
  /// Une seule commande FFI est en vol à la fois pour ne pas saturer la file
  /// ni retarder les frames de viewport.
  @override
  void updateLayerTransform(String id, double dx, double dy) {
    _pendingLayerTransform = _PendingLayerTransform(id, dx, dy);
    if (_transformDrainScheduled) return;
    _transformDrainScheduled = true;
    unawaited(
      _enqueue(() async {
        try {
          while (_pendingLayerTransform != null && !_disposed) {
            final pending = _pendingLayerTransform!;
            _pendingLayerTransform = null;
            await _handle.updateLayerTransform(
              id: pending.id,
              dx: pending.dx,
              dy: pending.dy,
            );
          }
        } finally {
          _transformDrainScheduled = false;
        }
      }),
    );
  }

  @override
  void endLayerTransform() {
    _enqueueGestureEnd(() async {
      // Envoie la dernière position accumulée avant de clore le geste.
      final pending = _pendingLayerTransform;
      _pendingLayerTransform = null;
      if (pending != null) {
        await _handle.updateLayerTransform(
          id: pending.id,
          dx: pending.dx,
          dy: pending.dy,
        );
      }
      await _handle.endLayerTransform();
    });
  }

  @override
  void cancelLayerTransform() {
    _pendingLayerTransform = null;
    _enqueueGestureEnd(_handle.cancelLayerTransform);
  }

  @override
  void beginTextFrameResize(String id) {
    _beginGesture();
    _pendingTextFrameResize = null;
    unawaited(_enqueue(() => _handle.beginTextFrameResize(id: id)));
  }

  @override
  void updateTextFrameResize(
    String id, {
    required double x,
    required double y,
    required double width,
    required double height,
  }) {
    _pendingTextFrameResize = _PendingTextFrameResize(id, x, y, width, height);
    if (_textFrameDrainScheduled) return;
    _textFrameDrainScheduled = true;
    unawaited(
      _enqueue(() async {
        try {
          while (_pendingTextFrameResize != null && !_disposed) {
            final pending = _pendingTextFrameResize!;
            _pendingTextFrameResize = null;
            await _handle.updateTextFrameResize(
              id: pending.id,
              x: pending.x,
              y: pending.y,
              width: pending.width,
              height: pending.height,
            );
          }
        } finally {
          _textFrameDrainScheduled = false;
        }
      }),
    );
  }

  @override
  void endTextFrameResize() {
    _enqueueGestureEnd(() async {
      final pending = _pendingTextFrameResize;
      _pendingTextFrameResize = null;
      if (pending != null) {
        await _handle.updateTextFrameResize(
          id: pending.id,
          x: pending.x,
          y: pending.y,
          width: pending.width,
          height: pending.height,
        );
      }
      await _handle.endTextFrameResize();
    });
  }

  @override
  void cancelTextFrameResize() {
    _pendingTextFrameResize = null;
    _enqueueGestureEnd(_handle.cancelTextFrameResize);
  }

  @override
  void translateLayer(String id, double dx, double dy) =>
      unawaited(_enqueue(() => _handle.translateLayer(id: id, dx: dx, dy: dy)));

  @override
  void flipLayer(String id, {required bool horizontal}) => unawaited(
    _enqueue(() => _handle.flipLayer(id: id, horizontal: horizontal)),
  );

  @override
  void rotateLayer(String id, double degrees) =>
      unawaited(_enqueue(() => _handle.rotateLayer(id: id, degrees: degrees)));

  @override
  void resetLayerTransform(String id) =>
      unawaited(_enqueue(() => _handle.resetLayerTransform(id: id)));

  Future<void> _flushPendingLayerWarp() async {
    final pending = _pendingLayerWarp;
    _pendingLayerWarp = null;
    if (pending == null || _disposed) return;
    await _handle.updateLayerWarp(
      layerId: pending.layerId,
      points: [
        for (final point in pending.points)
          ffi.PointDto(x: point.dx, y: point.dy),
      ],
    );
    if (!_disposed) _liveSignal.emit();
  }

  @override
  void beginLayerWarp(String layerId) {
    _beginGesture();
    _warpGestureEpoch = _gestureEpoch;
    _pendingLayerWarp = null;
    unawaited(_enqueue(() => _handle.beginLayerWarp(layerId: layerId)));
  }

  @override
  void updateLayerWarp(String layerId, List<Offset> points) {
    _pendingLayerWarp = _PendingLayerWarp(layerId, List<Offset>.of(points));
    if (_warpDrainScheduled) return;
    _warpDrainScheduled = true;
    unawaited(
      _enqueue(() async {
        try {
          while (_pendingLayerWarp != null && !_disposed) {
            await _flushPendingLayerWarp();
          }
        } finally {
          _warpDrainScheduled = false;
        }
      }),
    );
  }

  @override
  void endLayerWarpDrag() {
    final epoch = _warpGestureEpoch ?? _gestureEpoch;
    _warpGestureEpoch = null;
    unawaited(
      _enqueue(() async {
        try {
          await _flushPendingLayerWarp();
        } finally {
          _endGesture(epoch);
        }
      }),
    );
  }

  @override
  void commitLayerWarp() {
    final epoch = _warpGestureEpoch;
    _warpGestureEpoch = null;
    unawaited(
      _enqueue(() async {
        try {
          await _flushPendingLayerWarp();
          await _handle.commitLayerWarp();
        } finally {
          if (epoch != null) _endGesture(epoch);
        }
      }),
    );
  }

  @override
  void cancelLayerWarp() {
    _pendingLayerWarp = null;
    final epoch = _warpGestureEpoch;
    _warpGestureEpoch = null;
    unawaited(
      _enqueue(() async {
        try {
          await _handle.cancelLayerWarp();
        } finally {
          if (epoch != null) _endGesture(epoch);
        }
      }),
    );
  }

  double _controlNumber(String ownerId, String controlId) {
    final value = _view.numberOverrides[(ownerId, controlId)];
    if (value != null) return value;
    // Retombe sur le défaut du descripteur, seule source de vérité côté UI.
    if (ownerId.startsWith('tool:')) {
      final toolId = ownerId.substring('tool:'.length);
      for (final tool in catalog.tools) {
        if (tool.id != toolId) continue;
        for (final option in tool.options) {
          if (option.id == controlId) return option.defaultValue;
        }
      }
    }
    return 0;
  }

  static const _selectionTools = {
    'select',
    'selectRect',
    'selectEllipse',
    'lasso',
    'polygon',
    'wand',
  };

  @override
  void runToolAction(String ownerId, String controlId) {
    final selected = selectedLayer?.id;
    final toolId = ownerId.startsWith('tool:') ? ownerId.substring(5) : '';
    if (_selectionTools.contains(toolId)) {
      switch (controlId) {
        case 'invert':
          invertSelection();
        case 'grow':
          growSelection(
            _controlNumber(ownerId, 'growRadius').round().clamp(1, 100),
          );
        case 'shrink':
          shrinkSelection(
            _controlNumber(ownerId, 'growRadius').round().clamp(1, 100),
          );
        case 'featherSelection':
          featherSelection(_controlNumber(ownerId, 'feather'));
        case 'clearSelection':
          clearSelection();
        case 'mask':
          if (selected != null) maskFromSelection(selected);
      }
      return;
    }
    if (toolId == 'arrange') {
      switch (controlId) {
        case 'flipH':
          if (selected != null) flipLayer(selected, horizontal: true);
        case 'flipV':
          if (selected != null) flipLayer(selected, horizontal: false);
        case 'rotate90':
          if (selected != null) rotateLayer(selected, 90);
        case 'resetTransform':
          if (selected != null) resetLayerTransform(selected);
      }
      return;
    }
  }

  // --- actions automatiques classiques (M8) -------------------------------

  @override
  String? get lastErrorMessage {
    final error = _lastError;
    if (error is ffi.PixelityError) return error.message;
    return error?.toString();
  }

  @override
  Future<bool> autoEnhance({double strength = 0.7, bool preserveTone = true}) =>
      _enqueueResult<bool>(
        () async {
          await _handle.autoEnhance(
            strength: strength,
            preserveTone: preserveTone,
          );
          _lastError = null;
          _syncSnapshot();
          return true;
        },
        fallback: false,
        actionLabel: 'Amélioration automatique',
      );

  @override
  Future<bool> removeBackground({
    String? layerId,
    double tolerance = 0.1,
    bool edgeRefine = true,
    double feather = 1,
    bool sampleAll = false,
  }) => _enqueueResult<bool>(
    () async {
      _adoptLatestSnapshot();
      final target = layerId ?? selectedLayer?.id;
      if (target == null) {
        _lastError = 'Aucun calque sélectionné.';
        return false;
      }
      await _handle.removeBackground(
        layerId: target,
        tolerance: tolerance,
        edgeRefine: edgeRefine,
        feather: feather,
        sampleAll: sampleAll,
      );
      _lastError = null;
      _syncSnapshot();
      return true;
    },
    fallback: false,
    actionLabel: 'Suppression de fond',
  );

  @override
  Future<bool> autoCrop({
    double? angleDegrees,
    bool autoCrop = true,
    String ratio = 'Libre',
  }) => _enqueueResult<bool>(
    () async {
      await _handle.autoCrop(
        angleDegrees: angleDegrees,
        autoCrop: autoCrop,
        ratio: ratio,
      );
      _lastError = null;
      _syncSnapshot();
      return true;
    },
    fallback: false,
    actionLabel: 'Recadrage automatique',
  );

  @override
  Future<bool> superResolution({
    double factor = 2,
    bool denoise = true,
    bool face = true,
    String engine = 'Local (recommandé)',
  }) => _enqueueResult<bool>(
    () async {
      await _handle.superResolution(
        factor: factor,
        denoise: denoise,
        face: face,
        engine: engine,
      );
      _lastError = null;
      _syncSnapshot();
      return true;
    },
    fallback: false,
    actionLabel: 'Super-résolution',
  );

  // --- aperçu -------------------------------------------------------------

  @override
  CanvasPreview get preview => _view.preview;
}

/// Modèles dérivés d'un instantané immuable, calculés une seule fois.
///
/// Les listes exposées sont non modifiables et réutilisées tant que
/// l'instantané propriétaire ([snapshot]) reste celui de la session.
class _SessionViewCache {
  _SessionViewCache(this.snapshot);

  final ffi.SessionSnapshotDto snapshot;

  bool _documentResolved = false;
  PixelityDocument? _document;

  PixelityDocument? get document {
    if (!_documentResolved) {
      _documentResolved = true;
      final document = snapshot.document;
      if (document != null) {
        _document = PixelityDocument(
          name: document.name,
          width: document.width,
          height: document.height,
          resolution: document.resolution,
          colorSpace: document.colorSpace,
          bitDepth: document.bitDepth,
          dirty: document.dirty,
          seed: document.seed,
          fileLocation: snapshot.documentLocation,
        );
      }
    }
    return _document;
  }

  List<PixelityLayer>? _layers;
  Map<String, PixelityLayer>? _layersById;

  List<PixelityLayer> get layers =>
      _layers ??= List.unmodifiable(snapshot.layers.map(FfiSession._toLayer));

  Map<String, PixelityLayer> get _layersByIdMap {
    final cached = _layersById;
    if (cached != null) return cached;
    final byId = <String, PixelityLayer>{};
    for (final layer in layers) {
      byId.putIfAbsent(layer.id, () => layer);
    }
    _layersById = byId;
    return byId;
  }

  bool _selectedLayerResolved = false;
  PixelityLayer? _selectedLayer;

  PixelityLayer? get selectedLayer {
    if (!_selectedLayerResolved) {
      _selectedLayerResolved = true;
      final selectedId = snapshot.selectedLayer;
      _selectedLayer =
          (selectedId == null ? null : _layersByIdMap[selectedId]) ??
          (layers.isEmpty ? null : layers.first);
    }
    return _selectedLayer;
  }

  List<RecentDocument>? _recents;

  List<RecentDocument> get recents => _recents ??= List.unmodifiable(
    snapshot.recents.map(
      (recent) => RecentDocument(
        recent.name,
        recent.size,
        recent.age,
        recent.seed,
        location: recent.location,
        temporary: recent.temporary,
      ),
    ),
  );

  List<AppliedAdjustment>? _appliedAdjustments;

  List<AppliedAdjustment> get appliedAdjustments =>
      _appliedAdjustments ??= List.unmodifiable(
        snapshot.appliedAdjustments.map(
          (applied) => AppliedAdjustment(
            applied.instanceId,
            FfiSession._specFor(applied.info),
            enabled: applied.enabled,
          ),
        ),
      );

  List<HistoryEntry>? _history;

  List<HistoryEntry> get history => _history ??= List.unmodifiable(
    snapshot.history.map(
      (entry) =>
          HistoryEntry(entry.label, icon: FfiSession._historyIcon(entry.icon)),
    ),
  );

  bool _selectionResolved = false;
  SelectionSummary? _selection;

  SelectionSummary? get selection {
    if (!_selectionResolved) {
      _selectionResolved = true;
      final selection = snapshot.selection;
      if (selection != null) {
        final bounds = selection.bounds;
        _selection = SelectionSummary(
          x: bounds.x.toDouble(),
          y: bounds.y.toDouble(),
          width: bounds.width.toDouble(),
          height: bounds.height.toDouble(),
          coverage: selection.coverage,
          outlines: [
            for (final contour in selection.outline)
              [
                for (final point in contour)
                  CanvasPoint(point.x.toDouble(), point.y.toDouble()),
              ],
          ],
        );
      }
    }
    return _selection;
  }

  bool _cropResolved = false;
  CropState? _crop;

  CropState? get crop {
    if (!_cropResolved) {
      _cropResolved = true;
      final crop = snapshot.crop;
      if (crop != null) {
        _crop = CropState(
          x: crop.x,
          y: crop.y,
          width: crop.width,
          height: crop.height,
          angleDegrees: crop.angleDegrees,
        );
      }
    }
    return _crop;
  }

  String? _activeToolId;
  ToolSpec? _activeTool;

  String get activeToolId {
    final cached = _activeToolId;
    if (cached != null) return cached;
    final id = snapshot.activeTool;
    final resolved = catalog.legacySelectionTools.containsKey(id)
        ? catalog.selectToolId
        : id;
    _activeToolId = resolved;
    return resolved;
  }

  ToolSpec get activeTool => _activeTool ??= catalog.tools.firstWhere(
    (tool) => tool.id == activeToolId,
    orElse: () => catalog.tools.first,
  );

  Map<(String, String), double>? _numberOverrides;
  Map<(String, String), String>? _choiceOverrides;

  /// Première dérogation numérique non nulle par `(ownerId, controlId)`.
  Map<(String, String), double> get numberOverrides {
    final cached = _numberOverrides;
    if (cached != null) return cached;
    final overrides = <(String, String), double>{};
    for (final entry in snapshot.controls) {
      final number = entry.number;
      if (number == null) continue;
      overrides.putIfAbsent((entry.ownerId, entry.controlId), () => number);
    }
    _numberOverrides = overrides;
    return overrides;
  }

  /// Premier choix non nul par `(ownerId, controlId)`.
  Map<(String, String), String> get choiceOverrides {
    final cached = _choiceOverrides;
    if (cached != null) return cached;
    final overrides = <(String, String), String>{};
    for (final entry in snapshot.controls) {
      final choice = entry.choice;
      if (choice == null) continue;
      overrides.putIfAbsent((entry.ownerId, entry.controlId), () => choice);
    }
    _choiceOverrides = overrides;
    return overrides;
  }

  CanvasPreview? _preview;

  CanvasPreview get preview => _preview ??= CanvasPreview(
    exposure: snapshot.preview.exposure,
    contrast: snapshot.preview.contrast,
    saturation: snapshot.preview.saturation,
    temperature: snapshot.preview.temperature,
  );
}

class _PendingLayerTransform {
  const _PendingLayerTransform(this.id, this.dx, this.dy);

  final String id;
  final double dx;
  final double dy;
}

class _PendingTextFrameResize {
  const _PendingTextFrameResize(
    this.id,
    this.x,
    this.y,
    this.width,
    this.height,
  );

  final String id;
  final double x;
  final double y;
  final double width;
  final double height;
}

class _PendingLayerWarp {
  const _PendingLayerWarp(this.layerId, this.points);

  final String layerId;
  final List<Offset> points;
}

class _PendingNodeDrag {
  const _PendingNodeDrag(
    this.layerId,
    this.subpath,
    this.node,
    this.part,
    this.x,
    this.y,
  );

  final String layerId;
  final int subpath;
  final int node;
  final String part;
  final double x;
  final double y;
}

class _PendingStrokeSample {
  const _PendingStrokeSample(
    this.x,
    this.y,
    this.pressure,
    this.tiltX,
    this.tiltY,
  );

  final double x;
  final double y;
  final double pressure;
  final double tiltX;
  final double tiltY;
}

class _Signal extends ChangeNotifier {
  void emit() => notifyListeners();
}
