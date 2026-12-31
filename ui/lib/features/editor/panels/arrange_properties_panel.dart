import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../../core/mirror_icons.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart';
import '../../../domain/controls.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import 'property_carousel.dart';

const List<String> _anchorLabels = [
  'Haut gauche',
  'Haut centre',
  'Haut droite',
  'Centre gauche',
  'Centre',
  'Centre droite',
  'Bas gauche',
  'Bas centre',
  'Bas droite',
];

String _formatPixel(double value) {
  final rounded = value.roundToDouble();
  if ((value - rounded).abs() < 0.005) return rounded.toInt().toString();
  return value
      .toStringAsFixed(2)
      .replaceFirst(RegExp(r'0+$'), '')
      .replaceFirst(RegExp(r'\.$'), '');
}

double? _parsePixel(String raw) {
  final text = raw.trim().replaceAll(',', '.');
  if (text.isEmpty) return null;
  final value = double.tryParse(text);
  if (value == null || !value.isFinite) return null;
  return value;
}

Offset _anchorPoint(Rect bounds, int index) {
  final column = index % 3;
  final row = index ~/ 3;
  final dx = column == 0
      ? bounds.left
      : (column == 1 ? bounds.center.dx : bounds.right);
  final dy = row == 0
      ? bounds.top
      : (row == 1 ? bounds.center.dy : bounds.bottom);
  return Offset(dx, dy);
}

LayerTransform _compose(LayerTransform left, LayerTransform right) =>
    LayerTransform(
      a: left.a * right.a + left.c * right.b,
      b: left.b * right.a + left.d * right.b,
      c: left.a * right.c + left.c * right.d,
      d: left.b * right.c + left.d * right.d,
      e: left.a * right.e + left.c * right.f + left.e,
      f: left.b * right.e + left.d * right.f + left.f,
    );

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

LayerTransform _parentWorldTransform(
  List<PixelityLayer> layers,
  String layerId,
) {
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
    world = _compose(world, transform);
  }
  return world;
}

