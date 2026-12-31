import 'dart:async';
import 'dart:ui' show ImageFilter;

import 'package:material_ui/material_ui.dart';

import 'choice_pill.dart';
import 'format.dart';
import 'l10n.dart';
import 'theme.dart';

/// Surface flottante : flou d'arrière-plan, teinte sombre, liseré clair et ombre.
///
/// Panneaux flottants : le canevas reste visible et réactif derrière les panneaux.
/// Coût : un `BackdropFilter` par panneau ouvert; il est retiré quand le
/// panneau est fermé (voir docs/adr/0009-panneaux-flottants.md). Les surfaces
/// regroupées (`grouped: true`, utilisé par les pilules) partagent la capture
/// de leur [BackdropGroup] parent ; sans groupe, elles retombent sur un flou
/// autonome.
/// Masque de fondu vertical appliqué au contenu d'un panneau de verre, à
/// l'intérieur du `BackdropFilter` pour ne pas casser le flou d'arrière-plan.
class GlassFadeMask {
  const GlassFadeMask({required this.colors, required this.stops});

  final List<Color> colors;
  final List<double> stops;
}

/// Mixin des écrans/contrôles dont les popups `OverlayPortal` doivent rester
/// dans le même [BackdropGroup] que la pilule qui les ouvre.
///
/// Un `OverlayPortal` insère son contenu dans l'`Overlay` racine, hors de la
/// sous-arborescence du `BackdropGroup` de l'éditeur. Sans ce relais, un
/// `Pill`/`GlassPanel` `grouped: true` y retombe sur un flou autonome avec une
/// teinte différente des autres pilules. On réutilise donc le [BackdropKey]
/// du groupe ancêtre pour partager la capture du flou.
mixin SharedBackdropGroupState<T extends StatefulWidget> on State<T> {
  BackdropKey? _sharedBackdropKey;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sharedBackdropKey = BackdropGroup.of(context)?.backdropKey;
  }

  /// Enveloppe [child] dans le même groupe de flou que l'éditeur ancêtre.
  Widget inSharedBackdropGroup(Widget child) {
    final key = _sharedBackdropKey;
    return key == null ? child : BackdropGroup(backdropKey: key, child: child);
  }
}

class GlassPanel extends StatelessWidget {
  const GlassPanel({
    super.key,
    required this.child,
    this.radius = Radii.l,
    this.blur = 26,
    this.tint,
    this.borderColor,
    this.fadeMask,
    this.blurFactor = 1.0,
    this.grouped = false,
    this.shadow = true,
  });

  final Widget child;
  final double radius;
  final double blur;

  /// Teinte de fond personnalisée (par défaut le verre sombre standard).
  final Color? tint;

  /// Couleur de bordure personnalisée (par défaut `Pal.glassBorder`).
  final Color? borderColor;

  /// Masque alpha optionnel appliqué au contenu et à la teinte.
  final GlassFadeMask? fadeMask;

  /// Atténuation du flou d'arrière-plan (0 = aucun flou, 1 = nominal).
  final double blurFactor;

  /// Utilise `BackdropFilter.grouped` pour mutualiser la capture du flou avec
  /// les autres surfaces du [BackdropGroup] ancêtre. Sans groupe ancêtre, le
  /// filtre reste un flou autonome.
  final bool grouped;

  /// Ajoute l'ombre portée standard du verre (désactivable pour les surfaces
  /// intégrées à un panneau qui porte déjà sa propre ombre).
  final bool shadow;

  @override
  Widget build(BuildContext context) {
    final shape = BorderRadius.circular(radius);
    final sigma = blur;

    return DecoratedBox(
      decoration: BoxDecoration(
        borderRadius: shape,
        boxShadow: shadow
            ? [
                BoxShadow(
                  color: Colors.black.withValues(alpha: 0.42),
                  blurRadius: 32,
                  spreadRadius: -4,
                  offset: const Offset(0, 14),
                ),
              ]
            : null,
      ),
      child: ClipRRect(
        borderRadius: shape,
        child: _GlassLayer(
          sigma: sigma * blurFactor.clamp(0.0, 1.0),
          radius: shape,
          tint: tint,
          borderColor: borderColor,
          fadeMask: fadeMask,
          grouped: grouped,
          child: child,
        ),
      ),
    );
  }
}

