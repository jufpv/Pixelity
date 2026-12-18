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
    this.width = defaultWidth,
    this.valueFormatter,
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
  final double width;
  final String Function(double value)? valueFormatter;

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
    return Tooltip(
      message: label,
      child: SizedBox(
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
      ),
    );
  }
}

/// Empile un aperçu rond distinct **au-dessus** de la pilule de curseur.
///
/// L'aperçu reste hors de la pilule pour ne pas l'agrandir ni décaler le
/// curseur ; il suit la valeur horizontalement et grossit avec elle.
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

/// Aperçu circulaire d'une taille de trait au-dessus d'un curseur.
///
/// Un disque de la couleur du trait représente la taille courante : son
/// diamètre suit la valeur et son centre avance horizontalement le long du
/// curseur (il suit le doigt).
class StrokeSizePreview extends StatelessWidget {
  const StrokeSizePreview({
    super.key,
    required this.value,
    required this.min,
    required this.max,
    this.color = Colors.white,
  });

  /// Hauteur réservée à l'aperçu au-dessus de la pilule de curseur.
  static const double height = 72;

  final double value;
  final double min;
  final double max;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      key: const ValueKey('stroke-size-preview-circle'),
      painter: StrokeSizePreviewPainter(
        value: value,
        min: min,
        max: max,
        color: color,
      ),
      child: const SizedBox.expand(),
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
  });

  /// Diamètre visuel maximal du disque d'aperçu, en pixels logiques.
  static const double maxDiameter = 56;

  /// Diamètre minimal pour rester visible même à zéro.
  static const double minDiameter = 6;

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

  /// Diamètre du disque dessiné pour la valeur courante.
  double get diameter =>
      minDiameter + normalized * (maxDiameter - minDiameter);

  /// Centre du disque : avance horizontalement avec la valeur.
  Offset centerFor(Size size) {
    const inset = maxDiameter / 2 + 4;
    final travel = math.max(0.0, size.width - inset * 2);
    return Offset(inset + normalized * travel, size.height / 2);
  }

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) return;
    final center = centerFor(size);
    final radius = diameter / 2;
    final dimmed = value <= min;
    final fill = Paint()
      ..color = color.withValues(alpha: dimmed ? 0.32 : 0.9);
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
      oldDelegate.color != color;
}
