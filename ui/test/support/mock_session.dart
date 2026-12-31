import 'dart:convert';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';

import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/controls.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/domain/session.dart';

import 'mock_thumbnail.dart';

/// Implémentation locale de la session, conservée comme double de test.
///
/// La production utilise `FfiSession` (cœur Rust). `MockSession` reste la
/// référence de parité pour les tests d'interface et les captures, sans dépendre
/// de la bibliothèque native.
class MockSession extends PixelitySessionBase implements ControlEntrySource {
  MockSession() {
    _seedDocument();
  }

  // --- état ---------------------------------------------------------------
  PixelityDocument? _document;
  final List<PixelityLayer> _layers = [];
  final List<RecentDocument> _recents = [];

  /// Snapshots des projets récents réels (ouverts ou créés) pour restaurer
  /// leur contenu exact, comme le cache d'archives du cœur Rust.
  final Map<String, _MockRecentSnapshot> _recentSnapshots = {};
  final List<HistoryEntry> _history = [];
  int _historyIndex = -1;
  final List<_EffectState> _effectStates = [];
  final List<AppliedAdjustment> _applied = [];
  final Map<String, Object> _values = {};

  String _activeToolId = 'draw';
  bool _showRulers = false;
  bool _showGrid = false;
  bool _showGuides = false;
  bool _snap = true;
  String _workspace = 'Édition photo';

  bool _autosave = true;
  int _autosaveSeconds = 60;
  int _undoDepth = 200;
  String _language = 'Français';
  String _themeName = 'Sombre';
  String _interpolation = 'Bicubique';
  bool _brushCursor = true;
  String _toolRailSide = 'Gauche';
  bool _compactPanels = false;

  int _seq = 0;
  bool _previewBypass = false;
  String? _lastErrorMessage;

  void _seedDocument() {
    _document = PixelityDocument(
      name: 'Painted Hills',
      width: 5472,
      height: 2736,
      resolution: 300,
      seed: 3,
    );

    _layers.addAll([
      PixelityLayer(
        id: 'l-title',
        name: 'Titre',
        kind: LayerKind.text,
        subtitle: 'Archivo · 96 px',
        depth: 0,
      ),
      PixelityLayer(
        id: 'l-bg',
        name: 'Arrière-plan',
        kind: LayerKind.raster,
        subtitle: '5472 × 2736 px',
        width: 5472,
        height: 2736,
        depth: 0,
      ),
      PixelityLayer(
        id: 'l-group',
        name: 'Sujet',
        kind: LayerKind.group,
        depth: 0,
        opacity: 1,
      ),
      PixelityLayer(
        id: 'l-adjust',
        name: 'Réglage — Étalonnage',
        kind: LayerKind.adjustment,
        subtitle: 'Ombres · Hautes lumières',
        depth: 1,
        opacity: 0.85,
      ),
      PixelityLayer(
        id: 'l-cutout',
        name: 'Détourage',
        kind: LayerKind.raster,
        subtitle: '5472 × 2736 px',
        width: 5472,
        height: 2736,
        depth: 1,
        hasMask: true,
      ),
    ]);

    _history.addAll([
      HistoryEntry('Ouverture du document', icon: Icons.folder_open),
      HistoryEntry('Recadrage 16:9', icon: Icons.crop),
      HistoryEntry('Balance des blancs', icon: Icons.thermostat),
      HistoryEntry('Étalonnage', icon: Icons.gradient),
      HistoryEntry('Pinceau — 4 traits', icon: Icons.brush),
    ]);
    _historyIndex = _history.length - 1;
    _effectStates.addAll([
      for (var i = 0; i < _history.length; i++) _captureEffects(),
    ]);

    final grade = catalog.adjustments.firstWhere((a) => a.id == 'colorBalance');
    _applied.add(AppliedAdjustment('adj-1', grade));
  }

  // --- pile d'effets : instantanés d'historique ----------------------------
  Set<String> _effectInstanceIds() => {
    for (final layer in _layers)
      for (final fx in layer.effects) fx.id,
  };

  _EffectState _captureEffects() {
    final layers = <String, List<EffectInstance>>{
      for (final layer in _layers)
        layer.id: [for (final fx in layer.effects) fx.copyWith()],
    };
    final ids = _effectInstanceIds();
    final values = <String, Object>{
      for (final entry in _values.entries)
        if ((entry.key.startsWith('effect:') ||
                entry.key.startsWith('effectMeta:')) &&
            ids.contains(entry.key.split('/').first.split(':').last))
          entry.key: entry.value,
    };
    return _EffectState(layers, values);
  }

  void _restoreEffects(_EffectState state) {
    final ids = {
      ..._effectInstanceIds(),
      for (final saved in state.layers.values)
        for (final fx in saved) fx.id,
    };
    _values.removeWhere((k, _) {
      if (!k.startsWith('effect:') && !k.startsWith('effectMeta:')) {
        return false;
      }
      return ids.contains(k.split('/').first.split(':').last);
    });
    _values.addAll(state.values);
    for (final layer in _layers) {
      final saved = state.layers[layer.id] ?? const <EffectInstance>[];
      layer.effects = [for (final fx in saved) fx.copyWith()];
    }
  }

  // --- accès --------------------------------------------------------------
  @override
  PixelityDocument? get document => _document;

  @override
  RendererDiagnostics get rendererDiagnostics => const RendererDiagnostics(
    preference: 'cpu',
    fallbackReason: 'mock_session',
  );

  @override
  List<PixelityLayer> get layers => List.unmodifiable(_layers);

  @override
  PixelityLayer? get selectedLayer => layerSelectionCleared
      ? null
      : (_selectedOrNull ?? (_layers.isEmpty ? null : _layers.first));

  String? _selectedLayerIdValue;
  String? get _selectedLayerId => _selectedLayerIdValue;
  set _selectedLayerId(String? value) {
    _selectedLayerIdValue = value;
    if (value != null) markLayerSelectionSelected();
  }

  PixelityLayer? get _selectedOrNull {
    final id = _selectedLayerId;
    if (id == null) return null;
    for (final l in _layers) {
      if (l.id == id) return l;
    }
    return null;
  }

  @override
  List<RecentDocument> get recents => List.unmodifiable(_recents);

  @override
  String get activeToolId => _activeToolId;

  @override
  ToolSpec get activeTool =>
      catalog.tools.firstWhere((t) => t.id == _activeToolId);

  @override
  bool get showRulers => _showRulers;
  @override
  bool get showGrid => _showGrid;
  @override
  bool get showGuides => _showGuides;
  @override
  bool get snapEnabled => _snap;
  @override
  String get workspace => _workspace;

  // --- traits de retouche (M8) --------------------------------------------
  String? _strokeTool;
  String? _floodFillLayerName;
  Offset? _colorSelectionSeed;
  String _colorSelectionMode = 'Nouveau';

  /// Libellé et icône d'historique des outils de retouche, alignés sur le
  /// cœur Rust (`SessionState`). Nul pour les autres outils.
  String _toolChoice(String tool, String id, String fallback) {
    final control = _toolOption('tool:$tool', id);
    if (control == null) return fallback;
    final value = choiceValue('tool:$tool', control);
    return value.isEmpty ? fallback : value;
  }

  (String, IconData)? _retouchStrokeStyle(String tool) => switch (tool) {
    'draw' => switch (_toolChoice('draw', 'mode', 'Peinture')) {
      'Estompe' => ('Estompe', Icons.blur_on),
      'Netteté' => ('Netteté', Icons.details),
      'Adoucir' => ('Adoucir', Icons.blur_circular),
      'Exposition' => ('Exposition', Icons.exposure),
      'Saturer' => ('Saturer', Icons.palette),
      'Clonage' => ('Clonage', Icons.content_copy),
      'Réparation' => ('Réparation', Icons.healing),
      _ => null,
    },
    'arrange' =>
      _toolChoice('arrange', 'mode', 'Classique') == 'Déformation'
          ? ('Déformation', Icons.waves)
          : null,
    'warp' => ('Déformation', Icons.waves),
    'patch' =>
      _toolChoice(tool, 'mode', 'Réparation') == 'Clonage'
          ? ('Clonage', Icons.content_copy)
          : ('Réparation', Icons.healing),
    'detailBrush' => ('Saturer', Icons.palette),
    _ => null,
  };

  bool _canRetouchSelectedLayer() {
    final layer = selectedLayer;
    if (layer == null) return false;
    return layer.kind == LayerKind.raster && layer.visible && !layer.locked;
  }

  @override
  void beginStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {
    if (_strokeTool != null) endStroke();
    // Le pinceau et la gomme conservent le comportement local historique
    // (aucune simulation de pixels dans le double de test).
    if (_retouchStrokeStyle(_activeToolId) == null) return;
    if (_document == null || !_canRetouchSelectedLayer()) return;
    _strokeTool = _activeToolId;
  }

  @override
  void updateStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {
    if (_strokeTool == null) return;
  }

  @override
  void endStroke() {
    final tool = _strokeTool;
    _strokeTool = null;
    if (tool == null) return;
    final style = _retouchStrokeStyle(tool);
    if (style == null) return;
    pushHistory(style.$1, style.$2);
  }

  @override
  void cancelStroke() {
    _strokeTool = null;
  }

  @override
  void beginColorSelection({
    required double x,
    required double y,
    double tolerance = 0,
    String mode = 'Nouveau',
  }) {
    _colorSelectionSeed = Offset(x, y);
    _colorSelectionMode = mode;
    notifyListeners();
  }

  @override
  void updateColorSelection(double tolerance) {
    if (_colorSelectionSeed == null) return;
    notifyListeners();
  }

  @override
  void endColorSelection(double tolerance) {
    final seed = _colorSelectionSeed;
    final mode = _colorSelectionMode;
    _colorSelectionSeed = null;
    if (seed == null) return;
    magicWand(
      x: seed.dx,
      y: seed.dy,
      tolerance: tolerance,
      contiguous: true,
      sampleAll: false,
      feather: 0,
      mode: mode,
    );
  }

  @override
  void cancelColorSelection() {
    if (_colorSelectionSeed == null) return;
    _colorSelectionSeed = null;
    notifyListeners();
  }

  @override
  void magicWand({
    required double x,
    required double y,
    double tolerance = 15,
    bool contiguous = true,
    bool sampleAll = false,
    double feather = 0,
    String mode = 'Nouveau',
  }) {
    pushHistory('Sélection — Baguette magique', Icons.auto_fix_high);
  }

  @override
  void floodFill({
    required double x,
    required double y,
    double tolerance = 12,
    bool contiguous = true,
    bool sampleAll = false,
  }) {
    if (_document == null) return;
    final layer = selectedLayer;
    if (layer == null ||
        layer.kind != LayerKind.raster ||
        !layer.visible ||
        layer.locked) {
      return;
    }
    pushHistory('Remplissage — ${layer.name}', Icons.format_color_fill);
  }

  @override
  void beginFloodFill({
    required double x,
    required double y,
    double tolerance = 0,
    bool contiguous = true,
    bool sampleAll = false,
  }) {
    _floodFillLayerName = null;
    if (_document == null) return;
    final layer = selectedLayer;
    if (layer == null ||
        layer.kind != LayerKind.raster ||
        !layer.visible ||
        layer.locked) {
      return;
    }
    _floodFillLayerName = layer.name;
  }

  @override
  void updateFloodFill(double tolerance) {}

  @override
  void endFloodFill(double tolerance) {
    final name = _floodFillLayerName;
    _floodFillLayerName = null;
    if (name == null) return;
    pushHistory('Remplissage — $name', Icons.format_color_fill);
  }

  @override
  void cancelFloodFill() {
    _floodFillLayerName = null;
  }

  @override
  List<HistoryEntry> get history => List.unmodifiable(_history);
  @override
  int get historyIndex => _historyIndex;
  @override
  bool get canUndo => _historyIndex > 0;
  @override
  bool get canRedo => _historyIndex >= 0 && _historyIndex < _history.length - 1;

  @override
  List<AppliedAdjustment> get appliedAdjustments => List.unmodifiable(_applied);

  @override
  bool get autosave => _autosave;
  @override
  int get autosaveSeconds => _autosaveSeconds;
  @override
  int get undoDepth => _undoDepth;
  @override
  String get language => _language;
  @override
  String get themeName => _themeName;
  @override
  String get interpolation => _interpolation;
  @override
  bool get brushCursor => _brushCursor;
  @override
  String get toolRailSide => _toolRailSide;
  @override
  bool get compactPanels => _compactPanels;

  /// Aperçu provisoire du canevas avant le branchement du moteur de rendu.
  @override
  CanvasPreview get preview {
    double exposure = 0, contrast = 0, saturation = 0, temperature = 0;
    for (final applied in _applied.where((a) => a.enabled)) {
      final owner = 'adj:${applied.instanceId}';
      double v(String id) {
        if (!applied.spec.controls.any((c) => c.id == id)) return 0;
        return numberValue(
          owner,
          applied.spec.controls.firstWhere((c) => c.id == id),
        ).toDouble();
      }

      exposure += v('exposure');
      contrast += v('contrast');
      saturation += v('saturation');
      final tempK = v('temperature');
      if (tempK > 0) temperature += (tempK - 6500) / 4500;
    }
    return CanvasPreview(
      exposure: exposure,
      contrast: contrast,
      saturation: saturation,
      temperature: temperature.clamp(-1, 1),
    );
  }

  // --- document -----------------------------------------------------------
  @override
  void createDocument(NewDocumentSpec spec) {
    _rememberCurrentRecent();
    _document = PixelityDocument(
      name: spec.name,
      width: spec.width,
      height: spec.height,
      resolution: spec.resolution,
      colorSpace: spec.colorSpace,
      bitDepth: spec.bitDepth,
      seed: _seq + 2,
    );
    _layers
      ..clear()
      ..add(
        PixelityLayer(
          id: 'l-${++_seq}',
          name: spec.background == 'Transparent' ? 'Calque 1' : 'Fond',
          kind: LayerKind.raster,
          subtitle: '${spec.width} × ${spec.height} px',
          width: spec.width,
          height: spec.height,
        ),
      );
    _applied.clear();
    _values.clear();
    _selectedLayerId = _layers.first.id;
    _activeToolId = 'hand';
    _history
      ..clear()
      ..add(HistoryEntry('Nouveau document', icon: Icons.add_box_outlined));
    _historyIndex = 0;
    _effectStates
      ..clear()
      ..add(_captureEffects());
    _recordRecent(
      RecentDocument(
        spec.name,
        '${spec.width} × ${spec.height} px',
        'à l\'instant',
        4,
      ),
    );
    _recentSnapshots[spec.name] = _captureRecentSnapshot();
    notifyListeners();
  }

  void _recordRecent(RecentDocument recent) {
    _recents.removeWhere((item) => item.name == recent.name);
    _recents.insert(0, recent);
    if (_recents.length > 20) {
      final dropped = _recents.sublist(20);
      _recents.removeRange(20, _recents.length);
      for (final item in dropped) {
        _recentSnapshots.remove(item.name);
      }
    }
  }

  void _rememberCurrentRecent() {
    final doc = _document;
    if (doc == null) return;
    if (!_recentSnapshots.containsKey(doc.name) && doc.dirty != true) return;
    _recentSnapshots[doc.name] = _captureRecentSnapshot();
  }

  _MockRecentSnapshot _captureRecentSnapshot() => _MockRecentSnapshot(
    document: _cloneDocument(_document!),
    layers: [for (final layer in _layers) _cloneLayer(layer)],
    selectedLayerId: _selectedLayerId,
    applied: [for (final applied in _applied) _cloneApplied(applied)],
    values: Map<String, Object>.of(_values),
    previewBypass: _previewBypass,
  );

  static PixelityDocument _cloneDocument(PixelityDocument doc) =>
      PixelityDocument(
        name: doc.name,
        width: doc.width,
        height: doc.height,
        resolution: doc.resolution,
        colorSpace: doc.colorSpace,
        bitDepth: doc.bitDepth,
        dirty: doc.dirty,
        seed: doc.seed,
        fileLocation: doc.fileLocation,
      );

  static PixelityLayer _cloneLayer(PixelityLayer layer) => PixelityLayer(
    id: layer.id,
    name: layer.name,
    kind: layer.kind,
    opacity: layer.opacity,
    blend: layer.blend,
    visible: layer.visible,
    locked: layer.locked,
    hasMask: layer.hasMask,
    depth: layer.depth,
    subtitle: layer.subtitle,
    expanded: layer.expanded,
    transform: layer.transform,
    vector: layer.vector,
    text: layer.text,
    styles: layer.styles,
    effects: [for (final effect in layer.effects) effect.copyWith()],
    boundsX: layer.boundsX,
    boundsY: layer.boundsY,
    width: layer.width,
    height: layer.height,
  );

  static AppliedAdjustment _cloneApplied(AppliedAdjustment applied) =>
      AppliedAdjustment(
        applied.instanceId,
        applied.spec,
        enabled: applied.enabled,
      );

