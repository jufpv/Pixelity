import 'package:material_ui/material_ui.dart';

import '../../core/format.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'panels/color_picker.dart';

/// Rend les descripteurs d'un outil dans la grande pilule horizontale du bas.
class BottomControlList extends StatelessWidget {
  const BottomControlList({
    super.key,
    required this.session,
    required this.ownerId,
    required this.controls,
  });

  final ImaginSession session;
  final String ownerId;
  final List<ControlSpec> controls;

  @override
  Widget build(BuildContext context) {
    final items = <Widget>[];
    for (var i = 0; i < controls.length; i++) {
      if (i > 0) items.add(const BottomControlDivider());
      items.add(_buildControl(context, controls[i]));
    }
    return BottomPillLayout(children: items);
  }

  Widget _buildControl(BuildContext context, ControlSpec control) {
    switch (control.kind) {
      case ControlKind.slider:
        final value = session.numberValue(ownerId, control).toDouble();
        return BottomSliderControl(
          key: ValueKey('control-slider-$ownerId-${control.id}'),
          label: control.label,
          value: value,
          min: control.min,
          max: control.max,
          step: control.step,
          display: control.format(value),
          defaultValue: control.defaultValue,
          onChanged: (v) => session.setNumber(ownerId, control.id, v),
        );

      case ControlKind.toggle:
        final on = session.numberValue(ownerId, control) > 0;
        return BottomToggleControl(
          key: ValueKey('control-toggle-$ownerId-${control.id}'),
          label: control.label,
          value: on,
          onChanged: (v) => session.setNumber(ownerId, control.id, v ? 1 : 0),
        );

      case ControlKind.choice:
        return BottomChoiceControl(
          key: ValueKey('control-choice-$ownerId-${control.id}'),
          label: control.label,
          options: control.options,
          icons: control.optionIcons,
          iconOnlyOptions: control.iconOnlyOptions,
          showLabel: !control.hideLabel,
          value: session.choiceValue(ownerId, control),
          onChanged: (v) => session.setChoice(ownerId, control.id, v),
        );

      case ControlKind.color:
        final argb = session.numberValue(ownerId, control).toInt();
        return BottomColorControl(
          key: ValueKey('control-color-$ownerId-${control.id}'),
          label: control.label,
          colorArgb: argb,
          onChanged: (picked) => session.setNumber(ownerId, control.id, picked),
        );

      case ControlKind.action:
        return BottomActionControl(
          key: ValueKey('control-action-$ownerId-${control.id}'),
          label: control.label,
          icon: control.icon ?? Icons.play_circle_outline,
          iconOnly: control.iconOnly,
          onTap: () {
            session.runToolAction(ownerId, control.id);
            showToast(context, control.label);
          },
        );
    }
  }
}

/// Séparateur fin entre deux contrôles d'une pilule d'options.
class BottomControlDivider extends StatelessWidget {
  const BottomControlDivider({super.key});

  @override
  Widget build(BuildContext context) {
    final horizontal = BottomPillAxisScope.of(context) == Axis.horizontal;
    if (horizontal) {
      return Container(
        width: 1,
        height: 26,
        margin: const EdgeInsets.symmetric(horizontal: Gaps.xs),
        color: Pal.glassBorder,
      );
    }
    return Container(
      width: 26,
      height: 1,
      margin: const EdgeInsets.symmetric(vertical: Gaps.xs),
      color: Pal.glassBorder,
    );
  }
}

/// Curseur compact : libellé, valeur et piste sur une seule zone étroite.
class BottomSliderControl extends StatelessWidget {
  const BottomSliderControl({
    super.key,
    required this.label,
    required this.value,
    required this.min,
    required this.max,
    required this.step,
    required this.display,
    required this.onChanged,
    this.defaultValue,
  });

  final String label;
  final double value;
  final double min;
  final double max;
  final double step;
  final String display;
  final ValueChanged<double> onChanged;
  final double? defaultValue;

