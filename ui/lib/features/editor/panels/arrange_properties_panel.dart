import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';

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

class _ArrangePropertiesPanelState extends State<ArrangePropertiesPanel> {
  final TextEditingController _xController = TextEditingController();
  final TextEditingController _yController = TextEditingController();
  final FocusNode _xFocus = FocusNode();
  final FocusNode _yFocus = FocusNode();

  /// Centroïde actif parmi les 9 points (index 4 = centre par défaut).
  int _anchor = 4;
  bool _edited = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    widget.session.addListener(_onSessionChanged);
    _xFocus.addListener(_onFocusChanged);
    _yFocus.addListener(_onFocusChanged);
    _syncControllers(force: true);
  }

  @override
  void didUpdateWidget(covariant ArrangePropertiesPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
      _edited = false;
      _error = null;
      _syncControllers(force: true);
    }
  }

  @override
  void dispose() {
    widget.session.removeListener(_onSessionChanged);
    _xFocus.removeListener(_onFocusChanged);
    _yFocus.removeListener(_onFocusChanged);
    _xFocus.dispose();
    _yFocus.dispose();
    _xController.dispose();
    _yController.dispose();
    super.dispose();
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

  void _syncControllers({bool force = false}) {
    final bounds = _selectionBounds(widget.session);
    if (bounds == null) {
      if (force || (!_xFocus.hasFocus && !_yFocus.hasFocus)) {
        _setController(_xController, '');
        _setController(_yController, '');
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
  }

  void _onFocusChanged() {
    if (_xFocus.hasFocus || _yFocus.hasFocus) return;
    if (_edited) _applyPosition();
  }

  void _onChanged() {
    setState(() {
      _edited = true;
      _error = null;
    });
  }

  void _selectAnchor(int index) {
    if (_anchor == index) return;
    setState(() {
      _anchor = index;
      _edited = false;
      _error = null;
    });
    _syncControllers(force: true);
  }

  void _applyPosition() {
    final targets = _selectionTargets(widget.session);
    if (targets.isEmpty) return;
    Rect? union;
    for (final target in targets) {
      union = union == null
          ? target.bounds
          : union.expandToInclude(target.bounds);
    }
    if (union == null) return;
    final x = _parsePixel(_xController.text);
    final y = _parsePixel(_yController.text);
    if (x == null || y == null) {
      setState(() => _error = 'Valeur numérique invalide.');
      return;
    }
    final current = _anchorPoint(union, _anchor);
    final delta = Offset(x - current.dx, y - current.dy);
    if (delta.dx.abs() < 1e-6 && delta.dy.abs() < 1e-6) {
      setState(() {
        _edited = false;
        _error = null;
      });
      return;
    }
    final layers = widget.session.layers;
    final translation = LayerTransform(e: delta.dx, f: delta.dy);
    final updates = <String, LayerTransform>{};
    for (final target in targets) {
      final layer = target.layer;
      final parent = _parentWorldTransform(layers, layer.id);
      final inverseParent = _invertTransform(parent);
      if (inverseParent == null) continue;
      final baseWorld = _compose(parent, layer.transform);
      final translatedWorld = _compose(translation, baseWorld);
      updates[layer.id] = _compose(inverseParent, translatedWorld);
    }
    if (updates.isNotEmpty) {
      widget.session.setLayersTransform(updates);
    }
    _setController(_xController, _formatPixel(x));
    _setController(_yController, _formatPixel(y));
    setState(() {
      _edited = false;
      _error = null;
    });
  }

  bool get _canApply {
    if (_selectionBounds(widget.session) == null) return false;
    return _parsePixel(_xController.text) != null &&
        _parsePixel(_yController.text) != null;
  }

  @override
  Widget build(BuildContext context) {
    final targets = _selectionTargets(widget.session);
    final bounds = _selectionBounds(widget.session);
    if (bounds == null || targets.isEmpty) {
      return const Padding(
        key: ValueKey('arrange-properties-empty'),
        padding: EdgeInsets.fromLTRB(12, 16, 12, 16),
        child: SizedBox(
          width: double.infinity,
          child: Text(
            'Aucune sélection',
            textAlign: TextAlign.center,
            style: TextStyle(fontSize: 12.5, color: Pal.textDim),
          ),
        ),
      );
    }
    final hasError =
        (_xController.text.trim().isNotEmpty &&
            _parsePixel(_xController.text) == null) ||
        (_yController.text.trim().isNotEmpty &&
            _parsePixel(_yController.text) == null);
    return SingleChildScrollView(
      key: const ValueKey('arrange-properties-panel'),
      padding: const EdgeInsets.fromLTRB(12, 10, 12, 12),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              const Expanded(
                child: Text(
                  'Position de la sélection',
                  style: TextStyle(
                    fontSize: 13,
                    fontWeight: FontWeight.w700,
                    color: Pal.text,
                  ),
                ),
              ),
              if (targets.length > 1)
                Text(
                  '${targets.length} calques',
                  key: const ValueKey('arrange-properties-count'),
                  style: const TextStyle(fontSize: 11, color: Pal.textDim),
                ),
            ],
          ),
          const SizedBox(height: 10),
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              _AnchorGrid(selectedIndex: _anchor, onSelected: _selectAnchor),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    _PositionField(
                      label: 'X',
                      controller: _xController,
                      focusNode: _xFocus,
                      textInputAction: TextInputAction.next,
                      onChanged: _onChanged,
                      onSubmitted: (_) => _yFocus.requestFocus(),
                    ),
                    const SizedBox(height: 6),
                    _PositionField(
                      label: 'Y',
                      controller: _yController,
                      focusNode: _yFocus,
                      textInputAction: TextInputAction.done,
                      onChanged: _onChanged,
                      onSubmitted: (_) => _applyPosition(),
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
          const SizedBox(height: 10),
          SizedBox(
            height: 36,
            child: FilledButton(
              key: const ValueKey('arrange-position-apply'),
              onPressed: _canApply ? _applyPosition : null,
              child: const Text('Appliquer'),
            ),
          ),
        ],
      ),
    );
  }
}

