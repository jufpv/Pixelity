import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/pill_slider.dart';
import 'package:pixelity/core/theme.dart';

import 'support/mock_session.dart';

import 'package:pixelity/data/zero_copy_surface.dart';
import 'package:pixelity/domain/catalog.dart' as catalog;
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/panels/effects_panel.dart';
import 'package:pixelity/features/editor/panels/layers_panel.dart';
import 'package:pixelity/features/editor/vector_tools.dart';
import 'package:pixelity/features/startup/startup_failure_session.dart';
import 'package:pixelity/features/startup/strict_gpu_gate.dart';
import 'package:material_ui/material_ui.dart';

/// Double du canal natif zéro-copie pour observer la surface directe.
class _FakeZeroCopyHost extends PlatformZeroCopySurface {
  int createdCount = 0;
  final List<(int, int)> createdSizes = [];
  final List<(int, int)> resizeCalls = [];
  int presentCalls = 0;
  int releaseCalls = 0;
  int _nextTextureId = 41;

  @override
  Future<bool> isSupported() async => true;

  @override
  Future<ZeroCopySurfaceDescriptor?> createSurface({
    required int width,
    required int height,
  }) async {
    createdCount++;
    createdSizes.add((width, height));
    return ZeroCopySurfaceDescriptor(
      textureId: _nextTextureId++,
      width: width,
      height: height,
      kind: 'surface_texture',
      vulkanExternalMemory: true,
    );
  }

  @override
  Future<bool> resize(
    int textureId, {
    required int width,
    required int height,
  }) async {
    resizeCalls.add((width, height));
    return true;
  }

  @override
  Future<void> present(int textureId) async {
    presentCalls++;
  }

  @override
  Future<void> release(int textureId) async {
    releaseCalls++;
  }
}

/// Session stricte Android simulée : expose un renderer GPU prêt, attache la
/// surface native et refuse tout readback de viewport.
class _StrictDirectSession extends MockSession {
  int _revision = 0;
  final ChangeNotifier _live = ChangeNotifier();
  bool _gestureActive = false;
  bool attached = false;
  int attachCalls = 0;
  int resizeViewportCalls = 0;
  final List<CanvasViewportRequest> presented = [];
  final List<CanvasViewportRequest> readbacks = [];
  int canvasFrameReads = 0;
  final List<String> cropCalls = [];
  final List<String> selectionCalls = [];
  SelectionSummary? _selection;

  @override
  bool get usesRustCore => true;

  @override
  bool get requiresDirectViewport => true;

  @override
  bool get supportsDirectViewport => true;

  @override
  RendererDiagnostics get rendererDiagnostics => const RendererDiagnostics(
    activeBackend: 'gpu',
    preference: 'auto',
    gpuFeatureEnabled: true,
    gpuPlatformSupported: true,
    gpuAvailable: true,
    gpuAttempted: true,
    fallbackActive: false,
    deviceBackend: 'vulkan',
    adapterName: 'Fake Vulkan',
    supportsExternalSurface: true,
    zeroCopyAvailable: true,
  );

  @override
  int get contentRevision => _revision;

  @override
  Listenable get liveStateListenable => _live;

  @override
  SelectionSummary? get selection => _selection;

  @override
  bool get hasSelection => _selection != null;

  @override
  CanvasFrame? get canvasFrame {
    canvasFrameReads++;
    return null;
  }

  @override
  Future<void> requestViewport(CanvasViewportRequest request) {
    readbacks.add(request);
    // Le chemin strict ne doit jamais l'appeler ; on enregistre et on n'échoue
    // pas la microtask pour garder un diagnostic lisible dans le test.
    return Future<void>.value();
  }

  @override
  Future<bool> attachViewportSurface({
    required int surfaceId,
    required int width,
    required int height,
  }) async {
    attachCalls++;
    if (surfaceId < 0 || width <= 0 || height <= 0) return false;
    attached = true;
    return true;
  }

  @override
  Future<bool> resizeViewportSurface({
    required int width,
    required int height,
  }) async {
    resizeViewportCalls++;
    if (!attached) return false;
    return true;
  }

