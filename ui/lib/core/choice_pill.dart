import 'package:material_ui/material_ui.dart';

import 'pill.dart';
import 'theme.dart';

/// Pilule de choix unique, style commun à tous les panneaux.
class ChoicePill extends StatelessWidget {
  const ChoicePill({
    super.key,
    this.label,
    this.child,
    required this.selected,
    required this.onSelected,
    this.fontSize = 11,
  }) : assert(label != null || child != null, 'label ou child requis');

  final String? label;
  final Widget? child;
  final bool selected;
  final VoidCallback onSelected;
  final double fontSize;

  @override
  Widget build(BuildContext context) {
    final chip = ChoiceChip(
      label: child ??
          Text(
            label!,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
      selected: selected,
      onSelected: (_) => onSelected(),
      showCheckmark: false,
      labelStyle: TextStyle(
        fontFamily: UiFont.family,
        fontSize: fontSize,
        color: selected ? Colors.white : Pal.textDim,
        fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
      ),
      backgroundColor: Colors.transparent,
      selectedColor: Pal.accent,
      surfaceTintColor: Colors.transparent,
      side: BorderSide.none,
      shape: const StadiumBorder(),
      visualDensity: VisualDensity.compact,
      materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
      padding: const EdgeInsets.symmetric(horizontal: 6),
    );
    return Semantics(
      button: true,
      selected: selected,
      label: label,
      child: Pill(padding: EdgeInsets.zero, child: chip),
    );
  }
}

/// Rangée de pilules qui passe à la ligne.
class ChoicePillWrap extends StatelessWidget {
  const ChoicePillWrap({
    super.key,
    required this.options,
    required this.value,
    required this.onChanged,
    this.icons = const {},
    this.labels = const {},
    this.fontSize = 11,
    this.spacing = Gaps.xs,
  });

  final List<String> options;
  final String value;
  final ValueChanged<String> onChanged;

  /// Icône facultative affichée avant le libellé de chaque option.
  final Map<String, IconData> icons;

  /// Libellé affiché pour une option (la valeur métier reste l'option).
  final Map<String, String> labels;
  final double fontSize;
  final double spacing;

  @override
  Widget build(BuildContext context) {
    return Wrap(
      spacing: spacing,
      runSpacing: spacing,
      children: [
        for (final option in options) _pill(option),
      ],
    );
  }

  Widget _pill(String option) {
    final icon = icons[option];
    final display = labels[option] ?? option;
    return ChoicePill(
      label: display,
      selected: option == value,
      fontSize: fontSize,
      onSelected: () => onChanged(option),
      child: icon == null
          ? null
          : Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(icon, size: 14),
                const SizedBox(width: 4),
                Text(display),
              ],
            ),
    );
  }
}

/// Rangée de pilules défilant horizontalement.
class ChoicePillScroller extends StatelessWidget {
  const ChoicePillScroller({
    super.key,
    required this.options,
    required this.value,
    required this.onChanged,
    this.labels = const {},
    this.fontSize = 11,
    this.height = 32,
    this.padding = const EdgeInsets.symmetric(horizontal: Gaps.m),
  });

  final List<String> options;
  final String value;
  final ValueChanged<String> onChanged;
  final Map<String, String> labels;
  final double fontSize;
  final double height;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: height,
      child: ListView.separated(
        scrollDirection: Axis.horizontal,
        padding: padding,
        itemCount: options.length,
        separatorBuilder: (_, _) => const SizedBox(width: Gaps.xs),
        itemBuilder: (context, i) {
          final option = options[i];
          return ChoicePill(
            label: labels[option] ?? option,
            selected: option == value,
            fontSize: fontSize,
            onSelected: () => onChanged(option),
          );
        },
      ),
    );
  }
}
