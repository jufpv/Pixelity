import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/controls.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import 'color_picker.dart';
import 'model_controls.dart';

const int _kDefaultFillColor = 0xFF3B82F6;
const int _kDefaultFillEnd = 0xFF2DD4BF;
const List<String> _kFillLayerModes = <String>[
  'Couleur',
  'Dégradé linéaire',
  'Dégradé radial',
];
const double _kStopEpsilon = 1e-6;

/// Éditeur du contenu d'un calque `LayerKind.fill` : type de remplissage
/// (uni, dégradé linéaire ou radial), liste d'arrêts, angle/centre/rayon et
/// masque vectoriel (aucun, rectangle ou ellipse en coordonnées document).
///
/// Les modifications passent par [PixelitySession.setLayerFill] et
/// [PixelitySession.setLayerVectorMask] ; le widget écoute la session pour se
/// rafraîchir immédiatement.
class FillLayerEditor extends StatelessWidget {
  const FillLayerEditor({
    super.key,
    required this.session,
    this.keyPrefix = 'fill-layer',
  });

  final PixelitySession session;

  /// Préfixe des clés stables des contrôles (tests widget).
  final String keyPrefix;

  String _modeLabel(FillData? fill) => switch (fill?.kind) {
    'linear' => 'Dégradé linéaire',
    'radial' => 'Dégradé radial',
    _ => 'Couleur',
  };

  /// Liste d'arrêts triée et bornée dans `[0, 1]`, toujours d'au moins deux
  /// éléments pour un dégradé. Un remplissage uni fournit la couleur courante
  /// puis la couleur de fin par défaut.
  List<GradientStopData> _normalizedStops(FillData? fill) {
    if (fill == null) {
      return const [
        GradientStopData(0, _kDefaultFillColor),
        GradientStopData(1, _kDefaultFillEnd),
      ];
    }
    if (fill.kind == 'solid') {
      return [
        GradientStopData(0, fill.colorArgb),
        const GradientStopData(1, _kDefaultFillEnd),
      ];
    }
    final indexed = <(int, GradientStopData)>[];
    for (var i = 0; i < fill.stops.length; i++) {
      final stop = fill.stops[i];
      final offset = stop.offset.isFinite
          ? stop.offset.clamp(0.0, 1.0).toDouble()
          : 0.0;
      indexed.add((i, GradientStopData(offset, stop.colorArgb)));
    }
    if (indexed.isEmpty) {
      return const [
        GradientStopData(0, _kDefaultFillColor),
        GradientStopData(1, _kDefaultFillEnd),
      ];
    }
    if (indexed.length == 1) {
      indexed.add((indexed.length, const GradientStopData(1, _kDefaultFillEnd)));
    }
    indexed.sort((a, b) {
      final byOffset = a.$2.offset.compareTo(b.$2.offset);
      return byOffset != 0 ? byOffset : a.$1.compareTo(b.$1);
    });
    return [for (final entry in indexed) entry.$2];
  }

  List<GradientStopData> _sortedStops(Iterable<GradientStopData> stops) {
    final indexed = <(int, GradientStopData)>[];
    var i = 0;
    for (final stop in stops) {
      final offset = stop.offset.isFinite
          ? stop.offset.clamp(0.0, 1.0).toDouble()
          : 0.0;
      indexed.add((i++, GradientStopData(offset, stop.colorArgb)));
    }
    indexed.sort((a, b) {
      final byOffset = a.$2.offset.compareTo(b.$2.offset);
      return byOffset != 0 ? byOffset : a.$1.compareTo(b.$1);
    });
    return [for (final entry in indexed) entry.$2];
  }

  FillData _linearFill({
    required double width,
    required double height,
    required List<GradientStopData> stops,
    required double angleDegrees,
  }) {
    final w = width.isFinite && width > 0 ? width : 100.0;
    final h = height.isFinite && height > 0 ? height : 100.0;
    final radians = angleDegrees * math.pi / 180;
    final cosA = math.cos(radians);
    final sinA = math.sin(radians);
    final halfLength = (w * cosA.abs() + h * sinA.abs()) / 2;
    final cx = w / 2;
    final cy = h / 2;
    final dx = cosA * halfLength;
    final dy = sinA * halfLength;
    return FillData.linear(
      start: VectorPointData(cx - dx, cy - dy),
      end: VectorPointData(cx + dx, cy + dy),
      stops: _sortedStops(stops),
    );
  }