  void _restoreRecentSnapshot(_MockRecentSnapshot snapshot) {
    clearLayerSelectionGroup();
    _document = _cloneDocument(snapshot.document);
    _layers
      ..clear()
      ..addAll(snapshot.layers.map(_cloneLayer));
    _selectedLayerId = snapshot.selectedLayerId;
    _applied
      ..clear()
      ..addAll(snapshot.applied.map(_cloneApplied));
    _values
      ..clear()
      ..addAll(snapshot.values);
    _previewBypass = snapshot.previewBypass;
  }

  @override
  void openRecent(RecentDocument recent) {
    _rememberCurrentRecent();
    final snapshot = _recentSnapshots[recent.name];
    if (snapshot != null) {
      _restoreRecentSnapshot(snapshot);
      _document!.fileLocation = recent.location;
      _recordRecent(
        RecentDocument(
          recent.name,
          recent.size,
          'à l\'instant',
          recent.seed,
          location: recent.location,
          temporary: recent.location == null,
        ),
      );
      _activeToolId = 'hand';
      _history
        ..clear()
        ..add(
          HistoryEntry('Ouverture — ${recent.name}', icon: Icons.folder_open),
        );
      _historyIndex = 0;
      _effectStates
        ..clear()
        ..add(_captureEffects());
      notifyListeners();
      return;
    }
    final parts = recent.size.replaceAll(' px', '').split('×');
    final w = int.tryParse(parts.first.trim()) ?? 3000;
    final h = int.tryParse(parts.last.trim()) ?? 2000;
    _document = PixelityDocument(
      name: recent.name,
      width: w,
      height: h,
      seed: recent.seed,
      fileLocation: recent.location,
    );
    _layers
      ..clear()
      ..addAll([
        PixelityLayer(
          id: 'l-${++_seq}',
          name: 'Calque 1',
          kind: LayerKind.raster,
          subtitle: '$w × $h px',
        ),
        PixelityLayer(
          id: 'l-${++_seq}',
          name: 'Arrière-plan',
          kind: LayerKind.raster,
          subtitle: '$w × $h px',
          width: w,
          height: h,
        ),
      ]);
    _selectedLayerId = _layers.first.id;
    _activeToolId = 'hand';
    _history
      ..clear()
      ..add(
        HistoryEntry('Ouverture — ${recent.name}', icon: Icons.folder_open),
      );
    _historyIndex = 0;
    _effectStates
      ..clear()
      ..add(_captureEffects());
    notifyListeners();
  }

  @override
  Future<void> renameDocument(String name) async {
    final doc = _document;
    if (doc == null) return;
    final previous = doc.name;
    doc.name = name;
    for (var i = 0; i < _recents.length; i++) {
      final recent = _recents[i];
      if (recent.name == previous) {
        _recents[i] = RecentDocument(
          name,
          recent.size,
          recent.age,
          recent.seed,
          location: recent.location,
          temporary: recent.temporary,
        );
      }
    }
    if (_recentSnapshots.remove(previous) != null) {
      _recentSnapshots[name] = _captureRecentSnapshot();
    }
    notifyListeners();
  }

  @override
  Future<void> setDocumentLocation(String? location) async {
    final doc = _document;
    if (doc == null) return;
    doc.fileLocation = location;
    doc.dirty = false;
    final existing = _recents.where((item) => item.name == doc.name);
    _recordRecent(
      RecentDocument(
        doc.name,
        doc.sizeLabel,
        'à l\'instant',
        existing.isEmpty ? doc.seed : existing.first.seed,
        location: location,
        temporary: location == null,
      ),
    );
    _recentSnapshots[doc.name] = _captureRecentSnapshot();
    notifyListeners();
  }

  @override
  Future<void> discardDocument() async {
    final doc = _document;
    if (doc != null && doc.temporary) {
      _recents.removeWhere((item) => item.name == doc.name);
      _recentSnapshots.remove(doc.name);
    }
    _document = null;
    _layers.clear();
    _applied.clear();
    _values.clear();
    clearLayerSelectionGroup();
    _selectedLayerId = null;
    _history.clear();
    _effectStates.clear();
    _historyIndex = -1;
    notifyListeners();
  }

  @override
  void closeDocument() {
    _rememberCurrentRecent();
    _warpLayerId = null;
    _warpChanged = false;
    _document = null;
    _layers.clear();
    _applied.clear();
    _values.clear();
    clearLayerSelectionGroup();
    _selectedLayerId = null;
    _history.clear();
    _effectStates.clear();
    _historyIndex = -1;
    notifyListeners();
  }

  @override
  void selectTool(String id) {
    final target = catalog.legacySelectionTools.containsKey(id)
        ? catalog.selectToolId
        : id;
    if (target == catalog.layerSelectToolId) {
      // À chaque ouverture de l'outil Sélection de calque, le mode revient
      // au mode par défaut « = » (Nouveau/Remplacer).
      _values.removeWhere((key, _) => key.startsWith('tool:layerSelect/'));
    }
    if (target != _activeToolId && _warpLayerId != null) commitLayerWarp();
    _activeToolId = target;
    notifyListeners();
  }

  // --- vue ----------------------------------------------------------------
  @override
  void toggleRulers() {
    _showRulers = !_showRulers;
    notifyListeners();
  }

  @override
  void toggleGrid() {
    _showGrid = !_showGrid;
    notifyListeners();
  }

  @override
  void toggleGuides() {
    _showGuides = !_showGuides;
    notifyListeners();
  }

  @override
  void toggleSnap() {
    _snap = !_snap;
    notifyListeners();
  }

  @override
  void setWorkspace(String name) {
    _workspace = name;
    notifyListeners();
  }

  // --- calques ------------------------------------------------------------
  @override
  void selectLayer(String id) {
    if (id != _selectedLayerId && _warpLayerId != null) commitLayerWarp();
    clearLayerSelectionGroup();
    _selectedLayerId = id;
    notifyListeners();
  }

  PixelityLayer? _layer(String id) {
    for (final l in _layers) {
      if (l.id == id) return l;
    }
    return null;
  }

  @override
  void toggleLayerVisibility(String id) {
    final l = _layer(id);
    if (l == null) return;
    l.visible = !l.visible;
    if (!l.visible && _selectedLayerId == id) {
      PixelityLayer? fallback;
      for (final layer in _layers) {
        if (layer.id != id &&
            layer.visible &&
            !layer.locked &&
            layer.kind == LayerKind.raster) {
          fallback = layer;
          break;
        }
      }
      if (fallback == null) {
        for (final layer in _layers) {
          if (layer.id != id && layer.visible) {
            fallback = layer;
            break;
          }
        }
      }
      if (fallback != null) _selectedLayerId = fallback.id;
    }
    pushHistory(
      '${l.visible ? 'Afficher' : 'Masquer'} — ${l.name}',
      Icons.visibility,
    );
  }

  @override
  void toggleLayerLock(String id) {
    final l = _layer(id);
    if (l == null) return;
    l.locked = !l.locked;
    notifyListeners();
  }

  @override
  void toggleLayerExpanded(String id) {
    final l = _layer(id);
    if (l == null) return;
    l.expanded = !l.expanded;
    notifyListeners();
  }

  @override
  void setLayerOpacity(String id, double value) {
    final l = _layer(id);
    if (l == null) return;
    l.opacity = value.clamp(0, 1);
    _document?.dirty = true;
    notifyListeners();
  }

  @override
  void setLayerBlend(String id, String mode) {
    final l = _layer(id);
    if (l == null) return;
    l.blend = mode;
    pushHistory('Mode de fusion — $mode', Icons.layers_outlined);
  }

  @override
  void setLayerFillOpacity(String id, double value) {
    final l = _layer(id);
    if (l == null) return;
    l.fillOpacity = value.clamp(0, 1);
    _document?.dirty = true;
    notifyListeners();
  }

  @override
  void setLayerClipping(String id, bool clipping) {
    final l = _layer(id);
    if (l == null) return;
    l.clipping = clipping;
    pushHistory(
      clipping ? 'Écrêtage activé' : 'Écrêtage désactivé',
      Icons.content_cut_outlined,
    );
  }

  @override
  void setLayerMaskSettings(
    String id, {
    double density = 1,
    double feather = 0,
    bool inverted = false,
    bool linked = true,
    bool disabled = false,
  }) {
    final l = _layer(id);
    if (l == null) return;
    l.maskDensity = density.clamp(0, 1);
    l.maskFeather = feather.isFinite && feather > 0 ? feather : 0;
    l.maskInverted = inverted;
    l.maskLinked = linked;
    l.maskDisabled = disabled;
    pushHistory('Masque — ${l.name}', Icons.gradient_outlined);
  }

  @override
  void addFillLayer(FillData fill, {VectorData? vectorMask, String? name}) {
    final layer = PixelityLayer(
      id: 'l-${++_seq}',
      name: name ?? 'Remplissage',
      kind: LayerKind.fill,
      fill: fill,
      vectorMask: vectorMask,
    );
    _layers.insert(0, layer);
    _selectedLayerId = layer.id;
    pushHistory(
      'Remplissage — ${layer.name}',
      Icons.format_color_fill_outlined,
    );
  }

  @override
  void setLayerFill(String layerId, FillData? fill) {
    final layer = _layer(layerId);
    if (layer == null || layer.kind != LayerKind.fill) return;
    layer.fill = fill;
    pushHistory(
      'Remplissage — ${layer.name}',
      Icons.format_color_fill_outlined,
    );
  }

  @override
  void setLayerVectorMask(String layerId, VectorData? mask) {
    final layer = _layer(layerId);
    if (layer == null) return;
    layer.vectorMask = mask;
    pushHistory('Masque vectoriel — ${layer.name}', Icons.gradient_outlined);
  }

  @override
  void renameLayer(String id, String name) {
    final l = _layer(id);
    if (l == null) return;
    l.name = name;
    pushHistory('Renommer — $name', Icons.edit_outlined);
  }

  @override
  void addLayer({LayerKind kind = LayerKind.raster, String name = 'Calque'}) {
    final layer = PixelityLayer(
      id: 'l-${++_seq}',
      name: '$name ${_layers.length + 1}',
      kind: kind,
    );
    _layers.insert(0, layer);
    _selectedLayerId = layer.id;
    pushHistory('Nouveau calque', Icons.add);
  }

  PixelityLayer _makeLayerCopy(PixelityLayer l) {
    final effects = <EffectInstance>[];
    for (final fx in l.effects) {
      final newId = 'fx-${++_seq}';
      effects.add(
        EffectInstance(id: newId, effectId: fx.effectId, enabled: fx.enabled),
      );
      for (final prefix in const ['effect', 'effectMeta']) {
        final from = '$prefix:${fx.id}/';
        final to = '$prefix:$newId/';
        final copied = <String, Object>{};
        _values.forEach((k, v) {
          if (k.startsWith(from)) copied['$to${k.substring(from.length)}'] = v;
        });
        _values.addAll(copied);
      }
    }
    return PixelityLayer(
      id: 'l-${++_seq}',
      name: '${l.name} copie',
      kind: l.kind,
      opacity: l.opacity,
      blend: l.blend,
      visible: l.visible,
      hasMask: l.hasMask,
      depth: l.depth,
      subtitle: l.subtitle,
      expanded: true,
      transform: l.transform,
      vector: l.vector,
      text: l.text,
      styles: l.styles,
      effects: effects,
      boundsX: l.boundsX,
      boundsY: l.boundsY,
      width: l.width,
      height: l.height,
    );
  }

  @override
  void duplicateLayer(String id) {
    final l = _layer(id);
    if (l == null) return;
    final copy = _makeLayerCopy(l);
    _layers.insert(_layers.indexOf(l), copy);
    _selectedLayerId = copy.id;
    pushHistory('Dupliquer — ${l.name}', Icons.copy);
  }

  @override
  void duplicateLayers(Iterable<String> ids) {
    final targets = ids.toSet();
    if (targets.isEmpty) return;
    final ordered = [
      for (final layer in _layers)
        if (targets.contains(layer.id)) layer,
    ];
    if (ordered.isEmpty) return;
    if (ordered.length == 1) {
      duplicateLayer(ordered.first.id);
      return;
    }
    final copies = <PixelityLayer>[];
    for (final original in ordered) {
      final index = _layers.indexOf(original);
      if (index < 0) continue;
      final copy = _makeLayerCopy(original);
      _layers.insert(index, copy);
      copies.add(copy);
    }
    if (copies.isEmpty) return;
    clearLayerSelectionGroup();
    _selectedLayerId = copies.last.id;
    final label = copies.length == 1
        ? 'Dupliquer — ${ordered.first.name}'
        : 'Dupliquer — ${copies.length} calques';
    pushHistory(label, Icons.copy);
  }

  List<List<int>> _selectedLayerBlocks(Set<String> targets) {
    final blocks = <List<int>>[];
    var index = 0;
    while (index < _layers.length) {
      if (targets.contains(_layers[index].id)) {
        final depth = _layers[index].depth;
        var end = index + 1;
        while (end < _layers.length && _layers[end].depth > depth) {
          end++;
        }
        blocks.add([index, end]);
        index = end;
      } else {
        index++;
      }
    }
    return blocks;
  }

  @override
  void setLayersVisibility(Iterable<String> ids, bool visible) {
    final targets = {
      for (final id in ids)
        if (_layer(id) != null) id,
    };
    if (targets.isEmpty) return;
    final changedNames = <String>[];
    for (final layer in _layers) {
      if (targets.contains(layer.id) && layer.visible != visible) {
        layer.visible = visible;
        changedNames.add(layer.name);
      }
    }
    if (changedNames.isEmpty) return;
    final verb = visible ? 'Afficher' : 'Masquer';
    final label = changedNames.length == 1
        ? '$verb — ${changedNames.first}'
        : '$verb — ${changedNames.length} calques';
    pushHistory(label, Icons.visibility);
  }

  @override
  void deleteLayer(String id) {
    if (_layers.length <= 1) return;
    final index = _layers.indexWhere((l) => l.id == id);
    if (index < 0) return;
    final l = _layers[index];
    // Supprimer un groupe supprime tout son sous-arbre (descendants inclus).
    var end = index + 1;
    if (l.kind == LayerKind.group) {
      while (end < _layers.length && _layers[end].depth > l.depth) {
        end++;
      }
    }
    if (end - index >= _layers.length) return;
    final removed = _layers.sublist(index, end);
    final removedIds = {for (final layer in removed) layer.id};
    for (final layer in removed) {
      for (final fx in layer.effects) {
        _values.removeWhere(
          (k, _) =>
              k.startsWith('effect:${fx.id}/') ||
              k.startsWith('effectMeta:${fx.id}/'),
        );
      }
    }
    _layers.removeRange(index, end);
    clearLayerSelectionGroup();
    if (removedIds.contains(_selectedLayerId)) {
      _selectedLayerId = _layers.first.id;
    }
    pushHistory('Supprimer — ${l.name}', Icons.delete_outline);
  }

  @override
  void deleteLayers(Iterable<String> ids) {
    final targets = ids.toSet();
    final blocks = _selectedLayerBlocks(targets);
    if (blocks.isEmpty) return;
    if (_layers.length <= 1) return;
    final removedCount = blocks.fold<int>(
      0,
      (sum, block) => sum + (block[1] - block[0]),
    );
    if (removedCount >= _layers.length) return;
    final names = [for (final block in blocks) _layers[block[0]].name];
    final removedLayers = <PixelityLayer>[];
    for (final block in blocks.reversed) {
      removedLayers.addAll(_layers.sublist(block[0], block[1]));
      _layers.removeRange(block[0], block[1]);
    }
    for (final layer in removedLayers) {
      for (final fx in layer.effects) {
        _values.removeWhere(
          (k, _) =>
              k.startsWith('effect:${fx.id}/') ||
              k.startsWith('effectMeta:${fx.id}/'),
        );
      }
    }
    // La suppression via l'outil de sélection de calques laisse toujours
    // l'état « aucun calque sélectionné » (pas de bascule vers le suivant).
    clearLayerSelection();
    _selectedLayerId = null;
    final label = names.length == 1
        ? 'Supprimer — ${names.first}'
        : 'Supprimer — ${names.length} calques';
    pushHistory(label, Icons.delete_outline);
  }

  @override
  void addGroup(String name) {
    _layers.insert(
      0,
      PixelityLayer(id: 'l-${++_seq}', name: name, kind: LayerKind.group),
    );
    _selectedLayerId = _layers.first.id;
    pushHistory('Nouveau groupe', Icons.create_new_folder_outlined);
  }

  PixelityLayer _layerWithDepth(PixelityLayer l, int depth) => PixelityLayer(
    id: l.id,
    name: l.name,
    kind: l.kind,
    opacity: l.opacity,
    blend: l.blend,
    visible: l.visible,
    locked: l.locked,
    hasMask: l.hasMask,
    depth: depth,
    subtitle: l.subtitle,
    expanded: l.expanded,
    transform: l.transform,
    vector: l.vector,
    text: l.text,
    styles: l.styles,
    effects: l.effects,
    boundsX: l.boundsX,
    boundsY: l.boundsY,
    width: l.width,
    height: l.height,
  );

