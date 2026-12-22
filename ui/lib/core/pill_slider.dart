import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'theme.dart';

/// Petit composant de vue réutilisable : curseur compact à icône pour pilule.
///
/// Affiche uniquement une icône et une piste de curseur (aucun texte visible) ;
/// le libellé et la valeur formatée restent accessibles via l'info-bulle et la
/// sémantique. Prévu pour être placé dans une pilule flottante ou une zone
/// d'actions.
class PillSlider extends StatelessWidget {
  const PillSlider({
    super.key,
    required this.icon,
    required this.label,
    required this.value,
    required this.min,
    required this.max,
    required this.step,
    required this.onChanged,
    this.defaultValue,
    this.valueFormatter,
    this.centerReturn = false,
  });

  /// Largeur par défaut de la piste et de l'icône.
  static const double defaultWidth = 192;

  final IconData icon;
  final String label;
  final double value;
  final double min;
  final double max;
  final double step;
  final ValueChanged<double> onChanged;
  final double? defaultValue;
  final String Function(double value)? valueFormatter;

  /// Curseur relatif dont la bille revient au centre à chaque fin de geste.
  final bool centerReturn;

  @override
  Widget build(BuildContext context) {
    final divisions = step > 0
        ? ((max - min) / step).round().clamp(1, 100000)
        : null;
    final formattedValue =
        valueFormatter?.call(value) ?? value.toStringAsFixed(0);
    final slider = SliderTheme(
      data: SliderTheme.of(context).copyWith(
        trackHeight: 2.5,
        thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 5.5),
        overlayShape: const RoundSliderOverlayShape(overlayRadius: 12),
        inactiveTrackColor: Pal.glassBorder,
        activeTrackColor: Colors.white,
        thumbColor: Colors.white,
        overlayColor: Colors.white24,
      ),
      child: Slider(
        value: value.clamp(min, max),
        min: min,
        max: max,
        divisions: divisions,
        onChanged: onChanged,
        semanticFormatterCallback: (_) => '$label $formattedValue',
      ),
    );
    final track = centerReturn
        ? CenterReturnSlider(
            value: value,
            min: min,
            max: max,
            step: step,
            semanticLabel: '$label $formattedValue',
            onChanged: onChanged,
          )
        : slider;
    return Tooltip(
      message: label,
      child: SizedBox(
        width: defaultWidth,
        height: 40,
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 17, color: Colors.white),
            const SizedBox(width: 4),
            Expanded(
              child: defaultValue == null
                  ? track
                  : GestureDetector(
                      behavior: HitTestBehavior.translucent,
                      onDoubleTap: () => onChanged(defaultValue!),
                      child: track,
                    ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Empile un aperçu rond distinct **au-dessus** de la pilule de curseur.
///
/// L'aperçu reste hors de la pilule pour ne pas l'agrandir ni décaler le
/// curseur ; il reste centré au-dessus de la pilule et grossit avec la valeur.
class PillSliderWithPreview extends StatelessWidget {
  const PillSliderWithPreview({
    super.key,
    required this.preview,
    required this.child,
  });

  /// Largeur alignée sur la pilule porteuse (`PillSlider` + padding `Pill`).
  static const double slotWidth = PillSlider.defaultWidth + 6;

  final Widget preview;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        SizedBox(
          width: slotWidth,
          height: StrokeSizePreview.height,
          child: IgnorePointer(child: preview),
        ),
        const SizedBox(height: 4),
        child,
      ],
    );
  }
}

/// Aperçu circulaire fixe d'une taille de trait au-dessus d'un curseur.
///
/// Le disque est centré au-dessus de la pilule, ne se déplace jamais, et son
/// diamètre représente la taille réelle du trait à l'écran d'après le zoom
/// courant du canevas. La valeur numérique est superposée en son centre.
class StrokeSizePreview extends StatelessWidget {
  const StrokeSizePreview({
    super.key,
    required this.value,
    required this.min,
    required this.max,
    this.color = Colors.white,
    this.displayScale = 1.0,
    this.valueLabel,
  });

  /// Hauteur réservée à l'aperçu au-dessus de la pilule de curseur.
  static const double height = 72;

  final double value;
  final double min;
  final double max;
  final Color color;

  /// Pixels écran par pixel document (échelle réelle du canevas).
  final double displayScale;

