import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/format.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';

const int _kDefaultStrokeColor = 0xFF7C5CFF;
const int _kDefaultFillStart = 0xFF7C5CFF;
const int _kDefaultFillEnd = 0xFF2DD4BF;

const Map<String, String> _strokePositions = <String, String>{
  'Extérieur': 'outside',
  'Centré': 'center',
  'Intérieur': 'inside',
};

const List<String> _fillModes = <String>[
  'Aucun',
  'Couleur',
  'Dégradé linéaire',
  'Dégradé radial',
];

/// Panneau des styles non destructifs (contour, ombres, remplissage).
class StylePanel extends StatefulWidget {
  const StylePanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  State<StylePanel> createState() => _StylePanelState();
}

class _StylePanelState extends State<StylePanel> {
  LayerStyleData _style = const LayerStyleData();
  String? _layerId;
  int _selectedShadow = 0;
  double _gradientAngle = 0;

  ImaginSession get _session => widget.session;

  @override
  void initState() {
    super.initState();
    _session.addListener(_onSessionChanged);
    _syncFromSession(resetSelection: true);
  }

  @override
  void didUpdateWidget(StylePanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
      _layerId = null;
      _syncFromSession(resetSelection: true);
    }
  }

  @override
  void dispose() {
    _session.removeListener(_onSessionChanged);
    super.dispose();
  }

  void _syncFromSession({bool resetSelection = false}) {
    final layer = _session.selectedLayer;
    final next = layer?.styles ?? const LayerStyleData();
    if (layer?.id != _layerId || !identical(next, _style)) {
      _layerId = layer?.id;
      _style = next;
      if (resetSelection) {
        _selectedShadow = 0;
      } else if (_selectedShadow >= _style.shadows.length) {
        _selectedShadow = _style.shadows.isEmpty ? 0 : _style.shadows.length - 1;
      }
    }
  }

  void _onSessionChanged() {
    if (!mounted) return;
    setState(_syncFromSession);
  }

  ImaginLayer? get _layer => _session.selectedLayer;

  void _apply(LayerStyleData style) {
    final layer = _layer;
    if (layer == null) return;
    setState(() => _style = style);
    _session.setLayerStyle(layer.id, style.isEmpty ? null : style);
  }

  void _setStroke(StyleStrokeData? stroke) {
    _apply(LayerStyleData(stroke: stroke, shadows: _style.shadows, fill: _style.fill));
  }

  void _setShadows(List<DropShadowData> shadows) {
    _apply(LayerStyleData(stroke: _style.stroke, shadows: shadows, fill: _style.fill));
  }

  void _setFill(FillData? fill) {
    _apply(LayerStyleData(stroke: _style.stroke, shadows: _style.shadows, fill: fill));
  }

  void _updateShadow(int index, DropShadowData shadow) {
    final list = [..._style.shadows];
    list[index] = shadow;
    _setShadows(list);
  }

  void _addShadow() {
    final shadows = [
      ..._style.shadows,
      const DropShadowData(
        colorArgb: 0x80000000,
        offsetX: 0,
        offsetY: 4,
        blur: 8,
        spread: 0,
      ),
    ];
    setState(() => _selectedShadow = shadows.length - 1);
    _setShadows(shadows);
    showToast(context, 'Ombre ajoutée');
  }

  void _removeShadow(int index) {
    final shadows = [..._style.shadows]..removeAt(index);
    setState(() {
      _selectedShadow = shadows.isEmpty
          ? 0
          : index.clamp(0, shadows.length - 1);
    });
    _setShadows(shadows);
    showToast(context, 'Ombre supprimée');
  }

  void _clearStyle() {
    final layer = _layer;
    if (layer == null) return;
    setState(() {
      _style = const LayerStyleData();
      _selectedShadow = 0;
    });
    _session.setLayerStyle(layer.id, null);
    showToast(context, 'Style effacé');
  }

  int _startColor() {
    final fill = _style.fill;
    if (fill == null) return _kDefaultFillStart;
    if (fill.kind == 'solid') return fill.colorArgb;
    if (fill.stops.isNotEmpty) return fill.stops.first.colorArgb;
    return _kDefaultFillStart;
  }

  int _endColor() {
    final fill = _style.fill;
    if (fill == null) return _kDefaultFillEnd;
    if (fill.kind == 'solid') return fill.colorArgb;
    if (fill.stops.length > 1) return fill.stops[1].colorArgb;
    return _kDefaultFillEnd;
  }

  FillData _linearFill(int startArgb, int endArgb, double angleDegrees) {
    // Coordonnées locales au calque dans une boîte normalisée 0..100.
    final radians = angleDegrees * math.pi / 180;
    final dx = math.cos(radians) * 50;
    final dy = math.sin(radians) * 50;
    return FillData.linear(
      start: VectorPointData(50 - dx, 50 - dy),
      end: VectorPointData(50 + dx, 50 + dy),
      stops: [
        GradientStopData(0, startArgb),
        GradientStopData(1, endArgb),
      ],
    );
  }

  FillData _radialFill(
    VectorPointData center,
    double radius,
    int startArgb,
    int endArgb,
  ) {
    // Coordonnées locales au calque : centre en 0..100, rayon en pixels locaux.
    return FillData.radial(
      center: center,
      radius: radius,
      stops: [
        GradientStopData(0, startArgb),
        GradientStopData(1, endArgb),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final layer = _layer;
    return Column(
      children: [
        PanelHeader(
          title: 'Styles',
          subtitle: layer == null ? 'Aucun calque sélectionné' : layer.name,
          onClose: widget.onClose,
        ),
        const Divider(height: 1),
        Expanded(
          child: layer == null
              ? const EmptyState(
                  icon: Icons.auto_awesome,
                  title: 'Aucun calque sélectionné',
                  message: 'Sélectionnez un calque pour lui appliquer un contour, une ombre ou un remplissage.',
                )
              : _buildEditor(context),
        ),
      ],
    );
  }

  Widget _buildEditor(BuildContext context) {
    final style = _style;
    final stroke = style.stroke;
    final shadows = style.shadows;
    final fill = style.fill;
    final fillMode = switch (fill?.kind) {
      'solid' => 'Couleur',
      'linear' => 'Dégradé linéaire',
      'radial' => 'Dégradé radial',
      _ => 'Aucun',
    };
    final strokePosition = _strokePositions.entries
        .firstWhere(
          (e) => e.value == (stroke?.position ?? 'outside'),
          orElse: () => const MapEntry<String, String>('Extérieur', 'outside'),
        )
        .key;
    final selectedShadow = shadows.isEmpty
        ? 0
        : _selectedShadow.clamp(0, shadows.length - 1);

    return SingleChildScrollView(
      padding: const EdgeInsets.only(bottom: Gaps.xl),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.m, Gaps.m, Gaps.xs),
            child: Row(
              children: [
                const BadgeTag('Style non destructif', color: Pal.accent),
                const Spacer(),
                if (!style.isEmpty)
                  Text(
                    '${shadows.length} ombre${shadows.length > 1 ? 's' : ''}',
                    style: const TextStyle(fontSize: 10.5, color: Pal.textFaint),
                  ),
              ],
            ),
          ),
          const SectionTitle('Contour'),
          ToggleRow(
            key: const ValueKey('style-stroke-toggle'),
            label: 'Contour',
            hint: 'Halo appliqué autour du calque',
            value: stroke != null,
            onChanged: (on) {
              _setStroke(
                on
                    ? const StyleStrokeData(
                        colorArgb: _kDefaultStrokeColor,
                        width: 2,
                        position: 'outside',
                      )
                    : null,
              );
            },
          ),
          if (stroke != null) ...[
            _ColorSwatchRow(
              prefix: 'style-stroke-color',
              colorArgb: stroke.colorArgb,
              onPick: (argb) {
                _setStroke(
                  StyleStrokeData(
                    colorArgb: argb,
                    width: stroke.width,
                    position: stroke.position,
                  ),
                );
              },
            ),
            SliderRow(
              key: const ValueKey('style-stroke-width'),
              label: 'Épaisseur',
              value: stroke.width,
              min: 0,
              max: 40,
              step: 1,
              display: '${stroke.width.round()} px',
              defaultValue: 2,
              onChanged: (v) {
                _setStroke(
                  StyleStrokeData(
                    colorArgb: stroke.colorArgb,
                    width: v.roundToDouble(),
                    position: stroke.position,
                  ),
                );
              },
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  const Text('Position', style: TextStyle(fontSize: 11, color: Pal.textDim)),
                  const SizedBox(height: 6),
                  ChoicePillWrap(
                    key: const ValueKey('style-stroke-position'),
                    options: _strokePositions.keys.toList(),
                    value: strokePosition,
                    fontSize: 10.5,
                    onChanged: (label) {
                      final position = _strokePositions[label];
                      if (position == null) return;
                      _setStroke(
                        StyleStrokeData(
                          colorArgb: stroke.colorArgb,
                          width: stroke.width,
                          position: position,
                        ),
                      );
                    },
                  ),
                ],
              ),
            ),
          ],
          const Divider(height: Gaps.l),
          const SectionTitle('Ombres portées'),
          if (shadows.isEmpty)
            const Padding(
              padding: EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
              child: Text(
                'Aucune ombre portée.',
                style: TextStyle(fontSize: 11, color: Pal.textFaint),
              ),
            )
          else
            for (var i = 0; i < shadows.length; i++)
              _ShadowRow(
                key: ValueKey('style-shadow-row-$i'),
                index: i,
                shadow: shadows[i],
                selected: i == selectedShadow,
                onTap: () => setState(() => _selectedShadow = i),
                onDelete: () => _removeShadow(i),
              ),
          if (shadows.isNotEmpty) ...[
            const SizedBox(height: Gaps.xs),
            ..._buildShadowControls(selectedShadow, shadows[selectedShadow]),
          ],
          Padding(
            padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.xs),
            child: SecondaryButton(
              key: const ValueKey('style-shadow-add'),
              label: 'Ajouter une ombre',
              icon: Icons.add,
              onPressed: _addShadow,
            ),
          ),
          const Divider(height: Gaps.l),
          const SectionTitle('Remplissage'),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
            child: ChoicePillWrap(
              key: const ValueKey('style-fill-mode'),
              options: _fillModes,
              value: fillMode,
              fontSize: 10.5,
              onChanged: (mode) {
                switch (mode) {
                  case 'Aucun':
                    _setFill(null);
                  case 'Couleur':
                    _setFill(FillData.solid(_startColor()));
                  case 'Dégradé linéaire':
                    _setFill(_linearFill(_startColor(), _endColor(), _gradientAngle));
                  case 'Dégradé radial':
                    _setFill(
                      _radialFill(
                        const VectorPointData(50, 50),
                        50,
                        _startColor(),
                        _endColor(),
                      ),
                    );
                }
              },
            ),
          ),
          const SizedBox(height: Gaps.s),
          ..._buildFillControls(fill, fillMode),
          const Divider(height: Gaps.l),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
            child: SecondaryButton(
              key: const ValueKey('style-clear'),
              label: 'Effacer le style',
              icon: Icons.delete_sweep_outlined,
              onPressed: _clearStyle,
            ),
          ),
        ],
      ),
    );
  }

  List<Widget> _buildShadowControls(int index, DropShadowData shadow) {
    return [
      _ColorSwatchRow(
        prefix: 'style-shadow-color',
        colorArgb: shadow.colorArgb,
        onPick: (argb) => _updateShadow(
          index,
          DropShadowData(
            colorArgb: (argb & 0x00FFFFFF) | (shadow.colorArgb & 0xFF000000),
            offsetX: shadow.offsetX,
            offsetY: shadow.offsetY,
            blur: shadow.blur,
            spread: shadow.spread,
          ),
        ),
      ),
      SliderRow(
        key: const ValueKey('style-shadow-offset-x'),
        label: 'Décalage X',
        value: shadow.offsetX,
        min: -100,
        max: 100,
        step: 1,
        display: '${shadow.offsetX.round()} px',
        defaultValue: 0,
        onChanged: (v) => _updateShadow(
          index,
          DropShadowData(
            colorArgb: shadow.colorArgb,
            offsetX: v.roundToDouble(),
            offsetY: shadow.offsetY,
            blur: shadow.blur,
            spread: shadow.spread,
          ),
        ),
      ),
      SliderRow(
        key: const ValueKey('style-shadow-offset-y'),
        label: 'Décalage Y',
        value: shadow.offsetY,
        min: -100,
        max: 100,
        step: 1,
        display: '${shadow.offsetY.round()} px',
        defaultValue: 4,
        onChanged: (v) => _updateShadow(
          index,
          DropShadowData(
            colorArgb: shadow.colorArgb,
            offsetX: shadow.offsetX,
            offsetY: v.roundToDouble(),
            blur: shadow.blur,
            spread: shadow.spread,
          ),
        ),
      ),
      SliderRow(
        key: const ValueKey('style-shadow-blur'),
        label: 'Flou',
        value: shadow.blur,
        min: 0,
        max: 100,
        step: 1,
        display: '${shadow.blur.round()} px',
        defaultValue: 8,
        onChanged: (v) => _updateShadow(
          index,
          DropShadowData(
            colorArgb: shadow.colorArgb,
            offsetX: shadow.offsetX,
            offsetY: shadow.offsetY,
            blur: v.roundToDouble(),
            spread: shadow.spread,
          ),
        ),
      ),
      SliderRow(
        key: const ValueKey('style-shadow-spread'),
        label: 'Dilatation',
        value: shadow.spread,
        min: -20,
        max: 50,
        step: 1,
        display: '${shadow.spread.round()} px',
        defaultValue: 0,
        onChanged: (v) => _updateShadow(
          index,
          DropShadowData(
            colorArgb: shadow.colorArgb,
            offsetX: shadow.offsetX,
            offsetY: shadow.offsetY,
            blur: shadow.blur,
            spread: v.roundToDouble(),
          ),
        ),
      ),
    ];
  }

  List<Widget> _buildFillControls(FillData? fill, String mode) {
    if (fill == null) {
      return const [
        Padding(
          padding: EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.xs),
          child: Text(
            'Aucun remplissage de style.',
            style: TextStyle(fontSize: 11, color: Pal.textFaint),
          ),
        ),
      ];
    }
    final start = _startColor();
    final end = _endColor();
    final activeFill = fill;
    final widgets = <Widget>[];
    if (mode == 'Couleur') {
      widgets.add(
        _ColorSwatchRow(
          prefix: 'style-fill-color',
          colorArgb: activeFill.kind == 'solid' ? activeFill.colorArgb : start,
          onPick: (argb) => _setFill(FillData.solid(argb)),
        ),
      );
      return widgets;
    }
    widgets.add(
      const Padding(
        padding: EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.xs),
        child: Text(
          'Couleur de début',
          style: TextStyle(fontSize: 11, color: Pal.textDim),
        ),
      ),
    );
    widgets.add(
      _ColorSwatchRow(
        prefix: 'style-fill-start',
        colorArgb: start,
        onPick: (argb) {
          if (activeFill.kind == 'radial') {
            _setFill(
              _radialFill(
                activeFill.center ?? const VectorPointData(50, 50),
                activeFill.radius,
                argb,
                end,
              ),
            );
          } else {
            _setFill(_linearFill(argb, end, _gradientAngle));
          }
        },
      ),
    );
    widgets.add(
      const Padding(
        padding: EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.xs),
        child: Text(
          'Couleur de fin',
          style: TextStyle(fontSize: 11, color: Pal.textDim),
        ),
      ),
    );
    widgets.add(
      _ColorSwatchRow(
        prefix: 'style-fill-end',
        colorArgb: end,
        onPick: (argb) {
          if (activeFill.kind == 'radial') {
            _setFill(
              _radialFill(
                activeFill.center ?? const VectorPointData(50, 50),
                activeFill.radius,
                start,
                argb,
              ),
            );
          } else {
            _setFill(_linearFill(start, argb, _gradientAngle));
          }
        },
      ),
    );
    if (mode == 'Dégradé linéaire') {
      widgets.add(
        SliderRow(
          key: const ValueKey('style-fill-angle'),
          label: 'Angle',
          value: _gradientAngle,
          min: 0,
          max: 360,
          step: 1,
          display: '${_gradientAngle.round()}°',
          defaultValue: 0,
          onChanged: (v) {
            setState(() => _gradientAngle = v.roundToDouble());
            _setFill(_linearFill(start, end, _gradientAngle));
          },
        ),
      );
    } else if (mode == 'Dégradé radial') {
      final center = activeFill.center ?? const VectorPointData(50, 50);
      widgets.addAll([
        SliderRow(
          key: const ValueKey('style-fill-center-x'),
          label: 'Centre X',
          value: center.x,
          min: 0,
          max: 100,
          step: 1,
          display: '${center.x.round()} %',
          defaultValue: 50,
          onChanged: (v) => _setFill(
            _radialFill(VectorPointData(v.roundToDouble(), center.y), activeFill.radius, start, end),
          ),
        ),
        SliderRow(
          key: const ValueKey('style-fill-center-y'),
          label: 'Centre Y',
          value: center.y,
          min: 0,
          max: 100,
          step: 1,
          display: '${center.y.round()} %',
          defaultValue: 50,
          onChanged: (v) => _setFill(
            _radialFill(VectorPointData(center.x, v.roundToDouble()), activeFill.radius, start, end),
          ),
        ),
        SliderRow(
          key: const ValueKey('style-fill-radius'),
          label: 'Rayon',
          value: activeFill.radius,
          min: 1,
          max: 200,
          step: 1,
          display: '${activeFill.radius.round()} px',
          defaultValue: 50,
          onChanged: (v) => _setFill(
            _radialFill(center, v.roundToDouble(), start, end),
          ),
        ),
      ]);
    }
    return widgets;
  }
}

