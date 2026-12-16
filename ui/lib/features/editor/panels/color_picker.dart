import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/format.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';

/// Ouvre le sélecteur de couleur complet, réutilisable par tous les outils et
/// panneaux qui définissent une couleur.
///
/// La couleur appartient à l'appelant (réglage `tool:<id>/color`, remplissage,
/// contour, style…) : le composant ne lit ni ne modifie aucune couleur
/// globale.
Future<void> showColorPicker(
  BuildContext context, {
  required String title,
  required int initialColor,
  required ValueChanged<int> onChanged,
}) {
  return showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    backgroundColor: Colors.transparent,
    builder: (sheetContext) => FractionallySizedBox(
      heightFactor: 0.86,
      child: Material(
        key: const ValueKey('color-picker-sheet'),
        color: Pal.surface,
        clipBehavior: Clip.antiAlias,
        shape: const RoundedRectangleBorder(
          borderRadius: BorderRadius.vertical(top: Radius.circular(Radii.l)),
        ),
        child: ColorPicker(
          title: title,
          initialColor: initialColor,
          onChanged: onChanged,
          onClose: () => Navigator.of(sheetContext).pop(),
        ),
      ),
    ),
  );
}

/// Sélecteur de couleur complet : roue, RVB, alpha, nuancier et harmonies.
class ColorPicker extends StatefulWidget {
  const ColorPicker({
    super.key,
    required this.initialColor,
    required this.onChanged,
    this.title = 'Couleur',
    this.onClose,
  });

  final int initialColor;
  final ValueChanged<int> onChanged;
  final String title;
  final VoidCallback? onClose;

  @override
  State<ColorPicker> createState() => _ColorPickerState();
}

class _ColorPickerState extends State<ColorPicker> {
  late HSVColor _hsv;
  late double _alpha;
  int _lastSyncedColor = 0;
  String _harmony = 'Complémentaire';

  static const _harmonies = [
    'Complémentaire',
    'Analogique',
    'Triade',
    'Tétrade',
    'Monochrome',
  ];

  Color get _color => _hsv.withAlpha(_alpha).toColor();

  @override
  void initState() {
    super.initState();
    _syncFromColor(widget.initialColor);
  }