  @override
  void groupLayer(String id) {
    final index = _layers.indexWhere((l) => l.id == id);
    if (index < 0) return;
    final target = _layers[index];
    final depth = target.depth;
    var end = index + 1;
    if (target.kind == LayerKind.group) {
      while (end < _layers.length && _layers[end].depth > depth) {
        end++;
      }
    }
    for (var i = index; i < end; i++) {
      _layers[i] = _layerWithDepth(_layers[i], _layers[i].depth + 1);
    }
    final group = PixelityLayer(
      id: 'l-${++_seq}',
      name: 'Groupe',
      kind: LayerKind.group,
      depth: depth,
    );
    _layers.insert(index, group);
    final children = descendantLayerIds(group.id);
    if (children.isNotEmpty) {
      selectGroupChildren(group.id);
    } else {
      _selectedLayerId = group.id;
    }
    pushHistory('Grouper — ${target.name}', Icons.create_new_folder_outlined);
  }

  @override
  void groupLayers(Iterable<String> ids) {
    final targets = ids.toSet();
    final blocks = _selectedLayerBlocks(targets);
    if (blocks.isEmpty) return;
    if (blocks.length == 1) {
      groupLayer(_layers[blocks.first[0]].id);
      return;
    }
    final topIndex = blocks.first[0];
    final topDepth = _layers[topIndex].depth;
    final names = [for (final block in blocks) _layers[block[0]].name];
    final selectedMask = List<bool>.filled(_layers.length, false);
    final rootDepth = List<int>.filled(_layers.length, 0);
    for (final block in blocks) {
      final depth = _layers[block[0]].depth;
      for (var i = block[0]; i < block[1]; i++) {
        selectedMask[i] = true;
        rootDepth[i] = depth;
      }
    }
    final oldLayers = List<PixelityLayer>.of(_layers);
    final remaining = <PixelityLayer>[];
    final moved = <PixelityLayer>[];
    for (var i = 0; i < oldLayers.length; i++) {
      final layer = oldLayers[i];
      if (selectedMask[i]) {
        moved.add(_layerWithDepth(layer, layer.depth - rootDepth[i]));
      } else {
        remaining.add(layer);
      }
    }
    final group = PixelityLayer(
      id: 'l-${++_seq}',
      name: 'Groupe',
      kind: LayerKind.group,
      depth: topDepth,
    );
    final insertAt = topIndex.clamp(0, remaining.length);
    remaining.insert(insertAt, group);
    final childBase = topDepth + 1;
    for (var i = 0; i < moved.length; i++) {
      remaining.insert(
        insertAt + 1 + i,
        _layerWithDepth(moved[i], childBase + moved[i].depth),
      );
    }
    _layers
      ..clear()
      ..addAll(remaining);
    final children = descendantLayerIds(group.id);
    if (children.isNotEmpty) {
      selectGroupChildren(group.id);
    } else {
      _selectedLayerId = group.id;
    }
    final label = names.length == 1
        ? 'Grouper — ${names.first}'
        : 'Grouper — ${names.length} calques';
    pushHistory(label, Icons.create_new_folder_outlined);
  }

  @override
  void addMask(String id) {
    final l = _layer(id);
    if (l == null) return;
    l.hasMask = true;
    pushHistory('Ajouter un masque — ${l.name}', Icons.masks_outlined);
  }

  @override
  Future<Uint8List?> recentThumbnail(String name, {int size = 128}) async {
    final side = size.clamp(16, 256);
    final document = _document;
    if (document != null && document.name == name) {
      return mockProjectThumbnailPng(document, _layers, size: side);
    }
    final snapshot = _recentSnapshots[name];
    if (snapshot == null) return null;
    return mockProjectThumbnailPng(
      snapshot.document,
      snapshot.layers,
      size: side,
    );
  }

  @override
  Future<Uint8List?> layerThumbnail(String layerId, {int size = 128}) async {
    final layer = _layer(layerId);
    if (layer == null) return null;
    if (layer.kind == LayerKind.raster &&
        (layer.width <= 0 || layer.height <= 0)) {
      return null;
    }
    if (layer.kind == LayerKind.vector &&
        layer.vector == null &&
        (layer.width <= 0 || layer.height <= 0)) {
      return null;
    }
    if (layer.kind == LayerKind.text &&
        layer.text == null &&
        layer.subtitle == null) {
      return null;
    }
    if (layer.kind == LayerKind.group) {
      final index = _layers.indexWhere((item) => item.id == layerId);
      final hasChild =
          index >= 0 &&
          index + 1 < _layers.length &&
          _layers[index + 1].depth > layer.depth;
      if (!hasChild) return null;
    }
    return mockLayerThumbnailPng(layer, size: size);
  }

  @override
  void mergeVectorPaths(String id) {
    final layer = _layer(id);
    if (layer == null || layer.kind != LayerKind.vector) return;
    final data = layer.vector;
    if (data == null) return;
    var path = data.path;
    if (path.subpaths.isEmpty && data.shape != null) {
      path = data.shape!.toPathData();
    }
    if (path.subpaths.length < 2) return;
    // Le double local conserve les sous-tracés ; l'union géométrique réelle
    // est réalisée par le cœur Rust via `pixelity-render-cpu`.
    layer.vector = data.copyWith(clearShape: true, path: path);
    layer.subtitle = 'Tracé · ${path.subpaths.length} sous-tracé(s)';
    _applyVectorBounds(layer);
    pushHistory('Fusionner les tracés — ${layer.name}', Icons.merge_type);
    notifyListeners();
  }

  @override
  void moveLayer(String id, int delta) {
    final i = _layers.indexWhere((l) => l.id == id);
    if (i < 0) return;
    final depth = _layers[i].depth;
    var end = i + 1;
    while (end < _layers.length && _layers[end].depth > depth) {
      end++;
    }
    final blockLength = end - i;
    final remainingLength = _layers.length - blockLength;
    final target = (i + delta).clamp(0, remainingLength);
    final block = _layers.sublist(i, end);
    final name = block.first.name;
    _layers.removeRange(i, end);
    final newDepth = _insertionDepth(target);
    if (target == i && newDepth == depth) {
      _layers.insertAll(i, block);
      return;
    }
    final shifted = [
      for (final layer in block)
        _layerWithDepth(layer, layer.depth + newDepth - depth),
    ];
    _layers.insertAll(target, shifted);
    pushHistory('Réorganiser — $name', Icons.swap_vert);
  }

  /// Profondeur d'insertion à [index] dans la pile courante : sous un groupe
  /// si l'on arrive juste après son en-tête, sinon au niveau du calque
  /// suivant (ou du calque précédent en fin de liste).
  int _insertionDepth(int index) {
    if (index <= 0) return 0;
    final previous = _layers[index - 1];
    if (previous.kind == LayerKind.group) return previous.depth + 1;
    if (index < _layers.length) return _layers[index].depth;
    return previous.depth;
  }

  // --- descripteurs -------------------------------------------------------
  String _key(String ownerId, String controlId) => '$ownerId/$controlId';

  @override
  Iterable<ControlEntryValue> controlEntriesOf(String ownerId) {
    final prefix = '$ownerId/';
    final entries = <ControlEntryValue>[];
    for (final entry in _values.entries) {
      if (!entry.key.startsWith(prefix)) continue;
      final controlId = entry.key.substring(prefix.length);
      final value = entry.value;
      if (value is num) {
        entries.add(
          ControlEntryValue(
            ownerId: ownerId,
            controlId: controlId,
            number: value,
          ),
        );
      } else if (value is String) {
        entries.add(
          ControlEntryValue(
            ownerId: ownerId,
            controlId: controlId,
            choice: value,
          ),
        );
      }
    }
    return entries;
  }

  @override
  num numberValue(String ownerId, ControlSpec control) {
    final v = _values[_key(ownerId, control.id)];
    if (v is num) return v;
    return control.defaultValue;
  }

  @override
  String choiceValue(String ownerId, ControlSpec control) {
    final v = _values[_key(ownerId, control.id)];
    if (v is String) return v;
    return control.defaultChoice;
  }

  void _syncEffectValue(String ownerId, String controlId, Object value) {
    if (!ownerId.startsWith('effect:') && !ownerId.startsWith('effectMeta:')) {
      return;
    }
    if (_historyIndex < 0 || _historyIndex >= _effectStates.length) return;
    final instanceId = ownerId.split(':').last;
    if (!_effectInstanceIds().contains(instanceId)) return;
    _effectStates[_historyIndex].values[_key(ownerId, controlId)] = value;
  }

  @override
  void setNumber(String ownerId, String controlId, num value) {
    _values[_key(ownerId, controlId)] = value;
    _syncEffectValue(ownerId, controlId, value);
    if (ownerId == 'tool:shape' || ownerId == 'tool:pen') {
      if (controlId == 'fill') {
        if (ownerId == 'tool:shape') {
          clearShapeFillGradient();
        } else {
          clearPenFillGradient();
        }
      }
      if (controlId == 'stroke') {
        if (ownerId == 'tool:shape') {
          clearShapeStrokeGradient();
        } else {
          clearPenStrokeGradient();
        }
      }
      _applyShapeToolStyleToSelectedVector(ownerId, controlId, value);
      if (controlId == 'strokeWidth') {
        if (ownerId == 'tool:shape' && shapeStrokeGradient != null) {
          applyShapeStrokeGradientWithWidth(
            value.toDouble(),
            colorArgb: _argbColor(
              (_values['tool:shape/stroke'] as num?) ?? _shapeDefaultColor,
            ),
          );
        } else if (ownerId == 'tool:pen' && penStrokeGradient != null) {
          applyPenStrokeGradientWithWidth(
            value.toDouble(),
            colorArgb: _argbColor(
              (_values['tool:pen/stroke'] as num?) ?? _shapeDefaultColor,
            ),
          );
        }
      }
    }
    _document?.dirty = true;
    notifyListeners();
  }

  static const int _shapeDefaultColor = 0xFFF2E6D8;

  static int _argbColor(num value) {
    final number = value.toDouble();
    if (!number.isFinite || number < 0) return 0xFF000000;
    return number.round() & 0xFFFFFFFF;
  }

  /// Applique les réglages de style de l'outil Forme ou Plume au calque
  /// vecteur actif (forme ou tracé).
  void _applyShapeToolStyleToSelectedVector(
    String ownerId,
    String controlId,
    num value,
  ) {
    final layer = selectedLayer;
    if (layer == null || layer.kind != LayerKind.vector) return;
    final data = layer.vector;
    if (data == null) return;
    var updated = data;
    var changed = false;
    switch (controlId) {
      case 'fill':
        final color = _argbColor(value);
        if (data.fill?.kind != 'solid' || data.fill?.colorArgb != color) {
          updated = VectorData(
            shape: data.shape,
            path: data.path,
            fill: FillData.solid(color),
            stroke: data.stroke,
            fills: data.fills,
            strokes: data.strokes,
            fillRule: data.fillRule,
          );
          changed = true;
        }
      case 'stroke':
        final color = _argbColor(value);
        final stroke = data.stroke;
        if (stroke != null) {
          if (stroke.colorArgb != color || stroke.gradient != null) {
            updated = VectorData(
              shape: data.shape,
              path: data.path,
              fill: data.fill,
              stroke: PathStrokeData(
                colorArgb: color,
                width: stroke.width,
                cap: stroke.cap,
                join: stroke.join,
                dash: stroke.dash,
                opacity: stroke.opacity,
              ),
              fills: data.fills,
              strokes: data.strokes,
              fillRule: data.fillRule,
            );
            changed = true;
          }
        } else {
          final width =
              (_values['$ownerId/strokeWidth'] as num?)?.toDouble() ?? 0;
          if (width > 0) {
            updated = VectorData(
              shape: data.shape,
              path: data.path,
              fill: data.fill,
              stroke: PathStrokeData(
                colorArgb: color,
                width: width,
                cap: 'round',
                join: 'round',
              ),
              fills: data.fills,
              strokes: data.strokes,
              fillRule: data.fillRule,
            );
            changed = true;
          }
        }
      case 'strokeWidth':
        final width = value.toDouble() > 0 ? value.toDouble() : 0.0;
        if (width <= 0) {
          if (data.stroke != null) {
            updated = VectorData(
              shape: data.shape,
              path: data.path,
              fill: data.fill,
              stroke: null,
              fills: data.fills,
              strokes: data.strokes,
              fillRule: data.fillRule,
            );
            changed = true;
          }
        } else if (data.stroke != null) {
          if ((data.stroke!.width - width).abs() > 1e-9) {
            updated = VectorData(
              shape: data.shape,
              path: data.path,
              fill: data.fill,
              stroke: PathStrokeData(
                colorArgb: data.stroke!.colorArgb,
                width: width,
                cap: data.stroke!.cap,
                join: data.stroke!.join,
                dash: data.stroke!.dash,
                gradient: data.stroke!.gradient,
                opacity: data.stroke!.opacity,
              ),
              fills: data.fills,
              strokes: data.strokes,
              fillRule: data.fillRule,
            );
            changed = true;
          }
        } else {
          final color =
              (_values['$ownerId/stroke'] as num?)?.toInt() ??
              _shapeDefaultColor;
          final gradient = ownerId == 'tool:shape'
              ? shapeStrokeGradient
              : (ownerId == 'tool:pen' ? penStrokeGradient : null);
          updated = VectorData(
            shape: data.shape,
            path: data.path,
            fill: data.fill,
            stroke: PathStrokeData(
              colorArgb: color,
              width: width,
              cap: 'round',
              join: 'round',
              gradient: gradient?.toFillData(vectorDataBounds(data)),
            ),
            fills: data.fills,
            strokes: data.strokes,
            fillRule: data.fillRule,
          );
          changed = true;
        }
      case 'cornerRadius':
        final shape = data.shape;
        if (shape != null) {
          final radius = value.toDouble() > 0 ? value.toDouble() : 0.0;
          if ((shape.cornerRadius - radius).abs() > 1e-9) {
            final nextShape = shape.copyWith(cornerRadius: radius);
            updated = VectorData(
              shape: nextShape,
              path: data.path.subpaths.length <= 1
                  ? nextShape.toPathData()
                  : data.path,
              fill: data.fill,
              stroke: data.stroke,
              fills: data.fills,
              strokes: data.strokes,
              fillRule: data.fillRule,
            );
            changed = true;
          }
        }
    }
    if (changed) {
      _replaceVectorData(
        layer.id,
        updated,
        label: 'Modifier le tracé — ${layer.name}',
      );
    }
  }

  @override
  void setChoice(String ownerId, String controlId, String value) {
    if (ownerId == 'tool:arrange' &&
        controlId == 'mode' &&
        value == 'Classique' &&
        _warpLayerId != null) {
      commitLayerWarp();
    }
    _values[_key(ownerId, controlId)] = value;
    _syncEffectValue(ownerId, controlId, value);
    _document?.dirty = true;
    notifyListeners();
  }

  @override
  void resetOwner(String ownerId) {
    _values.removeWhere((k, _) => k.startsWith('$ownerId/'));
    notifyListeners();
  }

  @override
  void setControls(
    String ownerId, {
    Map<String, num> numbers = const {},
    Map<String, String> choices = const {},
    Iterable<String> remove = const [],
  }) {
    var changed = false;
    for (final controlId in remove) {
      changed = _values.remove(_key(ownerId, controlId)) != null || changed;
    }
    for (final entry in numbers.entries) {
      _values[_key(ownerId, entry.key)] = entry.value;
      _syncEffectValue(ownerId, entry.key, entry.value);
      changed = true;
    }
    for (final entry in choices.entries) {
      _values[_key(ownerId, entry.key)] = entry.value;
      _syncEffectValue(ownerId, entry.key, entry.value);
      changed = true;
    }
    if (changed) {
      _document?.dirty = true;
      notifyListeners();
    }
  }

  @override
  void removeControl(String ownerId, String controlId) =>
      setControls(ownerId, remove: [controlId]);

  // --- réglages appliqués -------------------------------------------------
  @override
  void applyAdjustment(AdjustmentSpec spec) {
    final id = 'adj-${++_seq}';
    _applied.insert(0, AppliedAdjustment(id, spec));
    _layers.insert(
      0,
      PixelityLayer(
        id: 'l-${++_seq}',
        name: 'Réglage — ${spec.name}',
        kind: LayerKind.adjustment,
        subtitle: spec.summary,
      ),
    );
    _selectedLayerId = _layers.first.id;
    pushHistory('Réglage — ${spec.name}', Icons.tune);
  }

  @override
  void removeAdjustment(String instanceId) {
    final key = 'adj:$instanceId/';
    _values.removeWhere((k, _) => k.startsWith(key));
    String? name;
    for (final a in _applied) {
      if (a.instanceId == instanceId) name = a.spec.name;
    }
    _applied.removeWhere((a) => a.instanceId == instanceId);
    if (name != null) {
      _layers.removeWhere(
        (l) => l.kind == LayerKind.adjustment && l.name == 'Réglage — $name',
      );
    }
    notifyListeners();
  }