class _ShadowRow extends StatelessWidget {
  const _ShadowRow({
    super.key,
    required this.index,
    required this.shadow,
    required this.selected,
    required this.onTap,
    required this.onDelete,
  });

  final int index;
  final DropShadowData shadow;
  final bool selected;
  final VoidCallback onTap;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: 2),
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(Radii.s),
        child: Container(
          padding: const EdgeInsets.fromLTRB(Gaps.s, 4, 0, 4),
          decoration: BoxDecoration(
            color: selected ? Pal.accentSoft : Pal.surfaceAlt,
            borderRadius: BorderRadius.circular(Radii.s),
            border: Border.all(
              color: selected ? Pal.accent.withValues(alpha: 0.55) : Pal.borderSoft,
            ),
          ),
          child: Row(
            children: [
              Container(
                width: 16,
                height: 16,
                decoration: BoxDecoration(
                  color: Color(shadow.colorArgb),
                  borderRadius: BorderRadius.circular(4),
                  border: Border.all(color: Pal.border),
                ),
              ),
              const SizedBox(width: Gaps.s),
              Expanded(
                child: Text(
                  'Ombre ${index + 1} · ${shadow.offsetX.round()}, ${shadow.offsetY.round()} · flou ${shadow.blur.round()}',
                  style: TextStyle(
                    fontSize: 11,
                    fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
                    color: Pal.text,
                    fontFeatures: const [FontFeature.tabularFigures()],
                  ),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
              IconButton(
                key: ValueKey('style-shadow-delete-$index'),
                onPressed: onDelete,
                icon: const Icon(Icons.close, size: 15),
                tooltip: 'Supprimer l\'ombre',
                color: Pal.textDim,
                visualDensity: VisualDensity.compact,
                constraints: const BoxConstraints.tightFor(width: 30, height: 28),
                padding: EdgeInsets.zero,
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Rangée de pastilles de couleur (nuancier commun + noir et blanc).
class _ColorSwatchRow extends StatelessWidget {
  const _ColorSwatchRow({
    required this.prefix,
    required this.colorArgb,
    required this.onPick,
  });

  final String prefix;
  final int colorArgb;
  final ValueChanged<int> onPick;

  @override
  Widget build(BuildContext context) {
    final colors = <Color>[
      ...Pal.swatches,
      Colors.black,
      Colors.white,
    ];
    final current = 0xFF000000 | colorArgb;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Container(
                width: 22,
                height: 22,
                decoration: BoxDecoration(
                  color: Color(colorArgb),
                  borderRadius: BorderRadius.circular(5),
                  border: Border.all(color: Pal.border),
                ),
              ),
              const SizedBox(width: Gaps.s),
              Text(
                hexOf(Color(colorArgb)),
                style: const TextStyle(
                  fontSize: 11,
                  color: Pal.textDim,
                  fontFeatures: [FontFeature.tabularFigures()],
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.s),
          Wrap(
            spacing: Gaps.s,
            runSpacing: Gaps.s,
            children: [
              for (final c in colors)
                GestureDetector(
                  key: ValueKey('$prefix-${c.toARGB32()}'),
                  onTap: () => onPick(0xFF000000 | c.toARGB32()),
                  child: Container(
                    width: 24,
                    height: 24,
                    decoration: BoxDecoration(
                      color: c,
                      shape: BoxShape.circle,
                      border: Border.all(
                        color: c.toARGB32() == current ? Pal.accent : Pal.border,
                        width: c.toARGB32() == current ? 2.2 : 1,
                      ),
                    ),
                  ),
                ),
            ],
          ),
        ],
      ),
    );
  }
}