  FillData _radialFill({
    required double centerX,
    required double centerY,
    required double radius,
    required List<GradientStopData> stops,
  }) => FillData.radial(
    center: VectorPointData(centerX, centerY),
    radius: radius.isFinite && radius > 0 ? radius : 1,
    stops: _sortedStops(stops),
  );

  FillData _rebuildGradient(
    FillData fill,
    List<GradientStopData> stops, {
    required double width,
    required double height,
  }) {
    if (fill.kind == 'radial') {
      final center = fill.center ?? VectorPointData(width / 2, height / 2);
      return _radialFill(
        centerX: center.x,
        centerY: center.y,
        radius: fill.radius,
        stops: stops,
      );
    }
    final angle = ShapeFillGradientData.fromFill(fill)?.angleDegrees ?? 0.0;
    return _linearFill(
      width: width,
      height: height,
      stops: stops,
      angleDegrees: angle,
    );
  }

  FillData _fillWithMode(
    String mode,
    FillData? current, {
    required double width,
    required double height,
  }) {
    final stops = _normalizedStops(current);
    switch (mode) {
      case 'Dégradé linéaire':
        return _linearFill(
          width: width,
          height: height,
          stops: stops,
          angleDegrees: 0,
        );
      case 'Dégradé radial':
        return _radialFill(
          centerX: width / 2,
          centerY: height / 2,
          radius: math.max(width, height) / 2,
          stops: stops,
        );
      default:
        return FillData.solid(stops.first.colorArgb);
    }
  }

  FillData _replaceStartColor(
    FillData fill,
    int argb, {
    required double width,
    required double height,
  }) {
    if (fill.kind == 'solid') return FillData.solid(argb);
    final stops = _normalizedStops(fill).toList();
    stops[0] = GradientStopData(stops[0].offset, argb);
    return _rebuildGradient(fill, stops, width: width, height: height);
  }

  FillData _replaceEndColor(
    FillData fill,
    int argb, {
    required double width,
    required double height,
  }) {
    if (fill.kind == 'solid') return FillData.solid(argb);
    final stops = _normalizedStops(fill).toList();
    stops[stops.length - 1] = GradientStopData(
      stops.last.offset,
      argb,
    );
    return _rebuildGradient(fill, stops, width: width, height: height);
  }

  FillData _updateStop(
    FillData fill,
    int index, {
    double? offset,
    int? colorArgb,
    required double width,
    required double height,
  }) {
    final stops = _normalizedStops(fill).toList();
    if (index < 0 || index >= stops.length) return fill;
    final current = stops[index];
    final nextOffset = offset == null
        ? current.offset
        : (offset.isFinite ? offset.clamp(0.0, 1.0).toDouble() : current.offset);
    stops[index] = GradientStopData(
      nextOffset,
      colorArgb ?? current.colorArgb,
    );
    return _rebuildGradient(fill, stops, width: width, height: height);
  }

  int _lerpArgb(int a, int b, double t) {
    final clamped = t.clamp(0.0, 1.0).toDouble();
    int channel(int shift) {
      final ca = (a >> shift) & 0xFF;
      final cb = (b >> shift) & 0xFF;
      return (ca + (cb - ca) * clamped).round().clamp(0, 255);
    }

    return (channel(24) << 24) |
        (channel(16) << 16) |
        (channel(8) << 8) |
        channel(0);
  }

  int _interpolatedStopColor(List<GradientStopData> stops, double offset) {
    if (stops.isEmpty) return _kDefaultFillColor;
    if (offset <= stops.first.offset) return stops.first.colorArgb;
    if (offset >= stops.last.offset) return stops.last.colorArgb;
    for (var i = 0; i < stops.length - 1; i++) {
      final a = stops[i];
      final b = stops[i + 1];
      if (offset >= a.offset && offset <= b.offset) {
        final span = b.offset - a.offset;
        final t = span <= _kStopEpsilon ? 0.0 : (offset - a.offset) / span;
        return _lerpArgb(a.colorArgb, b.colorArgb, t);
      }
    }
    return stops.last.colorArgb;
  }