  @override
  void toggleAdjustment(String instanceId) {
    for (final a in _applied) {
      if (a.instanceId == instanceId) a.enabled = !a.enabled;
    }
    notifyListeners();
  }

  @override
  void applyAdjustmentWithControls(
    AdjustmentSpec spec, {
    Map<String, num> numbers = const {},
    Map<String, String> choices = const {},
  }) {
    applyAdjustment(spec);
    final instance = _applied.first.instanceId;
    for (final entry in numbers.entries) {
      _values['adj:$instance/${entry.key}'] = entry.value;
    }
    for (final entry in choices.entries) {
      _values['adj:$instance/${entry.key}'] = entry.value;
    }
    notifyListeners();
  }

  @override
  bool get previewBypass => _previewBypass;

  @override
  void setPreviewBypass(bool enabled) {
    if (_previewBypass == enabled) return;
    _previewBypass = enabled;
    notifyListeners();
  }

  @override
  void setDocumentProfile(String profile) {
    final doc = _document;
    if (doc == null || doc.colorSpace == profile) return;
    doc.colorSpace = profile;
    doc.dirty = true;
    notifyListeners();
  }

  @override
  Future<HistogramData?> computeHistogram() async {
    final seed = _document?.seed ?? 1;
    List<int> bins(int channel) => List<int>.generate(256, (i) {
      final center = 96 + channel * 24 + (seed % 13);
      final d = (i - center) / 42.0;
      return (1200 * (0.25 + 0.75 * (1 / (1 + d * d)))).round();
    });
    return HistogramData(
      red: bins(0),
      green: bins(1),
      blue: bins(2),
      luma: bins(1),
    );
  }

  // --- déplacement interactif de calque -----------------------------------
  List<String> _transformLayerIds = const [];
  Map<String, LayerTransform> _transformBases = const {};
  bool _transformChanged = false;

  String? _textFrameLayerId;
  TextData? _textFrameBase;
  bool _textFrameChanged = false;

  @override
  void beginTextFrameResize(String id) {
    final layer = _layer(id);
    if (layer == null || layer.kind != LayerKind.text) return;
    _textFrameLayerId = id;
    _textFrameBase = layer.text ?? const TextData();
    _textFrameChanged = false;
  }

  @override
  void updateTextFrameResize(
    String id, {
    required double x,
    required double y,
    required double width,
    required double height,
  }) {
    if (_textFrameLayerId != id || _textFrameBase == null) {
      beginTextFrameResize(id);
    }
    final layer = _layer(id);
    final base = _textFrameBase;
    if (layer == null || layer.kind != LayerKind.text || base == null) return;
    final next = base.copyWith(
      x: x,
      y: y,
      boxWidth: math.max(1, width),
      boxHeight: math.max(1, height),
    );
    if (layer.text == next) return;
    layer.text = next;
    _applyTextBounds(layer);
    _textFrameChanged = true;
    notifyListeners();
  }

  @override
  void endTextFrameResize() {
    final id = _textFrameLayerId;
    final changed = _textFrameChanged;
    _textFrameLayerId = null;
    _textFrameBase = null;
    _textFrameChanged = false;
    if (id == null || !changed) return;
    final layer = _layer(id);
    if (layer != null) {
      pushHistory('Redimensionner le texte — ${layer.name}', Icons.open_with);
    }
    notifyListeners();
  }

  @override
  void cancelTextFrameResize() {
    final id = _textFrameLayerId;
    final base = _textFrameBase;
    _textFrameLayerId = null;
    _textFrameBase = null;
    _textFrameChanged = false;
    if (id == null || base == null) return;
    final layer = _layer(id);
    if (layer != null && layer.kind == LayerKind.text) {
      layer.text = base;
      _applyTextBounds(layer);
      notifyListeners();
    }
  }

  @override
  void setLayerTransform(String id, LayerTransform transform) {
    final l = _layer(id);
    if (l == null) return;
    if (l.transform.a == transform.a &&
        l.transform.b == transform.b &&
        l.transform.c == transform.c &&
        l.transform.d == transform.d &&
        l.transform.e == transform.e &&
        l.transform.f == transform.f) {
      return;
    }
    l.transform = transform;
    pushHistory('Transformer — ${l.name}', Icons.open_with);
  }

  @override
  void setLayersTransform(Map<String, LayerTransform> transforms) {
    var changed = 0;
    String? singleName;
    for (final entry in transforms.entries) {
      final l = _layer(entry.key);
      if (l == null) continue;
      final t = entry.value;
      if (l.transform.a == t.a &&
          l.transform.b == t.b &&
          l.transform.c == t.c &&
          l.transform.d == t.d &&
          l.transform.e == t.e &&
          l.transform.f == t.f) {
        continue;
      }
      l.transform = t;
      changed++;
      singleName = l.name;
    }
    if (changed == 0) return;
    pushHistory(
      changed == 1
          ? 'Transformer — $singleName'
          : 'Transformer — $changed calques',
      Icons.open_with,
    );
  }

  @override
  void beginLayerTransform(String id) {
    beginLayersTransform([id]);
  }

  @override
  void beginLayersTransform(Iterable<String> ids) {
    final validIds = <String>[];
    final bases = <String, LayerTransform>{};
    for (final id in ids) {
      if (validIds.contains(id)) continue;
      final l = _layer(id);
      if (l == null) continue;
      validIds.add(id);
      bases[id] = l.transform;
    }
    if (validIds.isEmpty) return;
    _transformLayerIds = validIds;
    _transformBases = bases;
    _transformChanged = false;
  }

  @override
  void updateLayerTransform(String id, double dx, double dy) {
    if (!_transformLayerIds.contains(id)) {
      beginLayerTransform(id);
    }
    final ids = List<String>.of(_transformLayerIds);
    var changed = false;
    for (final layerId in ids) {
      final l = _layer(layerId);
      final b = _transformBases[layerId];
      if (l == null || b == null) continue;
      l.transform = LayerTransform(
        a: b.a,
        b: b.b,
        c: b.c,
        d: b.d,
        e: b.e + dx,
        f: b.f + dy,
      );
      changed = true;
    }
    if (!changed) return;
    _transformChanged = true;
    notifyListeners();
  }

  @override
  void endLayerTransform() {
    final ids = _transformLayerIds;
    _transformLayerIds = const [];
    _transformBases = const {};
    if (ids.isEmpty || !_transformChanged) return;
    _transformChanged = false;
    if (ids.length > 1) {
      pushHistory('Déplacer — ${ids.length} calques', Icons.open_with);
    } else {
      final l = _layer(ids.first);
      if (l != null) {
        pushHistory('Déplacer — ${l.name}', Icons.open_with);
      }
    }
  }

  @override
  void cancelLayerTransform() {
    final ids = _transformLayerIds;
    final bases = _transformBases;
    _transformLayerIds = const [];
    _transformBases = const {};
    _transformChanged = false;
    if (ids.isEmpty) return;
    var changed = false;
    for (final id in ids) {
      final l = _layer(id);
      final base = bases[id];
      if (l == null || base == null) continue;
      l.transform = base;
      changed = true;
    }
    if (changed) notifyListeners();
  }

  // --- déformation par grille 3×3 -----------------------------------------
  String? _warpLayerId;
  bool _warpChanged = false;

  @override
  void beginLayerWarp(String layerId) {
    final layer = _layer(layerId);
    if (layer == null ||
        layer.kind != LayerKind.raster ||
        !layer.visible ||
        layer.locked) {
      _warpLayerId = null;
      _warpChanged = false;
      return;
    }
    if (_warpLayerId == layerId) return;
    if (_warpLayerId != null) commitLayerWarp();
    _warpLayerId = layerId;
    _warpChanged = false;
  }

  @override
  void updateLayerWarp(String layerId, List<Offset> points) {
    if (points.length != 9) return;
    if (_warpLayerId != layerId) {
      beginLayerWarp(layerId);
      if (_warpLayerId != layerId) return;
    }
    _warpChanged = true;
    _document?.dirty = true;
    notifyListeners();
  }

  @override
  void endLayerWarpDrag() {}

  @override
  void commitLayerWarp() {
    final id = _warpLayerId;
    final changed = _warpChanged;
    _warpLayerId = null;
    _warpChanged = false;
    if (id == null || !changed) return;
    final layer = _layer(id);
    if (layer != null) {
      pushHistory('Déformation — ${layer.name}', Icons.waves);
    }
  }

  @override
  void cancelLayerWarp() {
    if (_warpLayerId == null) return;
    _warpLayerId = null;
    _warpChanged = false;
    notifyListeners();
  }

  // --- vecteur, texte et styles de calque (M7) ----------------------------
  void _applyVectorBounds(PixelityLayer layer) {
    final data = layer.vector;
    if (data == null) return;
    final bounds = vectorPathBounds(data.path);
    if (bounds == null) {
      layer.boundsX = 0;
      layer.boundsY = 0;
      layer.width = 0;
      layer.height = 0;
      return;
    }
    final x = bounds.left.floor();
    final y = bounds.top.floor();
    layer.boundsX = x;
    layer.boundsY = y;
    layer.width = math.max(0, bounds.right.ceil() - x);
    layer.height = math.max(0, bounds.bottom.ceil() - y);
  }

  void _applyTextBounds(PixelityLayer layer) {
    final data = layer.text;
    if (data == null) {
      layer.boundsX = 0;
      layer.boundsY = 0;
      layer.width = 0;
      layer.height = 0;
      return;
    }
    layer.boundsX = data.x.floor();
    layer.boundsY = data.y.floor();
    layer.width = data.boxWidth.isFinite
        ? math.max(1, data.boxWidth.ceil())
        : TextData.defaultBoxWidth.ceil();
    layer.height = data.boxHeight.isFinite
        ? math.max(1, data.boxHeight.ceil())
        : TextData.defaultBoxHeight.ceil();
  }

  @override
  void addVectorLayer(VectorData data, {String? name}) {
    if (data.shape != null && data.path.subpaths.isEmpty) {
      data = data.copyWith(path: data.shape!.toPathData());
    }
    final layerName =
        name ??
        switch (data.shape?.kind) {
          'rectangle' => 'Rectangle',
          'roundedRectangle' => 'Rectangle arrondi',
          'ellipse' => 'Ellipse',
          'line' => 'Ligne',
          'triangle' => 'Triangle',
          'diamond' => 'Losange',
          'pentagon' => 'Pentagone',
          'star' => 'Étoile',
          'arrow' => 'Flèche',
          'heart' => 'Cœur',
          _ => 'Tracé',
        };
    final layer = PixelityLayer(
      id: 'l-${++_seq}',
      name: layerName,
      kind: LayerKind.vector,
      subtitle: 'Vecteur',
      vector: data,
    );
    _applyVectorBounds(layer);
    _layers.insert(0, layer);
    _selectedLayerId = layer.id;
    pushHistory('Forme — $layerName', Icons.category_outlined);
    notifyListeners();
  }

  void _replaceVectorData(
    String id,
    VectorData data, {
    String? label,
    IconData historyIcon = Icons.timeline,
    bool notify = true,
  }) {
    final l = _layer(id);
    if (l == null || l.kind != LayerKind.vector) return;
    l.vector = data;
    _applyVectorBounds(l);
    l.subtitle = data.shape != null
        ? 'Forme · ${data.path.subpaths.length} tracé(s)'
        : 'Tracé · ${data.path.subpaths.length} sous-tracé(s)';
    if (label != null) {
      pushHistory(label, historyIcon);
    } else if (notify) {
      notifyListeners();
    }
  }

  @override
  void setVectorFill(String layerId, FillData? fill) {
    final layer = _layer(layerId);
    final data = layer?.vector;
    if (layer == null || layer.kind != LayerKind.vector || data == null) {
      return;
    }
    if (data.fill == fill) return;
    _replaceVectorData(
      layerId,
      VectorData(
        shape: data.shape,
        path: data.path,
        fill: fill,
        stroke: data.stroke,
        fills: data.fills,
        strokes: data.strokes,
        fillRule: data.fillRule,
      ),
      label: 'Modifier le tracé — ${layer.name}',
    );
  }

  @override
  void setVectorStroke(String layerId, PathStrokeData? stroke) {
    final layer = _layer(layerId);
    final data = layer?.vector;
    if (layer == null || layer.kind != LayerKind.vector || data == null) {
      return;
    }
    if (data.stroke == stroke) return;
    _replaceVectorData(
      layerId,
      VectorData(
        shape: data.shape,
        path: data.path,
        fill: data.fill,
        stroke: stroke,
        fills: data.fills,
        strokes: data.strokes,
        fillRule: data.fillRule,
      ),
      label: 'Modifier le tracé — ${layer.name}',
    );
  }

  static VectorPointData _inversePoint(
    VectorPointData p,
    LayerTransform world,
  ) {
    final inv = world.inversePoint(Offset(p.x, p.y));
    return inv == null ? p : VectorPointData(inv.dx, inv.dy);
  }

  static VectorPathData _pathInverse(
    VectorPathData path,
    LayerTransform world,
  ) {
    if (world.a == 1 &&
        world.b == 0 &&
        world.c == 0 &&
        world.d == 1 &&
        world.e == 0 &&
        world.f == 0) {
      return path;
    }
    VectorPointData applyHandle(VectorPointData anchor, VectorPointData? h) {
      if (h == null) return const VectorPointData(0, 0);
      final start = _inversePoint(anchor, world);
      final end = _inversePoint(
        VectorPointData(anchor.x + h.x, anchor.y + h.y),
        world,
      );
      return VectorPointData(end.x - start.x, end.y - start.y);
    }

    return VectorPathData([
      for (final sp in path.subpaths)
        SubpathData(
          closed: sp.closed,
          nodes: [
            for (final node in sp.nodes)
              PathNodeData(
                point: _inversePoint(node.point, world),
                inHandle: node.inHandle == null
                    ? null
                    : applyHandle(node.point, node.inHandle),
                outHandle: node.outHandle == null
                    ? null
                    : applyHandle(node.point, node.outHandle),
                smooth: node.smooth,
              ),
          ],
        ),
    ]);
  }

  static FillData? _fillInverse(FillData? fill, LayerTransform world) {
    if (fill == null || fill.kind == 'solid') return fill;
    if (fill.kind == 'linear') {
      final start = fill.start == null
          ? null
          : _inversePoint(fill.start!, world);
      final end = fill.end == null ? null : _inversePoint(fill.end!, world);
      return FillData.linear(
        start: start ?? const VectorPointData(0, 0),
        end: end ?? const VectorPointData(1, 0),
        stops: fill.stops,
      );
    }
    final center = fill.center == null
        ? const VectorPointData(0, 0)
        : _inversePoint(fill.center!, world);
    final det = world.a * world.d - world.b * world.c;
    final scale = det.abs() < 1e-9 ? 1.0 : 1.0 / math.sqrt(det.abs());
    return FillData.radial(
      center: center,
      radius: fill.radius * scale,
      stops: fill.stops,
    );
  }

  @override
  void appendShapeToVectorLayer(
    String layerId,
    ShapeGeometryData shape, {
    FillData? fill,
    PathStrokeData? stroke,
  }) {
    final layer = _layer(layerId);
    if (layer == null || layer.kind != LayerKind.vector) {
      return;
    }
    final existing = layer.vector ?? const VectorData();
    final world = layerWorldTransform(_layers, layerId);
    final localShape = _pathInverse(shape.toPathData(), world);
    var basePath = existing.path;
    if (basePath.subpaths.isEmpty && existing.shape != null) {
      basePath = existing.shape!.toPathData();
    }
    final combined = VectorPathData([
      ...basePath.subpaths,
      ...localShape.subpaths,
    ]);
    final nextStroke = stroke == null
        ? null
        : PathStrokeData(
            colorArgb: stroke.colorArgb,
            width: stroke.width,
            cap: stroke.cap,
            join: stroke.join,
            dash: stroke.dash,
            gradient: _fillInverse(stroke.gradient, world),
            opacity: stroke.opacity,
          );
    _replaceVectorData(
      layerId,
      VectorData(
        shape: null,
        path: combined,
        fill: fill == null ? existing.fill : _fillInverse(fill, world),
        stroke: nextStroke,
        fills: existing.fills,
        strokes: existing.strokes,
        fillRule: existing.fillRule,
      ),
      label: 'Modifier le tracé — ${layer.name}',
    );
  }

  // --- édition de nœuds (geste coalescé, une entrée d'historique) ---------
  String? _nodeEditLayerId;
  VectorData? _nodeEditBase;
  bool _nodeEditChanged = false;

  @override
  void beginNodeEdit(String layerId) {
    final layer = _layer(layerId);
    if (layer == null ||
        layer.kind != LayerKind.vector ||
        layer.vector == null) {
      return;
    }
    _nodeEditLayerId = layerId;
    _nodeEditBase = layer.vector;
    _nodeEditChanged = false;
  }