  @override
  Widget build(BuildContext context) {
    final modified =
        defaultValue != null && (value - defaultValue!).abs() > 1e-9;
    final divisions = step > 0
        ? ((max - min) / step).round().clamp(1, 100000)
        : null;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.xs),
      child: SizedBox(
        width: 112,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            InkWell(
              onDoubleTap: defaultValue == null
                  ? null
                  : () => onChanged(defaultValue!),
              borderRadius: BorderRadius.circular(Radii.s),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 2),
                child: Row(
                  children: [
                    Expanded(
                      child: Text(
                        label,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontFamily: UiFont.family,
                          fontSize: 10.5,
                          fontWeight: modified
                              ? FontWeight.w600
                              : FontWeight.w500,
                          color: modified ? Colors.white : Pal.textDim,
                        ),
                      ),
                    ),
                    const SizedBox(width: Gaps.xs),
                    Text(
                      display,
                      style: TextStyle(
                        fontFamily: UiFont.family,
                        fontSize: 10.5,
                        color: modified ? Colors.white : Pal.text,
                        fontWeight: FontWeight.w600,
                        fontFeatures: const [FontFeature.tabularFigures()],
                      ),
                    ),
                  ],
                ),
              ),
            ),
            SizedBox(
              height: 22,
              child: SliderTheme(
                data: SliderTheme.of(context).copyWith(
                  trackHeight: 2.5,
                  thumbShape: const RoundSliderThumbShape(
                    enabledThumbRadius: 5.5,
                  ),
                  overlayShape: const RoundSliderOverlayShape(
                    overlayRadius: 12,
                  ),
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
                  semanticFormatterCallback: (_) => '$label $display',
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Puce bascule compacte ; active = fond blanc, texte/icône noirs.
class BottomToggleControl extends StatelessWidget {
  const BottomToggleControl({
    super.key,
    required this.label,
    required this.value,
    required this.onChanged,
    this.icon,
  });

  final String label;
  final bool value;
  final ValueChanged<bool> onChanged;
  final IconData? icon;

  @override
  Widget build(BuildContext context) {
    return _BottomChip(
      label: label,
      icon: icon,
      active: value,
      onTap: () => onChanged(!value),
    );
  }
}

/// Groupe de choix compacts affichés côte à côte dans la pilule.
class BottomChoiceControl extends StatelessWidget {
  const BottomChoiceControl({
    super.key,
    required this.label,
    required this.options,
    required this.value,
    required this.onChanged,
    this.icons = const {},
    this.iconOnlyOptions = const {},
    this.showLabel = true,
  });

  final String label;
  final List<String> options;
  final String value;
  final ValueChanged<String> onChanged;
  final Map<String, IconData> icons;
  final Set<String> iconOnlyOptions;
  final bool showLabel;

  @override
  Widget build(BuildContext context) {
    final vertical = BottomPillAxisScope.of(context) == Axis.vertical;
    final labelWidget = Text(
      label,
      style: const TextStyle(
        fontFamily: UiFont.family,
        fontSize: 10.5,
        color: Pal.textDim,
        fontWeight: FontWeight.w500,
      ),
    );
    final chips = [
      for (final option in options)
        _BottomChip(
          label: option,
          icon: icons[option],
          iconOnly: iconOnlyOptions.contains(option),
          active: option == value,
          onTap: () => onChanged(option),
        ),
    ];
    if (vertical) {
      return Padding(
        padding: const EdgeInsets.symmetric(horizontal: Gaps.xs),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (showLabel) ...[labelWidget, const SizedBox(height: Gaps.xs)],
            Wrap(
              alignment: WrapAlignment.center,
              spacing: Gaps.xs,
              runSpacing: Gaps.xs,
              children: chips,
            ),
          ],
        ),
      );
    }
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.xs),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          if (showLabel) ...[labelWidget, const SizedBox(width: Gaps.xs)],
          for (var i = 0; i < chips.length; i++) ...[
            if (i > 0) const SizedBox(width: Gaps.xs),
            chips[i],
          ],
        ],
      ),
    );
  }
}

/// Bouton d'action compact (lecture, validation, etc.).
class BottomActionControl extends StatelessWidget {
  const BottomActionControl({
    super.key,
    required this.label,
    required this.onTap,
    this.icon = Icons.play_circle_outline,
    this.iconBuilder,
    this.enabled = true,
    this.iconOnly = false,
  });

  final String label;
  final VoidCallback onTap;
  final IconData icon;
  final Widget Function(Color color)? iconBuilder;
  final bool enabled;
  final bool iconOnly;

