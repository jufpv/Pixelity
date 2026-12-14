import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/session.dart';

class ColorPanel extends StatefulWidget {
  const ColorPanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  State<ColorPanel> createState() => _ColorPanelState();
}

class _ColorPanelState extends State<ColorPanel> {
  HSVColor _hsv = HSVColor.fromColor(const Color(0xFFF2E6D8));
  bool _secondary = false;
  double _alpha = 1;
  String _harmony = 'Complémentaire';

  static const _swatches = <Color>[
    Color(0xFF0D0F14), Color(0xFF3A3F4B), Color(0xFF8A8F9C), Color(0xFFF2E6D8),
    Color(0xFFE4572E), Color(0xFFF3A712), Color(0xFFF0C808), Color(0xFF7BD88F),
    Color(0xFF2DD4BF), Color(0xFF3F88C5), Color(0xFF7C5CFF), Color(0xFFD46BFF),
  ];

  static const _harmonies = ['Complémentaire', 'Analogique', 'Triade', 'Tétrade', 'Monochrome'];

  Color get _color => _hsv.withAlpha(_alpha).toColor();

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
          HSVColor.fromAHSV(1, base, _hsv.saturation * (1 - i * 0.16), (_hsv.value * (1 - i * 0.14)).clamp(0.06, 1)).toColor()
        else
          HSVColor.fromAHSV(1, (base + offsets[i]) % 360, _hsv.saturation, _hsv.value).toColor(),
    ];
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      children: [
        PanelHeader(
          title: 'Couleur',
          subtitle: 'Avant-plan · ${_hex(_color)}',
          onClose: widget.onClose,
          actions: [
            IconAction(
              icon: Icons.swap_horiz,
              tooltip: 'Inverser avant-plan / arrière-plan',
              onPressed: () => setState(() => _secondary = !_secondary),
            ),
          ],
        ),
        const Divider(height: 1),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.only(bottom: Gaps.xl),
            children: [
              const SizedBox(height: Gaps.m),
              Center(child: _ColorWheel(hsv: _hsv, onChanged: (v) => setState(() => _hsv = v))),
              const SizedBox(height: Gaps.m),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Row(
                  children: [
                    _SwatchPair(
                      primary: _secondary ? _color.withValues(alpha: 1) : _color,
                      secondary: const Color(0xFF1A1C24),
                      onSwap: () => setState(() => _secondary = !_secondary),
                    ),
                    const SizedBox(width: Gaps.m),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            _hex(_color),
                            style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w600, fontFeatures: [FontFeature.tabularFigures()]),
                          ),
                          Text(
                            'R ${(_color.r * 255).round()}  V ${(_color.g * 255).round()}  B ${(_color.b * 255).round()}',
                            style: const TextStyle(fontSize: 11, color: Pal.textDim, fontFeatures: [FontFeature.tabularFigures()]),
                          ),
                        ],
                      ),
                    ),
                    IconAction(icon: Icons.colorize, tooltip: 'Pipette', onPressed: () => showToast(context, 'Pipette — échantillonnage actif')),
                  ],
                ),
              ),
              const Divider(height: Gaps.l),
              _rgbSlider('R', _color.r, (v) => _setRgb(r: (v * 255).round())),
              _rgbSlider('V', _color.g, (v) => _setRgb(g: (v * 255).round())),
              _rgbSlider('B', _color.b, (v) => _setRgb(b: (v * 255).round())),
              _rgbSlider('Alpha', _alpha, (v) => setState(() => _alpha = v)),
              const Divider(height: Gaps.l),
              const Padding(
                padding: EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, 6),
                child: Text('Nuancier', style: TextStyle(fontSize: 11, color: Pal.textDim)),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Wrap(
                  spacing: Gaps.s,
                  runSpacing: Gaps.s,
                  children: [
                    for (final c in [..._swatches, _color])
                      GestureDetector(
                        onTap: () => setState(() => _hsv = HSVColor.fromColor(c)),
                        child: Container(
                          width: 26,
                          height: 26,
                          decoration: BoxDecoration(
                            color: c,
                            shape: BoxShape.circle,
                            border: Border.all(
                              color: c.toARGB32() == _color.toARGB32() ? Colors.white : Pal.border,
                              width: c.toARGB32() == _color.toARGB32() ? 2 : 1,
                            ),
                          ),
                        ),
                      ),
                  ],
                ),
              ),
              const Divider(height: Gaps.l),
              const Padding(
                padding: EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, 6),
                child: Text('Harmonies', style: TextStyle(fontSize: 11, color: Pal.textDim)),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Wrap(
                  spacing: Gaps.xs,
                  children: [
                    for (final h in _harmonies)
                      Padding(
                        padding: const EdgeInsets.only(bottom: Gaps.xs),
                        child: ChoiceChip(
                          label: Text(h),
                          selected: h == _harmony,
                          onSelected: (_) => setState(() => _harmony = h),
                          showCheckmark: false,
                          labelStyle: TextStyle(fontFamily: UiFont.family, fontSize: 11, color: h == _harmony ? Colors.white : Pal.textDim),
                          backgroundColor: Pal.surfaceAlt,
                          selectedColor: Pal.accent,
                          side: BorderSide(color: h == _harmony ? Pal.accent : Pal.border),
                          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.pill)),
                          visualDensity: VisualDensity.compact,
                        ),
                      ),
                  ],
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

  Widget _rgbSlider(String label, double value, ValueChanged<double> onChanged) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
      child: Row(
        children: [
          SizedBox(width: 38, child: Text(label, style: const TextStyle(fontSize: 11, color: Pal.textDim))),
          Expanded(
            child: SizedBox(
              height: 26,
              child: SliderTheme(
                data: SliderTheme.of(context).copyWith(trackHeight: 2, thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 5)),
                child: Slider(value: value.clamp(0, 1), onChanged: onChanged),
              ),
            ),
          ),
          SizedBox(
            width: 34,
            child: Text(
              '${(value * 255).round()}',
              textAlign: TextAlign.right,
              style: const TextStyle(fontSize: 10.5, color: Pal.textDim, fontFeatures: [FontFeature.tabularFigures()]),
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
    setState(() => _hsv = HSVColor.fromColor(c));
  }

  String _hex(Color c) => '#${c.toARGB32().toRadixString(16).padLeft(8, '0').substring(2).toUpperCase()}';
}

class _SwatchPair extends StatelessWidget {
  const _SwatchPair({required this.primary, required this.secondary, required this.onSwap});

  final Color primary;
  final Color secondary;
  final VoidCallback onSwap;

  @override
  Widget build(BuildContext context) {
    return GestureDetector(
      onTap: onSwap,
      child: SizedBox(
        width: 56,
        height: 48,
        child: Stack(
          children: [
            Positioned(
              right: 0,
              top: 0,
              child: Container(
                width: 32,
                height: 32,
                decoration: BoxDecoration(
                  color: secondary,
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(color: Pal.border),
                ),
              ),
            ),
            Positioned(
              left: 0,
              bottom: 0,
              child: Container(
                width: 32,
                height: 32,
                decoration: BoxDecoration(
                  color: primary,
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(color: Colors.white24),
                ),
              ),
            ),
          ],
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
      var angle = math.atan2(d.dy, d.dx) * 180 / math.pi; // -180..180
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
            Color(0xFFFF3B30), Color(0xFFFFCC00), Color(0xFF34C759), Color(0xFF00C7BE),
            Color(0xFF007AFF), Color(0xFFAF52DE), Color(0xFFFF2D55), Color(0xFFFF3B30),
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
    final marker = center + Offset(math.cos(angle), math.sin(angle)) * (radius * hsv.saturation);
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