  VectorData _materialized(VectorData data) {
    if (data.shape != null) {
      final path = data.path.subpaths.isEmpty
          ? data.shape!.toPathData()
          : data.path;
      return VectorData(
        shape: null,
        path: path,
        fill: data.fill,
        stroke: data.stroke,
        fills: data.fills,
        strokes: data.strokes,
        fillRule: data.fillRule,
      );
    }
    return data;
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
    if (!x.isFinite || !y.isFinite) return;
    if (_nodeEditLayerId != layerId) {
      beginNodeEdit(layerId);
    }
    final layer = _layer(layerId);
    if (layer == null || layer.vector == null) return;
    final data = _materialized(layer.vector!);
    final subpaths = data.path.subpaths;
    if (subpath < 0 || subpath >= subpaths.length) return;
    final nodes = subpaths[subpath].nodes;
    if (node < 0 || node >= nodes.length) return;
    final current = nodes[node];
    final PathNodeData updatedNode;
    if (part == 'anchor') {
      updatedNode = PathNodeData(
        point: VectorPointData(x, y),
        inHandle: current.inHandle,
        outHandle: current.outHandle,
        smooth: current.smooth,
      );
    } else {
      final delta = VectorPointData(x - current.point.x, y - current.point.y);
      if (part == 'outHandle') {
        final opposite = current.smooth
            ? VectorPointData(-delta.x, -delta.y)
            : current.inHandle;
        updatedNode = PathNodeData(
          point: current.point,
          inHandle: opposite,
          outHandle: delta,
          smooth: current.smooth,
        );
      } else {
        final opposite = current.smooth
            ? VectorPointData(-delta.x, -delta.y)
            : current.outHandle;
        updatedNode = PathNodeData(
          point: current.point,
          inHandle: delta,
          outHandle: opposite,
          smooth: current.smooth,
        );
      }
    }
    final updatedNodes = List<PathNodeData>.of(nodes);
    updatedNodes[node] = updatedNode;
    final updatedSubpaths = List<SubpathData>.of(subpaths);
    updatedSubpaths[subpath] = SubpathData(
      nodes: updatedNodes,
      closed: subpaths[subpath].closed,
    );
    _replaceVectorData(
      layerId,
      VectorData(
        shape: null,
        path: VectorPathData(updatedSubpaths),
        fill: data.fill,
        stroke: data.stroke,
        fills: data.fills,
        strokes: data.strokes,
        fillRule: data.fillRule,
      ),
      notify: false,
    );
    _nodeEditChanged = true;
  }

  @override
  void endNodeEdit() {
    final layerId = _nodeEditLayerId;
    final changed = _nodeEditChanged;
    _nodeEditLayerId = null;
    _nodeEditBase = null;
    _nodeEditChanged = false;
    if (layerId == null) return;
    if (!changed) return;
    final layer = _layer(layerId);
    if (layer == null) return;
    pushHistory('Modifier le tracé — ${layer.name}', Icons.timeline);
  }

  @override
  void cancelNodeEdit() {
    final layerId = _nodeEditLayerId;
    final base = _nodeEditBase;
    _nodeEditLayerId = null;
    _nodeEditBase = null;
    _nodeEditChanged = false;
    if (layerId == null || base == null) return;
    final layer = _layer(layerId);
    if (layer == null) return;
    layer.vector = base;
    _applyVectorBounds(layer);
    notifyListeners();
  }

  @override
  void deleteNode(String layerId, int subpath, int node) {
    final layer = _layer(layerId);
    final raw = layer?.vector;
    if (layer == null || layer.kind != LayerKind.vector || raw == null) {
      return;
    }
    final data = _materialized(raw);
    final subpaths = data.path.subpaths;
    if (subpath < 0 ||
        subpath >= subpaths.length ||
        node < 0 ||
        node >= subpaths[subpath].nodes.length ||
        subpaths[subpath].nodes.length <= 2) {
      return;
    }
    final updatedSubpaths = List<SubpathData>.of(subpaths);
    final nodes = List<PathNodeData>.of(subpaths[subpath].nodes)
      ..removeAt(node);
    updatedSubpaths[subpath] = SubpathData(
      nodes: nodes,
      closed: subpaths[subpath].closed,
    );
    _replaceVectorData(
      layerId,
      VectorData(
        shape: null,
        path: VectorPathData(updatedSubpaths),
        fill: data.fill,
        stroke: data.stroke,
        fills: data.fills,
        strokes: data.strokes,
        fillRule: data.fillRule,
      ),
      label: 'Modifier le tracé — ${layer.name}',
    );
  }

  static VectorPointData _segmentMidpoint(PathNodeData from, PathNodeData to) {
    final p0 = from.point;
    final p3 = to.point;
    final c1 = VectorPointData(
      p0.x + (from.outHandle?.x ?? 0),
      p0.y + (from.outHandle?.y ?? 0),
    );
    final c2 = VectorPointData(
      p3.x + (to.inHandle?.x ?? 0),
      p3.y + (to.inHandle?.y ?? 0),
    );
    return VectorPointData(
      (p0.x + 3 * c1.x + 3 * c2.x + p3.x) / 8,
      (p0.y + 3 * c1.y + 3 * c2.y + p3.y) / 8,
    );
  }

  @override
  void insertNode(String layerId, int subpath, int node) {
    final layer = _layer(layerId);
    final raw = layer?.vector;
    if (layer == null || layer.kind != LayerKind.vector || raw == null) {
      return;
    }
    final data = _materialized(raw);
    final subpaths = data.path.subpaths;
    if (subpath < 0 ||
        subpath >= subpaths.length ||
        node < 0 ||
        node >= subpaths[subpath].nodes.length) {
      return;
    }
    final sp = subpaths[subpath];
    final next = node + 1 < sp.nodes.length ? node + 1 : (sp.closed ? 0 : -1);
    if (next < 0) return;
    final mid = _segmentMidpoint(sp.nodes[node], sp.nodes[next]);
    final nodes = List<PathNodeData>.of(sp.nodes)
      ..insert(node + 1, PathNodeData(point: mid));
    final updatedSubpaths = List<SubpathData>.of(subpaths);
    updatedSubpaths[subpath] = SubpathData(nodes: nodes, closed: sp.closed);
    _replaceVectorData(
      layerId,
      VectorData(
        shape: null,
        path: VectorPathData(updatedSubpaths),
        fill: data.fill,
        stroke: data.stroke,
        fills: data.fills,
        strokes: data.strokes,
        fillRule: data.fillRule,
      ),
      label: 'Modifier le tracé — ${layer.name}',
    );
  }

  @override
  void setNodeSmooth(String layerId, int subpath, int node) {
    final layer = _layer(layerId);
    final raw = layer?.vector;
    if (layer == null || layer.kind != LayerKind.vector || raw == null) {
      return;
    }
    final data = _materialized(raw);
    final subpaths = data.path.subpaths;
    if (subpath < 0 || subpath >= subpaths.length) return;
    final sp = subpaths[subpath];
    if (node < 0 || node >= sp.nodes.length) return;
    final current = sp.nodes[node];
    bool validHandle(VectorPointData? handle) =>
        handle != null &&
        handle.x.isFinite &&
        handle.y.isFinite &&
        (handle.x != 0 || handle.y != 0);
    final hasHandles =
        validHandle(current.inHandle) || validHandle(current.outHandle);
    final PathNodeData updatedNode;
    if (current.smooth) {
      // Lisse symétrique → poignées indépendantes.
      updatedNode = PathNodeData(
        point: current.point,
        inHandle: current.inHandle,
        outHandle: current.outHandle,
        smooth: false,
      );
    } else if (hasHandles) {
      // Poignées indépendantes → coin net sans poignées.
      updatedNode = PathNodeData(point: current.point, smooth: false);
    } else {
      VectorPointData out;
      VectorPointData inn;
      VectorPointData? prev;
      VectorPointData? next;
      if (node > 0) prev = sp.nodes[node - 1].point;
      if (node < sp.nodes.length - 1) next = sp.nodes[node + 1].point;
      if (sp.closed) {
        prev ??= sp.nodes.last.point;
        next ??= sp.nodes.first.point;
      }
      VectorPointData tangent;
      if (prev != null && next != null) {
        tangent = VectorPointData(
          (next.x - prev.x) * 0.2,
          (next.y - prev.y) * 0.2,
        );
      } else if (next != null) {
        tangent = VectorPointData(
          (next.x - current.point.x) / 3,
          (next.y - current.point.y) / 3,
        );
      } else if (prev != null) {
        tangent = VectorPointData(
          (current.point.x - prev.x) / 3,
          (current.point.y - prev.y) / 3,
        );
      } else {
        tangent = const VectorPointData(10, 0);
      }
      if (tangent.x == 0 && tangent.y == 0) {
        tangent = const VectorPointData(10, 0);
      }
      out = tangent;
      inn = VectorPointData(-tangent.x, -tangent.y);
      updatedNode = PathNodeData(
        point: current.point,
        inHandle: inn,
        outHandle: out,
        smooth: true,
      );
    }
    final nodes = List<PathNodeData>.of(sp.nodes);
    nodes[node] = updatedNode;
    final updatedSubpaths = List<SubpathData>.of(subpaths);
    updatedSubpaths[subpath] = SubpathData(nodes: nodes, closed: sp.closed);
    _replaceVectorData(
      layerId,
      VectorData(
        shape: null,
        path: VectorPathData(updatedSubpaths),
        fill: data.fill,
        stroke: data.stroke,
        fills: data.fills,
        strokes: data.strokes,
        fillRule: data.fillRule,
      ),
      label: 'Modifier le tracé — ${layer.name}',
    );
  }

  @override
  void setNodePosition(
    String layerId,
    int subpath,
    int node,
    double x,
    double y,
  ) {
    if (!x.isFinite || !y.isFinite) return;
    final layer = _layer(layerId);
    final raw = layer?.vector;
    if (layer == null || layer.kind != LayerKind.vector || raw == null) {
      return;
    }
    final data = _materialized(raw);
    final subpaths = data.path.subpaths;
    if (subpath < 0 || subpath >= subpaths.length) return;
    final sp = subpaths[subpath];
    if (node < 0 || node >= sp.nodes.length) return;
    final current = sp.nodes[node];
    if (current.point.x == x && current.point.y == y) return;
    final updatedNodes = List<PathNodeData>.of(sp.nodes);
    updatedNodes[node] = PathNodeData(
      point: VectorPointData(x, y),
      inHandle: current.inHandle,
      outHandle: current.outHandle,
      smooth: current.smooth,
    );
    final updatedSubpaths = List<SubpathData>.of(subpaths);
    updatedSubpaths[subpath] = SubpathData(
      nodes: updatedNodes,
      closed: sp.closed,
    );
    _replaceVectorData(
      layerId,
      VectorData(
        shape: null,
        path: VectorPathData(updatedSubpaths),
        fill: data.fill,
        stroke: data.stroke,
        fills: data.fills,
        strokes: data.strokes,
        fillRule: data.fillRule,
      ),
      label: 'Déplacer le nœud — ${layer.name}',
      historyIcon: Icons.open_with,
    );
  }

  ({
    int startIndex,
    int endIndex,
    double cornerX,
    double cornerY,
    double ux,
    double uy,
    double vx,
    double vy,
    double radius,
    double maxRadius,
    double tanHalf,
    double handleLen,
  })?
  _roundedCornerPair(SubpathData sp, int selectedNode) {
    final len = sp.nodes.length;
    if (len < 3) return null;
    bool validHandle(VectorPointData? handle) =>
        handle != null &&
        handle.x.isFinite &&
        handle.y.isFinite &&
        (handle.x != 0 || handle.y != 0);
    ({
      int startIndex,
      int endIndex,
      double cornerX,
      double cornerY,
      double ux,
      double uy,
      double vx,
      double vy,
      double radius,
      double maxRadius,
      double tanHalf,
      double handleLen,
    })?
    at(int startIndex) {
      if (startIndex < 0 || startIndex + 1 >= len) return null;
      final endIndex = startIndex + 1;
      final prevIndex = startIndex > 0
          ? startIndex - 1
          : (sp.closed ? len - 1 : -1);
      final nextIndex = endIndex + 1 < len
          ? endIndex + 1
          : (sp.closed ? 0 : -1);
      if (prevIndex < 0 ||
          nextIndex < 0 ||
          prevIndex == endIndex ||
          nextIndex == startIndex ||
          prevIndex == nextIndex) {
        return null;
      }
      final start = sp.nodes[startIndex];
      final end = sp.nodes[endIndex];
      final prev = sp.nodes[prevIndex];
      final next = sp.nodes[nextIndex];
      if (start.smooth ||
          end.smooth ||
          validHandle(start.inHandle) ||
          validHandle(end.outHandle) ||
          validHandle(prev.outHandle) ||
          validHandle(next.inHandle)) {
        return null;
      }
      final out = start.outHandle;
      final inn = end.inHandle;
      if (out == null ||
          !validHandle(out) ||
          inn == null ||
          !validHandle(inn)) {
        return null;
      }
      final outLen = math.sqrt(out.x * out.x + out.y * out.y);
      final inLen = math.sqrt(inn.x * inn.x + inn.y * inn.y);
      final d1x = out.x / outLen;
      final d1y = out.y / outLen;
      final d2x = inn.x / inLen;
      final d2y = inn.y / inLen;
      final rhsX = end.point.x - start.point.x;
      final rhsY = end.point.y - start.point.y;
      final det = -d1x * d2y + d2x * d1y;
      if (!det.isFinite || det.abs() <= 1e-4) return null;
      final t = (-rhsX * d2y + d2x * rhsY) / det;
      final s = (d1x * rhsY - d1y * rhsX) / det;
      if (!t.isFinite || !s.isFinite || t <= 1e-6 || s <= 1e-6) {
        return null;
      }
      final tolerance = 0.01 * math.max(1.0, math.max(t.abs(), s.abs()));
      if ((t - s).abs() > tolerance) return null;
      final cornerX = start.point.x + d1x * t;
      final cornerY = start.point.y + d1y * t;
      if (!cornerX.isFinite || !cornerY.isFinite) return null;
      final ux = prev.point.x - cornerX;
      final uy = prev.point.y - cornerY;
      final vx = next.point.x - cornerX;
      final vy = next.point.y - cornerY;
      final uLen = math.sqrt(ux * ux + uy * uy);
      final vLen = math.sqrt(vx * vx + vy * vy);
      if (!uLen.isFinite || !vLen.isFinite || uLen <= 1e-6 || vLen <= 1e-6) {
        return null;
      }
      final uxNorm = ux / uLen;
      final uyNorm = uy / uLen;
      final vxNorm = vx / vLen;
      final vyNorm = vy / vLen;
      final startVx = start.point.x - cornerX;
      final startVy = start.point.y - cornerY;
      final endVx = end.point.x - cornerX;
      final endVy = end.point.y - cornerY;
      final startLen = math.sqrt(startVx * startVx + startVy * startVy);
      final endLen = math.sqrt(endVx * endVx + endVy * endVy);
      if (startLen <= 1e-6 || endLen <= 1e-6) return null;
      final startDirDiff = math.sqrt(
        math.pow(startVx / startLen - uxNorm, 2) +
            math.pow(startVy / startLen - uyNorm, 2),
      );
      final endDirDiff = math.sqrt(
        math.pow(endVx / endLen - vxNorm, 2) +
            math.pow(endVy / endLen - vyNorm, 2),
      );
      final handleDir1 = math.sqrt(
        math.pow(d1x + uxNorm, 2) + math.pow(d1y + uyNorm, 2),
      );
      final handleDir2 = math.sqrt(
        math.pow(d2x + vxNorm, 2) + math.pow(d2y + vyNorm, 2),
      );
      if (startDirDiff > 0.02 ||
          endDirDiff > 0.02 ||
          handleDir1 > 0.02 ||
          handleDir2 > 0.02) {
        return null;
      }
      final cosTheta = (uxNorm * vxNorm + uyNorm * vyNorm).clamp(-1.0, 1.0);
      final sinTheta = math.sqrt(math.max(0.0, 1.0 - cosTheta * cosTheta));
      if (sinTheta < 0.05) return null;
      final tanHalf = sinTheta / math.max(1.0 + cosTheta, 1e-6);
      if (!tanHalf.isFinite || tanHalf <= 1e-6) return null;
      final tangent = 0.5 * (startLen + endLen);
      final radius = tangent * tanHalf;
      final theta = math.atan2(sinTheta, cosTheta).clamp(0.0, math.pi);
      final handleLen = (4.0 / 3.0) * math.tan(theta / 4.0) * radius;
      final handleTolerance = 0.02 * math.max(handleLen, 1.0) + 1e-6;
      if ((outLen - handleLen).abs() > handleTolerance ||
          (inLen - handleLen).abs() > handleTolerance) {
        return null;
      }
      final maxRadius = 0.5 * math.min(uLen, vLen) * tanHalf;
      if (!radius.isFinite || !maxRadius.isFinite || maxRadius <= 1e-6) {
        return null;
      }
      return (
        startIndex: startIndex,
        endIndex: endIndex,
        cornerX: cornerX,
        cornerY: cornerY,
        ux: uxNorm,
        uy: uyNorm,
        vx: vxNorm,
        vy: vyNorm,
        radius: radius,
        maxRadius: maxRadius,
        tanHalf: tanHalf,
        handleLen: handleLen,
      );
    }

    return at(selectedNode) ?? (selectedNode > 0 ? at(selectedNode - 1) : null);
  }