class _PositionField extends StatelessWidget {
  const _PositionField({
    required this.label,
    required this.controller,
    required this.focusNode,
    required this.textInputAction,
    required this.onChanged,
    required this.onSubmitted,
  });

  final String label;
  final TextEditingController controller;
  final FocusNode focusNode;
  final TextInputAction textInputAction;
  final VoidCallback onChanged;
  final ValueChanged<String> onSubmitted;

  @override
  Widget build(BuildContext context) {
    return TextField(
      key: ValueKey('arrange-position-${label.toLowerCase()}'),
      controller: controller,
      focusNode: focusNode,
      keyboardType: const TextInputType.numberWithOptions(
        decimal: true,
        signed: true,
      ),
      textInputAction: textInputAction,
      onChanged: (_) => onChanged(),
      onSubmitted: onSubmitted,
      style: const TextStyle(
        fontFamily: UiFont.family,
        fontSize: 13,
        color: Pal.text,
        fontFeatures: [FontFeature.tabularFigures()],
      ),
      decoration: InputDecoration(
        labelText: label,
        suffixText: 'px',
        isDense: true,
        contentPadding: const EdgeInsets.symmetric(
          horizontal: 10,
          vertical: 10,
        ),
        border: const OutlineInputBorder(),
      ),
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
      width: 96,
      height: 96,
      child: Column(
        children: [
          for (var row = 0; row < 3; row++)
            Expanded(
              child: Row(
                children: [
                  for (var column = 0; column < 3; column++)
                    Expanded(
                      child: Padding(
                        padding: const EdgeInsets.all(2),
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
          color: selected
              ? Pal.accent.withValues(alpha: 0.28)
              : Pal.surface.withValues(alpha: 0.4),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(8),
            side: BorderSide(
              color: selected
                  ? Pal.accent
                  : Pal.glassBorder.withValues(alpha: 0.7),
              width: selected ? 1.4 : 1,
            ),
          ),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            key: ValueKey('arrange-centroid-$index'),
            onTap: onTap,
            child: Center(
              child: Container(
                width: selected ? 9 : 6,
                height: selected ? 9 : 6,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: selected ? Pal.accent : Pal.textDim,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