class _GlassLayer extends StatelessWidget {
  const _GlassLayer({
    required this.sigma,
    required this.radius,
    required this.child,
    this.tint,
    this.borderColor,
    this.fadeMask,
    this.grouped = false,
  });

  final double sigma;
  final BorderRadius radius;
  final Widget child;
  final Color? tint;
  final Color? borderColor;
  final GlassFadeMask? fadeMask;
  final bool grouped;

  @override
  Widget build(BuildContext context) {
    final content = DecoratedBox(
      decoration: BoxDecoration(
        color: tint ?? Pal.glass.withValues(alpha: 0.58),
        borderRadius: radius,
        border: Border.all(color: borderColor ?? Pal.glassBorder),
        // En Flutter, un gradient remplace la couleur de fond : on ne peint
        // le reflet diagonal que pour le verre standard afin qu'une teinte
        // explicite (ex. sélection blanche) soit réellement visible.
        gradient: tint == null
            ? LinearGradient(
                begin: Alignment.topLeft,
                end: Alignment.bottomRight,
                colors: [
                  Colors.white.withValues(alpha: 0.055),
                  Colors.white.withValues(alpha: 0.012),
                  Colors.transparent,
                ],
                stops: const [0, 0.45, 1],
              )
            : null,
      ),
      child: Material(type: MaterialType.transparency, child: child),
    );

    Widget masked = content;
    final mask = fadeMask;
    if (mask != null) {
      masked = ShaderMask(
        blendMode: BlendMode.dstIn,
        shaderCallback: (bounds) => LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: mask.colors,
          stops: mask.stops,
        ).createShader(bounds),
        child: content,
      );
    }
    if (sigma <= 0) return masked;

    final filter = ImageFilter.blur(
      sigmaX: sigma,
      sigmaY: sigma,
      tileMode: TileMode.clamp,
    );
    if (grouped) {
      return BackdropFilter.grouped(filter: filter, child: masked);
    }
    return BackdropFilter(filter: filter, child: masked);
  }
}

/// Zone d'en-tête de l'éditeur : réserve la barre d'état et laisse passer
/// toutes les interactions qui ne touchent pas une pastille enfant.
///
/// Aucun fond, flou, bordure ni matériau : c'est un simple conteneur de
/// disposition transparent.
class HeaderZone extends StatelessWidget {
  const HeaderZone({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final top = MediaQuery.paddingOf(context).top;
    return Padding(
      padding: EdgeInsets.only(top: top),
      child: child,
    );
  }
}

class PanelHeader extends StatelessWidget {
  const PanelHeader({
    super.key,
    required this.title,
    this.subtitle,
    this.leading,
    this.actions = const [],
    this.onClose,
  });

  final String title;
  final String? subtitle;
  final Widget? leading;
  final List<Widget> actions;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.s, Gaps.s),
      child: Row(
        children: [
          if (leading != null) ...[leading!, const SizedBox(width: Gaps.s)],
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(
                  title,
                  style: Theme.of(context).textTheme.titleSmall,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
                if (subtitle != null)
                  Padding(
                    padding: const EdgeInsets.only(top: 1),
                    child: Text(
                      subtitle!,
                      style: Theme.of(context).textTheme.bodySmall
                          ?.copyWith(fontSize: 11),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
              ],
            ),
          ),
          ...actions,
          if (onClose != null)
            IconButton(
              key: const ValueKey('panel-close-button'),
              onPressed: onClose,
              icon: const Icon(Icons.close, size: 18),
              constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
              padding: EdgeInsets.zero,
              tooltip: AppStrings.of(context).t('close'),
            ),
        ],
      ),
    );
  }
}