  FillData _addStop(
    FillData fill, {
    required double width,
    required double height,
  }) {
    final stops = _normalizedStops(fill).toList();
    // Cherche le plus grand intervalle, bords du dégradé compris.
    var bestStart = 0.0;
    var bestEnd = stops.first.offset;
    var bestGap = bestEnd - bestStart;
    for (var i = 0; i < stops.length - 1; i++) {
      final gap = stops[i + 1].offset - stops[i].offset;
      if (gap > bestGap) {
        bestGap = gap;
        bestStart = stops[i].offset;
        bestEnd = stops[i + 1].offset;
      }
    }
    final tailGap = 1.0 - stops.last.offset;
    if (tailGap > bestGap) {
      bestGap = tailGap;
      bestStart = stops.last.offset;
      bestEnd = 1.0;
    }
    if (bestGap <= _kStopEpsilon) return fill;
    final offset = ((bestStart + bestEnd) / 2).clamp(0.0, 1.0).toDouble();
    final color = _interpolatedStopColor(stops, offset);
    stops.add(GradientStopData(offset, color));
    return _rebuildGradient(fill, stops, width: width, height: height);
  }

  FillData _removeStop(
    FillData fill,
    int index, {
    required double width,
    required double height,
  }) {
    final stops = _normalizedStops(fill).toList();
    if (stops.length <= 2 || index < 0 || index >= stops.length) return fill;
    stops.removeAt(index);
    return _rebuildGradient(fill, stops, width: width, height: height);
  }

  String _maskLabel(VectorData? mask) {
    if (mask == null) return 'Aucun';
    final kind = mask.shape?.kind;
    if (kind == 'ellipse') return 'Ellipse';
    if (kind == 'rectangle') return 'Rectangle';
    if (mask.shape == null) {
      final subpaths = mask.path.subpaths;
      if (subpaths.length == 1 &&
          subpaths.first.closed &&
          subpaths.first.nodes.length == 4) {
        return 'Rectangle';
      }
    }
    return 'Personnalisé';
  }

  double _finiteClamped(
    double value,
    double fallback,
    double min,
    double max,
  ) {
    if (!value.isFinite) return fallback;
    final safeMax = max.isNaN || max < min ? min : max;
    return value.clamp(min, safeMax).toDouble();
  }

  /// Géométrie document d'un masque rectangle/ellipse. Reprend celle de
  /// `mask.shape` lorsqu'elle existe, sinon son tracé, sinon le plein canevas.
  ({String kind, double x, double y, double width, double height})
  _maskGeometry(
    VectorData? mask, {
    required double docWidth,
    required double docHeight,
    required String label,
  }) {
    final fallbackKind = label == 'Ellipse' ? 'ellipse' : 'rectangle';
    final docW = _finiteClamped(docWidth, 100.0, 1.0, double.infinity);
    final docH = _finiteClamped(docHeight, 100.0, 1.0, double.infinity);
    final shape = mask?.shape;
    if (shape != null &&
        (shape.kind == 'rectangle' || shape.kind == 'ellipse')) {
      final width = _finiteClamped(shape.width, docW, 1.0, docW);
      final height = _finiteClamped(shape.height, docH, 1.0, docH);
      return (
        kind: shape.kind,
        x: _finiteClamped(shape.x, 0.0, 0.0, docW),
        y: _finiteClamped(shape.y, 0.0, 0.0, docH),
        width: width,
        height: height,
      );
    }
    if (mask != null && shape == null) {
      final bounds = vectorPathBounds(mask.path);
      if (bounds != null &&
          bounds.width.isFinite &&
          bounds.height.isFinite &&
          bounds.width > 0 &&
          bounds.height > 0) {
        return (
          kind: fallbackKind,
          x: _finiteClamped(bounds.left, 0.0, 0.0, docW),
          y: _finiteClamped(bounds.top, 0.0, 0.0, docH),
          width: _finiteClamped(bounds.width, docW, 1.0, docW),
          height: _finiteClamped(bounds.height, docH, 1.0, docH),
        );
      }
    }
    return (kind: fallbackKind, x: 0, y: 0, width: docW, height: docH);
  }