bool _hasSelectedAncestor(
  List<PixelityLayer> layers,
  PixelityLayer layer,
  Set<String> selectedIds,
) {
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

Rect? _layerContentBounds(PixelitySession session, PixelityLayer layer) {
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
  if (layer.kind == LayerKind.raster && session.layers.length == 1) {
    final doc = session.document;
    if (doc != null && doc.width > 0 && doc.height > 0) {
      return Rect.fromLTWH(0, 0, doc.width.toDouble(), doc.height.toDouble());
    }
  }
  return null;
}

Rect? _layerWorldBounds(PixelitySession session, PixelityLayer layer) {
  final layers = session.layers;
  if (layer.isGroup) {
    if (!layer.visible) return null;
    final index = layers.indexWhere((l) => l.id == layer.id);
    if (index < 0) return null;
    final baseDepth = layers[index].depth;
    Rect? union;
    for (var i = index + 1; i < layers.length; i++) {
      final child = layers[i];
      if (child.depth <= baseDepth) break;
      if (child.isGroup || !isLayerEffectivelyVisible(layers, child.id)) {
        continue;
      }
      final bounds = _layerWorldBounds(session, child);
      if (bounds == null || bounds.isEmpty) continue;
      union = union == null ? bounds : union.expandToInclude(bounds);
    }
    return union;
  }
  final local = _layerContentBounds(session, layer);
  if (local == null) return null;
  final world = layerWorldTransform(layers, layer.id);
  final corners = <Offset>[
    world.applyPoint(local.topLeft),
    world.applyPoint(local.topRight),
    world.applyPoint(local.bottomRight),
    world.applyPoint(local.bottomLeft),
  ];
  var minX = corners.first.dx;
  var maxX = corners.first.dx;
  var minY = corners.first.dy;
  var maxY = corners.first.dy;
  for (final point in corners.skip(1)) {
    minX = math.min(minX, point.dx);
    maxX = math.max(maxX, point.dx);
    minY = math.min(minY, point.dy);
    maxY = math.max(maxY, point.dy);
  }
  return Rect.fromLTRB(minX, minY, maxX, maxY);
}

List<({PixelityLayer layer, Rect bounds})> _selectionTargets(
  PixelitySession session,
) {
  final layers = session.layers;
  final selectedIds = session.selectedLayerIds;
  if (selectedIds.isEmpty) return const [];
  final targets = <({PixelityLayer layer, Rect bounds})>[];
  for (final layer in layers) {
    if (!selectedIds.contains(layer.id)) continue;
    if (_hasSelectedAncestor(layers, layer, selectedIds)) continue;
    if (layer.locked || !isLayerEffectivelyVisible(layers, layer.id)) continue;
    final bounds = _layerWorldBounds(session, layer);
    if (bounds == null || bounds.isEmpty) continue;
    targets.add((layer: layer, bounds: bounds));
  }
  return targets;
}

Rect? _selectionBounds(PixelitySession session) {
  final targets = _selectionTargets(session);
  Rect? union;
  for (final target in targets) {
    final bounds = target.bounds;
    union = union == null ? bounds : union.expandToInclude(bounds);
  }
  return union;
}

/// Panneau Propriétés de l'outil Disposition : position pixel-précise de la
/// sélection et choix du centroïde de référence parmi 9 points.
class ArrangePropertiesPanel extends StatefulWidget {
  const ArrangePropertiesPanel({super.key, required this.session});

  final PixelitySession session;

  @override
  State<ArrangePropertiesPanel> createState() => _ArrangePropertiesPanelState();
}

double _normalizeAngle(double degrees) {
  var value = degrees % 360;
  if (value < 0) value += 360;
  if ((value - 360).abs() < 0.005) value = 0;
  return value;
}

double _rotationDelta(double fromDegrees, double toDegrees) {
  var delta = (toDegrees - fromDegrees) % 360;
  if (delta > 180) delta -= 360;
  if (delta <= -180) delta += 360;
  return delta;
}

class _ArrangePropertiesPanelState extends State<ArrangePropertiesPanel> {
  final TextEditingController _xController = TextEditingController();
  final TextEditingController _yController = TextEditingController();
  final TextEditingController _wController = TextEditingController();
  final TextEditingController _hController = TextEditingController();
  final TextEditingController _rController = TextEditingController();
  final FocusNode _xFocus = FocusNode();
  final FocusNode _yFocus = FocusNode();
  final FocusNode _wFocus = FocusNode();
  final FocusNode _hFocus = FocusNode();
  final FocusNode _rFocus = FocusNode();

  /// Centroïde actif parmi les 9 points (index 4 = centre par défaut).
  int _anchor = 4;
  bool _lockAspect = false;
  bool _dirtyX = false;
  bool _dirtyY = false;
  bool _dirtyW = false;
  bool _dirtyH = false;
  bool _dirtyR = false;
  String? _error;

  bool get _hasEdits => _dirtyX || _dirtyY || _dirtyW || _dirtyH || _dirtyR;

  bool get _anyFieldFocused =>
      _xFocus.hasFocus ||
      _yFocus.hasFocus ||
      _wFocus.hasFocus ||
      _hFocus.hasFocus ||
      _rFocus.hasFocus;

  @override
  void initState() {
    super.initState();
    widget.session.addListener(_onSessionChanged);
    _xFocus.addListener(_onFocusChanged);
    _yFocus.addListener(_onFocusChanged);
    _wFocus.addListener(_onFocusChanged);
    _hFocus.addListener(_onFocusChanged);
    _rFocus.addListener(_onFocusChanged);
    _syncControllers(force: true);
  }

  @override
  void didUpdateWidget(covariant ArrangePropertiesPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
      _clearEdits();
      _error = null;
      _syncControllers(force: true);
    }
  }

  @override
  void dispose() {
    widget.session.removeListener(_onSessionChanged);
    _xFocus.removeListener(_onFocusChanged);
    _yFocus.removeListener(_onFocusChanged);
    _wFocus.removeListener(_onFocusChanged);
    _hFocus.removeListener(_onFocusChanged);
    _rFocus.removeListener(_onFocusChanged);
    _xFocus.dispose();
    _yFocus.dispose();
    _wFocus.dispose();
    _hFocus.dispose();
    _rFocus.dispose();
    _xController.dispose();
    _yController.dispose();
    _wController.dispose();
    _hController.dispose();
    _rController.dispose();
    super.dispose();
  }

  void _clearEdits() {
    _dirtyX = false;
    _dirtyY = false;
    _dirtyW = false;
    _dirtyH = false;
    _dirtyR = false;
  }

  void _onSessionChanged() {
    if (!mounted) return;
    _syncControllers();
    setState(() {});
  }

  void _setController(TextEditingController controller, String value) {
    if (controller.text == value) return;
    controller.value = TextEditingValue(
      text: value,
      selection: TextSelection.collapsed(offset: value.length),
    );
  }

  double _selectionRotationDegrees() {
    final layers = widget.session.layers;
    final targets = _selectionTargets(widget.session);
    if (targets.isEmpty) return 0;
    final layer = targets.first.layer;
    final parent = _parentWorldTransform(layers, layer.id);
    final world = _compose(parent, layer.transform);
    if (world.a.abs() < 1e-12 && world.b.abs() < 1e-12) return 0;
    return math.atan2(world.b, world.a) * 180 / math.pi;
  }

  void _syncControllers({bool force = false}) {
    final bounds = _selectionBounds(widget.session);
    if (bounds == null) {
      if (force || !_anyFieldFocused) {
        _setController(_xController, '');
        _setController(_yController, '');
        _setController(_wController, '');
        _setController(_hController, '');
        _setController(_rController, '');
      }
      return;
    }
    final point = _anchorPoint(bounds, _anchor);
    if (force || !_xFocus.hasFocus) {
      _setController(_xController, _formatPixel(point.dx));
    }
    if (force || !_yFocus.hasFocus) {
      _setController(_yController, _formatPixel(point.dy));
    }
    if (force || !_wFocus.hasFocus) {
      _setController(_wController, _formatPixel(bounds.width));
    }
    if (force || !_hFocus.hasFocus) {
      _setController(_hController, _formatPixel(bounds.height));
    }
    if (force || !_rFocus.hasFocus) {
      _setController(
        _rController,
        _formatPixel(_normalizeAngle(_selectionRotationDegrees())),
      );
    }
  }

  void _onFocusChanged() {
    if (_anyFieldFocused) return;
    if (_hasEdits) _applyEdits();
  }

  void _onFieldChanged(String field) {
    setState(() {
      switch (field) {
        case 'x':
          _dirtyX = true;
        case 'y':
          _dirtyY = true;
        case 'w':
          _dirtyW = true;
          if (_lockAspect) _syncLockedDimension('w');
        case 'h':
          _dirtyH = true;
          if (_lockAspect) _syncLockedDimension('h');
        case 'r':
          _dirtyR = true;
      }
      _error = null;
    });
  }

  void _syncLockedDimension(String changed) {
    final bounds = _selectionBounds(widget.session);
    if (bounds == null || bounds.width <= 0 || bounds.height <= 0) return;
    final aspect = bounds.width / bounds.height;
    if (!aspect.isFinite || aspect <= 0) return;
    if (changed == 'w') {
      final width = _parsePixel(_wController.text);
      if (width == null || width <= 0) return;
      _setController(_hController, _formatPixel(width / aspect));
      _dirtyH = true;
    } else {
      final height = _parsePixel(_hController.text);
      if (height == null || height <= 0) return;
      _setController(_wController, _formatPixel(height * aspect));
      _dirtyW = true;
    }
  }

  void _toggleAspectLock() {
    setState(() => _lockAspect = !_lockAspect);
  }

  void _selectAnchor(int index) {
    if (_anchor == index) return;
    setState(() {
      _anchor = index;
      _clearEdits();
      _error = null;
    });
    _syncControllers(force: true);
  }

  void _applyEdits() {
    final targets = _selectionTargets(widget.session);
    final bounds = _selectionBounds(widget.session);
    if (targets.isEmpty || bounds == null) return;

    final current = _anchorPoint(bounds, _anchor);
    final currentRotation = _selectionRotationDegrees();
    final x = _dirtyX ? _parsePixel(_xController.text) : current.dx;
    final y = _dirtyY ? _parsePixel(_yController.text) : current.dy;
    final w = _dirtyW ? _parsePixel(_wController.text) : bounds.width;
    final h = _dirtyH ? _parsePixel(_hController.text) : bounds.height;
    final r = _dirtyR ? _parsePixel(_rController.text) : currentRotation;
    if (x == null || y == null || w == null || h == null || r == null) {
      setState(() => _error = 'Valeur numérique invalide.');
      return;
    }
    if (!w.isFinite || !h.isFinite || w <= 0 || h <= 0) {
      setState(() => _error = 'Dimensions invalides.');
      return;
    }
    if (bounds.width <= 0 || bounds.height <= 0) {
      setState(() => _error = 'Dimensions invalides.');
      return;
    }

    final sx = w / bounds.width;
    final sy = h / bounds.height;
    if (!sx.isFinite || !sy.isFinite || sx <= 0 || sy <= 0) {
      setState(() => _error = 'Dimensions invalides.');
      return;
    }
    final delta = Offset(x - current.dx, y - current.dy);
    final deltaDegrees = _rotationDelta(currentRotation, r);
    final unchanged =
        (sx - 1).abs() < 1e-9 &&
        (sy - 1).abs() < 1e-9 &&
        delta.dx.abs() < 1e-9 &&
        delta.dy.abs() < 1e-9 &&
        deltaDegrees.abs() < 1e-9;
    if (unchanged) {
      setState(() {
        _clearEdits();
        _error = null;
      });
      _syncControllers(force: true);
      return;
    }

    final scale = LayerTransform(
      a: sx,
      d: sy,
      e: current.dx * (1 - sx),
      f: current.dy * (1 - sy),
    );
    final angleRad = deltaDegrees * math.pi / 180;
    final cosAngle = math.cos(angleRad);
    final sinAngle = math.sin(angleRad);
    final rotation = LayerTransform(
      a: cosAngle,
      b: sinAngle,
      c: -sinAngle,
      d: cosAngle,
      e: current.dx - cosAngle * current.dx + sinAngle * current.dy,
      f: current.dy - sinAngle * current.dx - cosAngle * current.dy,
    );
    final translation = LayerTransform(e: delta.dx, f: delta.dy);
    final layers = widget.session.layers;
    final updates = <String, LayerTransform>{};
    for (final target in targets) {
      final layer = target.layer;
      final parent = _parentWorldTransform(layers, layer.id);
      final inverseParent = _invertTransform(parent);
      if (inverseParent == null) continue;
      final baseWorld = _compose(parent, layer.transform);
      final scaledWorld = _compose(scale, baseWorld);
      final rotatedWorld = _compose(rotation, scaledWorld);
      final nextWorld = _compose(translation, rotatedWorld);
      updates[layer.id] = _compose(inverseParent, nextWorld);
    }
    if (updates.isNotEmpty) {
      widget.session.setLayersTransform(updates);
    }
    setState(() {
      _clearEdits();
      _error = null;
    });
    _syncControllers(force: true);
  }

  Widget _actionButton(BuildContext context, ControlSpec control) {
    return PropertyCarouselButton(
      buttonKey: ValueKey('control-action-tool:arrange-${control.id}'),
      icon: control.icon ?? Icons.play_circle_outline,
      tooltip: control.label,
      active: false,
      iconBuilder: switch (control.id) {
        'flipH' => (color) => MirrorHorizontalIcon(size: 18, color: color),
        'flipV' => (color) => MirrorVerticalIcon(size: 18, color: color),
        _ => null,
      },
      onTap: () {
        widget.session.runToolAction('tool:arrange', control.id);
        showToast(context, control.label);
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final controls = toolById('arrange')?.options ?? const <ControlSpec>[];
    final targets = _selectionTargets(widget.session);
    final bounds = _selectionBounds(widget.session);
    final hasSelection = bounds != null && targets.isNotEmpty;
    bool invalid(String text) =>
        text.trim().isNotEmpty && _parsePixel(text) == null;
    final hasError =
        hasSelection &&
        (invalid(_xController.text) ||
            invalid(_yController.text) ||
            invalid(_wController.text) ||
            invalid(_hController.text) ||
            invalid(_rController.text));
    final content = hasSelection
        ? Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (targets.length > 1) ...[
                Align(
                  alignment: Alignment.centerRight,
                  child: Text(
                    '${targets.length} calques',
                    key: const ValueKey('arrange-properties-count'),
                    style: const TextStyle(fontSize: 11, color: Pal.textDim),
                  ),
                ),
                const SizedBox(height: 6),
              ],
              Row(
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  _AnchorGrid(
                    selectedIndex: _anchor,
                    onSelected: _selectAnchor,
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        const _SectionLabel('Position'),
                        const SizedBox(height: 2),
                        _JoinedFieldGroup(
                          containerKey: const ValueKey(
                            'arrange-position-group',
                          ),
                          children: [
                            Expanded(
                              child: _CompactField(
                                label: 'X',
                                controller: _xController,
                                focusNode: _xFocus,
                                signed: true,
                                textInputAction: TextInputAction.next,
                                onChanged: () => _onFieldChanged('x'),
                                onSubmitted: (_) => _yFocus.requestFocus(),
                              ),
                            ),
                            const _GroupDivider(),
                            Expanded(
                              child: _CompactField(
                                label: 'Y',
                                controller: _yController,
                                focusNode: _yFocus,
                                signed: true,
                                textInputAction: TextInputAction.done,
                                onChanged: () => _onFieldChanged('y'),
                                onSubmitted: (_) => _applyEdits(),
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 5),
                        const _SectionLabel('Taille'),
                        const SizedBox(height: 2),
                        _JoinedFieldGroup(
                          containerKey: const ValueKey('arrange-size-group'),
                          children: [
                            Expanded(
                              child: _CompactField(
                                label: 'W',
                                controller: _wController,
                                focusNode: _wFocus,
                                textInputAction: TextInputAction.next,
                                onChanged: () => _onFieldChanged('w'),
                                onSubmitted: (_) => _hFocus.requestFocus(),
                              ),
                            ),
                            const _GroupDivider(),
                            _AspectLockButton(
                              locked: _lockAspect,
                              onTap: _toggleAspectLock,
                            ),
                            const _GroupDivider(),
                            Expanded(
                              child: _CompactField(
                                label: 'H',
                                controller: _hController,
                                focusNode: _hFocus,
                                textInputAction: TextInputAction.done,
                                onChanged: () => _onFieldChanged('h'),
                                onSubmitted: (_) => _applyEdits(),
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 5),
                        const _SectionLabel('Rotation'),
                        const SizedBox(height: 2),
                        _JoinedFieldGroup(
                          containerKey: const ValueKey(
                            'arrange-rotation-group',
                          ),
                          children: [
                            Expanded(
                              child: SizedBox(
                                key: const ValueKey('arrange-rotation'),
                                child: _CompactField(
                                  label: 'R',
                                  suffix: '°',
                                  controller: _rController,
                                  focusNode: _rFocus,
                                  signed: true,
                                  textInputAction: TextInputAction.done,
                                  onChanged: () => _onFieldChanged('r'),
                                  onSubmitted: (_) => _applyEdits(),
                                ),
                              ),
                            ),
                          ],
                        ),
                      ],
                    ),
                  ),
                ],
              ),
              if (hasError || _error != null)
                Padding(
                  padding: const EdgeInsets.only(top: 6),
                  child: Text(
                    _error ?? 'Valeur numérique invalide.',
                    key: const ValueKey('arrange-position-error'),
                    style: const TextStyle(fontSize: 11, color: Pal.danger),
                  ),
                ),
            ],
          )
        : const Padding(
            key: ValueKey('arrange-properties-empty'),
            padding: EdgeInsets.fromLTRB(4, 12, 4, 12),
            child: SizedBox(
              width: double.infinity,
              child: Text(
                'Aucune sélection',
                textAlign: TextAlign.center,
                style: TextStyle(fontSize: 12.5, color: Pal.textDim),
              ),
            ),
          );
    return SingleChildScrollView(
      key: const ValueKey('arrange-properties-panel'),
      padding: const EdgeInsets.fromLTRB(8, 6, 10, 8),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          PropertyCarousel(
            switchKey: const ValueKey('arrange-options-switch'),
            carouselKey: const ValueKey('arrange-options-carousel'),
            fadeKey: const ValueKey('arrange-options-carousel-fade'),
            children: [
              for (final control in controls) _actionButton(context, control),
            ],
          ),
          const SizedBox(height: 4),
          if (hasSelection)
            Padding(
              padding: const EdgeInsets.fromLTRB(4, 6, 2, 4),
              child: content,
            )
          else
            content,
        ],
      ),
    );
  }
}

class _SectionLabel extends StatelessWidget {
  const _SectionLabel(this.text);

  final String text;

  @override
  Widget build(BuildContext context) {
    return Text(
      text,
      style: const TextStyle(
        fontSize: 9.5,
        height: 1.1,
        fontWeight: FontWeight.w500,
        color: Pal.textFaint,
        letterSpacing: 0.1,
      ),
    );
  }
}

class _JoinedFieldGroup extends StatelessWidget {
  const _JoinedFieldGroup({this.containerKey, required this.children});

  final Key? containerKey;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return Container(
      key: containerKey,
      height: 32,
      decoration: BoxDecoration(
        color: Pal.surface.withValues(alpha: 0.55),
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: Pal.glassBorder.withValues(alpha: 0.8)),
      ),
      clipBehavior: Clip.antiAlias,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: children,
      ),
    );
  }
}