class SectionTitle extends StatelessWidget {
  const SectionTitle(this.text, {super.key});
  final String text;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.m, Gaps.m, Gaps.xs),
      child: Row(
        children: [
          Expanded(
            child: Text(
              text.toUpperCase(),
              style: Theme.of(context).textTheme.labelSmall
                  ?.copyWith(color: Pal.textFaint, letterSpacing: 0.8),
            ),
          ),
        ],
      ),
    );
  }
}

class IconAction extends StatelessWidget {
  const IconAction({
    super.key,
    required this.icon,
    required this.tooltip,
    this.onPressed,
  });

  final IconData icon;
  final String tooltip;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      enabled: onPressed != null,
      label: tooltip,
      excludeSemantics: true,
      child: IconButton(
        onPressed: onPressed,
        tooltip: tooltip,
        iconSize: 18,
        style: IconButton.styleFrom(
          foregroundColor: Pal.textDim,
          backgroundColor: Colors.transparent,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(Radii.s),
          ),
          minimumSize: const Size(48, 48),
          padding: EdgeInsets.zero,
        ),
        icon: Icon(icon),
      ),
    );
  }
}

/// Badge carré d'icône utilisé dans les en-têtes de panneaux.
class PanelIconBadge extends StatelessWidget {
  const PanelIconBadge({super.key, required this.icon});

  final IconData icon;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: 30,
      height: 30,
      decoration: BoxDecoration(
        color: Pal.accentSoft,
        borderRadius: BorderRadius.circular(Radii.s),
      ),
      child: Icon(icon, size: 16, color: Pal.accent),
    );
  }
}

/// Bandeau d'information avec icône, message et contenu optionnel à droite.
class InfoCard extends StatelessWidget {
  const InfoCard({
    super.key,
    required this.icon,
    required this.message,
    this.trailing,
  });

  final IconData icon;
  final String message;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    return Container(
      margin: const EdgeInsets.all(Gaps.m),
      padding: const EdgeInsets.all(Gaps.m),
      decoration: BoxDecoration(
        color: Pal.surfaceAlt,
        borderRadius: BorderRadius.circular(Radii.m),
        border: Border.all(color: Pal.border),
      ),
      child: Row(
        children: [
          Icon(icon, size: 18, color: Pal.accent),
          const SizedBox(width: Gaps.m),
          Expanded(
            child: Text(
              message,
              style: const TextStyle(
                fontSize: 11.5,
                color: Pal.textDim,
                height: 1.35,
              ),
            ),
          ),
          if (trailing != null) ...[const SizedBox(width: Gaps.s), trailing!],
        ],
      ),
    );
  }
}

/// Champ de recherche compact, style commun aux panneaux.
class PanelSearchField extends StatelessWidget {
  const PanelSearchField({
    super.key,
    required this.hint,
    required this.onChanged,
    this.fieldKey,
    this.controller,
    this.clearable = false,
  }) : assert(!clearable || controller != null);

  final String hint;
  final ValueChanged<String> onChanged;
  final Key? fieldKey;
  final TextEditingController? controller;
  final bool clearable;

  @override
  Widget build(BuildContext context) {
    Widget? suffix;
    if (clearable) {
      final controller = this.controller!;
      suffix = ValueListenableBuilder<TextEditingValue>(
        valueListenable: controller,
        builder: (context, value, _) {
          if (value.text.isEmpty) return const SizedBox.shrink();
          return IconButton(
            tooltip: 'Effacer la recherche',
            icon: const Icon(Icons.close, size: 16),
            color: Pal.textFaint,
            onPressed: () {
              controller.clear();
              onChanged('');
            },
          );
        },
      );
    }
    return Padding(
      padding: const EdgeInsets.all(Gaps.m),
      child: TextField(
        key: fieldKey,
        controller: controller,
        onChanged: onChanged,
        textInputAction: TextInputAction.search,
        style: const TextStyle(fontSize: 12.5),
        decoration: InputDecoration(
          isDense: true,
          hintText: hint,
          hintStyle: const TextStyle(fontSize: 12.5, color: Pal.textFaint),
          prefixIcon: const Icon(Icons.search, size: 17, color: Pal.textFaint),
          suffixIcon: suffix,
          filled: true,
          fillColor: Pal.surfaceAlt,
          contentPadding: const EdgeInsets.symmetric(vertical: 10),
          border: OutlineInputBorder(
            borderRadius: BorderRadius.circular(Radii.s),
            borderSide: BorderSide.none,
          ),
        ),
      ),
    );
  }
}

