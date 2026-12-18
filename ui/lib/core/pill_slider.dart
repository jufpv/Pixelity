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
    this.width = 192,
    this.valueFormatter,
    this.showStrokePreview = false,
    this.strokePreviewColor = Colors.white,
    this.strokePreviewKey,
  });

  final IconData icon;
  final String label;
  final double value;
  final double min;
  final double max;
  final double step;
  final ValueChanged<double> onChanged;
  final double? defaultValue;
  final double width;
  final String Function(double value)? valueFormatter;

  /// Affiche au-dessus du curseur un échantillon de trait dont l'épaisseur et
  /// la position suivent la valeur (aperçu d'une épaisseur de trait).
  final bool showStrokePreview;

  /// Couleur de l'échantillon de trait (celle du contour de l'outil).
  final Color strokePreviewColor;

  /// Clé du widget d'aperçu de trait.
  final Key? strokePreviewKey;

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
    final row = SizedBox(
      width: width,
      height: 40,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 17, color: Colors.white),
          const SizedBox(width: 4),
          Expanded(
            child: defaultValue == null
                ? slider
                : GestureDetector(
                    behavior: HitTestBehavior.translucent,
                    onDoubleTap: () => onChanged(defaultValue!),
                    child: slider,
                  ),
          ),
        ],
      ),
    );
    return Tooltip(
      message: label,
      child: showStrokePreview
          ? SizedBox(
              width: width,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  SizedBox(
                    height: StrokeWidthPreview.height,
                    child: StrokeWidthPreview(
                      key: strokePreviewKey,
                      value: value.clamp(min, max).toDouble(),
                      min: min,
                      max: max,
                      color: strokePreviewColor,
                    ),
                  ),
                  row,
                ],
              ),
            )
          : row,
    );
  }
}

/// Aperçu visuel d'une épaisseur de trait au-dessus d'un curseur.
///
/// Un segment horizontal à bouts ronds représente le trait : son épaisseur
/// reflète la valeur courante et son centre se déplace horizontalement avec
/// la valeur (il suit le doigt le long du curseur).
class StrokeWidthPreview extends StatelessWidget {
  const StrokeWidthPreview({
    super.key,
    required this.value,
    required this.min,
    required this.max,
    this.color = Colors.white,
  });

  /// Hauteur réservée au-dessus du curseur.
  static const double height = 64;

  final double value;
  final double min;
  final double max;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      key: const ValueKey('stroke-width-preview-line'),
      painter: StrokeWidthPreviewPainter(
        value: value,
        min: min,
        max: max,
        color: color,
      ),
      child: const SizedBox.expand(),
    );
  }
}

/// Peint l'échantillon de trait au-dessus du curseur d'épaisseur.
class StrokeWidthPreviewPainter extends CustomPainter {
  const StrokeWidthPreviewPainter({
    required this.value,
    required this.min,
    required this.max,
    required this.color,
  });

  /// Épaisseur visuelle maximale du trait d'aperçu, en pixels logiques.
  static const double maxVisualThickness = 44;

  final double value;
  final double min;
  final double max;
  final Color color;

  /// Position normalisée de la valeur dans la plage du curseur.
  double get normalized {
    final span = max - min;
    if (!span.isFinite || span <= 0) return 0;
    return ((value - min) / span).clamp(0.0, 1.0);
  }

  /// Épaisseur du trait dessiné pour la valeur courante.
  double get strokeThickness {
    final span = max - min;
    if (!span.isFinite || span <= 0) return 1.5;
    final scale = math.min(1.0, maxVisualThickness / span);
    final raw = ((value - min).clamp(0.0, span).toDouble()) * scale;
    return math.max(1.5, raw);
  }

  /// Longueur du segment d'aperçu.
  double lineLength(double width) =>
      math.min(88.0, math.max(52.0, width * 0.42));

  /// Centre du segment : avance horizontalement avec la valeur.
  Offset centerFor(Size size) {
    final length = lineLength(size.width);
    final margin = length / 2 + 8;
    final travel = math.max(0.0, size.width - margin * 2);
    return Offset(margin + normalized * travel, size.height / 2);
  }

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) return;
    final center = centerFor(size);
    final half = lineLength(size.width) / 2;
    final thickness = strokeThickness;
    final start = Offset(center.dx - half, center.dy);
    final end = Offset(center.dx + half, center.dy);
    final dimmed = value <= min;
    final lineColor = dimmed ? color.withValues(alpha: 0.35) : color;
    final halo = color.computeLuminance() > 0.5
        ? Colors.black.withValues(alpha: dimmed ? 0.25 : 0.45)
        : Colors.white.withValues(alpha: dimmed ? 0.25 : 0.7);
    final haloPaint = Paint()
      ..color = halo
      ..strokeWidth = thickness + 2.4
      ..strokeCap = StrokeCap.round;
    final widthPaint = Paint()
      ..color = lineColor
      ..strokeWidth = thickness
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(start, end, haloPaint);
    canvas.drawLine(start, end, widthPaint);
  }

  @override
  bool shouldRepaint(StrokeWidthPreviewPainter oldDelegate) =>
      oldDelegate.value != value ||
      oldDelegate.min != min ||
      oldDelegate.max != max ||
      oldDelegate.color != color;
}
