import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../../core/session_listenable.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/controls.dart';
import '../../../domain/model_digest.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import 'color_picker.dart';
import 'model_controls.dart';
import 'panel_scaffold.dart';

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

const ControlSpec _strokeToggleControl = ControlSpec(
  id: 'stroke-toggle',
  label: 'Contour',
  hint: 'Halo appliqué autour du calque',
  kind: ControlKind.toggle,
);

const List<ControlSpec> _strokeDetailControls = [
  ControlSpec(
    id: 'stroke-color',
    label: 'Couleur',
    kind: ControlKind.color,
    defaultValue: 4286340351.0, // 0xFF7C5CFF
  ),
  ControlSpec(
    id: 'stroke-width',
    label: 'Épaisseur',
    kind: ControlKind.slider,
    min: 0,
    max: 40,
    step: 1,
    defaultValue: 2,
    unit: 'px',
  ),
  ControlSpec(
    id: 'stroke-position',
    label: 'Position',
    kind: ControlKind.choice,
    options: ['Extérieur', 'Centré', 'Intérieur'],
    defaultChoice: 'Extérieur',
  ),
];

const List<ControlSpec> _shadowControls = [
  ControlSpec(
    id: 'shadow-color',
    label: 'Couleur',
    kind: ControlKind.color,
    defaultValue: 0x80000000,
  ),
  ControlSpec(
    id: 'shadow-offset-x',
    label: 'Décalage X',
    kind: ControlKind.slider,
    min: -100,
    max: 100,
    step: 1,
    defaultValue: 0,
    unit: 'px',
  ),
  ControlSpec(
    id: 'shadow-offset-y',
    label: 'Décalage Y',
    kind: ControlKind.slider,
    min: -100,
    max: 100,
    step: 1,
    defaultValue: 4,
    unit: 'px',
  ),
  ControlSpec(
    id: 'shadow-blur',
    label: 'Flou',
    kind: ControlKind.slider,
    min: 0,
    max: 100,
    step: 1,
    defaultValue: 8,
    unit: 'px',
  ),
  ControlSpec(
    id: 'shadow-spread',
    label: 'Dilatation',
    kind: ControlKind.slider,
    min: -20,
    max: 50,
    step: 1,
    defaultValue: 0,
    unit: 'px',
  ),
];

const List<ControlSpec> _fillAngleControls = [
  ControlSpec(
    id: 'fill-angle',
    label: 'Angle',
    kind: ControlKind.slider,
    min: 0,
    max: 360,
    step: 1,
    defaultValue: 0,
  ),
];

const List<ControlSpec> _fillRadialControls = [
  ControlSpec(
    id: 'fill-center-x',
    label: 'Centre X',
    kind: ControlKind.slider,
    min: 0,
    max: 100,
    step: 1,
    defaultValue: 50,
    unit: '%',
  ),
  ControlSpec(
    id: 'fill-center-y',
    label: 'Centre Y',
    kind: ControlKind.slider,
    min: 0,
    max: 100,
    step: 1,
    defaultValue: 50,
    unit: '%',
  ),
  ControlSpec(
    id: 'fill-radius',
    label: 'Rayon',
    kind: ControlKind.slider,
    min: 1,
    max: 200,
    step: 1,
    defaultValue: 50,
    unit: 'px',
  ),
];

const ControlSpec _fillModeControl = ControlSpec(
  id: 'fill-mode',
  label: '',
  kind: ControlKind.choice,
  options: _fillModes,
  defaultChoice: 'Aucun',
  hideLabel: true,
);

/// Panneau des styles non destructifs (contour, ombres, remplissage).
class StylePanel extends StatefulWidget {
  const StylePanel({
    super.key,
    required this.session,
    this.onClose,
    this.floating = false,
  });

  final PixelitySession session;
  final VoidCallback? onClose;

  /// Rend le panneau sous forme de carte flottante (sans en-tête de panneau
  /// latéral) pour être hébergé dans une `FloatingWindow`.
  final bool floating;

  @override
  State<StylePanel> createState() => _StylePanelState();
}

class _StylePanelState extends State<StylePanel> {
  LayerStyleData _style = const LayerStyleData();
  String? _layerId;
  int _selectedShadow = 0;
  double _gradientAngle = 0;

  PixelitySession get _session => widget.session;

  @override
  void initState() {
    super.initState();
    _syncFromSession(resetSelection: true);
  }