/// Ligne « libellé / valeur » utilisée dans les dialogues et l'à-propos.
class InfoRow extends StatelessWidget {
  const InfoRow(
    this.label,
    this.value, {
    super.key,
    this.fontSize = 12,
    this.labelColor = Pal.textDim,
    this.valueColor = Pal.text,
  });

  final String label;
  final String value;
  final double fontSize;
  final Color labelColor;
  final Color valueColor;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 150,
            child: Text(
              label,
              style: TextStyle(fontSize: fontSize, color: labelColor),
            ),
          ),
          Expanded(
            child: Text(
              value,
              style: TextStyle(fontSize: fontSize, color: valueColor),
            ),
          ),
        ],
      ),
    );
  }
}

class SliderRow extends StatelessWidget {
  const SliderRow({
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
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          InkWell(
            onDoubleTap: defaultValue == null
                ? null
                : () => onChanged(defaultValue!),
            borderRadius: BorderRadius.circular(Radii.s),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    label,
                    style: Theme.of(context).textTheme.bodySmall?.copyWith(
                      color: modified ? Pal.text : Pal.textDim,
                      fontWeight: modified ? FontWeight.w600 : FontWeight.w500,
                    ),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
                const SizedBox(width: Gaps.s),
                Text(
                  display,
                  style: TextStyle(
                    fontSize: 11.5,
                    color: modified ? Pal.accent : Pal.textDim,
                    fontFeatures: const [FontFeature.tabularFigures()],
                  ),
                ),
              ],
            ),
          ),
          SizedBox(
            height: 28,
            child: SliderTheme(
              data: SliderTheme.of(context).copyWith(
                trackHeight: 3,
                thumbShape: const RoundSliderThumbShape(
                  enabledThumbRadius: 6.5,
                ),
              ),
              child: Slider(
                value: value.clamp(min, max),
                min: min,
                max: max,
                divisions: ((max - min) / step).round().clamp(1, 100000),
                onChanged: onChanged,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class ToggleRow extends StatelessWidget {
  const ToggleRow({
    super.key,
    required this.label,
    required this.value,
    required this.onChanged,
    this.hint,
  });

  final String label;
  final bool value;
  final ValueChanged<bool> onChanged;
  final String? hint;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      toggled: value,
      child: InkWell(
        onTap: () => onChanged(!value),
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 48),
          child: Padding(
            padding: const EdgeInsets.fromLTRB(Gaps.m, 2, Gaps.s, 2),
            child: Row(
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        label,
                        style: Theme.of(context).textTheme.bodyMedium,
                      ),
                      if (hint != null)
                        Text(
                          hint!,
                          style: Theme.of(context).textTheme.bodySmall
                              ?.copyWith(fontSize: 11),
                        ),
                    ],
                  ),
                ),
                Transform.scale(
                  scale: 0.8,
                  child: Switch(value: value, onChanged: onChanged),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class ChoiceRow extends StatelessWidget {
  const ChoiceRow({
    super.key,
    required this.label,
    required this.options,
    required this.value,
    required this.onChanged,
    this.icons = const {},
    this.labels = const {},
  });

  final String label;
  final List<String> options;
  final String value;
  final ValueChanged<String> onChanged;
  final Map<String, IconData> icons;
  final Map<String, String> labels;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            label,
            style: Theme.of(context).textTheme.bodySmall
                ?.copyWith(color: Pal.textDim),
          ),
          const SizedBox(height: 6),
          ChoicePillWrap(
            options: options,
            value: value,
            icons: icons,
            labels: labels,
            fontSize: 11.5,
            onChanged: onChanged,
          ),
        ],
      ),
    );
  }
}

