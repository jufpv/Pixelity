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
import 'fill_layer_editor.dart';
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

const ControlSpec _innerShadowToggleControl = ControlSpec(
  id: 'inner-shadow-toggle',
  label: 'Ombre interne',
  hint: 'Ombre projetée à l\'intérieur de la silhouette',
  kind: ControlKind.toggle,
);

const List<ControlSpec> _innerShadowControls = [
  ControlSpec(
    id: 'inner-shadow-color',
    label: 'Couleur',
    kind: ControlKind.color,
    defaultValue: 0x80000000,
  ),
  ControlSpec(
    id: 'inner-shadow-offset-x',
    label: 'Décalage X',
    kind: ControlKind.slider,
    min: -100,
    max: 100,
    step: 1,
    defaultValue: 0,
    unit: 'px',
  ),
  ControlSpec(
    id: 'inner-shadow-offset-y',
    label: 'Décalage Y',
    kind: ControlKind.slider,
    min: -100,
    max: 100,
    step: 1,
    defaultValue: 4,
    unit: 'px',
  ),
  ControlSpec(
    id: 'inner-shadow-blur',
    label: 'Flou',
    kind: ControlKind.slider,
    min: 0,
    max: 100,
    step: 1,
    defaultValue: 8,
    unit: 'px',
  ),
  ControlSpec(
    id: 'inner-shadow-spread',
    label: 'Choke',
    kind: ControlKind.slider,
    min: 0,
    max: 50,
    step: 1,
    defaultValue: 0,
    unit: 'px',
  ),
];

const ControlSpec _outerGlowToggleControl = ControlSpec(
  id: 'outer-glow-toggle',
  label: 'Lueur externe',
  hint: 'Halo coloré autour de la silhouette',
  kind: ControlKind.toggle,
);

const List<ControlSpec> _outerGlowControls = [
  ControlSpec(
    id: 'outer-glow-color',
    label: 'Couleur',
    kind: ControlKind.color,
    defaultValue: 0xFFFFC800,
  ),
  ControlSpec(
    id: 'outer-glow-blur',
    label: 'Flou',
    kind: ControlKind.slider,
    min: 0,
    max: 100,
    step: 1,
    defaultValue: 10,
    unit: 'px',
  ),
  ControlSpec(
    id: 'outer-glow-spread',
    label: 'Dispersion',
    kind: ControlKind.slider,
    min: -20,
    max: 50,
    step: 1,
    defaultValue: 0,
    unit: 'px',
  ),
];

const ControlSpec _innerGlowToggleControl = ControlSpec(
  id: 'inner-glow-toggle',
  label: 'Lueur interne',
  hint: 'Halo coloré à l\'intérieur de la silhouette',
  kind: ControlKind.toggle,
);

const List<ControlSpec> _innerGlowControls = [
  ControlSpec(
    id: 'inner-glow-color',
    label: 'Couleur',
    kind: ControlKind.color,
    defaultValue: 0xFFFF4FD8,
  ),
  ControlSpec(
    id: 'inner-glow-blur',
    label: 'Flou',
    kind: ControlKind.slider,
    min: 0,
    max: 100,
    step: 1,
    defaultValue: 10,
    unit: 'px',
  ),
  ControlSpec(
    id: 'inner-glow-spread',
    label: 'Dispersion',
    kind: ControlKind.slider,
    min: -20,
    max: 50,
    step: 1,
    defaultValue: 0,
    unit: 'px',
  ),
];

const ControlSpec _bevelToggleControl = ControlSpec(
  id: 'bevel-toggle',
  label: 'Biseau',
  hint: 'Relief directionnel sur les bords de la silhouette',
  kind: ControlKind.toggle,
);

const List<ControlSpec> _bevelControls = [
  ControlSpec(
    id: 'bevel-size',
    label: 'Profondeur',
    kind: ControlKind.slider,
    min: 1,
    max: 64,
    step: 1,
    defaultValue: 6,
    unit: 'px',
  ),
  ControlSpec(
    id: 'bevel-angle',
    label: 'Angle',
    kind: ControlKind.slider,
    min: 0,
    max: 360,
    step: 1,
    defaultValue: 135,
  ),
  ControlSpec(
    id: 'bevel-altitude',
    label: 'Altitude',
    kind: ControlKind.slider,
    min: 0,
    max: 90,
    step: 1,
    defaultValue: 45,
  ),
  ControlSpec(
    id: 'bevel-soften',
    label: 'Adoucissement',
    kind: ControlKind.slider,
    min: 0,
    max: 40,
    step: 1,
    defaultValue: 0,
    unit: 'px',
  ),
  ControlSpec(
    id: 'bevel-highlight',
    label: 'Couleur claire',
    kind: ControlKind.color,
    defaultValue: 0xFFFFFFFF,
  ),
  ControlSpec(
    id: 'bevel-shadow',
    label: 'Couleur sombre',
    kind: ControlKind.color,
    defaultValue: 0xFF000000,
  ),
];