  @override
  void didUpdateWidget(StylePanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      _layerId = null;
      _syncFromSession(resetSelection: true);
    }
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
        _selectedShadow = _style.shadows.isEmpty
            ? 0
            : _style.shadows.length - 1;
      }
    }
  }

  PixelityLayer? get _layer => _session.selectedLayer;

  void _apply(LayerStyleData style) {
    final layer = _layer;
    if (layer == null) return;
    setState(() => _style = style);
    _session.setLayerStyle(layer.id, style.isEmpty ? null : style);
  }

  void _setStroke(StyleStrokeData? stroke) {
    _apply(
      LayerStyleData(
        stroke: stroke,
        shadows: _style.shadows,
        fill: _style.fill,
      ),
    );
  }

  void _setShadows(List<DropShadowData> shadows) {
    _apply(
      LayerStyleData(
        stroke: _style.stroke,
        shadows: shadows,
        fill: _style.fill,
      ),
    );
  }

  void _setFill(FillData? fill) {
    _apply(
      LayerStyleData(
        stroke: _style.stroke,
        shadows: _style.shadows,
        fill: fill,
      ),
    );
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
      stops: [GradientStopData(0, startArgb), GradientStopData(1, endArgb)],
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
      stops: [GradientStopData(0, startArgb), GradientStopData(1, endArgb)],
    );
  }

  String _signature(PixelitySession session) {
    final layer = session.selectedLayer;
    return '${layer?.id ?? ''}|${layer?.name ?? ''}|'
        '${layerStyleDigest(layer?.styles)}';
  }

  @override
  Widget build(BuildContext context) {
    return SessionListenableBuilder(
      session: _session,
      signature: _signature,
      onSessionChanged: (_) => _syncFromSession(),
      builder: _buildContent,
    );
  }

  Widget _buildContent(BuildContext context) {
    final layer = _layer;
    final subtitle = layer == null ? 'Aucun calque sélectionné' : layer.name;
    final content = layer == null
        ? const EmptyState(
            icon: Icons.auto_awesome,
            title: 'Aucun calque sélectionné',
            message: 'Sélectionnez un calque pour lui appliquer un contour, une ombre ou un remplissage.',
          )
        : _buildEditor(context);
    return PanelScaffold(
      title: 'Styles',
      subtitle: subtitle,
      onClose: widget.onClose,
      floating: widget.floating,
      floatingPanelId: 'Styles',
      child: content,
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
                    style: const TextStyle(
                      fontSize: 10.5,
                      color: Pal.textFaint,
                    ),
                  ),
              ],
            ),
          ),
          const SectionTitle('Contour'),
          ModelControlList(
            controls: [
              _strokeToggleControl,
              if (stroke != null) ..._strokeDetailControls,
            ],
            binding: ModelControlBinding(
              numberValue: (id) => switch (id) {
                'stroke-toggle' => stroke != null ? 1 : 0,
                'stroke-color' => stroke?.colorArgb ?? _kDefaultStrokeColor,
                'stroke-width' => stroke?.width ?? 2,
                _ => 0,
              },
              choiceValue: (id) =>
                  id == 'stroke-position' ? strokePosition : '',
              setNumber: (id, value) {
                if (id == 'stroke-toggle') {
                  _setStroke(
                    value > 0.5
                        ? const StyleStrokeData(
                            colorArgb: _kDefaultStrokeColor,
                            width: 2,
                            position: 'outside',
                          )
                        : null,
                  );
                } else if (stroke != null && id == 'stroke-color') {
                  _setStroke(
                    StyleStrokeData(
                      colorArgb: value.toInt(),
                      width: stroke.width,
                      position: stroke.position,
                    ),
                  );
                } else if (stroke != null && id == 'stroke-width') {
                  _setStroke(
                    StyleStrokeData(
                      colorArgb: stroke.colorArgb,
                      width: value.roundToDouble(),
                      position: stroke.position,
                    ),
                  );
                }
              },
              setChoice: (id, value) {
                if (stroke == null || id != 'stroke-position') return;
                final position = _strokePositions[value];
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
            keyPrefix: 'style',
          ),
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
          ModelControlList(
            controls: const [_fillModeControl],
            binding: ModelControlBinding(
              numberValue: (_) => 0,
              choiceValue: (_) => fillMode,
              setNumber: (_, _) {},
              setChoice: (_, mode) {
                switch (mode) {
                  case 'Aucun':
                    _setFill(null);
                  case 'Couleur':
                    _setFill(FillData.solid(_startColor()));
                  case 'Dégradé linéaire':
                    _setFill(
                      _linearFill(_startColor(), _endColor(), _gradientAngle),
                    );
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
            keyPrefix: 'style',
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
    DropShadowData updated({
      int? colorArgb,
      double? offsetX,
      double? offsetY,
      double? blur,
      double? spread,
    }) => DropShadowData(
      colorArgb: colorArgb ?? shadow.colorArgb,
      offsetX: offsetX ?? shadow.offsetX,
      offsetY: offsetY ?? shadow.offsetY,
      blur: blur ?? shadow.blur,
      spread: spread ?? shadow.spread,
    );
    return [
      ModelControlList(
        controls: _shadowControls,
        binding: ModelControlBinding(
          numberValue: (id) => switch (id) {
            'shadow-color' => shadow.colorArgb,
            'shadow-offset-x' => shadow.offsetX,
            'shadow-offset-y' => shadow.offsetY,
            'shadow-blur' => shadow.blur,
            'shadow-spread' => shadow.spread,
            _ => 0,
          },
          choiceValue: (_) => '',
          setNumber: (id, value) {
            switch (id) {
              case 'shadow-color':
                _updateShadow(
                  index,
                  updated(
                    colorArgb:
                        (value.toInt() & 0x00FFFFFF) |
                        (shadow.colorArgb & 0xFF000000),
                  ),
                );
              case 'shadow-offset-x':
                _updateShadow(index, updated(offsetX: value.roundToDouble()));
              case 'shadow-offset-y':
                _updateShadow(index, updated(offsetY: value.roundToDouble()));
              case 'shadow-blur':
                _updateShadow(index, updated(blur: value.roundToDouble()));
              case 'shadow-spread':
                _updateShadow(index, updated(spread: value.roundToDouble()));
            }
          },
          setChoice: (_, _) {},
        ),
        keyPrefix: 'style',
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
        ColorField(
          prefix: 'style-fill-color',
          colorArgb: activeFill.kind == 'solid' ? activeFill.colorArgb : start,
          onChanged: (argb) => _setFill(FillData.solid(argb)),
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
      ColorField(
        prefix: 'style-fill-start',
        colorArgb: start,
        onChanged: (argb) {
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
      ColorField(
        prefix: 'style-fill-end',
        colorArgb: end,
        onChanged: (argb) {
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
        ModelControlList(
          controls: _fillAngleControls,
          binding: ModelControlBinding(
            numberValue: (_) => _gradientAngle,
            choiceValue: (_) => '',
            setNumber: (_, value) {
              setState(() => _gradientAngle = value.roundToDouble());
              _setFill(_linearFill(start, end, _gradientAngle));
            },
            setChoice: (_, _) {},
          ),
          keyPrefix: 'style',
          displayFor: (_, value) => '${value.round()}°',
        ),
      );
    } else if (mode == 'Dégradé radial') {
      final center = activeFill.center ?? const VectorPointData(50, 50);
      widgets.add(
        ModelControlList(
          controls: _fillRadialControls,
          binding: ModelControlBinding(
            numberValue: (id) => switch (id) {
              'fill-center-x' => center.x,
              'fill-center-y' => center.y,
              'fill-radius' => activeFill.radius,
              _ => 0,
            },
            choiceValue: (_) => '',
            setNumber: (id, value) {
              switch (id) {
                case 'fill-center-x':
                  _setFill(
                    _radialFill(
                      VectorPointData(value.roundToDouble(), center.y),
                      activeFill.radius,
                      start,
                      end,
                    ),
                  );
                case 'fill-center-y':
                  _setFill(
                    _radialFill(
                      VectorPointData(center.x, value.roundToDouble()),
                      activeFill.radius,
                      start,
                      end,
                    ),
                  );
                case 'fill-radius':
                  _setFill(
                    _radialFill(center, value.roundToDouble(), start, end),
                  );
              }
            },
            setChoice: (_, _) {},
          ),
          keyPrefix: 'style',
          displayFor: (control, value) => control.id == 'fill-radius'
              ? '${value.round()} px'
              : '${value.round()} %',
        ),
      );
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
              color: selected
                  ? Pal.accent.withValues(alpha: 0.55)
                  : Pal.borderSoft,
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
                constraints: const BoxConstraints.tightFor(
                  width: 30,
                  height: 28,
                ),
                padding: EdgeInsets.zero,
              ),
            ],
          ),
        ),
      ),
    );
  }
}