class ColorRow extends StatelessWidget {
  const ColorRow({
    super.key,
    required this.label,
    required this.color,
    required this.onTap,
    this.subtitle,
  });

  final String label;
  final Color color;
  final VoidCallback onTap;
  final String? subtitle;

  @override
  Widget build(BuildContext context) {
    final hex = hexOf(color);
    return Semantics(
      button: true,
      label: '$label $hex',
      excludeSemantics: true,
      child: InkWell(
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 48),
          child: Padding(
            padding: const EdgeInsets.fromLTRB(Gaps.m, 6, Gaps.m, 6),
            child: Row(
              children: [
                Container(
                  width: 30,
                  height: 30,
                  decoration: BoxDecoration(
                    color: color,
                    borderRadius: BorderRadius.circular(Radii.s),
                    border: Border.all(color: Pal.border),
                  ),
                ),
                const SizedBox(width: Gaps.m),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        label,
                        style: Theme.of(context).textTheme.bodyMedium,
                      ),
                      if (subtitle != null)
                        Text(
                          subtitle!,
                          style: Theme.of(context).textTheme.bodySmall
                              ?.copyWith(fontSize: 11),
                        ),
                    ],
                  ),
                ),
                Text(
                  hex,
                  style: const TextStyle(
                    fontSize: 11,
                    color: Pal.textDim,
                    fontFeatures: [FontFeature.tabularFigures()],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class ActionRow extends StatelessWidget {
  const ActionRow({
    super.key,
    required this.label,
    required this.icon,
    required this.onTap,
    this.hint,
    this.enabled = true,
  });

  final String label;
  final IconData icon;
  final VoidCallback onTap;
  final String? hint;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      enabled: enabled,
      child: InkWell(
        onTap: enabled ? onTap : null,
        child: Opacity(
          opacity: enabled ? 1.0 : 0.45,
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 48),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(Gaps.m, 9, Gaps.m, 9),
              child: Row(
                children: [
                  Icon(icon, size: 17, color: Pal.accent),
                  const SizedBox(width: Gaps.m),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text(
                          label,
                          style: Theme.of(context).textTheme.bodyMedium,
                        ),
                        if (hint != null)
                          Text(
                            hint!,
                            style: Theme.of(context).textTheme.bodySmall
                                ?.copyWith(fontSize: 11),
                          ),
                      ],
                    ),
                  ),
                  const Icon(
                    Icons.chevron_right,
                    size: 16,
                    color: Pal.textFaint,
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class BadgeTag extends StatelessWidget {
  const BadgeTag(this.text, {super.key, this.color = Pal.textFaint});
  final String text;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1.5),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(4),
        border: Border.all(color: color.withValues(alpha: 0.35)),
      ),
      child: Text(
        text,
        style: TextStyle(
          fontSize: 9,
          fontWeight: FontWeight.w700,
          letterSpacing: 0.3,
          color: color,
        ),
      ),
    );
  }
}

class SheetGrabber extends StatelessWidget {
  const SheetGrabber({super.key});

  @override
  Widget build(BuildContext context) {
    return Center(
      child: Container(
        width: 36,
        height: 4,
        margin: const EdgeInsets.symmetric(vertical: Gaps.s),
        decoration: BoxDecoration(
          color: Pal.border,
          borderRadius: BorderRadius.circular(Radii.pill),
        ),
      ),
    );
  }
}

class EmptyState extends StatelessWidget {
  const EmptyState({
    super.key,
    required this.icon,
    required this.title,
    this.message,
  });

  final IconData icon;
  final String title;
  final String? message;

  @override
  Widget build(BuildContext context) {
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(Gaps.xl),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 34, color: Pal.textFaint),
            const SizedBox(height: Gaps.m),
            Text(
              title,
              textAlign: TextAlign.center,
              style: Theme.of(context).textTheme.titleSmall,
            ),
            if (message != null) ...[
              const SizedBox(height: Gaps.xs),
              Text(
                message!,
                textAlign: TextAlign.center,
                style: Theme.of(context).textTheme.bodySmall,
              ),
            ],
          ],
        ),
      ),
    );
  }
}