  @override
  void didUpdateWidget(ColorPicker oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.initialColor != oldWidget.initialColor &&
        widget.initialColor != _lastSyncedColor) {
      _syncFromColor(widget.initialColor);
    }
  }

  void _syncFromColor(int argb) {
    _lastSyncedColor = argb;
    final color = Color(argb);
    _hsv = HSVColor.fromColor(color);
    _alpha = color.a;
  }

  void _commitColor() {
    final argb = _color.toARGB32();
    if (argb == _lastSyncedColor) return;
    _lastSyncedColor = argb;
    widget.onChanged(argb);
  }

  void _updateColor(VoidCallback change) {
    setState(change);
    _commitColor();
  }

  List<Color> get _harmonyColors {
    final base = _hsv.hue;
    final offsets = switch (_harmony) {
      'Analogique' => [-30.0, 0.0, 30.0],
      'Triade' => [0.0, 120.0, 240.0],
      'Tétrade' => [0.0, 90.0, 180.0, 270.0],
      'Monochrome' => [0.0, 0.0, 0.0, 0.0],
      _ => [0.0, 180.0],
    };
    return [
      for (var i = 0; i < offsets.length; i++)
        if (_harmony == 'Monochrome')
          HSVColor.fromAHSV(
            1,
            base,
            _hsv.saturation * (1 - i * 0.16),
            (_hsv.value * (1 - i * 0.14)).clamp(0.06, 1),
          ).toColor()
        else
          HSVColor.fromAHSV(
            1,
            (base + offsets[i]) % 360,
            _hsv.saturation,
            _hsv.value,
          ).toColor(),
    ];
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      children: [
        PanelHeader(
          leading: const PanelIconBadge(icon: Icons.palette_outlined),
          title: widget.title,
          subtitle: hexOf(_color),
          onClose: widget.onClose,
        ),
        const Divider(height: 1),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.only(bottom: Gaps.xl),
            children: [
              const SizedBox(height: Gaps.m),
              Center(
                child: _ColorWheel(
                  hsv: _hsv,
                  onChanged: (v) => _updateColor(() => _hsv = v),
                ),
              ),
              const SizedBox(height: Gaps.m),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Row(
                  children: [
                    Container(
                      width: 48,
                      height: 48,
                      decoration: BoxDecoration(
                        color: _color,
                        borderRadius: BorderRadius.circular(Radii.s),
                        border: Border.all(color: Pal.border),
                      ),
                    ),
                    const SizedBox(width: Gaps.m),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            hexOf(_color),
                            style: const TextStyle(
                              fontSize: 15,
                              fontWeight: FontWeight.w600,
                              fontFeatures: [FontFeature.tabularFigures()],
                            ),
                          ),
                          Text(
                            'R ${(_color.r * 255).round()}  V ${(_color.g * 255).round()}  B ${(_color.b * 255).round()}',
                            style: const TextStyle(
                              fontSize: 11,
                              color: Pal.textDim,
                              fontFeatures: [FontFeature.tabularFigures()],
                            ),
                          ),
                        ],
                      ),
                    ),
                    IconAction(
                      icon: Icons.colorize,
                      tooltip: 'Pipette',
                      onPressed: () => showToast(
                        context,
                        'Pipette — échantillonnage actif',
                      ),
                    ),
                  ],
                ),
              ),
              const Divider(height: Gaps.l),
              _rgbSlider(
                'R',
                _color.r,
                (v) => _setRgb(r: (v * 255).round()),
              ),
              _rgbSlider(
                'V',
                _color.g,
                (v) => _setRgb(g: (v * 255).round()),
              ),
              _rgbSlider(
                'B',
                _color.b,
                (v) => _setRgb(b: (v * 255).round()),
              ),
              _rgbSlider(
                'Alpha',
                _alpha,
                (v) => _updateColor(() => _alpha = v),
              ),
              const Divider(height: Gaps.l),
              const Padding(
                padding: EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, 6),
                child: Text(
                  'Nuancier',
                  style: TextStyle(fontSize: 11, color: Pal.textDim),
                ),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Wrap(
                  spacing: 4,
                  runSpacing: 4,
                  children: [
                    for (final c in _swatches())
                      _ColorSwatchButton(
                        key: ValueKey(
                          'color-picker-swatch-${c.toARGB32()}',
                        ),
                        color: c,
                        selected: c.toARGB32() == _color.toARGB32(),
                        size: 48,
                        swatchSize: 30,
                        onTap: () =>
                            _updateColor(() => _hsv = HSVColor.fromColor(c)),
                      ),
                  ],
                ),
              ),
              const Divider(height: Gaps.l),
              const Padding(
                padding: EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, 6),
                child: Text(
                  'Harmonies',
                  style: TextStyle(fontSize: 11, color: Pal.textDim),
                ),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: ChoicePillWrap(
                  options: _harmonies,
                  value: _harmony,
                  onChanged: (h) => setState(() => _harmony = h),
                ),
              ),
              const SizedBox(height: Gaps.s),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Row(
                  children: [
                    for (final c in _harmonyColors)
                      Expanded(
                        child: Container(
                          height: 34,
                          margin: const EdgeInsets.only(right: 4),
                          decoration: BoxDecoration(
                            color: c,
                            borderRadius: BorderRadius.circular(6),
                            border: Border.all(color: Pal.border),
                          ),
                        ),
                      ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  List<Color> _swatches() {
    final colors = [...Pal.swatches];
    if (!colors.any((c) => c.toARGB32() == _color.toARGB32())) {
      colors.add(_color);
    }
    return colors;
  }

  Widget _rgbSlider(String label, double value, ValueChanged<double> onChanged) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
      child: Row(
        children: [
          SizedBox(
            width: 38,
            child: Text(
              label,
              style: const TextStyle(fontSize: 11, color: Pal.textDim),
            ),
          ),
          Expanded(
            child: SizedBox(
              height: 26,
              child: SliderTheme(
                data: SliderTheme.of(context).copyWith(
                  trackHeight: 2,
                  thumbShape: const RoundSliderThumbShape(
                    enabledThumbRadius: 5,
                  ),
                ),
                child: Slider(value: value.clamp(0, 1), onChanged: onChanged),
              ),
            ),
          ),
          SizedBox(
            width: 34,
            child: Text(
              '${(value * 255).round()}',
              textAlign: TextAlign.right,
              style: const TextStyle(
                fontSize: 10.5,
                color: Pal.textDim,
                fontFeatures: [FontFeature.tabularFigures()],
              ),
            ),
          ),
        ],
      ),
    );
  }

  void _setRgb({int? r, int? g, int? b}) {
    final c = Color.fromARGB(
      255,
      r ?? (_color.r * 255).round(),
      g ?? (_color.g * 255).round(),
      b ?? (_color.b * 255).round(),
    );
    _updateColor(() => _hsv = HSVColor.fromColor(c));
  }
}

/// Champ de couleur réutilisable : aperçu cliquable (ouvre [showColorPicker])
/// et rangée de pastilles rapides. Les clés `prefix-ARGB` sont stables pour
/// les tests et les usages existants.
class ColorField extends StatelessWidget {
  const ColorField({
    super.key,
    required this.colorArgb,
    required this.onChanged,
    this.label,
    this.prefix,
    this.showSwatches = true,
  });

