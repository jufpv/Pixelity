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