/// Barre d'action commune aux panneaux de détail (réinitialiser / appliquer).
class PanelApplyBar extends StatelessWidget {
  const PanelApplyBar({
    super.key,
    required this.onReset,
    required this.onApply,
    this.applyLabel,
    this.applyIcon = Icons.check,
  });

  final VoidCallback onReset;
  final VoidCallback onApply;
  final String? applyLabel;
  final IconData applyIcon;

  @override
  Widget build(BuildContext context) {
    final strings = AppStrings.of(context);
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        const Divider(height: 1),
        Padding(
          padding: const EdgeInsets.all(Gaps.m),
          child: Row(
            children: [
              Expanded(
                child: SecondaryButton(
                  label: strings.t('reset'),
                  icon: Icons.restart_alt,
                  onPressed: onReset,
                ),
              ),
              const SizedBox(width: Gaps.s),
              Expanded(
                flex: 2,
                child: PrimaryButton(
                  label: applyLabel ?? strings.t('apply'),
                  icon: applyIcon,
                  expanded: true,
                  onPressed: onApply,
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class PrimaryButton extends StatelessWidget {
  const PrimaryButton({
    super.key,
    required this.label,
    required this.onPressed,
    this.icon,
    this.expanded = false,
  });

  final String label;
  final VoidCallback? onPressed;
  final IconData? icon;
  final bool expanded;

  @override
  Widget build(BuildContext context) {
    final child = FilledButton.icon(
      onPressed: onPressed,
      icon: icon == null ? const SizedBox.shrink() : Icon(icon, size: 18),
      label: Text(label),
      style: FilledButton.styleFrom(
        backgroundColor: Pal.accent,
        foregroundColor: Colors.white,
        minimumSize: const Size(0, 48),
        visualDensity: VisualDensity.standard,
        tapTargetSize: MaterialTapTargetSize.padded,
        padding: const EdgeInsets.symmetric(
          horizontal: Gaps.l,
          vertical: Gaps.m,
        ),
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(Radii.m),
        ),
        textStyle: const TextStyle(
          fontFamily: UiFont.family,
          fontSize: 13.5,
          fontWeight: FontWeight.w600,
        ),
      ),
    );
    return expanded ? SizedBox(width: double.infinity, child: child) : child;
  }
}

class SecondaryButton extends StatelessWidget {
  const SecondaryButton({
    super.key,
    required this.label,
    required this.onPressed,
    this.icon,
  });

  final String label;
  final VoidCallback? onPressed;
  final IconData? icon;

  @override
  Widget build(BuildContext context) {
    return OutlinedButton.icon(
      onPressed: onPressed,
      icon: icon == null ? const SizedBox.shrink() : Icon(icon, size: 17),
      label: Text(label),
      style: OutlinedButton.styleFrom(
        foregroundColor: Pal.text,
        side: const BorderSide(color: Pal.border),
        minimumSize: const Size(0, 48),
        visualDensity: VisualDensity.standard,
        tapTargetSize: MaterialTapTargetSize.padded,
        padding: const EdgeInsets.symmetric(
          horizontal: Gaps.l,
          vertical: Gaps.m,
        ),
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(Radii.m),
        ),
        textStyle: const TextStyle(
          fontFamily: UiFont.family,
          fontSize: 13,
          fontWeight: FontWeight.w600,
        ),
      ),
    );
  }
}

/// Décalage vertical du toast sous la rangée de pilules de l'interface.
const double toastTopOffset = 62;

/// Largeur maximale d'un toast (centré horizontalement).
const double toastMaxWidth = 420;

OverlayEntry? _activeToastEntry;

OverlayState? _rootOverlay() {
  OverlayState? found;
  void visit(Element element) {
    if (found != null) return;
    if (element is StatefulElement && element.state is OverlayState) {
      found = element.state as OverlayState;
      return;
    }
    element.visitChildren(visit);
  }

  final root = WidgetsBinding.instance.rootElement;
  if (root != null) visit(root);
  return found;
}

void _dismissToast() {
  final entry = _activeToastEntry;
  _activeToastEntry = null;
  if (entry != null && entry.mounted) entry.remove();
}

void _showToastOnOverlay(OverlayState overlay, String message) {
  _dismissToast();
  late final OverlayEntry entry;
  entry = OverlayEntry(
    builder: (_) => _ToastOverlay(
      message: message,
      onTimeout: () {
        if (identical(_activeToastEntry, entry)) _dismissToast();
      },
    ),
  );
  _activeToastEntry = entry;
  overlay.insert(entry);
}

void _showLegacySnackBar(ScaffoldMessengerState messenger, String message) {
  messenger
    ..hideCurrentSnackBar()
    ..showSnackBar(
      SnackBar(
        content: Text(message),
        duration: const Duration(seconds: 3),
        margin: const EdgeInsets.all(Gaps.m),
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(Radii.m),
        ),
      ),
    );
}

/// Affiche une notification centrée en haut, sous les pilules d'interface,
/// avec une largeur maximale.
void showToast(BuildContext context, String message) {
  final overlay = Overlay.maybeOf(context, rootOverlay: true) ?? _rootOverlay();
  if (overlay != null && overlay.mounted) {
    _showToastOnOverlay(overlay, message);
    return;
  }
  final messenger = ScaffoldMessenger.maybeOf(context);
  if (messenger != null) _showLegacySnackBar(messenger, message);
}

/// Affiche un toast sur un messager déjà capturé, utile après le `pop` d'une
/// route pour que la confirmation reste visible sur l'écran précédent.
void showToastOn(ScaffoldMessengerState messenger, String message) {
  final overlay = _rootOverlay();
  if (overlay != null && overlay.mounted) {
    _showToastOnOverlay(overlay, message);
    return;
  }
  _showLegacySnackBar(messenger, message);
}

class _ToastOverlay extends StatefulWidget {
  const _ToastOverlay({required this.message, required this.onTimeout});

  final String message;
  final VoidCallback onTimeout;

  @override
  State<_ToastOverlay> createState() => _ToastOverlayState();
}

class _ToastOverlayState extends State<_ToastOverlay> {
  Timer? _timer;

  @override
  void initState() {
    super.initState();
    _timer = Timer(const Duration(seconds: 3), widget.onTimeout);
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Positioned(
      top: 0,
      left: 0,
      right: 0,
      child: IgnorePointer(
        child: SafeArea(
          bottom: false,
          child: Padding(
            padding: const EdgeInsets.only(
              top: toastTopOffset,
              left: Gaps.m,
              right: Gaps.m,
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.center,
              children: [
                Semantics(
                  liveRegion: true,
                  container: true,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: toastMaxWidth),
                    child: Container(
                      key: const ValueKey('app-toast'),
                      padding: const EdgeInsets.symmetric(
                        horizontal: Gaps.l,
                        vertical: 10,
                      ),
                      decoration: BoxDecoration(
                        color: Pal.surfaceHigh.withValues(alpha: 0.98),
                        borderRadius: BorderRadius.circular(Radii.m),
                        border: Border.all(color: Pal.glassBorder),
                        boxShadow: [
                          BoxShadow(
                            color: Colors.black.withValues(alpha: 0.35),
                            blurRadius: 20,
                            offset: const Offset(0, 6),
                          ),
                        ],
                      ),
                      child: Text(
                        widget.message,
                        textAlign: TextAlign.center,
                        style: const TextStyle(
                          fontFamily: UiFont.family,
                          fontSize: 13.5,
                          height: 1.3,
                          color: Pal.text,
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
