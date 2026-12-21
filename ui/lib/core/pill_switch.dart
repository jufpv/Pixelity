import 'package:material_ui/material_ui.dart';

import 'pill.dart';
import 'pill_side_label.dart';
import 'theme.dart';

/// Option d'un [PillSwitch] : valeur métier, icône, info-bulle et clé
/// optionnelle pour les tests/la sémantique.
class PillSwitchOption<T> {
  const PillSwitchOption({
    required this.value,
    required this.icon,
    required this.tooltip,
    this.key,
    this.iconBuilder,
  });

  final T value;
  final IconData icon;
  final String tooltip;
  final Key? key;
  final Widget Function(Color color)? iconBuilder;
}

/// Interrupteur segmenté réutilisable, dimensionné pour les pilules de
/// l'éditeur : un seul choix actif à la fois, pastille blanche animée et
/// icônes 40 × 40.
///
/// Contrairement à une rangée de boutons indépendants, chaque segment reste
/// une cible tactile et une entrée sémantique complètes ; le composant est
/// générique et fonctionne avec deux options ou plus, horizontalement ou
/// verticalement.
class PillSwitch<T> extends StatelessWidget {
  const PillSwitch({
    super.key,
    required this.value,
    required this.options,
    required this.onChanged,
    this.axis = Axis.horizontal,
  });

  final T value;
  final List<PillSwitchOption<T>> options;
  final ValueChanged<T> onChanged;
  final Axis axis;

  @override
  Widget build(BuildContext context) {
    if (options.isEmpty) return const SizedBox.shrink();
    final selectedIndex = options.indexWhere((option) => option.value == value);
    final horizontal = axis == Axis.horizontal;
    final width = horizontal
        ? PillButton.width * options.length
        : PillButton.width;
    final height = horizontal
        ? PillButton.height
        : PillButton.height * options.length;

    Alignment alignmentFor(int index) {
      if (options.length <= 1) return Alignment.center;
      final position = (index / (options.length - 1)) * 2 - 1;
      return horizontal ? Alignment(position, 0) : Alignment(0, position);
    }

    Widget optionWidget(PillSwitchOption<T> option) {
      final selected = option.value == value;
      final color = selected ? Colors.black : Colors.white;
      Widget widget = Tooltip(
        message: option.tooltip,
        child: Material(
          type: MaterialType.transparency,
          shape: const CircleBorder(),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            onTap: () => onChanged(option.value),
            customBorder: const CircleBorder(),
            focusColor: Pal.accent.withValues(alpha: 0.48),
            hoverColor: Colors.white.withValues(alpha: 0.14),
            child: SizedBox(
              width: PillButton.width,
              height: PillButton.height,
              child: Center(
                child: option.iconBuilder != null
                    ? option.iconBuilder!(color)
                    : Icon(option.icon, size: 18, color: color),
              ),
            ),
          ),
        ),
      );
      if (PillLabelScope.enabledOf(context)) {
        widget = PillSideLabelWrapper(label: option.tooltip, child: widget);
      }
      return Semantics(
        key: option.key,
        container: true,
        button: true,
        selected: selected,
        enabled: true,
        label: option.tooltip,
        excludeSemantics: true,
        child: widget,
      );
    }

    return SizedBox(
      width: width,
      height: height,
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (selectedIndex >= 0)
            AnimatedAlign(
              duration: const Duration(milliseconds: 180),
              curve: Curves.easeOutCubic,
              alignment: alignmentFor(selectedIndex),
              child: Material(
                key: const ValueKey('pill-switch-thumb'),
                color: Colors.white,
                shape: const CircleBorder(),
                child: const SizedBox(
                  width: PillButton.width,
                  height: PillButton.height,
                ),
              ),
            ),
          Material(
            type: MaterialType.transparency,
            child: Flex(
              direction: axis,
              mainAxisSize: MainAxisSize.min,
              children: [for (final option in options) optionWidget(option)],
            ),
          ),
        ],
      ),
    );
  }
}