const ControlSpec _satinToggleControl = ControlSpec(
  id: 'satin-toggle',
  label: 'Satin',
  hint: 'Motif doux à l\'intérieur de la silhouette',
  kind: ControlKind.toggle,
);

const List<ControlSpec> _satinControls = [
  ControlSpec(
    id: 'satin-color',
    label: 'Couleur',
    kind: ControlKind.color,
    defaultValue: 0xC8FFFFFF,
  ),
  ControlSpec(
    id: 'satin-angle',
    label: 'Angle',
    kind: ControlKind.slider,
    min: 0,
    max: 360,
    step: 1,
    defaultValue: 45,
  ),
  ControlSpec(
    id: 'satin-distance',
    label: 'Distance',
    kind: ControlKind.slider,
    min: 0,
    max: 60,
    step: 1,
    defaultValue: 4,
    unit: 'px',
  ),
  ControlSpec(
    id: 'satin-size',
    label: 'Taille',
    kind: ControlKind.slider,
    min: 1,
    max: 80,
    step: 1,
    defaultValue: 8,
    unit: 'px',
  ),
  ControlSpec(
    id: 'satin-blur',
    label: 'Flou',
    kind: ControlKind.slider,
    min: 0,
    max: 60,
    step: 1,
    defaultValue: 3,
    unit: 'px',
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
  const StylePanel({super.key, required this.session, this.onClose});

  final PixelitySession session;
  final VoidCallback? onClose;

  @override
  State<StylePanel> createState() => _StylePanelState();
}

class _StylePanelState extends State<StylePanel> {
  LayerStyleData _style = const LayerStyleData();
  String? _layerId;
  int _selectedShadow = 0;
  int _selectedInnerShadow = 0;
  int _selectedStroke = 0;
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
      final strokeCount = next.effectiveStrokes.length;
      if (resetSelection) {
        _selectedShadow = 0;
        _selectedInnerShadow = 0;
        _selectedStroke = 0;
      } else {
        if (_selectedShadow >= _style.shadows.length) {
          _selectedShadow = _style.shadows.isEmpty
              ? 0
              : _style.shadows.length - 1;
        }
        if (_selectedInnerShadow >= _style.innerShadows.length) {
          _selectedInnerShadow = _style.innerShadows.isEmpty
              ? 0
              : _style.innerShadows.length - 1;
        }
        if (_selectedStroke >= strokeCount) {
          _selectedStroke = strokeCount == 0 ? 0 : strokeCount - 1;
        }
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

  void _setStrokes(List<StyleStrokeData> strokes) {
    _apply(_style.withStrokes(strokes));
  }

  void _setStroke(StyleStrokeData? stroke) {
    _setStrokes(stroke == null ? const [] : [stroke]);
  }

  void _updateStroke(int index, StyleStrokeData stroke) {
    final list = [..._style.effectiveStrokes];
    if (index < 0 || index >= list.length) return;
    list[index] = stroke;
    _apply(_style.withStrokes(list));
  }

  void _addStroke() {
    final list = [
      ..._style.effectiveStrokes,
      const StyleStrokeData(
        colorArgb: _kDefaultStrokeColor,
        width: 2,
        position: 'outside',
      ),
    ];
    setState(() => _selectedStroke = list.length - 1);
    _setStrokes(list);
    showToast(context, 'Contour ajouté');
  }

  void _removeStroke(int index) {
    final list = [..._style.effectiveStrokes];
    if (index < 0 || index >= list.length) return;
    list.removeAt(index);
    setState(() {
      _selectedStroke = list.isEmpty
          ? 0
          : index.clamp(0, list.length - 1);
    });
    _setStrokes(list);
    showToast(context, 'Contour supprimé');
  }

  void _setShadows(List<DropShadowData> shadows) {
    _apply(_style.copyWith(shadows: shadows));
  }

  void _setFill(FillData? fill) {
    _apply(_style.copyWith(fill: fill, clearFill: fill == null));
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

  void _setInnerShadows(List<InnerShadowData> shadows) {
    _apply(_style.copyWith(innerShadows: shadows));
  }

  void _addInnerShadow() {
    final shadows = [
      ..._style.innerShadows,
      const InnerShadowData(
        colorArgb: 0x80000000,
        offsetX: 0,
        offsetY: 4,
        blur: 8,
        spread: 0,
      ),
    ];
    setState(() => _selectedInnerShadow = shadows.length - 1);
    _setInnerShadows(shadows);
  }

  void _removeInnerShadow(int index) {
    final shadows = [..._style.innerShadows];
    if (index < 0 || index >= shadows.length) return;
    shadows.removeAt(index);
    setState(() {
      _selectedInnerShadow = shadows.isEmpty
          ? 0
          : index.clamp(0, shadows.length - 1);
    });
    _setInnerShadows(shadows);
  }

  void _updateInnerShadow(int index, InnerShadowData shadow) {
    final shadows = [..._style.innerShadows];
    if (index < 0 || index >= shadows.length) return;
    shadows[index] = shadow;
    _setInnerShadows(shadows);
  }

  void _setOuterGlow(GlowData? glow) {
    _apply(
      _style.copyWith(outerGlow: glow, clearOuterGlow: glow == null),
    );
  }

  void _setInnerGlow(GlowData? glow) {
    _apply(
      _style.copyWith(innerGlow: glow, clearInnerGlow: glow == null),
    );
  }

  void _setBevel(BevelData? bevel) {
    _apply(_style.copyWith(bevel: bevel, clearBevel: bevel == null));
  }

  void _setSatin(SatinData? satin) {
    _apply(_style.copyWith(satin: satin, clearSatin: satin == null));
  }

  void _clearStyle() {
    final layer = _layer;
    if (layer == null) return;
    setState(() {
      _style = const LayerStyleData();
      _selectedShadow = 0;
      _selectedInnerShadow = 0;
      _selectedStroke = 0;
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
        '${layerStyleDigest(layer?.styles)}|'
        '${fillDigest(layer?.fill)}|'
        '${vectorDigest(layer?.vectorMask)}';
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
      panelId: 'Styles',
      child: content,
    );
  }

  Widget _buildEditor(BuildContext context) {
    final layer = _layer;
    final isFillLayer = layer?.kind == LayerKind.fill;
    final style = _style;
    final strokes = style.effectiveStrokes;
    final selectedStrokeIndex = strokes.isEmpty
        ? 0
        : _selectedStroke.clamp(0, strokes.length - 1);
    final stroke = strokes.isEmpty ? null : strokes[selectedStrokeIndex];
    final shadows = style.shadows;
    final innerShadows = style.innerShadows;
    final selectedInnerShadow = innerShadows.isEmpty
        ? 0
        : _selectedInnerShadow.clamp(0, innerShadows.length - 1);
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
                'stroke-toggle' => strokes.isNotEmpty ? 1 : 0,
                'stroke-color' => stroke?.colorArgb ?? _kDefaultStrokeColor,
                'stroke-width' => stroke?.width ?? 2,
                _ => 0,
              },
              choiceValue: (id) =>
                  id == 'stroke-position' ? strokePosition : '',
              setNumber: (id, value) {
                if (id == 'stroke-toggle') {
                  if (value > 0.5) {
                    if (strokes.isEmpty) {
                      _setStroke(
                        const StyleStrokeData(
                          colorArgb: _kDefaultStrokeColor,
                          width: 2,
                          position: 'outside',
                        ),
                      );
                    }
                  } else {
                    _setStrokes(const []);
                  }
                } else if (stroke != null && id == 'stroke-color') {
                  _updateStroke(
                    selectedStrokeIndex,
                    StyleStrokeData(
                      colorArgb: value.toInt(),
                      width: stroke.width,
                      position: stroke.position,
                    ),
                  );
                } else if (stroke != null && id == 'stroke-width') {
                  _updateStroke(
                    selectedStrokeIndex,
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
                _updateStroke(
                  selectedStrokeIndex,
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
          if (strokes.length > 1)
            for (var i = 0; i < strokes.length; i++)
              _ShadowRow(
                key: ValueKey('style-stroke-row-$i'),
                colorArgb: strokes[i].colorArgb,
                summary:
                    'Contour ${i + 1} · ${strokes[i].width.round()} px · ${strokes[i].position}',
                deleteKey: 'style-stroke-delete-$i',
                deleteTooltip: 'Supprimer le contour',
                selected: i == selectedStrokeIndex,
                onTap: () => setState(() => _selectedStroke = i),
                onDelete: () => _removeStroke(i),
              ),
          Padding(
            padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.xs),
            child: SecondaryButton(
              key: const ValueKey('style-stroke-add'),
              label: 'Ajouter un contour',
              icon: Icons.add,
              onPressed: _addStroke,
            ),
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
                colorArgb: shadows[i].colorArgb,
                summary:
                    'Ombre ${i + 1} · ${shadows[i].offsetX.round()}, ${shadows[i].offsetY.round()} · flou ${shadows[i].blur.round()}',
                deleteKey: 'style-shadow-delete-$i',
                deleteTooltip: 'Supprimer l\'ombre',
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
          const SectionTitle('Ombre interne'),
          ModelControlList(
            controls: [
              _innerShadowToggleControl,
              if (innerShadows.isNotEmpty) ..._innerShadowControls,
            ],
            binding: ModelControlBinding(
              numberValue: (id) => switch (id) {
                'inner-shadow-toggle' => innerShadows.isNotEmpty ? 1 : 0,
                'inner-shadow-color' =>
                  innerShadows.isEmpty
                      ? 0x80000000
                      : innerShadows[selectedInnerShadow].colorArgb,
                'inner-shadow-offset-x' =>
                  innerShadows.isEmpty
                      ? 0
                      : innerShadows[selectedInnerShadow].offsetX,
                'inner-shadow-offset-y' =>
                  innerShadows.isEmpty
                      ? 4
                      : innerShadows[selectedInnerShadow].offsetY,
                'inner-shadow-blur' =>
                  innerShadows.isEmpty
                      ? 8
                      : innerShadows[selectedInnerShadow].blur,
                'inner-shadow-spread' =>
                  innerShadows.isEmpty
                      ? 0
                      : innerShadows[selectedInnerShadow].spread,
                _ => 0,
              },
              choiceValue: (_) => '',
              setNumber: (id, value) {
                if (id == 'inner-shadow-toggle') {
                  if (value > 0.5) {
                    if (innerShadows.isEmpty) _addInnerShadow();
                  } else {
                    _setInnerShadows(const []);
                  }
                  return;
                }
                if (innerShadows.isEmpty) return;
                final current = innerShadows[selectedInnerShadow];
                final updated = switch (id) {
                  'inner-shadow-color' => current.copyWith(
                    colorArgb:
                        (value.toInt() & 0x00FFFFFF) |
                        (current.colorArgb & 0xFF000000),
                  ),
                  'inner-shadow-offset-x' => current.copyWith(
                    offsetX: value.roundToDouble(),
                  ),
                  'inner-shadow-offset-y' => current.copyWith(
                    offsetY: value.roundToDouble(),
                  ),
                  'inner-shadow-blur' => current.copyWith(
                    blur: value.roundToDouble(),
                  ),
                  'inner-shadow-spread' => current.copyWith(
                    spread: value.roundToDouble(),
                  ),
                  _ => null,
                };
                if (updated != null) {
                  _updateInnerShadow(selectedInnerShadow, updated);
                }
              },
              setChoice: (_, _) {},
            ),
            keyPrefix: 'style',
          ),
          if (innerShadows.length > 1)
            for (var i = 0; i < innerShadows.length; i++)
              _ShadowRow(
                key: ValueKey('style-inner-shadow-row-$i'),
                colorArgb: innerShadows[i].colorArgb,
                summary:
                    'Ombre interne ${i + 1} · ${innerShadows[i].offsetX.round()}, ${innerShadows[i].offsetY.round()}',
                deleteKey: 'style-inner-shadow-delete-$i',
                deleteTooltip: 'Supprimer l\'ombre interne',
                selected: i == selectedInnerShadow,
                onTap: () => setState(() => _selectedInnerShadow = i),
                onDelete: () => _removeInnerShadow(i),
              ),
          Padding(
            padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.xs),
            child: SecondaryButton(
              key: const ValueKey('style-inner-shadow-add'),
              label: 'Ajouter une ombre interne',
              icon: Icons.add,
              onPressed: _addInnerShadow,
            ),
          ),
          ..._buildOuterGlowSection(style.outerGlow),
          ..._buildInnerGlowSection(style.innerGlow),
          ..._buildBevelSection(style.bevel),
          ..._buildSatinSection(style.satin),
          if (isFillLayer) ...[
            const Divider(height: Gaps.l),
            const SectionTitle('Calque de remplissage'),
            FillLayerEditor(
              key: const ValueKey('style-fill-layer-editor'),
              session: _session,
              keyPrefix: 'fill-layer',
            ),
          ] else ...[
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
          ],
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

  List<Widget> _buildOuterGlowSection(GlowData? glow) {
    return [
      const Divider(height: Gaps.l),
      const SectionTitle('Lueur externe'),
      ModelControlList(
        controls: [
          _outerGlowToggleControl,
          if (glow != null) ..._outerGlowControls,
        ],
        binding: ModelControlBinding(
          numberValue: (id) => switch (id) {
            'outer-glow-toggle' => glow != null ? 1 : 0,
            'outer-glow-color' => glow?.colorArgb ?? 0xFFFFC800,
            'outer-glow-blur' => glow?.blur ?? 10,
            'outer-glow-spread' => glow?.spread ?? 0,
            _ => 0,
          },
          choiceValue: (_) => '',
          setNumber: (id, value) {
            if (id == 'outer-glow-toggle') {
              _setOuterGlow(
                value > 0.5
                    ? const GlowData(colorArgb: 0xFFFFC800, blur: 10, spread: 0)
                    : null,
              );
              return;
            }
            if (glow == null) return;
            final updated = switch (id) {
              'outer-glow-color' => glow.copyWith(
                colorArgb:
                    (value.toInt() & 0x00FFFFFF) |
                    (glow.colorArgb & 0xFF000000),
              ),
              'outer-glow-blur' => glow.copyWith(
                blur: value.roundToDouble(),
              ),
              'outer-glow-spread' => glow.copyWith(
                spread: value.roundToDouble(),
              ),
              _ => null,
            };
            if (updated != null) _setOuterGlow(updated);
          },
          setChoice: (_, _) {},
        ),
        keyPrefix: 'style',
      ),
    ];
  }

  List<Widget> _buildInnerGlowSection(GlowData? glow) {
    return [
      const Divider(height: Gaps.l),
      const SectionTitle('Lueur interne'),
      ModelControlList(
        controls: [
          _innerGlowToggleControl,
          if (glow != null) ..._innerGlowControls,
        ],
        binding: ModelControlBinding(
          numberValue: (id) => switch (id) {
            'inner-glow-toggle' => glow != null ? 1 : 0,
            'inner-glow-color' => glow?.colorArgb ?? 0xFFFF4FD8,
            'inner-glow-blur' => glow?.blur ?? 10,
            'inner-glow-spread' => glow?.spread ?? 0,
            _ => 0,
          },
          choiceValue: (_) => '',
          setNumber: (id, value) {
            if (id == 'inner-glow-toggle') {
              _setInnerGlow(
                value > 0.5
                    ? const GlowData(colorArgb: 0xFFFF4FD8, blur: 10, spread: 0)
                    : null,
              );
              return;
            }
            if (glow == null) return;
            final updated = switch (id) {
              'inner-glow-color' => glow.copyWith(
                colorArgb:
                    (value.toInt() & 0x00FFFFFF) |
                    (glow.colorArgb & 0xFF000000),
              ),
              'inner-glow-blur' => glow.copyWith(
                blur: value.roundToDouble(),
              ),
              'inner-glow-spread' => glow.copyWith(
                spread: value.roundToDouble(),
              ),
              _ => null,
            };
            if (updated != null) _setInnerGlow(updated);
          },
          setChoice: (_, _) {},
        ),
        keyPrefix: 'style',
      ),
    ];
  }

  List<Widget> _buildBevelSection(BevelData? bevel) {
    return [
      const Divider(height: Gaps.l),
      const SectionTitle('Biseau'),
      ModelControlList(
        controls: [_bevelToggleControl, if (bevel != null) ..._bevelControls],
        binding: ModelControlBinding(
          numberValue: (id) => switch (id) {
            'bevel-toggle' => bevel != null ? 1 : 0,
            'bevel-size' => bevel?.size ?? 6,
            'bevel-angle' => bevel?.angleDegrees ?? 135,
            'bevel-altitude' => bevel?.altitude ?? 45,
            'bevel-soften' => bevel?.soften ?? 0,
            'bevel-highlight' => bevel?.highlightColorArgb ?? 0xFFFFFFFF,
            'bevel-shadow' => bevel?.shadowColorArgb ?? 0xFF000000,
            _ => 0,
          },
          choiceValue: (_) => '',
          setNumber: (id, value) {
            if (id == 'bevel-toggle') {
              _setBevel(value > 0.5 ? const BevelData() : null);
              return;
            }
            if (bevel == null) return;
            final updated = switch (id) {
              'bevel-size' => bevel.copyWith(size: value.roundToDouble()),
              'bevel-angle' => bevel.copyWith(
                angleDegrees: value.roundToDouble(),
              ),
              'bevel-altitude' => bevel.copyWith(
                altitude: value.roundToDouble(),
              ),
              'bevel-soften' => bevel.copyWith(
                soften: value.roundToDouble(),
              ),
              'bevel-highlight' => bevel.copyWith(
                highlightColorArgb:
                    (value.toInt() & 0x00FFFFFF) |
                    (bevel.highlightColorArgb & 0xFF000000),
              ),
              'bevel-shadow' => bevel.copyWith(
                shadowColorArgb:
                    (value.toInt() & 0x00FFFFFF) |
                    (bevel.shadowColorArgb & 0xFF000000),
              ),
              _ => null,
            };
            if (updated != null) _setBevel(updated);
          },
          setChoice: (_, _) {},
        ),
        keyPrefix: 'style',
      ),
    ];
  }

  List<Widget> _buildSatinSection(SatinData? satin) {
    return [
      const Divider(height: Gaps.l),
      const SectionTitle('Satin'),
      ModelControlList(
        controls: [_satinToggleControl, if (satin != null) ..._satinControls],
        binding: ModelControlBinding(
          numberValue: (id) => switch (id) {
            'satin-toggle' => satin != null ? 1 : 0,
            'satin-color' => satin?.colorArgb ?? 0xC8FFFFFF,
            'satin-angle' => satin?.angleDegrees ?? 45,
            'satin-distance' => satin?.distance ?? 4,
            'satin-size' => satin?.size ?? 8,
            'satin-blur' => satin?.blur ?? 3,
            _ => 0,
          },
          choiceValue: (_) => '',
          setNumber: (id, value) {
            if (id == 'satin-toggle') {
              _setSatin(
                value > 0.5
                    ? const SatinData(colorArgb: 0xC8FFFFFF)
                    : null,
              );
              return;
            }
            if (satin == null) return;
            final updated = switch (id) {
              'satin-color' => satin.copyWith(
                colorArgb:
                    (value.toInt() & 0x00FFFFFF) |
                    (satin.colorArgb & 0xFF000000),
              ),
              'satin-angle' => satin.copyWith(
                angleDegrees: value.roundToDouble(),
              ),
              'satin-distance' => satin.copyWith(
                distance: value.roundToDouble(),
              ),
              'satin-size' => satin.copyWith(size: value.roundToDouble()),
              'satin-blur' => satin.copyWith(blur: value.roundToDouble()),
              _ => null,
            };
            if (updated != null) _setSatin(updated);
          },
          setChoice: (_, _) {},
        ),
        keyPrefix: 'style',
      ),
    ];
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
    required this.colorArgb,
    required this.summary,
    required this.deleteKey,
    required this.deleteTooltip,
    required this.selected,
    required this.onTap,
    required this.onDelete,
  });

  final int colorArgb;
  final String summary;
  final String deleteKey;
  final String deleteTooltip;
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
                  color: Color(colorArgb),
                  borderRadius: BorderRadius.circular(4),
                  border: Border.all(color: Pal.border),
                ),
              ),
              const SizedBox(width: Gaps.s),
              Expanded(
                child: Text(
                  summary,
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
                key: ValueKey(deleteKey),
                onPressed: onDelete,
                icon: const Icon(Icons.close, size: 15),
                tooltip: deleteTooltip,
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