  @override
  void roundNodeCorner(String layerId, int subpath, int node, double radius) {
    final layer = _layer(layerId);
    final raw = layer?.vector;
    if (layer == null ||
        layer.kind != LayerKind.vector ||
        raw == null ||
        !radius.isFinite ||
        radius < 0) {
      return;
    }
    final data = _materialized(raw);
    final subpaths = data.path.subpaths;
    if (subpath < 0 || subpath >= subpaths.length) return;
    final sp = subpaths[subpath];
    final len = sp.nodes.length;
    if (len < 3 || node < 0 || node >= len) return;
    final pair = _roundedCornerPair(sp, node);
    if (pair != null) {
      final effective = math.min(radius, pair.maxRadius);
      final List<PathNodeData> updatedNodes;
      if (effective <= 1e-6) {
        updatedNodes = <PathNodeData>[
          ...sp.nodes.sublist(0, pair.startIndex),
          PathNodeData(point: VectorPointData(pair.cornerX, pair.cornerY)),
          ...sp.nodes.sublist(pair.endIndex + 1),
        ];
      } else {
        final tangent = effective / pair.tanHalf;
        final handleLen =
            pair.handleLen * (effective / math.max(pair.radius, 1e-6));
        updatedNodes = List<PathNodeData>.of(sp.nodes);
        updatedNodes[pair.startIndex] = PathNodeData(
          point: VectorPointData(
            pair.cornerX + pair.ux * tangent,
            pair.cornerY + pair.uy * tangent,
          ),
          outHandle: VectorPointData(
            -pair.ux * handleLen,
            -pair.uy * handleLen,
          ),
        );
        updatedNodes[pair.endIndex] = PathNodeData(
          point: VectorPointData(
            pair.cornerX + pair.vx * tangent,
            pair.cornerY + pair.vy * tangent,
          ),
          inHandle: VectorPointData(-pair.vx * handleLen, -pair.vy * handleLen),
        );
      }
      final updatedSubpaths = List<SubpathData>.of(subpaths);
      updatedSubpaths[subpath] = SubpathData(
        nodes: updatedNodes,
        closed: sp.closed,
      );
      _replaceVectorData(
        layerId,
        VectorData(
          shape: null,
          path: VectorPathData(updatedSubpaths),
          fill: data.fill,
          stroke: data.stroke,
          fills: data.fills,
          strokes: data.strokes,
          fillRule: data.fillRule,
        ),
        label: 'Arrondir le coin — ${layer.name}',
      );
      return;
    }
    if (radius <= 0) return;
    final prevIndex = node > 0 ? node - 1 : (sp.closed ? len - 1 : -1);
    final nextIndex = node + 1 < len ? node + 1 : (sp.closed ? 0 : -1);
    if (prevIndex < 0 || nextIndex < 0 || prevIndex == nextIndex) return;
    bool validHandle(VectorPointData? handle) =>
        handle != null &&
        handle.x.isFinite &&
        handle.y.isFinite &&
        (handle.x != 0 || handle.y != 0);
    final corner = sp.nodes[node];
    final prev = sp.nodes[prevIndex];
    final next = sp.nodes[nextIndex];
    if (corner.smooth ||
        validHandle(corner.inHandle) ||
        validHandle(corner.outHandle) ||
        validHandle(prev.outHandle) ||
        validHandle(next.inHandle)) {
      return;
    }
    final ux = prev.point.x - corner.point.x;
    final uy = prev.point.y - corner.point.y;
    final vx = next.point.x - corner.point.x;
    final vy = next.point.y - corner.point.y;
    final uLen = math.sqrt(ux * ux + uy * uy);
    final vLen = math.sqrt(vx * vx + vy * vy);
    if (!uLen.isFinite || !vLen.isFinite || uLen <= 1e-6 || vLen <= 1e-6) {
      return;
    }
    final u = VectorPointData(ux / uLen, uy / uLen);
    final v = VectorPointData(vx / vLen, vy / vLen);
    final cosTheta = (u.x * v.x + u.y * v.y).clamp(-1.0, 1.0);
    final sinTheta = math.sqrt(math.max(0.0, 1.0 - cosTheta * cosTheta));
    if (sinTheta < 0.05) return;
    final tanHalf = sinTheta / math.max(1.0 + cosTheta, 1e-6);
    if (!tanHalf.isFinite || tanHalf <= 1e-6) return;
    final maxTangent = 0.5 * math.min(uLen, vLen);
    final maxRadius = maxTangent * tanHalf;
    final effectiveRadius = math.min(radius, maxRadius);
    if (!effectiveRadius.isFinite || effectiveRadius <= 1e-6) return;
    final tangent = math.min(effectiveRadius / tanHalf, maxTangent);
    final theta = math.atan2(sinTheta, cosTheta).clamp(0.0, math.pi);
    final handleLen = (4.0 / 3.0) * math.tan(theta / 4.0) * effectiveRadius;
    if (!tangent.isFinite || !handleLen.isFinite) return;
    final start = PathNodeData(
      point: VectorPointData(
        corner.point.x + u.x * tangent,
        corner.point.y + u.y * tangent,
      ),
      outHandle: VectorPointData(-u.x * handleLen, -u.y * handleLen),
    );
    final end = PathNodeData(
      point: VectorPointData(
        corner.point.x + v.x * tangent,
        corner.point.y + v.y * tangent,
      ),
      inHandle: VectorPointData(-v.x * handleLen, -v.y * handleLen),
    );
    final updatedNodes = <PathNodeData>[
      ...sp.nodes.sublist(0, node),
      start,
      end,
      ...sp.nodes.sublist(node + 1),
    ];
    final updatedSubpaths = List<SubpathData>.of(subpaths);
    updatedSubpaths[subpath] = SubpathData(
      nodes: updatedNodes,
      closed: sp.closed,
    );
    _replaceVectorData(
      layerId,
      VectorData(
        shape: null,
        path: VectorPathData(updatedSubpaths),
        fill: data.fill,
        stroke: data.stroke,
        fills: data.fills,
        strokes: data.strokes,
        fillRule: data.fillRule,
      ),
      label: 'Arrondir le coin — ${layer.name}',
    );
  }

  @override
  void booleanVectorLayers(String baseId, String otherId, String operation) {
    final baseIndex = _layers.indexWhere((l) => l.id == baseId);
    final otherIndex = _layers.indexWhere((l) => l.id == otherId);
    if (baseIndex < 0 || otherIndex < 0 || baseId == otherId) return;
    final base = _layers[baseIndex];
    final other = _layers[otherIndex];
    final baseIsVector = base.kind == LayerKind.vector;
    final otherIsVector = other.kind == LayerKind.vector;
    final baseIsRaster = base.kind == LayerKind.raster;
    final otherIsRaster = other.kind == LayerKind.raster;
    if ((!baseIsVector && !baseIsRaster) ||
        (!otherIsVector && !otherIsRaster)) {
      return;
    }
    if (baseIsVector && otherIsVector) {
      final baseData = base.vector ?? const VectorData();
      final otherData = other.vector ?? const VectorData();
      final subpaths = <SubpathData>[];
      switch (operation) {
        case 'subtract':
          subpaths.addAll(baseData.path.subpaths);
        case 'intersect':
          subpaths.addAll(baseData.path.subpaths);
        case 'exclude':
          subpaths
            ..addAll(baseData.path.subpaths)
            ..addAll(otherData.path.subpaths);
        default:
          subpaths
            ..addAll(baseData.path.subpaths)
            ..addAll(otherData.path.subpaths);
      }
      base.vector = baseData.copyWith(
        clearShape: true,
        path: VectorPathData(subpaths),
        fillRule: 'nonzero',
      );
      _applyVectorBounds(base);
    } else if (baseIsVector && !otherIsVector) {
      // Pixel au-dessus / Vecteur en dessous : la soustraction garde le
      // vecteur, les autres opérations le transforment en calque pixel.
      if (operation != 'subtract') {
        final doc = _document;
        _layers[baseIndex] = PixelityLayer(
          id: base.id,
          name: base.name,
          kind: LayerKind.raster,
          opacity: base.opacity,
          blend: base.blend,
          visible: base.visible,
          locked: base.locked,
          hasMask: base.hasMask,
          depth: base.depth,
          subtitle: doc == null
              ? base.subtitle
              : '${doc.width} × ${doc.height} px',
          expanded: base.expanded,
          transform: base.transform,
          styles: base.styles,
          effects: base.effects,
          boundsX: base.boundsX,
          boundsY: base.boundsY,
          width: base.width,
          height: base.height,
        );
      }
    }
    // Vecteur au-dessus / Pixel en dessous ou Pixel/Pixel : le calque du
    // dessous conserve son type et reçoit le résultat (pas de pixels simulés
    // dans le double de test).
    final baseName = base.name;
    _layers.removeWhere((l) => l.id == otherId);
    _selectedLayerId = baseId;
    final label = switch (operation) {
      'subtract' => 'Soustraction',
      'intersect' => 'Intersection',
      'exclude' => 'Exclusion',
      _ => 'Union',
    };
    pushHistory('$label — $baseName', Icons.join_full);
    notifyListeners();
  }

  @override
  void addTextLayer(TextData data) {
    final snippet = data.content.trim().replaceAll('\n', ' ');
    final short = snippet.length > 22
        ? '${snippet.substring(0, 22)}…'
        : snippet;
    final name = short.isEmpty ? 'Texte' : 'Texte — $short';
    final layer = PixelityLayer(
      id: 'l-${++_seq}',
      name: name,
      kind: LayerKind.text,
      subtitle: '${data.fontFamily} · ${data.fontSize.round()} px',
      text: data,
    );
    _applyTextBounds(layer);
    _layers.insert(0, layer);
    _selectedLayerId = layer.id;
    pushHistory('Texte — ${data.fontFamily}', Icons.title);
    notifyListeners();
  }

  @override
  void updateTextLayer(String id, TextData data) {
    final l = _layer(id);
    if (l == null || l.kind != LayerKind.text) return;
    l.text = data;
    _applyTextBounds(l);
    l.subtitle = '${data.fontFamily} · ${data.fontSize.round()} px';
    final snippet = data.content.trim().replaceAll('\n', ' ');
    if (snippet.isNotEmpty) {
      final short = snippet.length > 22
          ? '${snippet.substring(0, 22)}…'
          : snippet;
      l.name = 'Texte — $short';
    }
    pushHistory('Modifier le texte — ${l.name}', Icons.edit_outlined);
    notifyListeners();
  }

  @override
  void convertTextToVector(String id) {
    final index = _layers.indexWhere((l) => l.id == id);
    if (index < 0) return;
    final l = _layers[index];
    if (l.kind != LayerKind.text) return;
    final data = l.text ?? const TextData();
    final path = VectorPathData([
      SubpathData(
        nodes: [
          PathNodeData(point: VectorPointData(data.x, data.y)),
          PathNodeData(
            point: VectorPointData(data.x + data.fontSize * 2, data.y),
          ),
          PathNodeData(
            point: VectorPointData(
              data.x + data.fontSize * 2,
              data.y + data.fontSize,
            ),
          ),
          PathNodeData(point: VectorPointData(data.x, data.y + data.fontSize)),
        ],
        closed: true,
      ),
    ]);
    final converted = PixelityLayer(
      id: l.id,
      name: 'Contour — ${l.name}',
      kind: LayerKind.vector,
      opacity: l.opacity,
      blend: l.blend,
      visible: l.visible,
      locked: l.locked,
      hasMask: l.hasMask,
      depth: l.depth,
      subtitle: 'Contour vectoriel',
      expanded: l.expanded,
      transform: l.transform,
      vector: VectorData(path: path, fill: FillData.solid(data.colorArgb)),
      styles: l.styles,
      effects: [
        for (final fx in l.effects)
          EffectInstance(id: fx.id, effectId: fx.effectId, enabled: fx.enabled),
      ],
    );
    _applyVectorBounds(converted);
    _layers[index] = converted;
    _selectedLayerId = converted.id;
    pushHistory('Convertir en contour — ${converted.name}', Icons.gesture);
    notifyListeners();
  }

  @override
  void tramerLayers(Iterable<String> ids) {
    final requested = ids.toSet();
    if (requested.isEmpty) return;
    final convertedIds = <String>[];
    final convertedNames = <String>[];
    var index = 0;
    while (index < _layers.length) {
      final layer = _layers[index];
      if (!requested.contains(layer.id) || layer.kind == LayerKind.raster) {
        index++;
        continue;
      }
      if (layer.kind == LayerKind.group) {
        final depth = layer.depth;
        var end = index + 1;
        while (end < _layers.length && _layers[end].depth > depth) {
          end++;
        }
        _layers.removeRange(index + 1, end);
      }
      final width = layer.width > 0 ? layer.width : (_document?.width ?? 0);
      final height = layer.height > 0 ? layer.height : (_document?.height ?? 0);
      final converted = PixelityLayer(
        id: layer.id,
        name: layer.name,
        kind: LayerKind.raster,
        opacity: layer.opacity,
        blend: layer.blend,
        visible: layer.visible,
        locked: layer.locked,
        hasMask: layer.hasMask,
        depth: layer.depth,
        subtitle: '$width × $height px',
        expanded: layer.expanded,
        transform: layer.transform,
        styles: layer.styles,
        effects: [
          for (final fx in layer.effects)
            EffectInstance(
              id: fx.id,
              effectId: fx.effectId,
              enabled: fx.enabled,
            ),
        ],
        boundsX: layer.boundsX,
        boundsY: layer.boundsY,
        width: width,
        height: height,
      );
      _layers[index] = converted;
      convertedIds.add(converted.id);
      convertedNames.add(converted.name);
      index++;
    }
    if (convertedIds.isEmpty) return;
    if (_selectedLayerId != null &&
        !_layers.any((layer) => layer.id == _selectedLayerId)) {
      _selectedLayerId = convertedIds.first;
    }
    final label = convertedNames.length == 1
        ? 'Tramer — ${convertedNames.first}'
        : 'Tramer — ${convertedNames.length} calques';
    pushHistory(label, Icons.photo_outlined);
    notifyListeners();
  }

  @override
  void setLayerStyle(String id, LayerStyleData? style) {
    final l = _layer(id);
    if (l == null) return;
    l.styles = (style == null || style.isEmpty) ? null : style;
    pushHistory('Style de calque — ${l.name}', Icons.auto_awesome);
    notifyListeners();
  }

  // --- actions automatiques classiques (M8) -------------------------------

  @override
  String? get lastErrorMessage => _lastErrorMessage;

  void _insertAdjustmentSilently(
    AdjustmentSpec spec,
    Map<String, num> numbers,
  ) {
    final id = 'adj-${++_seq}';
    _applied.insert(0, AppliedAdjustment(id, spec));
    final layerId = 'l-${++_seq}';
    _layers.insert(
      0,
      PixelityLayer(
        id: layerId,
        name: 'Réglage — ${spec.name}',
        kind: LayerKind.adjustment,
        subtitle: spec.summary,
      ),
    );
    _selectedLayerId = layerId;
    for (final entry in numbers.entries) {
      _values['adj:$id/${entry.key}'] = entry.value;
    }
  }

  @override
  Future<bool> autoEnhance({double strength = 0.7, bool preserveTone = true}) {
    final doc = _document;
    if (doc == null) {
      _lastErrorMessage = 'Aucun document ouvert.';
      return Future.value(false);
    }
    final s = strength.isFinite ? strength.clamp(0.0, 1.0).toDouble() : 0.7;
    _lastErrorMessage = null;
    final previousSelection = _selectedLayerId;
    AdjustmentSpec specOf(String id) =>
        catalog.adjustments.firstWhere((a) => a.id == id);
    _insertAdjustmentSilently(specOf('whiteBalance'), {
      'temperature': 6500 + 400 * s,
      'tint': 0,
    });
    _insertAdjustmentSilently(specOf('exposure'), {
      'exposure': (preserveTone ? 0.35 : 0.65) * s,
      'contrast': 0.15 * s,
    });
    _insertAdjustmentSilently(specOf('levels'), {
      'inBlack': 0.02 * s,
      'inWhite': 1 - 0.05 * s,
    });
    _insertAdjustmentSilently(specOf('vibrance'), {
      'vibrance': 0.25 * s,
      'saturation': 0.10 * s,
    });
    _selectedLayerId = previousSelection;
    pushHistory('Amélioration automatique — ${doc.name}', Icons.auto_awesome);
    return Future.value(true);
  }