  VectorData _shapeMask({
    required String kind,
    required double x,
    required double y,
    required double width,
    required double height,
    VectorData? base,
  }) {
    final geometry = ShapeGeometryData(
      kind: kind,
      x: x,
      y: y,
      width: width,
      height: height,
    );
    final path = geometry.toPathData();
    if (base != null) {
      return base.copyWith(shape: geometry, path: path);
    }
    return VectorData(shape: geometry, path: path);
  }

  Widget _buildStopsEditor({
    required BuildContext context,
    required FillData fill,
    required List<GradientStopData> stops,
    required double width,
    required double height,
    required void Function(FillData) setFill,
  }) {
    void updateStop(int index, {double? offset, int? colorArgb}) {
      setFill(
        _updateStop(
          fill,
          index,
          offset: offset,
          colorArgb: colorArgb,
          width: width,
          height: height,
        ),
      );
    }

    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, 0),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  'Arrêts (${stops.length})',
                  style: const TextStyle(
                    fontSize: 11,
                    fontWeight: FontWeight.w600,
                    color: Pal.textDim,
                  ),
                ),
              ),
              TextButton.icon(
                key: ValueKey('$keyPrefix-stop-add'),
                onPressed: () => setFill(
                  _addStop(fill, width: width, height: height),
                ),
                icon: const Icon(Icons.add, size: 15),
                label: const Text('Ajouter'),
                style: TextButton.styleFrom(
                  foregroundColor: Pal.accent,
                  minimumSize: const Size(0, 30),
                  padding: const EdgeInsets.symmetric(horizontal: Gaps.s),
                  visualDensity: VisualDensity.compact,
                  textStyle: const TextStyle(
                    fontSize: 11,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 2),
          ConstrainedBox(
            constraints: const BoxConstraints(maxHeight: 216),
            child: SingleChildScrollView(
              key: ValueKey('$keyPrefix-stops-scroll'),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                mainAxisSize: MainAxisSize.min,
                children: [
                  for (var i = 0; i < stops.length; i++)
                    Container(
                      key: ValueKey('$keyPrefix-stop-$i'),
                      margin: const EdgeInsets.only(bottom: 4),
                      padding: const EdgeInsets.fromLTRB(6, 2, 2, 2),
                      decoration: BoxDecoration(
                        color: Pal.surfaceAlt,
                        borderRadius: BorderRadius.circular(Radii.s),
                        border: Border.all(color: Pal.borderSoft),
                      ),
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Row(
                            children: [
                              Tooltip(
                                message: 'Couleur de l\'arrêt ${i + 1}',
                                child: InkWell(
                                  key: ValueKey(
                                    '$keyPrefix-stop-$i-color',
                                  ),
                                  borderRadius: BorderRadius.circular(4),
                                  onTap: () => showColorPicker(
                                    context,
                                    title: 'Arrêt ${i + 1}',
                                    initialColor: stops[i].colorArgb,
                                    onChanged: (argb) =>
                                        updateStop(i, colorArgb: argb),
                                  ),
                                  child: Container(
                                    width: 22,
                                    height: 22,
                                    decoration: BoxDecoration(
                                      color: Color(stops[i].colorArgb),
                                      borderRadius: BorderRadius.circular(4),
                                      border: Border.all(color: Pal.border),
                                    ),
                                  ),
                                ),
                              ),
                              const SizedBox(width: 6),
                              Expanded(
                                child: Text(
                                  'Arrêt ${i + 1}',
                                  style: const TextStyle(
                                    fontSize: 11,
                                    fontWeight: FontWeight.w500,
                                    color: Pal.text,
                                  ),
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                ),
                              ),
                              Text(
                                stops[i].offset.toStringAsFixed(2),
                                key: ValueKey(
                                  '$keyPrefix-stop-$i-offset-value',
                                ),
                                style: const TextStyle(
                                  fontSize: 10.5,
                                  color: Pal.textDim,
                                  fontFeatures: [
                                    FontFeature.tabularFigures(),
                                  ],
                                ),
                              ),
                              const SizedBox(width: 2),
                              IconButton(
                                key: ValueKey('$keyPrefix-stop-$i-remove'),
                                onPressed: stops.length > 2
                                    ? () => setFill(
                                        _removeStop(
                                          fill,
                                          i,
                                          width: width,
                                          height: height,
                                        ),
                                      )
                                    : null,
                                icon: const Icon(Icons.close, size: 14),
                                tooltip: 'Supprimer l\'arrêt',
                                color: Pal.textDim,
                                disabledColor: Pal.textFaint.withValues(
                                  alpha: 0.4,
                                ),
                                visualDensity: VisualDensity.compact,
                                constraints: const BoxConstraints.tightFor(
                                  width: 26,
                                  height: 26,
                                ),
                                padding: EdgeInsets.zero,
                              ),
                            ],
                          ),
                          SizedBox(
                            key: ValueKey('$keyPrefix-stop-$i-offset'),
                            height: 24,
                            child: SliderTheme(
                              data: SliderTheme.of(context).copyWith(
                                trackHeight: 2,
                                thumbShape: const RoundSliderThumbShape(
                                  enabledThumbRadius: 5.5,
                                ),
                                overlayShape: const RoundSliderOverlayShape(
                                  overlayRadius: 10,
                                ),
                              ),
                              child: Slider(
                                key: ValueKey(
                                  '$keyPrefix-stop-$i-offset-slider',
                                ),
                                value: stops[i].offset.clamp(0.0, 1.0),
                                min: 0,
                                max: 1,
                                divisions: 100,
                                onChanged: (value) =>
                                    updateStop(i, offset: value),
                                semanticFormatterCallback: (v) =>
                                    'Position ${(v * 100).round()} %',
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final layer = session.selectedLayer;
        if (layer == null || layer.kind != LayerKind.fill) {
          return const SizedBox.shrink();
        }
        final fill = layer.fill;
        final mode = _modeLabel(fill);
        final doc = session.document;
        final width = (doc?.width ?? 100).toDouble();
        final height = (doc?.height ?? 100).toDouble();
        final safeWidth = width.isFinite && width > 0 ? width : 100.0;
        final safeHeight = height.isFinite && height > 0 ? height : 100.0;
        final stops = _normalizedStops(fill);
        final start = stops.first.colorArgb;
        final end = stops.last.colorArgb;
        final mask = layer.vectorMask;
        final maskLabel = _maskLabel(mask);
        final maskOptions = maskLabel == 'Personnalisé'
            ? const ['Aucun', 'Rectangle', 'Ellipse', 'Personnalisé']
            : const ['Aucun', 'Rectangle', 'Ellipse'];
        final maskIsEditable =
            maskLabel == 'Rectangle' || maskLabel == 'Ellipse';
        final maskGeometry = maskIsEditable
            ? _maskGeometry(
                mask,
                docWidth: safeWidth,
                docHeight: safeHeight,
                label: maskLabel,
              )
            : null;

        void setFill(FillData next) => session.setLayerFill(layer.id, next);

        void setMaskGeometry({
          double? x,
          double? y,
          double? width,
          double? height,
        }) {
          final current = maskGeometry;
          if (current == null) return;
          final nextX = _finiteClamped(
            x ?? current.x,
            current.x,
            0.0,
            safeWidth,
          );
          final nextY = _finiteClamped(
            y ?? current.y,
            current.y,
            0.0,
            safeHeight,
          );
          final nextWidth = _finiteClamped(
            width ?? current.width,
            current.width,
            1.0,
            safeWidth,
          );
          final nextHeight = _finiteClamped(
            height ?? current.height,
            current.height,
            1.0,
            safeHeight,
          );
          session.setLayerVectorMask(
            layer.id,
            _shapeMask(
              kind: current.kind,
              x: nextX,
              y: nextY,
              width: nextWidth,
              height: nextHeight,
              base: mask,
            ),
          );
        }

        Widget sliderGroup({
          required List<ControlSpec> controls,
          required ModelControlBinding binding,
          String? Function(ControlSpec, num)? displayFor,
        }) => ModelControlList(
          controls: controls,
          binding: binding,
          keyPrefix: keyPrefix,
          displayFor: displayFor,
        );

        final children = <Widget>[
          Padding(
            padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.xs),
            child: ChoicePillWrap(
              key: ValueKey('$keyPrefix-kind'),
              options: _kFillLayerModes,
              value: mode,
              fontSize: 10.5,
              onChanged: (nextMode) {
                if (nextMode == mode) return;
                setFill(
                  _fillWithMode(
                    nextMode,
                    fill,
                    width: safeWidth,
                    height: safeHeight,
                  ),
                );
              },
            ),
          ),
        ];

        if (mode == 'Couleur') {
          children.add(
            ColorField(
              prefix: '$keyPrefix-color',
              colorArgb: fill?.kind == 'solid'
                  ? fill!.colorArgb
                  : _kDefaultFillColor,
              label: 'Couleur',
              onChanged: (argb) => setFill(FillData.solid(argb)),
            ),
          );
        } else {
          children.add(
            ColorField(
              prefix: '$keyPrefix-start',
              colorArgb: start,
              label: 'Début',
              onChanged: (argb) => setFill(
                _replaceStartColor(
                  fill!,
                  argb,
                  width: safeWidth,
                  height: safeHeight,
                ),
              ),
            ),
          );
          children.add(
            ColorField(
              prefix: '$keyPrefix-end',
              colorArgb: end,
              label: 'Fin',
              onChanged: (argb) => setFill(
                _replaceEndColor(
                  fill!,
                  argb,
                  width: safeWidth,
                  height: safeHeight,
                ),
              ),
            ),
          );
          children.add(
            _buildStopsEditor(
              context: context,
              fill: fill!,
              stops: stops,
              width: safeWidth,
              height: safeHeight,
              setFill: setFill,
            ),
          );
        }

        if (mode == 'Dégradé linéaire') {
          final angle =
              ShapeFillGradientData.fromFill(fill)?.angleDegrees ?? 0.0;
          children.add(
            sliderGroup(
              controls: const [
                ControlSpec(
                  id: 'angle',
                  label: 'Angle',
                  kind: ControlKind.slider,
                  min: 0,
                  max: 360,
                  step: 1,
                  defaultValue: 0,
                ),
              ],
              binding: ModelControlBinding(
                numberValue: (_) => angle,
                choiceValue: (_) => '',
                setNumber: (_, value) => setFill(
                  _linearFill(
                    width: safeWidth,
                    height: safeHeight,
                    stops: stops,
                    angleDegrees: value.roundToDouble(),
                  ),
                ),
                setChoice: (_, _) {},
              ),
              displayFor: (_, value) => '${value.round()}°',
            ),
          );
        } else if (mode == 'Dégradé radial') {
          final center = fill?.center ?? VectorPointData(width / 2, height / 2);
          final maxRadius = math.max(safeWidth, safeHeight);
          final radius = (fill?.radius ?? maxRadius / 2)
              .clamp(1.0, maxRadius)
              .toDouble();
          final centerX = (center.x / safeWidth * 100)
              .clamp(0.0, 100.0)
              .toDouble();
          final centerY = (center.y / safeHeight * 100)
              .clamp(0.0, 100.0)
              .toDouble();
          children.add(
            sliderGroup(
              controls: [
                const ControlSpec(
                  id: 'center-x',
                  label: 'Centre X',
                  kind: ControlKind.slider,
                  min: 0,
                  max: 100,
                  step: 1,
                  defaultValue: 50,
                  unit: '%',
                ),
                const ControlSpec(
                  id: 'center-y',
                  label: 'Centre Y',
                  kind: ControlKind.slider,
                  min: 0,
                  max: 100,
                  step: 1,
                  defaultValue: 50,
                  unit: '%',
                ),
                ControlSpec(
                  id: 'radius',
                  label: 'Rayon',
                  kind: ControlKind.slider,
                  min: 1,
                  max: maxRadius,
                  step: 1,
                  defaultValue: maxRadius / 2,
                  unit: 'px',
                ),
              ],
              binding: ModelControlBinding(
                numberValue: (id) => switch (id) {
                  'center-x' => centerX,
                  'center-y' => centerY,
                  'radius' => radius,
                  _ => 0,
                },
                choiceValue: (_) => '',
                setNumber: (id, value) {
                  switch (id) {
                    case 'center-x':
                      setFill(
                        _radialFill(
                          centerX: safeWidth * value / 100,
                          centerY: center.y,
                          radius: radius,
                          stops: stops,
                        ),
                      );
                    case 'center-y':
                      setFill(
                        _radialFill(
                          centerX: center.x,
                          centerY: safeHeight * value / 100,
                          radius: radius,
                          stops: stops,
                        ),
                      );
                    case 'radius':
                      setFill(
                        _radialFill(
                          centerX: center.x,
                          centerY: center.y,
                          radius: value.roundToDouble(),
                          stops: stops,
                        ),
                      );
                  }
                },
                setChoice: (_, _) {},
              ),
              displayFor: (control, value) => control.id == 'radius'
                  ? '${value.round()} px'
                  : '${value.round()} %',
            ),
          );
        }

        children
          ..add(const Divider(height: Gaps.l))
          ..add(
            const Padding(
              padding: EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.xs),
              child: Text(
                'Masque vectoriel',
                style: TextStyle(
                  fontSize: 11,
                  fontWeight: FontWeight.w600,
                  color: Pal.textDim,
                ),
              ),
            ),
          )
          ..add(
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
              child: ChoicePillWrap(
                key: ValueKey('$keyPrefix-mask'),
                options: maskOptions,
                value: maskLabel,
                fontSize: 10.5,
                onChanged: (nextMask) {
                  if (nextMask == maskLabel) return;
                  if (nextMask == 'Aucun') {
                    session.setLayerVectorMask(layer.id, null);
                  } else if (nextMask == 'Personnalisé') {
                    return;
                  } else {
                    final nextKind = nextMask == 'Ellipse'
                        ? 'ellipse'
                        : 'rectangle';
                    final geometry = maskIsEditable && maskGeometry != null
                        ? maskGeometry
                        : _maskGeometry(
                            null,
                            docWidth: safeWidth,
                            docHeight: safeHeight,
                            label: nextMask,
                          );
                    session.setLayerVectorMask(
                      layer.id,
                      _shapeMask(
                        kind: nextKind,
                        x: geometry.x,
                        y: geometry.y,
                        width: geometry.width,
                        height: geometry.height,
                        base: maskIsEditable ? mask : null,
                      ),
                    );
                  }
                },
              ),
            ),
          );

        if (maskGeometry != null) {
          children.add(
            Padding(
              padding: const EdgeInsets.fromLTRB(
                Gaps.m,
                Gaps.xs,
                Gaps.m,
                0,
              ),
              child: Text(
                'Géométrie du masque (coordonnées document)',
                style: const TextStyle(fontSize: 10.5, color: Pal.textDim),
              ),
            ),
          );
          children.add(
            sliderGroup(
              controls: [
                ControlSpec(
                  id: 'mask-x',
                  label: 'X',
                  kind: ControlKind.slider,
                  min: 0,
                  max: safeWidth,
                  step: 1,
                  defaultValue: 0,
                  unit: 'px',
                ),
                ControlSpec(
                  id: 'mask-y',
                  label: 'Y',
                  kind: ControlKind.slider,
                  min: 0,
                  max: safeHeight,
                  step: 1,
                  defaultValue: 0,
                  unit: 'px',
                ),
                ControlSpec(
                  id: 'mask-width',
                  label: 'Largeur',
                  kind: ControlKind.slider,
                  min: 1,
                  max: safeWidth,
                  step: 1,
                  defaultValue: safeWidth,
                  unit: 'px',
                ),
                ControlSpec(
                  id: 'mask-height',
                  label: 'Hauteur',
                  kind: ControlKind.slider,
                  min: 1,
                  max: safeHeight,
                  step: 1,
                  defaultValue: safeHeight,
                  unit: 'px',
                ),
              ],
              binding: ModelControlBinding(
                numberValue: (id) => switch (id) {
                  'mask-x' => maskGeometry.x,
                  'mask-y' => maskGeometry.y,
                  'mask-width' => maskGeometry.width,
                  'mask-height' => maskGeometry.height,
                  _ => 0,
                },
                choiceValue: (_) => '',
                setNumber: (id, value) {
                  if (!value.isFinite) return;
                  final rounded = value.roundToDouble();
                  switch (id) {
                    case 'mask-x':
                      setMaskGeometry(x: rounded);
                    case 'mask-y':
                      setMaskGeometry(y: rounded);
                    case 'mask-width':
                      setMaskGeometry(width: rounded);
                    case 'mask-height':
                      setMaskGeometry(height: rounded);
                  }
                },
                setChoice: (_, _) {},
              ),
              displayFor: (_, value) => '${value.round()} px',
            ),
          );
        }

        final maskSummary = switch (maskLabel) {
          'Aucun' =>
            'Plein canevas (${safeWidth.round()} × ${safeHeight.round()} px)',
          'Personnalisé' => 'Forme personnalisée conservée',
          _ when maskGeometry != null =>
            '$maskLabel · x ${maskGeometry.x.round()}, '
                'y ${maskGeometry.y.round()} · '
                '${maskGeometry.width.round()} × '
                '${maskGeometry.height.round()} px',
          _ => maskLabel,
        };

        children
          ..add(
            Padding(
              padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, 0),
              child: Text(
                maskSummary,
                style: const TextStyle(fontSize: 10.5, color: Pal.textFaint),
              ),
            ),
          )
          ..add(
            Padding(
              padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, 0),
              child: SecondaryButton(
                key: ValueKey('$keyPrefix-mask-clear'),
                label: 'Retirer le masque',
                icon: Icons.layers_clear_outlined,
                onPressed: mask == null
                    ? null
                    : () => session.setLayerVectorMask(layer.id, null),
              ),
            ),
          );

        return Column(
          key: ValueKey('$keyPrefix-editor'),
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: children,
        );
      },
    );
  }
}