  @override
  Future<void> detachViewportSurface() async {
    attached = false;
  }

  @override
  Future<bool> presentViewport(CanvasViewportRequest request) async {
    if (!attached) return false;
    presented.add(request);
    return true;
  }

  @override
  void dispose() {
    _live.dispose();
    super.dispose();
  }

  @override
  void pushHistory(String label, IconData icon) {
    _revision++;
    super.pushHistory(label, icon);
  }

  @override
  void setNumber(String ownerId, String controlId, num value) {
    _revision++;
    super.setNumber(ownerId, controlId, value);
  }

  @override
  void setChoice(String ownerId, String controlId, String value) {
    _revision++;
    super.setChoice(ownerId, controlId, value);
  }

  @override
  void resetOwner(String ownerId) {
    _revision++;
    super.resetOwner(ownerId);
  }

  @override
  void removeAdjustment(String instanceId) {
    _revision++;
    super.removeAdjustment(instanceId);
  }

  @override
  void toggleAdjustment(String instanceId) {
    _revision++;
    super.toggleAdjustment(instanceId);
  }

  @override
  void setLayerOpacity(String id, double value) {
    _revision++;
    super.setLayerOpacity(id, value);
  }

  @override
  void setPreviewBypass(bool enabled) {
    _revision++;
    super.setPreviewBypass(enabled);
  }

  @override
  void setDocumentProfile(String profile) {
    _revision++;
    super.setDocumentProfile(profile);
  }

  @override
  void undo() {
    if (!canUndo) return;
    _revision++;
    super.undo();
  }

  @override
  void redo() {
    if (!canRedo) return;
    _revision++;
    super.redo();
  }

  @override
  void jumpHistory(int index) {
    if (index < 0 || index >= history.length) return;
    _revision++;
    super.jumpHistory(index);
  }

  @override
  void selectRectangle({
    required double x,
    required double y,
    required double width,
    required double height,
    double feather = 0,
    String mode = 'Nouveau',
    bool antialias = true,
  }) {
    selectionCalls.add(
      'rect:${x.round()},${y.round()},${width.round()},${height.round()}',
    );
    _selection = SelectionSummary(
      x: x,
      y: y,
      width: width,
      height: height,
      coverage: 0.5,
    );
    _revision++;
    notifyListeners();
  }

  @override
  void beginStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {
    _gestureActive = true;
    _revision++;
    super.beginStroke(
      x: x,
      y: y,
      pressure: pressure,
      tiltX: tiltX,
      tiltY: tiltY,
    );
    _live.notifyListeners();
  }

  @override
  void updateStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) {
    _revision++;
    super.updateStroke(
      x: x,
      y: y,
      pressure: pressure,
      tiltX: tiltX,
      tiltY: tiltY,
    );
    if (_gestureActive) {
      _live.notifyListeners();
    } else {
      notifyListeners();
    }
  }

  @override
  void endStroke() {
    _gestureActive = false;
    _revision++;
    super.endStroke();
    notifyListeners();
  }

  @override
  void cancelStroke() {
    _gestureActive = false;
    _revision++;
    super.cancelStroke();
    notifyListeners();
  }

  @override
  void beginLayerTransform(String id) {
    _gestureActive = true;
    _revision++;
    super.beginLayerTransform(id);
    _live.notifyListeners();
  }

  @override
  void updateLayerTransform(String id, double dx, double dy) {
    _revision++;
    super.updateLayerTransform(id, dx, dy);
  }

  @override
  void endLayerTransform() {
    _gestureActive = false;
    _revision++;
    super.endLayerTransform();
    notifyListeners();
  }

  @override
  void cancelLayerTransform() {
    _gestureActive = false;
    _revision++;
    super.cancelLayerTransform();
    notifyListeners();
  }

  @override
  void cropLayers({
    required double x,
    required double y,
    required double width,
    required double height,
  }) {
    cropCalls.add(
      '${x.toStringAsFixed(1)},${y.toStringAsFixed(1)},'
      '${width.toStringAsFixed(1)},${height.toStringAsFixed(1)}',
    );
    super.cropLayers(x: x, y: y, width: width, height: height);
  }

  @override
  void applyCrop({
    required double x,
    required double y,
    required double width,
    required double height,
    double angleDegrees = 0,
  }) {
    _revision++;
    super.applyCrop(
      x: x,
      y: y,
      width: width,
      height: height,
      angleDegrees: angleDegrees,
    );
  }

  @override
  void clearCrop() {
    _revision++;
    super.clearCrop();
  }

  @override
  void createDocument(NewDocumentSpec spec) {
    _revision++;
    super.createDocument(spec);
  }

  @override
  Future<bool> openDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
    bool allowPsdDestructive = true,
  }) {
    _revision++;
    return super.openDocumentBytes(
      bytes,
      name: name,
      allowPsdDestructive: allowPsdDestructive,
    );
  }
}

