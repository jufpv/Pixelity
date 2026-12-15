import 'dart:async';
import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';

import '../domain/catalog.dart' as catalog;
import '../domain/controls.dart';
import '../domain/models.dart';
import '../domain/session.dart';
import '../src/rust/api/dto.dart' as ffi;
import '../src/rust/api/engine.dart' as ffi;
import 'session_icons.dart';

/// Implémentation de [ImaginSession] adossée au cœur Rust via
/// `flutter_rust_bridge`.
///
/// Les commandes sont envoyées à l'acteur Rust et sérialisées dans une file de
/// `Future`s : l'ordre est garanti malgré le pool de threads du pont. Les
/// instantanés arrivent par un flux d'événements et remplacent le cache local.
class FfiSession extends ImaginSession {
  FfiSession._(this._handle) {
    _snapshot = _handle.snapshot();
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
  StreamSubscription<ffi.SessionEventDto>? _subscription;

  /// Dernière frame composée par le cœur (nulle tant qu'aucun viewport n'a été
  /// demandé ou que la session locale est utilisée).
  CanvasFrame? _frame;

  Future<void> _queue = Future<void>.value();
  CanvasViewportRequest? _pendingViewportRequest;
  bool _viewportInFlight = false;
  Object? _lastError;
  bool _disposed = false;

  /// Dernière erreur typée ou technique observée, pour les tests et le journal.
  Object? get lastError => _lastError;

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
    final latest = _handle.snapshot();
    if (latest.generation.toInt() >= _snapshot.generation.toInt()) {
      _snapshot = latest;
      notifyListeners();
    }
  }

  @override
  Future<void> whenCommandsApplied() async {
    await _queue;
    if (_disposed) return;
    final latest = _handle.snapshot();
    if (latest.generation.toInt() >= _snapshot.generation.toInt()) {
      _snapshot = latest;
    }
  }

  void _onEvent(ffi.SessionEventDto event) {
    if (_disposed) return;
    // Les instantanés sont ordonnés par génération : ne jamais régresser si un
    // relevé synchrone plus récent a déjà été lu par `flush()`.
    if (event.generation.toInt() < _snapshot.generation.toInt()) return;
    _snapshot = event.snapshot;
    notifyListeners();
  }

  /// Ajoute une action à la file sérialisée.
  ///
  /// Les erreurs sont capturées dans [lastError] : la file continue de
  /// fonctionner après une commande refusée par le cœur.
  Future<void> _enqueue(Future<void> Function() action) {
    final next = _queue.then((_) async {
      try {
        await action();
      } on ffi.ImaginError catch (error) {
        _lastError = error;
      } catch (error) {
        _lastError = error;
        debugPrint('Commande Rust refusée : $error');
      }
    });
    _queue = next;
    return next;
  }

  @override
  void dispose() {
    _disposed = true;
    final subscription = _subscription;
    _subscription = null;
    if (subscription != null) unawaited(subscription.cancel());
    _handle.shutdown();
    super.dispose();
  }

  // --- document -----------------------------------------------------------

  @override
  ImaginDocument? get document {
    final document = _snapshot.document;
    if (document == null) return null;
    return ImaginDocument(
      name: document.name,
      width: document.width,
      height: document.height,
      resolution: document.resolution,
      colorSpace: document.colorSpace,
      bitDepth: document.bitDepth,
      dirty: document.dirty,
      seed: document.seed,
    );
  }

  @override
  List<ImaginLayer> get layers =>
      List.unmodifiable(_snapshot.layers.map(_toLayer));

  ImaginLayer _toLayer(ffi.LayerDto layer) => ImaginLayer(
    id: layer.id,
    name: layer.name,
    kind: _toLayerKind(layer.kind),
    opacity: layer.opacity,
    blend: layer.blend,
    visible: layer.visible,
    locked: layer.locked,
    hasMask: layer.hasMask,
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
  );