/// Ouvre l'éditeur de remplissage d'un calque dans une boîte de dialogue
/// défilante, utilisable depuis le panneau Calques ou la barre d'outils.
Future<void> showFillLayerEditorDialog(
  BuildContext context,
  PixelitySession session,
) {
  return showDialog<void>(
    context: context,
    builder: (dialogContext) {
      final screen = MediaQuery.sizeOf(dialogContext);
      final maxHeight = math.max(240.0, math.min(560.0, screen.height - 48));
      final width = math.max(240.0, math.min(400.0, screen.width - 48));
      return Dialog(
        key: const ValueKey('fill-layer-editor-dialog'),
        backgroundColor: Pal.surfaceAlt,
        insetPadding: const EdgeInsets.all(16),
        child: SizedBox(
          width: width,
          child: ConstrainedBox(
            constraints: BoxConstraints(maxHeight: maxHeight),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Padding(
                  padding: const EdgeInsets.fromLTRB(
                    Gaps.m,
                    Gaps.s,
                    Gaps.xs,
                    Gaps.xs,
                  ),
                  child: Row(
                    children: [
                      const Expanded(
                        child: Text(
                          'Remplissage du calque',
                          style: TextStyle(
                            fontSize: 14,
                            fontWeight: FontWeight.w700,
                            color: Pal.text,
                          ),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                      IconButton(
                        key: const ValueKey('fill-layer-editor-close'),
                        onPressed: () => Navigator.pop(dialogContext),
                        icon: const Icon(Icons.close, size: 18),
                        tooltip: 'Fermer',
                        color: Pal.textDim,
                      ),
                    ],
                  ),
                ),
                const Divider(height: 1),
                Flexible(
                  child: SingleChildScrollView(
                    key: const ValueKey('fill-layer-editor-scroll'),
                    padding: const EdgeInsets.only(bottom: Gaps.m),
                    child: FillLayerEditor(session: session),
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    },
  );
}