Future<void> _pumpDirect(WidgetTester tester, {int frames = 8}) async {
  for (var i = 0; i < frames; i++) {
    await tester.pump(const Duration(milliseconds: 20));
  }
}

typedef _CanvasContext = ({
  _StrictDirectSession session,
  _FakeZeroCopyHost host,
  ValueNotifier<int> validate,
});

Future<_CanvasContext> _pumpStrictCanvas(
  WidgetTester tester, {
  Size size = const Size(800, 600),
  double factor = 4,
  bool smallDocument = false,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);

  final originalHost = PlatformZeroCopySurface.instance;
  final host = _FakeZeroCopyHost();
  PlatformZeroCopySurface.instance = host;
  addTearDown(() => PlatformZeroCopySurface.instance = originalHost);

  final session = _StrictDirectSession();
  addTearDown(session.dispose);
  if (smallDocument) {
    session.createDocument(
      const NewDocumentSpec(name: 'Test', width: 100, height: 100),
    );
  }
  final validate = ValueNotifier<int>(0);
  addTearDown(validate.dispose);

  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: CanvasPane(
          session: session,
          zoom: CanvasZoom()..setFactor(factor),
          cropValidation: validate,
        ),
      ),
    ),
  );
  await _pumpDirect(tester);

  expect(session.attachCalls, 1, reason: 'surface native attachée une fois');
  expect(find.byKey(const ValueKey('canvas-native-texture')), findsOneWidget);
  expect(find.byKey(const ValueKey('canvas-frame-image')), findsNothing);
  expect(find.byKey(const ValueKey('canvas-checkerboard')), findsNothing);
  expect(find.byKey(const ValueKey('canvas-direct-error')), findsNothing);
  expect(session.presented, isNotEmpty);
  expect(session.readbacks, isEmpty);
  expect(session.canvasFrameReads, 0);
  return (session: session, host: host, validate: validate);
}