  final int colorArgb;
  final ValueChanged<int> onChanged;
  final String? label;
  final String? prefix;
  final bool showSwatches;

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
          Semantics(
            button: true,
            label: '${label ?? 'Couleur'} ${hexOf(Color(colorArgb))}',
            child: InkWell(
              key: prefix == null ? null : ValueKey('$prefix-open'),
              borderRadius: BorderRadius.circular(Radii.s),
              onTap: () => showColorPicker(
                context,
                title: label ?? 'Couleur',
                initialColor: colorArgb,
                onChanged: onChanged,
              ),
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 48),
                child: Padding(
                  padding: const EdgeInsets.symmetric(vertical: 4),
                  child: Row(
                    children: [
                      Container(
                        width: 24,
                        height: 24,
                        decoration: BoxDecoration(
                          color: Color(colorArgb),
                          borderRadius: BorderRadius.circular(5),
                          border: Border.all(color: Pal.border),
                        ),
                      ),
                      const SizedBox(width: Gaps.s),
                      if (label != null)
                        Expanded(
                          child: Text(
                            label!,
                            style: const TextStyle(fontSize: 12),
                          ),
                        )
                      else
                        const Spacer(),
                      Text(
                        hexOf(Color(colorArgb)),
                        style: const TextStyle(
                          fontSize: 11,
                          color: Pal.textDim,
                          fontFeatures: [FontFeature.tabularFigures()],
                        ),
                      ),
                      const SizedBox(width: 6),
                      const Icon(Icons.tune, size: 14, color: Pal.textDim),
                    ],
                  ),
                ),
              ),
            ),
          ),
          if (showSwatches) ...[
            const SizedBox(height: Gaps.xs),
            Wrap(
              spacing: 4,
              runSpacing: 4,
              children: [
                for (final c in colors)
                  _ColorSwatchButton(
                    key: prefix == null
                        ? null
                        : ValueKey('$prefix-${c.toARGB32()}'),
                    color: c,
                    selected: c.toARGB32() == current,
                    size: 40,
                    swatchSize: 28,
                    onTap: () => onChanged(0xFF000000 | c.toARGB32()),
                  ),
              ],
            ),
          ],
        ],
      ),
    );
  }
}

class _ColorSwatchButton extends StatelessWidget {
  const _ColorSwatchButton({
    super.key,
    required this.color,
    required this.selected,
    required this.size,
    required this.swatchSize,
    required this.onTap,
  });

  final Color color;
  final bool selected;
  final double size;
  final double swatchSize;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      selected: selected,
      label: 'Couleur ${hexOf(color)}',
      child: SizedBox(
        width: size,
        height: size,
        child: Center(
          child: Material(
            color: Colors.transparent,
            shape: const CircleBorder(),
            clipBehavior: Clip.antiAlias,
            child: InkWell(
              customBorder: const CircleBorder(),
              onTap: onTap,
              focusColor: Pal.accent.withValues(alpha: 0.48),
              hoverColor: Colors.white.withValues(alpha: 0.14),
              child: SizedBox(
                width: size,
                height: size,
                child: Center(
                  child: Container(
                    width: swatchSize,
                    height: swatchSize,
                    decoration: BoxDecoration(
                      color: color,
                      shape: BoxShape.circle,
                      border: Border.all(
                        color: selected ? Colors.white : Pal.border,
                        width: selected ? 2 : 1,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _ColorWheel extends StatelessWidget {
  const _ColorWheel({required this.hsv, required this.onChanged});

  final HSVColor hsv;
  final ValueChanged<HSVColor> onChanged;

  @override
  Widget build(BuildContext context) {
    const size = 186.0;
    void handle(Offset local) {
      const c = Offset(size / 2, size / 2);
      final d = local - c;
      final dist = d.distance;
      final sat = (dist / (size / 2 - 6)).clamp(0.0, 1.0);
      final angle = math.atan2(d.dy, d.dx) * 180 / math.pi;
      final hue = (angle + 90 + 360) % 360;
      onChanged(HSVColor.fromAHSV(1, hue, sat, hsv.value));
    }

    return GestureDetector(
      onPanDown: (d) => handle(d.localPosition),
      onPanUpdate: (d) => handle(d.localPosition),
      child: CustomPaint(
        size: const Size(size, size),
        painter: _WheelPainter(hsv: hsv),
      ),
    );
  }
}

class _WheelPainter extends CustomPainter {
  _WheelPainter({required this.hsv});
  final HSVColor hsv;

  @override
  void paint(Canvas canvas, Size size) {
    final center = size.center(Offset.zero);
    final radius = size.width / 2 - 6;
    final rect = Rect.fromCircle(center: center, radius: radius);

    canvas.drawCircle(
      center,
      radius,
      Paint()
        ..shader = const SweepGradient(
          colors: [
            Color(0xFFFF3B30),
            Color(0xFFFFCC00),
            Color(0xFF34C759),
            Color(0xFF00C7BE),
            Color(0xFF007AFF),
            Color(0xFFAF52DE),
            Color(0xFFFF2D55),
            Color(0xFFFF3B30),
          ],
        ).createShader(rect),
    );
    canvas.drawCircle(
      center,
      radius,
      Paint()
        ..shader = RadialGradient(
          colors: [Colors.white, Colors.white.withValues(alpha: 0)],
        ).createShader(rect),
    );
    canvas.drawCircle(
      center,
      radius,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..color = Pal.border,
    );

    final angle = (hsv.hue - 90) * math.pi / 180;
    final marker =
        center + Offset(math.cos(angle), math.sin(angle)) * (radius * hsv.saturation);
    canvas.drawCircle(marker, 8, Paint()..color = Colors.white);
    canvas.drawCircle(
      marker,
      8,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2
        ..color = hsv.toColor(),
    );
  }

  @override
  bool shouldRepaint(_WheelPainter old) => old.hsv != hsv;
}