  static LayerKind _toLayerKind(ffi.LayerKindDto kind) => switch (kind) {
    ffi.LayerKindDto.raster => LayerKind.raster,
    ffi.LayerKindDto.group => LayerKind.group,
    ffi.LayerKindDto.text => LayerKind.text,
    ffi.LayerKindDto.adjustment => LayerKind.adjustment,
  };

  static ffi.LayerKindDto _toLayerKindDto(LayerKind kind) => switch (kind) {
    LayerKind.raster => ffi.LayerKindDto.raster,
    LayerKind.group => ffi.LayerKindDto.group,
    LayerKind.text => ffi.LayerKindDto.text,
    LayerKind.adjustment => ffi.LayerKindDto.adjustment,
  };

  @override
  ImaginLayer? get selectedLayer {
    final selectedId = _snapshot.selectedLayer;
    if (selectedId != null) {
      for (final layer in _snapshot.layers) {
        if (layer.id == selectedId) return _toLayer(layer);
      }
    }
    return _snapshot.layers.isEmpty ? null : _toLayer(_snapshot.layers.first);
  }

  @override
  List<RecentDocument> get recents => List.unmodifiable(
    _snapshot.recents.map(
      (recent) =>
          RecentDocument(recent.name, recent.size, recent.age, recent.seed),
    ),
  );

  @override
  void createDocument(NewDocumentSpec spec) => unawaited(
    _enqueue(
      () => _handle.createDocument(
        spec: ffi.NewDocumentSpecDto(
          name: spec.name,
          width: spec.width,
          height: spec.height,
          resolution: spec.resolution,
          colorSpace: spec.colorSpace,
          bitDepth: spec.bitDepth,
          background: spec.background,
        ),
      ),
    ),
  );

  @override
  void openRecent(RecentDocument recent) => unawaited(
    _enqueue(
      () => _handle.openRecent(
        recent: ffi.RecentDocumentDto(
          name: recent.name,
          size: recent.size,
          age: recent.age,
          seed: recent.seed,
        ),
      ),
    ),
  );

  @override
  void closeDocument() => unawaited(_enqueue(_handle.closeDocument));

  // --- outils -------------------------------------------------------------

  @override
  String get activeToolId {
    final id = _snapshot.activeTool;
    return catalog.legacySelectionTools.containsKey(id)
        ? catalog.selectToolId
        : id;
  }

  @override
  ToolSpec get activeTool => catalog.tools.firstWhere(
    (tool) => tool.id == activeToolId,
    orElse: () => catalog.tools.first,
  );