  @override
  Widget build(BuildContext context) {
    return _BottomChip(
      label: label,
      icon: icon,
      iconBuilder: iconBuilder,
      iconOnly: iconOnly,
      active: false,
      onTap: enabled ? onTap : null,
    );
  }
}

/// Pastille de couleur cliquable ouvrant le sélecteur complet.
class BottomColorControl extends StatelessWidget {
  const BottomColorControl({
    super.key,
    required this.label,
    required this.colorArgb,
    required this.onChanged,
  });

  final String label;
  final int colorArgb;
  final ValueChanged<int> onChanged;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 2),
      child: Semantics(
        button: true,
        label: '$label, ${hexOf(Color(colorArgb))}',
        excludeSemantics: true,
        child: Material(
          color: Colors.transparent,
          shape: const StadiumBorder(),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            customBorder: const StadiumBorder(),
            focusColor: Pal.accent.withValues(alpha: 0.48),
            hoverColor: Colors.white.withValues(alpha: 0.14),
            onTap: () => showColorPicker(
              context,
              title: label,
              initialColor: colorArgb,
              onChanged: onChanged,
            ),
            child: ConstrainedBox(
              constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
                decoration: BoxDecoration(
                  shape: BoxShape.rectangle,
                  borderRadius: BorderRadius.circular(Radii.pill),
                  border: Border.all(color: Pal.glassBorder),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Container(
                      width: 18,
                      height: 18,
                      decoration: BoxDecoration(
                        color: Color(colorArgb),
                        shape: BoxShape.circle,
                        border: Border.all(color: Colors.white54),
                      ),
                    ),
                    const SizedBox(width: 6),
                    Text(
                      label,
                      style: const TextStyle(
                        fontFamily: UiFont.family,
                        fontSize: 11.5,
                        fontWeight: FontWeight.w500,
                        color: Colors.white,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Surface commune des puces : blanc/noir si actif, verre bordé sinon.
class _BottomChip extends StatelessWidget {
  const _BottomChip({
    required this.label,
    required this.active,
    required this.onTap,
    this.icon,
    this.iconBuilder,
    this.iconOnly = false,
  });

  final String label;
  final bool active;
  final VoidCallback? onTap;
  final IconData? icon;
  final Widget Function(Color color)? iconBuilder;
  final bool iconOnly;

  @override
  Widget build(BuildContext context) {
    final foreground = active
        ? Colors.black
        : (onTap == null ? Pal.textFaint : Colors.white);
    final iconWidget = iconBuilder != null
        ? iconBuilder!(foreground)
        : (icon != null ? Icon(icon, size: 15, color: foreground) : null);
    final chip = Padding(
      padding: const EdgeInsets.symmetric(horizontal: 2),
      child: Material(
        color: active ? Colors.white : Colors.transparent,
        shape: StadiumBorder(
          side: BorderSide(color: active ? Colors.white : Pal.glassBorder),
        ),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          customBorder: const StadiumBorder(),
          onTap: onTap,
          canRequestFocus: onTap != null,
          focusColor: Pal.accent.withValues(alpha: 0.48),
          hoverColor: Colors.white.withValues(alpha: 0.14),
          child: ConstrainedBox(
            constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
              child: Center(
                widthFactor: 1,
                heightFactor: 1,
                child: iconOnly && iconWidget != null
                    ? iconWidget
                    : Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          if (iconWidget != null) ...[
                            iconWidget,
                            const SizedBox(width: 4),
                          ],
                          Text(
                            label,
                            style: TextStyle(
                              fontFamily: UiFont.family,
                              fontSize: 11.5,
                              fontWeight: active
                                  ? FontWeight.w600
                                  : FontWeight.w500,
                              color: foreground,
                            ),
                          ),
                        ],
                      ),
              ),
            ),
          ),
        ),
      ),
    );
    if (!iconOnly) {
      return Semantics(
        button: true,
        enabled: onTap != null,
        selected: active,
        child: chip,
      );
    }
    return Semantics(
      button: true,
      enabled: onTap != null,
      selected: active,
      label: label,
      excludeSemantics: true,
      child: Tooltip(message: label, child: chip),
    );
  }
}