  /// Texte de valeur affiché au centre du cercle.
  final String? valueLabel;

  @override
  Widget build(BuildContext context) {
    final label = valueLabel ?? value.round().toString();
    return Stack(
      alignment: Alignment.center,
      children: [
        Positioned.fill(
          child: CustomPaint(
            key: const ValueKey('stroke-size-preview-circle'),
            painter: StrokeSizePreviewPainter(
              value: value,
              min: min,
              max: max,
              color: color,
              displayScale: displayScale,
            ),
          ),
        ),
        IgnorePointer(
          child: Text(
            label,
            key: const ValueKey('stroke-size-preview-value'),
            textAlign: TextAlign.center,
            style: const TextStyle(
              fontFamily: UiFont.family,
              fontSize: 12,
              fontWeight: FontWeight.w700,
              height: 1,
              color: Colors.white,
              shadows: [
                Shadow(color: Color(0xF2000000), blurRadius: 2),
                Shadow(
                  color: Color(0xE6000000),
                  blurRadius: 3,
                  offset: Offset(0, 1),
                ),
                Shadow(color: Color(0xCC000000), blurRadius: 5),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

/// Peint le disque d'aperçu de taille au-dessus du curseur.
class StrokeSizePreviewPainter extends CustomPainter {
  const StrokeSizePreviewPainter({
    required this.value,
    required this.min,
    required this.max,
    required this.color,
    this.displayScale = 1.0,
  });

  /// Diamètre visuel maximal du disque d'aperçu, en pixels logiques.
  static const double maxDiameter = 64;

  /// Diamètre minimal pour rester visible même à zéro.
  static const double minDiameter = 4;

  final double value;
  final double min;
  final double max;
  final Color color;

  /// Pixels écran par pixel document (échelle réelle du canevas).
  final double displayScale;

  /// Position normalisée de la valeur dans la plage du curseur.
  double get normalized {
    final span = max - min;
    if (!span.isFinite || span <= 0) return 0;
    return ((value - min) / span).clamp(0.0, 1.0);
  }

  /// Diamètre du disque : taille réelle du trait à l'écran, bornée pour tenir
  /// dans la zone d'aperçu.
  double get diameter {
    final scale = displayScale.isFinite && displayScale > 0
        ? displayScale
        : 1.0;
    final raw = math.max(0.0, value) * scale;
    return raw.clamp(minDiameter, maxDiameter).toDouble();
  }

  /// Centre fixe du disque, toujours centré au-dessus de la pilule.
  Offset centerFor(Size size) => Offset(size.width / 2, size.height / 2);

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) return;
    final center = centerFor(size);
    final radius = diameter / 2;
    final dimmed = value <= min;
    final fill = Paint()..color = color.withValues(alpha: dimmed ? 0.32 : 0.9);
    final haloColor = color.computeLuminance() > 0.5
        ? Colors.black.withValues(alpha: 0.55)
        : Colors.white.withValues(alpha: 0.85);
    final halo = Paint()
      ..color = haloColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2.4;
    canvas.drawCircle(center, radius, fill);
    canvas.drawCircle(center, radius, halo);
  }

  @override
  bool shouldRepaint(StrokeSizePreviewPainter oldDelegate) =>
      oldDelegate.value != value ||
      oldDelegate.min != min ||
      oldDelegate.max != max ||
      oldDelegate.color != color ||
      oldDelegate.displayScale != displayScale;
}

/// Curseur relatif à bille recentrée au centre à chaque fin de geste.
///
/// Un glissement vers la gauche réduit la valeur, vers la droite l'augmente.
/// La course complète du curseur couvre toute la plage ; chaque geste repart
/// donc du centre et peut être répété pour affiner ou cumuler un réglage.
class CenterReturnSlider extends StatefulWidget {
  const CenterReturnSlider({
    super.key,
    required this.value,
    required this.min,
    required this.max,
    required this.step,
    required this.onChanged,
    this.semanticLabel,
  });

  final double value;
  final double min;
  final double max;
  final double step;
  final ValueChanged<double> onChanged;
  final String? semanticLabel;

  @override
  State<CenterReturnSlider> createState() => _CenterReturnSliderState();
}

class _CenterReturnSliderState extends State<CenterReturnSlider> {
  double _trackWidth = 0;
  double _rawDragOffset = 0;
  double _dragOffset = 0;
  double _startValue = 0;
  int? _pointer;

  bool get _dragging => _pointer != null;

  void _start(PointerDownEvent event) {
    if (_pointer != null) return;
    setState(() {
      _pointer = event.pointer;
      _rawDragOffset = 0;
      _dragOffset = 0;
      _startValue = widget.value;
    });
  }

  void _move(PointerMoveEvent event) {
    if (event.pointer != _pointer) return;
    final width = _trackWidth;
    if (width <= 0 || !event.delta.dx.isFinite) return;
    final travel = math.max(1.0, width - 16.0);
    final maxOffset = travel / 2;
    _rawDragOffset += event.delta.dx;
    final nextOffset = _rawDragOffset.clamp(-maxOffset, maxOffset).toDouble();
    final span = widget.max - widget.min;
    final rawValue = _startValue + (nextOffset / travel) * span;
    final stepped = widget.step > 0
        ? (rawValue / widget.step).round() * widget.step
        : rawValue;
    final next = stepped.clamp(widget.min, widget.max).toDouble();
    setState(() => _dragOffset = nextOffset);
    if ((next - widget.value).abs() > 1e-9) {
      widget.onChanged(next);
    }
  }

  void _end(PointerEvent event) {
    if (event.pointer != _pointer) return;
    setState(() {
      _pointer = null;
      _rawDragOffset = 0;
      _dragOffset = 0;
    });
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        _trackWidth = constraints.maxWidth;
        return Semantics(
          slider: true,
          label: widget.semanticLabel,
          child: MouseRegion(
            cursor: SystemMouseCursors.resizeLeftRight,
            child: Listener(
              behavior: HitTestBehavior.opaque,
              onPointerDown: _start,
              onPointerMove: _move,
              onPointerUp: _end,
              onPointerCancel: _end,
              child: TweenAnimationBuilder<double>(
                tween: Tween<double>(end: _dragOffset),
                duration: _dragging
                    ? Duration.zero
                    : const Duration(milliseconds: 140),
                curve: Curves.easeOutCubic,
                builder: (context, offset, _) => CustomPaint(
                  painter: CenterReturnSliderPainter(
                    offset: offset,
                    active: _dragging,
                  ),
                  child: const SizedBox(height: 40, width: double.infinity),
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

/// Peint la piste et la bille du [CenterReturnSlider].
class CenterReturnSliderPainter extends CustomPainter {
  const CenterReturnSliderPainter({required this.offset, this.active = false});

  /// Décalage horizontal courant de la bille depuis le centre, en pixels.
  final double offset;

  /// Vrai pendant un geste de glissement.
  final bool active;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) return;
    final center = Offset(size.width / 2, size.height / 2);
    const inset = 8.0;
    final left = inset;
    final right = size.width - inset;
    if (right > left) {
      canvas.drawLine(
        Offset(left, center.dy),
        Offset(right, center.dy),
        Paint()
          ..color = Pal.glassBorder
          ..strokeWidth = 2.5
          ..strokeCap = StrokeCap.round,
      );
      // Repère central fixe pour visualiser le point de départ de la bille.
      canvas.drawLine(
        Offset(center.dx, center.dy - 4),
        Offset(center.dx, center.dy + 4),
        Paint()
          ..color = Pal.textDim.withValues(alpha: 0.75)
          ..strokeWidth = 1.2
          ..strokeCap = StrokeCap.round,
      );
    }
    final thumb = center + Offset(offset, 0);
    if (offset.abs() > 0.01) {
      canvas.drawLine(
        center,
        thumb,
        Paint()
          ..color = Colors.white.withValues(alpha: 0.8)
          ..strokeWidth = 2.5
          ..strokeCap = StrokeCap.round,
      );
    }
    if (active) {
      canvas.drawCircle(
        thumb,
        12,
        Paint()..color = Colors.white.withValues(alpha: 0.18),
      );
    }
    canvas.drawCircle(thumb, 5.5, Paint()..color = Colors.white);
  }

  @override
  bool shouldRepaint(CenterReturnSliderPainter oldDelegate) =>
      oldDelegate.offset != offset || oldDelegate.active != active;
}