  @override
  void selectTool(String id) {
    final legacyShape = catalog.legacySelectionTools[id];
    if (legacyShape != null) {
      unawaited(
        _enqueue(() async {
          await _handle.selectTool(id: catalog.selectToolId);
          await _handle.setChoice(
            ownerId: 'tool:${catalog.selectToolId}',
            controlId: 'shape',
            value: legacyShape,
          );
        }),
      );
      return;
    }
    unawaited(_enqueue(() => _handle.selectTool(id: id)));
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
  void selectLayer(String id) =>
      unawaited(_enqueue(() => _handle.selectLayer(id: id)));

  @override
  void toggleLayerVisibility(String id) =>
      unawaited(_enqueue(() => _handle.toggleLayerVisibility(id: id)));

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
  void deleteLayer(String id) =>
      unawaited(_enqueue(() => _handle.deleteLayer(id: id)));

  @override
  void addGroup(String name) =>
      unawaited(_enqueue(() => _handle.addGroup(name: name)));

  @override
  void addMask(String id) => unawaited(_enqueue(() => _handle.addMask(id: id)));

  @override
  void moveLayer(String id, int delta) =>
      unawaited(_enqueue(() => _handle.moveLayer(id: id, delta: delta)));

  // --- descripteurs -------------------------------------------------------

  @override
  num numberValue(String ownerId, ControlSpec control) {
    for (final entry in _snapshot.controls) {
      if (entry.ownerId == ownerId &&
          entry.controlId == control.id &&
          entry.number != null) {
        return entry.number!;
      }
    }
    return control.defaultValue;
  }

  @override
  String choiceValue(String ownerId, ControlSpec control) {
    for (final entry in _snapshot.controls) {
      if (entry.ownerId == ownerId &&
          entry.controlId == control.id &&
          entry.choice != null) {
        return entry.choice!;
      }
    }
    // Compatibilité avec un état persisté qui utilisait encore un identifiant
    // d'outil de sélection dédié (selectRect, selectEllipse, lasso, polygon).
    final legacyShape = catalog.legacySelectionTools[_snapshot.activeTool];
    if (ownerId == 'tool:${catalog.selectToolId}' &&
        control.id == 'shape' &&
        legacyShape != null) {
      return legacyShape;
    }
    return control.defaultChoice;
  }

  @override
  void setNumber(String ownerId, String controlId, num value) => unawaited(
    _enqueue(
      () => _handle.setNumber(
        ownerId: ownerId,
        controlId: controlId,
        value: value.toDouble(),
      ),
    ),
  );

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

  // --- réglages appliqués -------------------------------------------------

  @override
  List<AppliedAdjustment> get appliedAdjustments => List.unmodifiable(
    _snapshot.appliedAdjustments.map(
      (applied) => AppliedAdjustment(
        applied.instanceId,
        _specFor(applied.info),
        enabled: applied.enabled,
      ),
    ),
  );

  AdjustmentSpec _specFor(ffi.AdjustmentInfoDto info) {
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
  Future<HistogramData?> computeHistogram() {
    final completer = Completer<HistogramData?>();
    unawaited(
      _enqueue(() async {
        try {
          final histogram = await _handle.requestHistogram();
          completer.complete(
            HistogramData(
              red: histogram.red.toList(growable: false),
              green: histogram.green.toList(growable: false),
              blue: histogram.blue.toList(growable: false),
              luma: histogram.luma.toList(growable: false),
            ),
          );
        } on ffi.ImaginError catch (error) {
          _lastError = error;
          debugPrint('Histogramme refusé : ${error.code} — ${error.message}');
          completer.complete(null);
        } catch (error) {
          _lastError = error;
          debugPrint('Histogramme indisponible : $error');
          completer.complete(null);
        }
      }),
    );
    return completer.future;
  }

  // --- historique ---------------------------------------------------------

  @override
  List<HistoryEntry> get history => List.unmodifiable(
    _snapshot.history.map(
      (entry) => HistoryEntry(entry.label, icon: iconFromName(entry.icon)),
    ),
  );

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
  Future<String> exportDocument(ExportSettings settings) async {
    if (document == null) return 'Aucun document ouvert.';
    final artifact = await exportDocumentFile(settings);
    if (artifact != null) return artifact.message;
    final error = _lastError;
    if (error is ffi.ImaginError) return error.message;
    return 'Export impossible.';
  }

  @override
  Future<ExportArtifact?> exportDocumentFile(ExportSettings settings) {
    final completer = Completer<ExportArtifact?>();
    unawaited(
      _enqueue(() async {
        try {
          final file = await _handle.exportDocumentBytes(
            settings: _exportSettingsDto(settings),
          );
          completer.complete(
            ExportArtifact(
              bytes: Uint8List.fromList(file.bytes),
              fileName: file.fileName,
              mimeType: file.mimeType,
              message: file.message,
              width: file.width,
              height: file.height,
            ),
          );
        } on ffi.ImaginError catch (error) {
          _lastError = error;
          completer.complete(null);
        } catch (error) {
          _lastError = error;
          completer.complete(null);
        }
      }),
    );
    return completer.future;
  }

  @override
  Future<Uint8List?> saveNativeDocument() {
    final completer = Completer<Uint8List?>();
    unawaited(
      _enqueue(() async {
        try {
          final bytes = await _handle.saveNativeDocument();
          // Un enregistrement explicite réussi clôt le journal d'autosave :
          // une reprise ultérieure ne doit pas restaurer un état antérieur.
          await _handle.resetAutosave();
          completer.complete(Uint8List.fromList(bytes));
        } on ffi.ImaginError catch (error) {
          _lastError = error;
          completer.complete(null);
        } catch (error) {
          _lastError = error;
          completer.complete(null);
        }
      }),
    );
    return completer.future;
  }

  void _syncSnapshot() {
    if (_disposed) return;
    final latest = _handle.snapshot();
    if (latest.generation.toInt() >= _snapshot.generation.toInt()) {
      _snapshot = latest;
      notifyListeners();
    }
  }

  @override
  Future<bool> openDocumentBytes(Uint8List bytes, {String name = 'document'}) {
    final completer = Completer<bool>();
    unawaited(
      _enqueue(() async {
        try {
          await _handle.openDocumentBytes(bytes: bytes, fileName: name);
          _syncSnapshot();
          completer.complete(true);
        } on ffi.ImaginError catch (error) {
          _lastError = error;
          completer.complete(false);
        } catch (error) {
          _lastError = error;
          completer.complete(false);
        }
      }),
    );
    return completer.future;
  }

  @override
  Future<void> configureStorage(String directory) =>
      _enqueue(() => _handle.setStorageDir(directory: directory));

  @override
  Future<bool> recoverAutosave() {
    final completer = Completer<bool>();
    unawaited(
      _enqueue(() async {
        try {
          final recovered = await _handle.recoverAutosave();
          if (recovered) _syncSnapshot();
          completer.complete(recovered);
        } on ffi.ImaginError catch (error) {
          _lastError = error;
          completer.complete(false);
        } catch (error) {
          _lastError = error;
          completer.complete(false);
        }
      }),
    );
    return completer.future;
  }

  /// Force l'écriture de l'instantané d'autosave en attente (tests, arrêt
  /// explicite). Les commandes ordinaires ne paient jamais l'encodage WAL.
  Future<void> flushAutosave() =>
      _enqueue(() => _handle.flushAutosave());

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

  /// Demande une frame du viewport au cœur.
  ///
  /// La demande passe par la même file que les commandes : la frame reflète
  /// toujours l'état laissé par les commandes précédentes. Les réponses plus
  /// anciennes que la frame courante sont ignorées et [notifyListeners] n'est
  /// appelé que si les pixels ont réellement changé. Une erreur de rendu est
  /// avalée : l'édition continue avec la frame précédente.
  @override
  Future<void> requestViewport(CanvasViewportRequest request) {
    // Les frames ne passent pas par la file des commandes : une frame lente ne
    // doit jamais retarder les échantillons de pinceau suivants. Une seule
    // requête est en vol ; les suivantes sont coalescées sur la plus récente.
    _pendingViewportRequest = request;
    if (_viewportInFlight) return Future<void>.value();
    _viewportInFlight = true;
    return _drainViewportRequests();
  }

  Future<void> _drainViewportRequests() async {
    try {
      while (!_disposed && _pendingViewportRequest != null) {
        final request = _pendingViewportRequest!;
        _pendingViewportRequest = null;
        try {
          final frame = await _handle.requestViewport(
            request: ffi.ViewportRequestDto(
              x: request.x,
              y: request.y,
              width: request.width,
              height: request.height,
              outWidth: request.outWidth,
              outHeight: request.outHeight,
            ),
          );
          if (_disposed) return;
          final revision = frame.revision.toInt();
          final current = _frame;
          if (current != null && revision < current.revision) continue;
          if (current != null &&
              current.width == frame.width &&
              current.height == frame.height &&
              current.revision == revision &&
              _samePixels(current.pixels, frame.pixels)) {
            continue;
          }
          // Le buffer FRB est déjà un Uint8List : aucune copie supplémentaire.
          _frame = CanvasFrame(
            width: frame.width,
            height: frame.height,
            pixels: frame.pixels,
            revision: revision,
            viewport: request,
          );
          notifyListeners();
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

  /// Compare deux tampons RGBA sans copie ni allocation.
  static bool _samePixels(Uint8List a, Uint8List b) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (a[i] != b[i]) return false;
    }
    return true;
  }

  // --- outils M4 ----------------------------------------------------------

  @override
  int get contentRevision => _snapshot.renderRevision.toInt();

  @override
  int get foregroundColor => _snapshot.foregroundColor;

  @override
  void setForegroundColor(int color) =>
      unawaited(_enqueue(() => _handle.setForegroundColor(color: color)));

  @override
  SelectionSummary? get selection {
    final selection = _snapshot.selection;
    if (selection == null) return null;
    final bounds = selection.bounds;
    return SelectionSummary(
      x: bounds.x.toDouble(),
      y: bounds.y.toDouble(),
      width: bounds.width.toDouble(),
      height: bounds.height.toDouble(),
      coverage: selection.coverage,
    );
  }

  @override
  CropState? get crop {
    final crop = _snapshot.crop;
    if (crop == null) return null;
    return CropState(
      x: crop.x,
      y: crop.y,
      width: crop.width,
      height: crop.height,
      angleDegrees: crop.angleDegrees,
    );
  }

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
  void beginStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) => unawaited(
    _enqueue(
      () => _handle.beginStroke(
        x: x,
        y: y,
        pressure: pressure,
        tiltX: tiltX,
        tiltY: tiltY,
      ),
    ),
  );

  @override
  void updateStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) => unawaited(
    _enqueue(
      () => _handle.updateStroke(
        x: x,
        y: y,
        pressure: pressure,
        tiltX: tiltX,
        tiltY: tiltY,
      ),
    ),
  );

  @override
  void endStroke() => unawaited(_enqueue(_handle.endStroke));

  @override
  void cancelStroke() => unawaited(_enqueue(_handle.cancelStroke));

  @override
  Future<void> commitStroke(List<StrokeSample> samples) {
    if (samples.isEmpty) return Future<void>.value();
    final payload = [
      for (final sample in samples)
        ffi.StrokeSampleDto(
          x: sample.x,
          y: sample.y,
          pressure: sample.pressure,
          tiltX: sample.tiltX,
          tiltY: sample.tiltY,
        ),
    ];
    return _enqueue(() => _handle.commitStroke(samples: payload));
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
  void setLayerTransform(String id, LayerTransform transform) => unawaited(
    _enqueue(
      () => _handle.setLayerTransform(
        id: id,
        transform: ffi.TransformDto(
          a: transform.a,
          b: transform.b,
          c: transform.c,
          d: transform.d,
          e: transform.e,
          f: transform.f,
        ),
      ),
    ),
  );

  @override
  void beginLayerTransform(String id) =>
      unawaited(_enqueue(() => _handle.beginLayerTransform(id: id)));

  @override
  void updateLayerTransform(String id, double dx, double dy) => unawaited(
    _enqueue(() => _handle.updateLayerTransform(id: id, dx: dx, dy: dy)),
  );

  @override
  void endLayerTransform() =>
      unawaited(_enqueue(() => _handle.endLayerTransform()));

  @override
  void cancelLayerTransform() =>
      unawaited(_enqueue(() => _handle.cancelLayerTransform()));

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

  double _controlNumber(String ownerId, String controlId) {
    for (final entry in _snapshot.controls) {
      if (entry.ownerId == ownerId &&
          entry.controlId == controlId &&
          entry.number != null) {
        return entry.number!;
      }
    }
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
    'colorSelect',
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
    if (toolId == 'crop' && controlId == 'resetCrop') {
      clearCrop();
    }
  }

  // --- aperçu -------------------------------------------------------------

  @override
  CanvasPreview get preview => CanvasPreview(
    exposure: _snapshot.preview.exposure,
    contrast: _snapshot.preview.contrast,
    saturation: _snapshot.preview.saturation,
    temperature: _snapshot.preview.temperature,
  );
}
