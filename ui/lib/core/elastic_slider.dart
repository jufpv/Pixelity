import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'theme.dart';

/// Curseur élastique à bille recentrée au centre à chaque fin de geste.
///
/// Un glissement vers la gauche réduit la valeur, vers la droite l'augmente.
/// La course complète du curseur couvre toute la plage ; chaque geste repart
/// donc du centre et peut être répété pour affiner ou cumuler un réglage.
/// La bille revient au centre avec une animation douce dès que le doigt est
/// relâché.
class ElasticSlider extends StatefulWidget {
  const ElasticSlider({
    super.key,
    required this.value,
    required this.min,
    required this.max,
    required this.step,
    required this.onChanged,
    this.onChangeStart,
    this.onChangeEnd,
    this.semanticLabel,
    this.height = 40,
    this.trackColor = Pal.glassBorder,
    this.centerTickColor = Pal.textDim,
    this.thumbColor = Colors.white,
  });

  final double value;
  final double min;
  final double max;
  final double step;
  final ValueChanged<double> onChanged;
  final VoidCallback? onChangeStart;
  final VoidCallback? onChangeEnd;
  final String? semanticLabel;
  final double height;
  final Color trackColor;
  final Color centerTickColor;
  final Color thumbColor;

  @override
  State<ElasticSlider> createState() => _ElasticSliderState();
}

class _ElasticSliderState extends State<ElasticSlider> {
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
    widget.onChangeStart?.call();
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
    widget.onChangeEnd?.call();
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
                  painter: ElasticSliderPainter(
                    offset: offset,
                    active: _dragging,
                    trackColor: widget.trackColor,
                    centerTickColor: widget.centerTickColor,
                    thumbColor: widget.thumbColor,
                  ),
                  child: SizedBox(
                    height: widget.height,
                    width: double.infinity,
                  ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

/// Peint la piste, le repère central et la bille du [ElasticSlider].
class ElasticSliderPainter extends CustomPainter {
  const ElasticSliderPainter({
    required this.offset,
    this.active = false,
    this.trackColor = Pal.glassBorder,
    this.centerTickColor = Pal.textDim,
    this.thumbColor = Colors.white,
  });

  /// Décalage horizontal courant de la bille depuis le centre, en pixels.
  final double offset;

  /// Vrai pendant un geste de glissement.
  final bool active;

  final Color trackColor;
  final Color centerTickColor;
  final Color thumbColor;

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
          ..color = trackColor
          ..strokeWidth = 2.5
          ..strokeCap = StrokeCap.round,
      );
      // Repère central fixe pour visualiser le point de départ de la bille.
      canvas.drawLine(
        Offset(center.dx, center.dy - 4),
        Offset(center.dx, center.dy + 4),
        Paint()
          ..color = centerTickColor.withValues(alpha: 0.75)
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
          ..color = thumbColor.withValues(alpha: 0.8)
          ..strokeWidth = 2.5
          ..strokeCap = StrokeCap.round,
      );
    }
    if (active) {
      canvas.drawCircle(
        thumb,
        12,
        Paint()..color = thumbColor.withValues(alpha: 0.18),
      );
    }
    canvas.drawCircle(thumb, 5.5, Paint()..color = thumbColor);
  }

  @override
  bool shouldRepaint(ElasticSliderPainter oldDelegate) =>
      oldDelegate.offset != offset ||
      oldDelegate.active != active ||
      oldDelegate.trackColor != trackColor ||
      oldDelegate.centerTickColor != centerTickColor ||
      oldDelegate.thumbColor != thumbColor;
}