  @override
  Future<bool> removeBackground({
    String? layerId,
    double tolerance = 0.1,
    bool edgeRefine = true,
    double feather = 1,
    bool sampleAll = false,
  }) {
    if (_document == null) {
      _lastErrorMessage = 'Aucun document ouvert.';
      return Future.value(false);
    }
    final targetId = layerId ?? selectedLayer?.id;
    final layer = targetId == null ? null : _layer(targetId);
    if (layer == null) {
      _lastErrorMessage = 'Calque introuvable : ${targetId ?? ''}';
      return Future.value(false);
    }
    if (layer.kind != LayerKind.raster) {
      _lastErrorMessage =
          'Le calque « ${layer.name} » n\'est pas un calque raster.';
      return Future.value(false);
    }
    if (layer.locked) {
      _lastErrorMessage = 'Le calque « ${layer.name} » est verrouillé.';
      return Future.value(false);
    }
    _lastErrorMessage = null;
    layer.hasMask = true;
    pushHistory('Suppression de fond — ${layer.name}', Icons.masks_outlined);
    return Future.value(true);
  }

  @override
  Future<bool> autoCrop({
    double? angleDegrees,
    bool autoCrop = true,
    String ratio = 'Libre',
  }) {
    final doc = _document;
    if (doc == null) {
      _lastErrorMessage = 'Aucun document ouvert.';
      return Future.value(false);
    }
    _lastErrorMessage = null;
    final angle = angleDegrees != null && angleDegrees.isFinite
        ? angleDegrees.clamp(-45.0, 45.0).toDouble()
        : 0.0;
    var width = doc.width.toDouble();
    var height = doc.height.toDouble();
    double? aspect;
    switch (ratio) {
      case '1:1':
        aspect = 1.0;
      case '4:3':
        aspect = 4 / 3;
      case '3:2':
        aspect = 1.5;
      case '16:9':
        aspect = 16 / 9;
      case '9:16':
        aspect = 9 / 16;
      case 'Original':
        aspect = doc.width / doc.height;
    }
    if (aspect != null) {
      var w = width;
      var h = w / aspect;
      if (h > height) {
        h = height;
        w = h * aspect;
      }
      width = w.floorToDouble().clamp(1, doc.width.toDouble());
      height = h.floorToDouble().clamp(1, doc.height.toDouble());
    } else if (autoCrop) {
      final insetX = (width * 0.02).roundToDouble();
      final insetY = (height * 0.02).roundToDouble();
      width = (width - insetX * 2).clamp(1, doc.width.toDouble());
      height = (height - insetY * 2).clamp(1, doc.height.toDouble());
    }
    final x = ((doc.width - width) / 2).floorToDouble();
    final y = ((doc.height - height) / 2).floorToDouble();
    _crop = CropState(
      x: x,
      y: y,
      width: width.round().clamp(1, 1 << 31),
      height: height.round().clamp(1, 1 << 31),
      angleDegrees: angle,
    );
    pushHistory('Recadrage automatique — ${doc.name}', Icons.crop);
    return Future.value(true);
  }

  String _factorLabel(double factor) {
    if ((factor - factor.roundToDouble()).abs() < 1e-3) {
      return '${factor.round()}';
    }
    return factor.toString().replaceAll('.', ',');
  }

  @override
  Future<bool> superResolution({
    double factor = 2,
    bool denoise = true,
    bool face = true,
    String engine = 'Local (recommandé)',
  }) {
    final doc = _document;
    if (doc == null) {
      _lastErrorMessage = 'Aucun document ouvert.';
      return Future.value(false);
    }
    final normalized = engine.trim().toLowerCase();
    if (normalized == 'serveur' || normalized == 'server') {
      _lastErrorMessage =
          'Moteur serveur indisponible en M8 (aucun appel réseau).';
      return Future.value(false);
    }
    const factors = [1.5, 2.0, 3.0, 4.0];
    final applied =
        factor.isFinite &&
            factors.any((allowed) => (factor - allowed).abs() <= 1e-3)
        ? factor
        : 2.0;
    final newWidth = math.max(1, (doc.width * applied).round());
    final newHeight = math.max(1, (doc.height * applied).round());
    final pixels = newWidth * newHeight;
    if (pixels > 100000000) {
      _lastErrorMessage =
          'Sortie $newWidth×$newHeight ($pixels pixels) au-delà du garde-fou 100 MP.';
      return Future.value(false);
    }
    _lastErrorMessage = null;
    final scaleX = newWidth / doc.width;
    final scaleY = newHeight / doc.height;
    _document = PixelityDocument(
      name: doc.name,
      width: newWidth,
      height: newHeight,
      resolution: doc.resolution,
      colorSpace: doc.colorSpace,
      bitDepth: doc.bitDepth,
      dirty: true,
      seed: doc.seed,
      fileLocation: doc.fileLocation,
    );
    final oldSubtitle = '${doc.width} × ${doc.height} px';
    for (final layer in _layers) {
      final t = layer.transform;
      layer.transform = LayerTransform(
        a: t.a,
        b: t.b,
        c: t.c,
        d: t.d,
        e: t.e * scaleX,
        f: t.f * scaleY,
      );
      if (layer.kind == LayerKind.raster) {
        layer.boundsX = (layer.boundsX * scaleX).round();
        layer.boundsY = (layer.boundsY * scaleY).round();
        layer.width = (layer.width * scaleX).round();
        layer.height = (layer.height * scaleY).round();
        if (layer.subtitle == oldSubtitle) {
          layer.subtitle = '$newWidth × $newHeight px';
        }
      }
    }
    final crop = _crop;
    if (crop != null) {
      _crop = CropState(
        x: crop.x * scaleX,
        y: crop.y * scaleY,
        width: (crop.width * scaleX).round().clamp(1, newWidth),
        height: (crop.height * scaleY).round().clamp(1, newHeight),
        angleDegrees: crop.angleDegrees,
      );
    }
    pushHistory(
      'Super résolution ×${_factorLabel(applied)} — ${doc.name}',
      Icons.zoom_in,
    );
    return Future.value(true);
  }

  // --- effets non destructifs (M8) ----------------------------------------
  String _effectLabel(String effectId) =>
      catalog.effectById(effectId)?.name ?? effectId;

  @override
  void addEffect(String layerId, String effectId) {
    final layer = _layer(layerId);
    if (layer == null) return;
    final spec = catalog.effectById(effectId.trim());
    if (spec == null) return;
    final instanceId = 'fx-${++_seq}';
    // Reporter les réglages en cours d'édition (propriétaires brouillon
    // `effect:<effectId>` / `effectMeta:<effectId>`) sur la nouvelle instance.
    final copied = <String, Object?>{};
    _values.forEach((key, value) {
      for (final prefix in const ['effect', 'effectMeta']) {
        final from = '$prefix:${spec.id}/';
        if (key.startsWith(from)) {
          copied['$prefix:$instanceId/${key.substring(from.length)}'] = value;
        }
      }
    });
    _values.addAll(copied.cast<String, Object>());
    layer.effects = [
      ...layer.effects,
      EffectInstance(id: instanceId, effectId: spec.id),
    ];
    pushHistory('Effet — ${spec.name}', Icons.auto_awesome);
  }

  @override
  void removeEffect(String layerId, String instanceId) {
    final layer = _layer(layerId);
    if (layer == null) return;
    final index = layer.effects.indexWhere((fx) => fx.id == instanceId);
    if (index < 0) return;
    final removed = layer.effects[index];
    layer.effects = [...layer.effects.where((fx) => fx.id != instanceId)];
    _values.removeWhere(
      (k, _) =>
          k.startsWith('effect:$instanceId/') ||
          k.startsWith('effectMeta:$instanceId/'),
    );
    pushHistory(
      'Supprimer l\'effet — ${_effectLabel(removed.effectId)}',
      Icons.delete_outline,
    );
  }

  @override
  void toggleEffect(String layerId, String instanceId) {
    final layer = _layer(layerId);
    if (layer == null) return;
    final index = layer.effects.indexWhere((fx) => fx.id == instanceId);
    if (index < 0) return;
    final current = layer.effects[index];
    final updated = current.copyWith(enabled: !current.enabled);
    final next = [...layer.effects];
    next[index] = updated;
    layer.effects = next;
    pushHistory(
      '${updated.enabled ? 'Activer' : 'Désactiver'} l\'effet — '
      '${_effectLabel(updated.effectId)}',
      Icons.visibility,
    );
  }

  @override
  void moveEffect(String layerId, String instanceId, int delta) {
    final layer = _layer(layerId);
    if (layer == null) return;
    final from = layer.effects.indexWhere((fx) => fx.id == instanceId);
    if (from < 0) return;
    final to = (from + delta).clamp(0, layer.effects.length - 1);
    if (to == from) return;
    final next = [...layer.effects];
    final moved = next.removeAt(from);
    next.insert(to, moved);
    layer.effects = next;
    pushHistory('Réordonner les effets — ${layer.name}', Icons.swap_vert);
  }

  @override
  void rasterizeEffects(String layerId) {
    final layer = _layer(layerId);
    if (layer == null || layer.effects.isEmpty) return;
    for (final fx in layer.effects) {
      _values.removeWhere(
        (k, _) =>
            k.startsWith('effect:${fx.id}/') ||
            k.startsWith('effectMeta:${fx.id}/'),
      );
    }
    layer.effects = [];
    pushHistory('Rastériser les effets — ${layer.name}', Icons.layers);
  }

  // --- historique ---------------------------------------------------------
  @override
  void undo() {
    if (!canUndo) return;
    _warpLayerId = null;
    _warpChanged = false;
    _historyIndex -= 1;
    if (_historyIndex < _effectStates.length) {
      _restoreEffects(_effectStates[_historyIndex]);
    }
    notifyListeners();
  }

  @override
  void redo() {
    if (!canRedo) return;
    _warpLayerId = null;
    _warpChanged = false;
    _historyIndex += 1;
    if (_historyIndex < _effectStates.length) {
      _restoreEffects(_effectStates[_historyIndex]);
    }
    notifyListeners();
  }

  @override
  void jumpHistory(int index) {
    if (index < 0 || index >= _history.length) return;
    _warpLayerId = null;
    _warpChanged = false;
    _historyIndex = index;
    if (_historyIndex < _effectStates.length) {
      _restoreEffects(_effectStates[_historyIndex]);
    }
    notifyListeners();
  }

  @override
  void pushHistory(String label, IconData icon) {
    if (_historyIndex < _history.length - 1) {
      _history.removeRange(_historyIndex + 1, _history.length);
      if (_effectStates.length > _historyIndex + 1) {
        _effectStates.removeRange(_historyIndex + 1, _effectStates.length);
      }
    }
    _history.add(HistoryEntry(label, icon: icon));
    if (_history.length > _undoDepth) {
      _history.removeAt(0);
      if (_effectStates.isNotEmpty) _effectStates.removeAt(0);
    }
    while (_effectStates.length < _history.length - 1) {
      _effectStates.add(_captureEffects());
    }
    _effectStates.add(_captureEffects());
    _historyIndex = _history.length - 1;
    _document?.dirty = true;
    notifyListeners();
  }

  // --- recadrage ----------------------------------------------------------
  CropState? _crop;

  @override
  CropState? get crop => _crop;

  @override
  void applyCrop({
    required double x,
    required double y,
    required double width,
    required double height,
    double angleDegrees = 0,
  }) {
    if (_document == null) return;
    _crop = CropState(
      x: x,
      y: y,
      width: width.round().clamp(1, 1 << 31),
      height: height.round().clamp(1, 1 << 31),
      angleDegrees: angleDegrees,
    );
    notifyListeners();
  }

  @override
  void clearCrop() {
    if (_crop == null) return;
    _crop = null;
    notifyListeners();
  }

  @override
  void resizeCanvas({required int width, required int height}) {
    final doc = _document;
    if (doc == null) return;
    if (width <= 0 || height <= 0 || width > 30000 || height > 30000) {
      return;
    }
    if (_crop == null && doc.width == width && doc.height == height) return;
    final oldSubtitle = '${doc.width} × ${doc.height} px';
    final newSubtitle = '$width × $height px';
    _document = PixelityDocument(
      name: doc.name,
      width: width,
      height: height,
      resolution: doc.resolution,
      colorSpace: doc.colorSpace,
      bitDepth: doc.bitDepth,
      dirty: true,
      seed: doc.seed,
      fileLocation: doc.fileLocation,
    );
    _crop = null;
    for (final layer in _layers) {
      if (layer.kind == LayerKind.raster && layer.subtitle == oldSubtitle) {
        layer.subtitle = newSubtitle;
      }
    }
    pushHistory('Redimensionner le canvas — $width × $height', Icons.crop);
    notifyListeners();
  }

  @override
  void cropLayers({
    required double x,
    required double y,
    required double width,
    required double height,
  }) {
    if (_document == null || width <= 0 || height <= 0) return;
    if (!canCropSelectedLayer) return;
    final layer = selectedLayer!;
    if (layer.kind == LayerKind.vector) {
      final data = layer.vector;
      if (data != null) {
        final clip = Rect.fromLTRB(x, y, x + width, y + height);
        final transform = layer.transform;
        final subpaths = <SubpathData>[];
        for (final subpath in data.path.subpaths) {
          final points = [
            for (final node in subpath.nodes)
              transform.applyPoint(Offset(node.point.x, node.point.y)),
          ];
          if (points.length < 2) continue;
          bool inside(Offset p) =>
              p.dx >= clip.left &&
              p.dx <= clip.right &&
              p.dy >= clip.top &&
              p.dy <= clip.bottom;
          if (points.every(inside)) {
            subpaths.add(subpath);
            continue;
          }
          PathNodeData toLocal(Offset p) {
            final local = transform.inversePoint(p) ?? p;
            return PathNodeData(point: VectorPointData(local.dx, local.dy));
          }

          if (subpath.closed && points.length >= 3) {
            var polygon = points;
            if ((polygon.first - polygon.last).distance <= 1e-3) {
              polygon = polygon.sublist(0, polygon.length - 1);
            }
            final clipped = _clipPolygonRect(polygon, clip);
            if (clipped.length >= 3) {
              subpaths.add(
                SubpathData(
                  nodes: [for (final p in clipped) toLocal(p)],
                  closed: true,
                ),
              );
            }
          } else {
            for (final segment in _clipPolylineRect(points, clip)) {
              if (segment.length >= 2) {
                subpaths.add(
                  SubpathData(
                    nodes: [for (final p in segment) toLocal(p)],
                    closed: false,
                  ),
                );
              }
            }
          }
        }
        layer.vector = data.copyWith(
          clearShape: true,
          path: VectorPathData(subpaths),
        );
        layer.subtitle = 'Tracé · ${subpaths.length} sous-tracé(s)';
        _applyVectorBounds(layer);
      }
    }
    pushHistory('Rogner — ${layer.name}', Icons.crop);
    notifyListeners();
  }

  static const _selectionTools = {
    'select',
    'selectRect',
    'selectEllipse',
    'lasso',
    'polygon',
    'wand',
  };

  ControlSpec? _toolOption(String ownerId, String controlId) {
    if (!ownerId.startsWith('tool:')) return null;
    final toolId = ownerId.substring('tool:'.length);
    for (final tool in catalog.tools) {
      if (tool.id != toolId) continue;
      for (final option in tool.options) {
        if (option.id == controlId) return option;
      }
    }
    return null;
  }

  double _toolNumber(String ownerId, String controlId) {
    final control = _toolOption(ownerId, controlId);
    if (control == null) return 0;
    return numberValue(ownerId, control).toDouble();
  }

  @override
  void runToolAction(String ownerId, String controlId) {
    final toolId = ownerId.startsWith('tool:') ? ownerId.substring(5) : '';
    if (_selectionTools.contains(toolId)) {
      switch (controlId) {
        case 'invert':
          invertSelection();
        case 'grow':
          growSelection(
            _toolNumber(ownerId, 'growRadius').round().clamp(1, 100),
          );
        case 'shrink':
          shrinkSelection(
            _toolNumber(ownerId, 'growRadius').round().clamp(1, 100),
          );
        case 'featherSelection':
          featherSelection(_toolNumber(ownerId, 'feather'));
        case 'clearSelection':
          clearSelection();
        case 'mask':
          final selected = selectedLayer;
          if (selected != null) maskFromSelection(selected.id);
      }
      notifyListeners();
      return;
    }
    if (toolId == 'arrange') {
      final layer = selectedLayer;
      if (layer == null) return;
      switch (controlId) {
        case 'flipH':
          final t = layer.transform;
          layer.transform = LayerTransform(
            a: -t.a,
            b: -t.b,
            c: t.c,
            d: t.d,
            e: t.e,
            f: t.f,
          );
          pushHistory('Miroir horizontal — ${layer.name}', Icons.flip);
        case 'flipV':
          final t = layer.transform;
          layer.transform = LayerTransform(
            a: t.a,
            b: t.b,
            c: -t.c,
            d: -t.d,
            e: t.e,
            f: t.f,
          );
          pushHistory('Miroir vertical — ${layer.name}', Icons.flip);
        case 'rotate90':
          layer.transform = LayerTransform(a: 0, b: 1, c: -1, d: 0, e: 0, f: 0);
          pushHistory('Rotation — ${layer.name}', Icons.rotate_90_degrees_cw);
        case 'resetTransform':
          layer.transform = LayerTransform.identity;
          pushHistory(
            'Réinitialiser la transformation — ${layer.name}',
            Icons.restart_alt,
          );
      }
      return;
    }
  }