class _GroupDivider extends StatelessWidget {
  const _GroupDivider();

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: SizedBox(
        width: 1,
        child: ColoredBox(color: Pal.glassBorder.withValues(alpha: 0.65)),
      ),
    );
  }
}

class _AspectLockButton extends StatelessWidget {
  const _AspectLockButton({required this.locked, required this.onTap});

  final bool locked;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: locked
          ? 'Déverrouiller les proportions'
          : 'Verrouiller les proportions',
      child: Semantics(
        button: true,
        selected: locked,
        label: 'Conserver les proportions',
        excludeSemantics: true,
        child: Material(
          color: locked ? Pal.accentSoft : Colors.transparent,
          child: InkWell(
            key: const ValueKey('arrange-aspect-lock'),
            onTap: onTap,
            child: SizedBox(
              width: 30,
              height: 32,
              child: Center(
                child: Icon(
                  Icons.link,
                  size: 17,
                  color: locked ? Pal.accent : Pal.textDim,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _CompactField extends StatelessWidget {
  const _CompactField({
    required this.label,
    required this.controller,
    required this.focusNode,
    required this.textInputAction,
    required this.onChanged,
    required this.onSubmitted,
    this.suffix = 'px',
    this.signed = false,
  });

  final String label;
  final TextEditingController controller;
  final FocusNode focusNode;
  final TextInputAction textInputAction;
  final VoidCallback onChanged;
  final ValueChanged<String> onSubmitted;
  final String suffix;
  final bool signed;

  void _selectAll() {
    final text = controller.text;
    if (text.isEmpty) return;
    controller.selection = TextSelection(
      baseOffset: 0,
      extentOffset: text.length,
    );
  }

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        SizedBox(
          width: 13,
          child: Center(
            child: Text(
              label,
              style: const TextStyle(
                fontSize: 10,
                fontWeight: FontWeight.w600,
                color: Pal.textFaint,
              ),
            ),
          ),
        ),
        Expanded(
          child: Center(
            child: TextField(
              key: ValueKey('arrange-position-${label.toLowerCase()}'),
              controller: controller,
              focusNode: focusNode,
              keyboardType: TextInputType.numberWithOptions(
                decimal: true,
                signed: signed,
              ),
              textInputAction: textInputAction,
              onTap: _selectAll,
              onChanged: (_) => onChanged(),
              onSubmitted: onSubmitted,
              textAlignVertical: TextAlignVertical.center,
              style: const TextStyle(
                fontFamily: UiFont.family,
                fontSize: 12,
                color: Pal.text,
                fontFeatures: [FontFeature.tabularFigures()],
              ),
              decoration: InputDecoration(
                isDense: true,
                border: InputBorder.none,
                enabledBorder: InputBorder.none,
                focusedBorder: InputBorder.none,
                disabledBorder: InputBorder.none,
                contentPadding: const EdgeInsets.only(top: 7, bottom: 8),
                suffixText: suffix,
                suffixStyle: const TextStyle(fontSize: 10, color: Pal.textDim),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _AnchorGrid extends StatelessWidget {
  const _AnchorGrid({required this.selectedIndex, required this.onSelected});

  final int selectedIndex;
  final ValueChanged<int> onSelected;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      key: const ValueKey('arrange-anchor-grid'),
      width: 84,
      height: 84,
      child: Column(
        children: [
          for (var row = 0; row < 3; row++)
            Expanded(
              child: Row(
                children: [
                  for (var column = 0; column < 3; column++)
                    Expanded(
                      child: Padding(
                        padding: const EdgeInsets.all(1.5),
                        child: _AnchorCell(
                          index: row * 3 + column,
                          selected: selectedIndex == row * 3 + column,
                          onTap: () => onSelected(row * 3 + column),
                        ),
                      ),
                    ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class _AnchorCell extends StatelessWidget {
  const _AnchorCell({
    required this.index,
    required this.selected,
    required this.onTap,
  });

  final int index;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final label = _anchorLabels[index];
    return Tooltip(
      message: label,
      child: Semantics(
        button: true,
        selected: selected,
        label: label,
        excludeSemantics: true,
        child: Material(
          color: selected ? Colors.white : Pal.textDim.withValues(alpha: 0.55),
          borderRadius: BorderRadius.circular(2.5),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            key: ValueKey('arrange-centroid-$index'),
            onTap: onTap,
            child: const SizedBox.expand(),
          ),
        ),
      ),
    );
  }
}