Future<({_StrictDirectSession session, _FakeZeroCopyHost host})>
_pumpStrictEditor(WidgetTester tester) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1200, 900);
  addTearDown(tester.view.reset);

  final originalHost = PlatformZeroCopySurface.instance;
  final host = _FakeZeroCopyHost();
  PlatformZeroCopySurface.instance = host;
  addTearDown(() => PlatformZeroCopySurface.instance = originalHost);

  final session = _StrictDirectSession();
  addTearDown(session.dispose);

  await tester.pumpWidget(
    MaterialApp(
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await _pumpDirect(tester, frames: 12);

  expect(session.attachCalls, 1);
  expect(find.byKey(const ValueKey('canvas-native-texture')), findsOneWidget);
  expect(find.byKey(const ValueKey('canvas-frame-image')), findsNothing);
  expect(find.byKey(const ValueKey('canvas-direct-error')), findsNothing);
  expect(session.presented, isNotEmpty);
  expect(session.readbacks, isEmpty);
  expect(session.canvasFrameReads, 0);
  return (session: session, host: host);
}

Future<void> _expectDirectProgress(
  WidgetTester tester,
  _StrictDirectSession session,
  int before,
  String reason, {
  bool debounce = false,
}) async {
  if (debounce) {
    await tester.pump(const Duration(milliseconds: 120));
  }
  await _pumpDirect(tester);
  expect(
    session.presented.length,
    greaterThan(before),
    reason: '$reason : nouvelle frame directe attendue',
  );
  expect(session.readbacks, isEmpty, reason: '$reason : readback interdit');
  expect(
    session.canvasFrameReads,
    0,
    reason: '$reason : aucune frame CPU ne doit être lue',
  );
  expect(
    find.byKey(const ValueKey('canvas-native-texture')),
    findsOneWidget,
    reason: reason,
  );
  expect(
    find.byKey(const ValueKey('canvas-frame-image')),
    findsNothing,
    reason: reason,
  );
}

const RendererDiagnostics _readyDiagnostics = RendererDiagnostics(
  activeBackend: 'gpu',
  preference: 'auto',
  gpuFeatureEnabled: true,
  gpuPlatformSupported: true,
  gpuAvailable: true,
  gpuAttempted: true,
  fallbackActive: false,
  deviceBackend: 'vulkan',
  adapterName: 'Mock Vulkan',
  supportsExternalSurface: true,
  zeroCopyAvailable: true,
);

const ZeroCopySurfaceCapabilities _readyZeroCopy = ZeroCopySurfaceCapabilities(
  supported: true,
  textureRegistryAvailable: true,
  presentationEnabled: true,
  vulkanExternalMemory: false,
  protocol: 'zero_copy_protocol_v1',
);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('démarrage strict GPU/zéro-copie', () {
    test('Android avec GPU actif et zéro-copie prête : accepté', () {
      final readiness = evaluateStrictGpuReadiness(
        diagnostics: _readyDiagnostics,
        zeroCopy: _readyZeroCopy,
        isAndroid: true,
        zeroCopyHostSupported: true,
      );
      expect(readiness.ready, isTrue);
      expect(readiness.reasons, isEmpty);
      expect(readiness.reason, 'ok');
    });

    test('Android refuse chaque capacité GPU/zéro-copie manquante', () {
      const cpuFallback = RendererDiagnostics(
        activeBackend: 'cpu',
        preference: 'auto',
        gpuFeatureEnabled: true,
        gpuPlatformSupported: true,
        gpuAvailable: false,
        gpuAttempted: true,
        fallbackActive: true,
        fallbackReason: 'gpu_init_failed: NoAdapter',
        supportsExternalSurface: false,
        zeroCopyAvailable: false,
      );
      const noFeature = RendererDiagnostics(
        activeBackend: 'gpu',
        gpuFeatureEnabled: false,
        gpuPlatformSupported: true,
        gpuAvailable: true,
        gpuAttempted: true,
        supportsExternalSurface: true,
        zeroCopyAvailable: true,
      );
      const noExternal = RendererDiagnostics(
        activeBackend: 'gpu',
        gpuFeatureEnabled: true,
        gpuPlatformSupported: true,
        gpuAvailable: true,
        gpuAttempted: true,
        supportsExternalSurface: false,
        zeroCopyAvailable: false,
      );
      final cases =
          <
            (
              String,
              RendererDiagnostics,
              ZeroCopySurfaceCapabilities,
              bool?,
              String,
            )
          >[
            (
              'backend cpu + repli',
              cpuFallback,
              _readyZeroCopy,
              true,
              'backend=cpu (gpu requis)',
            ),
            (
              'feature gpu désactivée',
              noFeature,
              _readyZeroCopy,
              true,
              'feature_gpu_desactivee',
            ),
            (
              'surface externe absente',
              noExternal,
              _readyZeroCopy,
              true,
              'surface_externe_non_supportee',
            ),
            (
              'plugin zéro-copie absent',
              _readyDiagnostics,
              const ZeroCopySurfaceCapabilities(),
              false,
              'plugin_zero_copy_non_supporte',
            ),
            (
              'canal natif indisponible',
              _readyDiagnostics,
              _readyZeroCopy,
              false,
              'canal_zero_copy_indisponible',
            ),
          ];
      for (final (label, diagnostics, caps, host, expectedReason) in cases) {
        final readiness = evaluateStrictGpuReadiness(
          diagnostics: diagnostics,
          zeroCopy: caps,
          isAndroid: true,
          zeroCopyHostSupported: host,
        );
        expect(readiness.ready, isFalse, reason: label);
        expect(readiness.reasons, contains(expectedReason), reason: label);
      }

      const noRegistry = ZeroCopySurfaceCapabilities(
        supported: true,
        textureRegistryAvailable: false,
        presentationEnabled: false,
      );
      final incomplete = evaluateStrictGpuReadiness(
        diagnostics: _readyDiagnostics,
        zeroCopy: noRegistry,
        isAndroid: true,
        zeroCopyHostSupported: true,
      );
      expect(incomplete.ready, isFalse);
      expect(incomplete.reasons, contains('texture_registry_indisponible'));
      expect(incomplete.reasons, contains('presentation_zero_copy_desactivee'));
    });

    test('hôte non Android : toujours prêt et session d’échec relayée', () {
      final host = evaluateStrictGpuReadiness(
        diagnostics: const RendererDiagnostics(),
        zeroCopy: const ZeroCopySurfaceCapabilities(),
        isAndroid: false,
      );
      expect(host.ready, isTrue);

      const failure = StartupFailure(
        title: 'Démarrage impossible',
        message: 'GPU Vulkan requis',
        reason: 'gpu_indisponible',
      );
      final failed = StartupFailureSession(failure);
      addTearDown(failed.dispose);
      expect(failed.startupFailure, same(failure));
      expect(failed.requiresDirectViewport, isFalse);
    });
  });

  testWidgets(
    'mode strict : pinceau, retouche, pan et zoom restent en direct sans readback',
    (tester) async {
      final ctx = await _pumpStrictCanvas(tester);
      final session = ctx.session;

      session.selectTool('draw');
      await tester.pump();
      var before = session.presented.length;
      final brush = await tester.startGesture(const Offset(400, 300));
      await tester.pump();
      await brush.moveBy(const Offset(24, 12));
      await _expectDirectProgress(tester, session, before, 'trait pinceau');
      await brush.up();
      await _pumpDirect(tester);

      session.selectLayer('l-bg');
      session.selectTool('patch');
      await tester.pump();
      before = session.presented.length;
      final retouch = await tester.startGesture(const Offset(400, 300));
      await tester.pump();
      await retouch.moveBy(const Offset(18, 10));
      await _expectDirectProgress(tester, session, before, 'trait retouche');
      await retouch.up();
      await _pumpDirect(tester);

      session.selectTool('hand');
      await tester.pump();
      before = session.presented.length;
      final pan = await tester.startGesture(const Offset(400, 300));
      await tester.pump();
      await pan.moveBy(const Offset(40, 24));
      await tester.pump();
      expect(
        find.byKey(const ValueKey('canvas-native-texture')),
        findsOneWidget,
        reason: 'texture native ancrée pendant le pan',
      );
      await pan.up();
      await _expectDirectProgress(
        tester,
        session,
        before,
        'pan après anti-rebond',
        debounce: true,
      );

      before = session.presented.length;
      final first = await tester.startGesture(
        const Offset(320, 300),
        pointer: 1,
      );
      final second = await tester.startGesture(
        const Offset(480, 300),
        pointer: 2,
      );
      await tester.pump();
      for (var i = 0; i < 4; i++) {
        await first.moveBy(const Offset(-8, 0));
        await second.moveBy(const Offset(8, 0));
        await tester.pump(const Duration(milliseconds: 16));
      }
      await first.up();
      await second.up();
      await _expectDirectProgress(
        tester,
        session,
        before,
        'zoom pincement après anti-rebond',
        debounce: true,
      );
    },
  );

  testWidgets(
    'mode strict : Disposition, réglages, calques, effets, historique et ouverture en direct',
    (tester) async {
      final ctx = await _pumpStrictCanvas(tester);
      final session = ctx.session;

      session.selectLayer('l-bg');
      session.selectTool('arrange');
      await tester.pump();
      var before = session.presented.length;
      final drag = await tester.startGesture(const Offset(400, 300));
      await tester.pump();
      await drag.moveBy(const Offset(32, 16));
      await _expectDirectProgress(
        tester,
        session,
        before,
        'déplacement Disposition',
      );
      await drag.up();
      await _pumpDirect(tester);

      final exposure = catalog.adjustments.firstWhere(
        (adjustment) => adjustment.id == 'exposure',
      );
      final exposureControl = exposure.controls.firstWhere(
        (control) => control.id == 'exposure',
      );
      before = session.presented.length;
      session.setNumber('adj:adj-1', exposureControl.id, 0.75);
      await _expectDirectProgress(tester, session, before, 'curseur réglage');

      before = session.presented.length;
      session.applyAdjustmentWithControls(exposure, numbers: {'exposure': 0.8});
      await _expectDirectProgress(
        tester,
        session,
        before,
        'application réglage',
      );

      before = session.presented.length;
      session.toggleLayerVisibility('l-bg');
      await _expectDirectProgress(tester, session, before, 'visibilité calque');

      before = session.presented.length;
      session.setLayerOpacity('l-bg', 0.4);
      await _expectDirectProgress(tester, session, before, 'opacité calque');

      before = session.presented.length;
      session.addEffect('l-bg', 'gaussian');
      await _expectDirectProgress(tester, session, before, 'ajout effet');
      final effectId = session.layers
          .firstWhere((layer) => layer.id == 'l-bg')
          .effects
          .last
          .id;
      before = session.presented.length;
      session.toggleEffect('l-bg', effectId);
      await _expectDirectProgress(tester, session, before, 'bascule effet');

      before = session.presented.length;
      session.setPreviewBypass(true);
      await _expectDirectProgress(tester, session, before, 'avant/après');

      before = session.presented.length;
      session.undo();
      await _expectDirectProgress(tester, session, before, 'annuler');

      before = session.presented.length;
      session.redo();
      await _expectDirectProgress(tester, session, before, 'rétablir');

      before = session.presented.length;
      await session.openDocumentBytes(
        Uint8List.fromList([1, 2, 3]),
        name: 'import.png',
      );
      await _expectDirectProgress(
        tester,
        session,
        before,
        'ouverture de document',
      );
      expect(session.document?.name, 'import');
    },
  );

  testWidgets(
    'mode strict : forme, plume, sélection et validation de recadrage en direct',
    (tester) async {
      final ctx = await _pumpStrictCanvas(
        tester,
        size: const Size(400, 400),
        factor: 1,
        smallDocument: true,
      );
      final session = ctx.session;
      Offset screenOf(Offset docPoint) {
        final origin = tester.getTopLeft(find.byType(CanvasPane));
        return origin +
            Offset(28 + docPoint.dx * 3.44, 28 + docPoint.dy * 3.44);
      }

      penShapeMode.value = true;
      addTearDown(() => penShapeMode.value = false);
      session.selectTool('pen');
      await tester.pump();
      var before = session.presented.length;
      final shape = await tester.startGesture(screenOf(const Offset(20, 55)));
      await tester.pump();
      await shape.moveBy(Offset(35 * 3.44, 25 * 3.44));
      await tester.pump();
      await shape.up();
      await _expectDirectProgress(tester, session, before, 'forme');
      expect(
        session.layers.where((layer) => layer.kind == LayerKind.vector),
        isNotEmpty,
      );

      penShapeMode.value = false;
      session.selectTool('pen');
      await tester.pump();
      for (final point in const [
        Offset(55, 20),
        Offset(80, 35),
        Offset(65, 70),
      ]) {
        await tester.tapAt(screenOf(point));
        await tester.pump(const Duration(milliseconds: 400));
      }
      expect(find.byKey(const ValueKey('pen-validate-path')), findsOneWidget);
      before = session.presented.length;
      await tester.tap(find.byKey(const ValueKey('pen-validate-path')));
      await _expectDirectProgress(tester, session, before, 'plume');

      session.selectTool('select');
      await tester.pump();
      before = session.presented.length;
      final selection = await tester.startGesture(
        screenOf(const Offset(10, 10)),
      );
      await tester.pump();
      await selection.moveBy(Offset(30 * 3.44, 20 * 3.44));
      await tester.pump();
      await selection.up();
      await _expectDirectProgress(tester, session, before, 'sélection');
      expect(session.selectionCalls, isNotEmpty);

      // Le rognage cible le calque sélectionné : choisir le fond plein
      // document pour tester le cadre aux coins du canevas.
      session.selectLayer(session.layers.last.id);
      session.selectTool('crop');
      await tester.pump();
      expect(session.cropCalls, isEmpty);
      final crop = await tester.startGesture(screenOf(const Offset(100, 100)));
      await tester.pump();
      await crop.moveBy(const Offset(-100, -100));
      await tester.pump();
      await crop.up();
      await tester.pump();
      expect(
        session.cropCalls,
        isEmpty,
        reason: 'le cadre déplacé n’est pas appliqué sans validation',
      );

      before = session.presented.length;
      ctx.validate.value++;
      await _expectDirectProgress(
        tester,
        session,
        before,
        'validation recadrage',
      );
      expect(session.cropCalls, isNotEmpty);
    },
  );

  testWidgets(
    'mode strict : EditorScreen — curseurs, calques, effets et Annuler en direct sans recréer le canevas',
    (tester) async {
      final ctx = await _pumpStrictEditor(tester);
      final session = ctx.session;

      session.selectTool('select');
      await tester.pump();
      session.selectTool('draw');
      await tester.pump();
      session.setChoice('tool:draw', 'mode', 'Gomme');
      await tester.pump();
      await _pumpDirect(tester);
      session.setNumber('tool:draw', 'size', 55);
      await _pumpDirect(tester);

      final canvasBefore = tester.widget<CanvasPane>(find.byType(CanvasPane));
      final beforeSlider = session.presented.length;
      final sizeButton = find.byKey(
        const ValueKey('control-slider-tool:draw-size'),
      );
      expect(sizeButton, findsOneWidget);
      await tester.tap(sizeButton);
      await _pumpDirect(tester);
      final sliderPill = find.byKey(const ValueKey('draw-value-slider-pill'));
      expect(sliderPill, findsOneWidget);
      final slider = find.descendant(
        of: sliderPill,
        matching: find.byType(CenterReturnSlider),
      );
      expect(slider, findsOneWidget);
      final trackWidth = tester.getSize(slider).width;
      await tester.drag(slider, Offset((trackWidth - 16) * (85 / 499), 0));
      await _pumpDirect(tester);
      await _expectDirectProgress(
        tester,
        session,
        beforeSlider,
        'curseur outil',
      );
      expect(
        identical(
          tester.widget<CanvasPane>(find.byType(CanvasPane)),
          canvasBefore,
        ),
        isTrue,
        reason: 'un tick de curseur ne recrée pas CanvasPane',
      );
      expect(
        session.numberValue(
          'tool:draw',
          catalog
              .toolById('draw')!
              .options
              .firstWhere((option) => option.id == 'size'),
        ),
        closeTo(140, 1e-9),
      );
      await tester.tap(sizeButton);
      await _pumpDirect(tester);
      expect(
        find.byKey(const ValueKey('draw-value-slider-pill')),
        findsNothing,
      );

      // Le panneau Calques s'ouvre depuis son en-tête permanent en bas.
      await tester.tap(find.byKey(const ValueKey('layers-bottom-header')));
      await _pumpDirect(tester, frames: 20);
      expect(find.byType(LayersPanel), findsOneWidget);
      final beforeVisibility = session.presented.length;
      final titleTile = find.byKey(const ValueKey('layer-tile-l-title'));
      if (session.selectedLayer?.id != 'l-title') {
        // Premier clic : sélection du calque.
        await tester.tap(titleTile);
        await _pumpDirect(tester);
      }
      // Menu d'actions via le bouton « … » de la ligne.
      await tester.tap(
        find.byKey(const ValueKey('layer-menu-button-l-title')),
      );
      await _pumpDirect(tester, frames: 25);
      await tester.tap(
        find.byKey(const ValueKey('layer-menu-action-visibility')),
      );
      await _expectDirectProgress(
        tester,
        session,
        beforeVisibility,
        'visibilité calque UI',
      );
      expect(
        session.layers.firstWhere((layer) => layer.id == 'l-title').visible,
        isFalse,
      );

      final beforeOpacity = session.presented.length;
      await tester.tap(
        find.byKey(const ValueKey('layer-menu-button-l-title')),
      );
      await _pumpDirect(tester, frames: 25);
      await tester.tap(find.byKey(const ValueKey('layer-menu-action-opacity')));
      await _pumpDirect(tester, frames: 25);
      final opacity = find.byKey(const ValueKey('layer-opacity-slider'));
      expect(opacity, findsOneWidget);
      tester.widget<Slider>(opacity).onChanged!(0.45);
      await _pumpDirect(tester);
      await tester.tap(find.text('Appliquer'));
      await _expectDirectProgress(
        tester,
        session,
        beforeOpacity,
        'opacité calque UI',
      );
      expect(session.selectedLayer!.opacity, closeTo(0.45, 1e-9));

      // Les outils photo/effets sont disponibles pour un calque raster.
      session.selectLayer('l-bg');
      await _pumpDirect(tester);
      final selected = session.selectedLayer!;
      session.addEffect(selected.id, 'gaussian');
      await _pumpDirect(tester);
      final effectId = selected.effects.last.id;
      await tester.tap(
        find.byKey(const ValueKey('bottom-options-close-button')),
      );
      await _pumpDirect(tester);
      await tester.tap(find.byKey(const ValueKey('rail-tool-photo')));
      await _pumpDirect(tester);
      await tester.tap(find.byKey(const ValueKey('rail-panel-Effets')));
      await _pumpDirect(tester);
      expect(find.byType(EffectsPanel), findsOneWidget);
      final toggle = find.byKey(ValueKey('effect-toggle-$effectId'));
      expect(toggle, findsOneWidget);
      final beforeToggle = session.presented.length;
      await tester.tap(toggle);
      await _expectDirectProgress(
        tester,
        session,
        beforeToggle,
        'bascule effet UI',
      );
      expect(
        session.selectedLayer!.effects
            .firstWhere((effect) => effect.id == effectId)
            .enabled,
        isFalse,
      );

      final beforeUndo = session.presented.length;
      await tester.tap(find.byKey(const ValueKey('editor-undo-button')));
      await _expectDirectProgress(
        tester,
        session,
        beforeUndo,
        'bouton Annuler',
      );
      expect(session.readbacks, isEmpty);
      expect(session.canvasFrameReads, 0);
      expect(find.byKey(const ValueKey('canvas-direct-error')), findsNothing);
    },
  );

  testWidgets(
    'hôte non strict : MockSession conserve le rendu procédural sans surface directe',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(400, 400);
      addTearDown(tester.view.reset);

      final originalHost = PlatformZeroCopySurface.instance;
      final host = _FakeZeroCopyHost();
      PlatformZeroCopySurface.instance = host;
      addTearDown(() => PlatformZeroCopySurface.instance = originalHost);

      final session = MockSession();
      addTearDown(session.dispose);
      expect(session.requiresDirectViewport, isFalse);
      expect(session.supportsDirectViewport, isFalse);
      expect(session.usesGpuRenderer, isFalse);

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: CanvasPane(session: session, zoom: CanvasZoom()),
          ),
        ),
      );
      await tester.pump();

      expect(find.byKey(const ValueKey('canvas-native-texture')), findsNothing);
      expect(find.byKey(const ValueKey('canvas-direct-error')), findsNothing);
      expect(tester.takeException(), isNull);
      expect(host.createdCount, 0);
      expect(host.presentCalls, 0);
    },
  );
}