  // --- export -------------------------------------------------------------
  static String _mockSvgColor(int argb) {
    final rgb = argb & 0x00FFFFFF;
    return '#${rgb.toRadixString(16).padLeft(6, '0')}';
  }

  String _mockSvgPath(VectorPathData path) {
    final buffer = StringBuffer();
    for (final subpath in path.subpaths) {
      if (subpath.nodes.isEmpty) continue;
      final first = subpath.nodes.first.point;
      buffer.write(
        'M ${first.x.toStringAsFixed(2)} ${first.y.toStringAsFixed(2)}',
      );
      final segments = subpath.closed
          ? subpath.nodes.length
          : subpath.nodes.length - 1;
      for (var i = 0; i < segments; i++) {
        final a = subpath.nodes[i];
        final b = subpath.nodes[(i + 1) % subpath.nodes.length];
        if (a.outHandle != null || b.inHandle != null) {
          final c1 = a.outHandle == null
              ? a.point
              : VectorPointData(
                  a.point.x + a.outHandle!.x,
                  a.point.y + a.outHandle!.y,
                );
          final c2 = b.inHandle == null
              ? b.point
              : VectorPointData(
                  b.point.x + b.inHandle!.x,
                  b.point.y + b.inHandle!.y,
                );
          buffer.write(
            ' C ${c1.x.toStringAsFixed(2)} ${c1.y.toStringAsFixed(2)} '
            '${c2.x.toStringAsFixed(2)} ${c2.y.toStringAsFixed(2)} '
            '${b.point.x.toStringAsFixed(2)} ${b.point.y.toStringAsFixed(2)}',
          );
        } else {
          buffer.write(
            ' L ${b.point.x.toStringAsFixed(2)} ${b.point.y.toStringAsFixed(2)}',
          );
        }
      }
      if (subpath.closed) buffer.write(' Z');
    }
    return buffer.toString();
  }

  String _mockSvg(PixelityDocument doc, double scale) {
    final width = math.max(1, (doc.width * scale).round());
    final height = math.max(1, (doc.height * scale).round());
    final out = StringBuffer(
      '<?xml version="1.0" encoding="UTF-8"?>\n'
      '<svg xmlns="http://www.w3.org/2000/svg" width="$width" height="$height" '
      'viewBox="0 0 ${doc.width} ${doc.height}">',
    );
    for (final layer in _layers.reversed) {
      if (!layer.visible) continue;
      final vector = layer.vector;
      if (layer.kind == LayerKind.vector && vector != null) {
        final d = _mockSvgPath(vector.path);
        if (d.isEmpty) continue;
        final fill = vector.fill;
        final fillAttr = fill == null
            ? 'fill="none"'
            : fill.kind == 'solid'
            ? 'fill="${_mockSvgColor(fill.colorArgb)}"'
            : 'fill="${_mockSvgColor(fill.stops.isEmpty ? 0xFF000000 : fill.stops.first.colorArgb)}"';
        final stroke = vector.stroke;
        final strokeAttr = stroke == null || stroke.width <= 0
            ? ''
            : ' stroke="${_mockSvgColor(stroke.colorArgb)}" stroke-width="${stroke.width.toStringAsFixed(2)}"';
        out.write('<path d="$d" $fillAttr$strokeAttr/>');
      } else if (layer.kind == LayerKind.text && layer.text != null) {
        final text = layer.text!;
        final content = text.content
            .replaceAll('&', '&amp;')
            .replaceAll('<', '&lt;')
            .replaceAll('>', '&gt;');
        out.write(
          '<text x="${text.x.toStringAsFixed(2)}" y="${text.y.toStringAsFixed(2)}" '
          'font-family="${text.fontFamily}" font-size="${text.fontSize.toStringAsFixed(2)}" '
          'fill="${_mockSvgColor(text.colorArgb)}">$content</text>',
        );
      }
    }
    out.write('</svg>\n');
    return out.toString();
  }

  @override
  Future<ExportArtifact?> exportDocumentFile(ExportSettings settings) async {
    final doc = _document;
    if (doc == null) return null;
    final format = settings.format.trim().toLowerCase();
    if (format == 'svg') {
      final width = math.max(1, (doc.width * settings.scale).round());
      final height = math.max(1, (doc.height * settings.scale).round());
      final bytes = Uint8List.fromList(
        utf8.encode(_mockSvg(doc, settings.scale)),
      );
      return ExportArtifact(
        bytes: bytes,
        fileName: '${doc.name}.svg',
        mimeType: 'image/svg+xml',
        message:
            'Export — ${doc.name}.svg ($width px de large, ${settings.summary})',
        width: width,
        height: height,
      );
    }
    final ext = switch (format) {
      'png' => 'png',
      'jpeg' || 'jpg' => 'jpg',
      'webp' => 'webp',
      'tiff' || 'tif' => 'tif',
      'psd' => 'psd',
      _ => null,
    };
    if (ext == null) return null;
    final mime = switch (format) {
      'jpeg' || 'jpg' => 'image/jpeg',
      'webp' => 'image/webp',
      'tiff' || 'tif' => 'image/tiff',
      'psd' => 'image/vnd.adobe.photoshop',
      _ => 'image/png',
    };
    final width = math.max(1, (doc.width * settings.scale).round());
    final height = math.max(1, (doc.height * settings.scale).round());
    final bytes = switch (format) {
      'png' => [0x89, 0x50, 0x4E, 0x47],
      'jpeg' || 'jpg' => [0xFF, 0xD8, 0xFF],
      'webp' => [0x52, 0x49, 0x46, 0x46],
      'psd' => [0x38, 0x42, 0x50, 0x53],
      _ => [0x49, 0x49, 0x2A, 0x00],
    };
    return ExportArtifact(
      bytes: Uint8List.fromList(bytes),
      fileName: '${doc.name}.$ext',
      mimeType: mime,
      message:
          'Export — ${doc.name}.$ext ($width px de large, ${settings.summary})',
      width: width,
      height: height,
    );
  }

  @override
  Future<Uint8List?> saveNativeDocument() async {
    final doc = _document;
    if (doc == null) return null;
    return Uint8List.fromList('PIXELITY1:${doc.name}'.codeUnits);
  }

  /// Rapport PSD simulé pour les tests d'interface.
  PsdImportReport? mockPsdImportReport;
  PsdImportReport? _lastImportReport;

  @override
  PsdImportReport? get lastImportReport => _lastImportReport;

  @override
  Future<PsdImportReport?> inspectPsdImport(
    Uint8List bytes, {
    required String name,
    String policy = 'visual',
  }) async => mockPsdImportReport;

  @override
  Future<PsdImportReport?> importPsdDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
    String policy = 'visual',
    bool allowDestructive = false,
  }) async {
    final report = mockPsdImportReport;
    if (report != null && report.requiresConfirmation && !allowDestructive) {
      return null;
    }
    final opened = await openDocumentBytes(
      bytes,
      name: name,
      allowPsdDestructive: allowDestructive,
    );
    return opened ? report : null;
  }

  @override
  Future<bool> openDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
    bool allowPsdDestructive = true,
  }) async {
    _lastImportReport = null;
    if (bytes.isEmpty) return false;
    _rememberCurrentRecent();
    final base = name.replaceAll(RegExp(r'\.[^.]+$'), '');
    _document = PixelityDocument(
      name: base.isEmpty ? 'Document' : base,
      width: 512,
      height: 512,
      seed: _seq + 2,
    );
    _layers
      ..clear()
      ..add(
        PixelityLayer(
          id: 'l-${++_seq}',
          name: 'Calque 1',
          kind: LayerKind.raster,
          subtitle: '512 × 512 px',
        ),
      );
    _selectedLayerId = _layers.first.id;
    _applied.clear();
    _values.clear();
    _activeToolId = 'hand';
    _history
      ..clear()
      ..add(
        HistoryEntry('Ouverture — ${_document!.name}', icon: Icons.folder_open),
      );
    _historyIndex = 0;
    _effectStates
      ..clear()
      ..add(_captureEffects());
    _recordRecent(
      RecentDocument(_document!.name, '512 × 512 px', 'à l\'instant', 4),
    );
    _recentSnapshots[_document!.name] = _captureRecentSnapshot();
    if (name.toLowerCase().endsWith('.psd') ||
        (bytes.length >= 4 &&
            bytes[0] == 0x38 &&
            bytes[1] == 0x42 &&
            bytes[2] == 0x50 &&
            bytes[3] == 0x53)) {
      _lastImportReport = mockPsdImportReport;
    }
    notifyListeners();
    return true;
  }

  String _importedBaseName(String name, String fallback) {
    final leaf = name.split(RegExp(r'[/\\]')).last;
    final dot = leaf.lastIndexOf('.');
    final base = (dot > 0 ? leaf.substring(0, dot) : leaf).trim();
    return base.isEmpty ? fallback : base;
  }

  @override
  Future<bool> importLayerBytes(Uint8List bytes, {required String name}) async {
    final doc = _document;
    if (bytes.isEmpty || doc == null) return false;
    final lower = name.toLowerCase();
    final head = String.fromCharCodes(bytes.take(2048)).toLowerCase();
    final isSvg = lower.endsWith('.svg') || head.contains('<svg');
    if (isSvg) {
      final base = _importedBaseName(name, 'SVG');
      final side = math.min(doc.width, doc.height) * 0.5;
      final x = (doc.width - side) / 2;
      final y = (doc.height - side) / 2;
      addVectorLayer(
        VectorData(
          shape: ShapeGeometryData(
            kind: 'rectangle',
            x: x,
            y: y,
            width: side,
            height: side,
          ),
          fill: const FillData.solid(0xFF3B82F6),
        ),
        name: base,
      );
      return true;
    }
    final isImage =
        lower.endsWith('.png') ||
        lower.endsWith('.jpg') ||
        lower.endsWith('.jpeg') ||
        lower.endsWith('.webp') ||
        head.startsWith('\u0089png') ||
        bytes.take(3).join(',') == '255,216,255';
    if (!isImage) return false;
    final base = _importedBaseName(name, 'Image');
    final layer = PixelityLayer(
      id: 'l-${++_seq}',
      name: base,
      kind: LayerKind.raster,
      subtitle: '${doc.width} × ${doc.height} px',
      width: doc.width,
      height: doc.height,
    );
    _layers.insert(0, layer);
    _selectedLayerId = layer.id;
    clearLayerSelectionGroup();
    pushHistory('Importer — $base', Icons.file_upload_outlined);
    notifyListeners();
    return true;
  }

  @override
  Future<void> configureStorage(String directory) async {}

  @override
  Future<bool> recoverAutosave() async => false;

  // --- préférences --------------------------------------------------------
  @override
  void setAutosave(bool value) {
    _autosave = value;
    notifyListeners();
  }

  @override
  void setAutosaveSeconds(int seconds) {
    _autosaveSeconds = seconds;
    notifyListeners();
  }

  @override
  void setUndoDepth(int depth) {
    _undoDepth = depth;
    notifyListeners();
  }

  @override
  void setLanguage(String language) {
    _language = language;
    notifyListeners();
  }

  @override
  void setThemeName(String themeName) {
    _themeName = themeName;
    notifyListeners();
  }

  @override
  void setInterpolation(String value) {
    _interpolation = value;
    notifyListeners();
  }

  @override
  void setBrushCursor(bool value) {
    _brushCursor = value;
    notifyListeners();
  }

  @override
  void setToolRailSide(String side) {
    _toolRailSide = side;
    notifyListeners();
  }

  @override
  void setCompactPanels(bool value) {
    _compactPanels = value;
    notifyListeners();
  }
}

class _EffectState {
  _EffectState(this.layers, this.values);
  final Map<String, List<EffectInstance>> layers;
  final Map<String, Object> values;
}

List<Offset> _clipPolygonRect(List<Offset> points, Rect rect) {
  if (points.isEmpty) return const [];
  List<Offset> clipEdge(
    List<Offset> input,
    bool Function(Offset) inside,
    Offset Function(Offset, Offset) intersect,
  ) {
    final output = <Offset>[];
    if (input.isEmpty) return output;
    var previous = input.last;
    var previousInside = inside(previous);
    for (final current in input) {
      final currentInside = inside(current);
      if (currentInside) {
        if (!previousInside) output.add(intersect(previous, current));
        output.add(current);
      } else if (previousInside) {
        output.add(intersect(previous, current));
      }
      previous = current;
      previousInside = currentInside;
    }
    return output;
  }

  Offset intersectVertical(Offset a, Offset b, double x) {
    final dx = b.dx - a.dx;
    if (dx.abs() <= 1e-9) return Offset(x, a.dy);
    final t = ((x - a.dx) / dx).clamp(0.0, 1.0);
    return Offset(x, a.dy + (b.dy - a.dy) * t);
  }

  Offset intersectHorizontal(Offset a, Offset b, double y) {
    final dy = b.dy - a.dy;
    if (dy.abs() <= 1e-9) return Offset(a.dx, y);
    final t = ((y - a.dy) / dy).clamp(0.0, 1.0);
    return Offset(a.dx + (b.dx - a.dx) * t, y);
  }

  var polygon = List<Offset>.of(points);
  polygon = clipEdge(
    polygon,
    (p) => p.dx >= rect.left,
    (a, b) => intersectVertical(a, b, rect.left),
  );
  polygon = clipEdge(
    polygon,
    (p) => p.dx <= rect.right,
    (a, b) => intersectVertical(a, b, rect.right),
  );
  polygon = clipEdge(
    polygon,
    (p) => p.dy >= rect.top,
    (a, b) => intersectHorizontal(a, b, rect.top),
  );
  polygon = clipEdge(
    polygon,
    (p) => p.dy <= rect.bottom,
    (a, b) => intersectHorizontal(a, b, rect.bottom),
  );
  final cleaned = <Offset>[];
  for (final point in polygon) {
    if (!point.isFinite) continue;
    if (cleaned.isEmpty || (cleaned.last - point).distance > 1e-4) {
      cleaned.add(point);
    }
  }
  if (cleaned.length > 1 && (cleaned.first - cleaned.last).distance <= 1e-4) {
    cleaned.removeLast();
  }
  return cleaned;
}

bool _insideRect(Offset p, Rect rect) =>
    p.dx >= rect.left &&
    p.dx <= rect.right &&
    p.dy >= rect.top &&
    p.dy <= rect.bottom;

(Offset, Offset)? _clipSegmentRect(Offset a, Offset b, Rect rect) {
  final dx = b.dx - a.dx;
  final dy = b.dy - a.dy;
  var t0 = 0.0;
  var t1 = 1.0;
  final p = [-dx, dx, -dy, dy];
  final q = [
    a.dx - rect.left,
    rect.right - a.dx,
    a.dy - rect.top,
    rect.bottom - a.dy,
  ];
  for (var i = 0; i < 4; i++) {
    if (p[i].abs() <= 1e-9) {
      if (q[i] < 0) return null;
    } else {
      final r = q[i] / p[i];
      if (p[i] < 0) {
        if (r > t1) return null;
        if (r > t0) t0 = r;
      } else {
        if (r < t0) return null;
        if (r < t1) t1 = r;
      }
    }
  }
  if (t0 > t1) return null;
  return (
    Offset(a.dx + t0 * dx, a.dy + t0 * dy),
    Offset(a.dx + t1 * dx, a.dy + t1 * dy),
  );
}

List<List<Offset>> _clipPolylineRect(List<Offset> points, Rect rect) {
  final result = <List<Offset>>[];
  var current = <Offset>[];
  void flush() {
    if (current.length >= 2) {
      result.add(current);
    }
    current = <Offset>[];
  }

  if (points.every((p) => _insideRect(p, rect))) {
    return [points];
  }
  for (var i = 0; i + 1 < points.length; i++) {
    final clipped = _clipSegmentRect(points[i], points[i + 1], rect);
    if (clipped == null) {
      flush();
      continue;
    }
    final (start, end) = clipped;
    if (current.isNotEmpty && (current.last - start).distance <= 1e-3) {
      if ((current.last - end).distance > 1e-4) current.add(end);
    } else {
      flush();
      current.add(start);
      if ((start - end).distance > 1e-4) current.add(end);
    }
  }
  flush();
  return result;
}

class _MockRecentSnapshot {
  const _MockRecentSnapshot({
    required this.document,
    required this.layers,
    required this.selectedLayerId,
    required this.applied,
    required this.values,
    required this.previewBypass,
  });

  final PixelityDocument document;
  final List<PixelityLayer> layers;
  final String? selectedLayerId;
  final List<AppliedAdjustment> applied;
  final Map<String, Object> values;
  final bool previewBypass;
}
