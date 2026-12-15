import 'dart:ui' show ImageFilter;

import 'package:material_ui/material_ui.dart';

import 'choice_pill.dart';
import 'format.dart';
import 'theme.dart';


/// Surface flottante : flou d'arrière-plan, teinte sombre, liseré clair et ombre.
///
/// Reprend le principe des panneaux flottants de l'application de référence :
/// le canevas reste visible et réactif derrière les panneaux.
/// Coût : un `BackdropFilter` par panneau ouvert ; il est retiré quand le
/// panneau est fermé (voir docs/adr/0009-panneaux-flottants.md).
class GlassPanel extends StatelessWidget {
  const GlassPanel({
    super.key,
    required this.child,
    this.radius = Radii.l,
    this.blur = 26,
  });

  final Widget child;
  final double radius;
  final double blur;

  @override
  Widget build(BuildContext context) {
    final shape = BorderRadius.circular(radius);
    final sigma = blur;

    return DecoratedBox(
      decoration: BoxDecoration(
        borderRadius: shape,
        boxShadow: [
          BoxShadow(
            color: Colors.black.withValues(alpha: 0.42),
            blurRadius: 32,
            spreadRadius: -4,
            offset: const Offset(0, 14),
          ),
        ],
      ),
      child: ClipRRect(
        borderRadius: shape,
        child: _GlassLayer(sigma: sigma, radius: shape, child: child),
      ),
    );
  }
}

class _GlassLayer extends StatelessWidget {
  const _GlassLayer({
    required this.sigma,
    required this.radius,
    required this.child,
  });

  final double sigma;
  final BorderRadius radius;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final content = DecoratedBox(
      decoration: BoxDecoration(
        color: Pal.glass.withValues(alpha: 0.58),
        borderRadius: radius,
        border: Border.all(color: Pal.glassBorder),
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [
            Colors.white.withValues(alpha: 0.055),
            Colors.white.withValues(alpha: 0.012),
            Colors.transparent,
          ],
          stops: const [0, 0.45, 1],
        ),
      ),
      child: Material(type: MaterialType.transparency, child: child),
    );

    if (sigma <= 0) return content;

    return BackdropFilter(
      filter: ImageFilter.blur(sigmaX: sigma, sigmaY: sigma, tileMode: TileMode.clamp),
      child: content,
    );
  }
}

/// En-tête bord à bord : couvre la barre d'état Android, floute le canevas
/// derrière lui et se termine par un bord franc (pas de rayon inférieur).
///
/// Remplace la barre flottante détachée : le contenu (nom du fichier, annuler,
/// zoom, menu) reste identique, seule l'enveloppe change.
class GlassHeader extends StatelessWidget {
  const GlassHeader({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final top = MediaQuery.paddingOf(context).top;

    return ClipRect(
      child: BackdropFilter(
        filter: ImageFilter.blur(sigmaX: 28, sigmaY: 28, tileMode: TileMode.clamp),
        child: Container(
          padding: EdgeInsets.only(top: top),
          decoration: BoxDecoration(
            color: Pal.glass.withValues(alpha: 0.58),
            border: const Border(bottom: BorderSide(color: Pal.glassBorder)),
            gradient: LinearGradient(
              begin: Alignment.topLeft,
              end: Alignment.bottomRight,
              colors: [
                Colors.white.withValues(alpha: 0.06),
                Colors.white.withValues(alpha: 0.015),
                Colors.transparent,
              ],
              stops: const [0, 0.5, 1],
            ),
          ),
          child: Material(type: MaterialType.transparency, child: child),
        ),
      ),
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
                Text(title, style: Theme.of(context).textTheme.titleSmall),
                if (subtitle != null)
                  Padding(
                    padding: const EdgeInsets.only(top: 1),
                    child: Text(
                      subtitle!,
                      style: Theme.of(context).textTheme.bodySmall?.copyWith(fontSize: 11),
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
              onPressed: onClose,
              icon: const Icon(Icons.close, size: 18),
              visualDensity: VisualDensity.compact,
              tooltip: 'Fermer',
            ),
        ],
      ),
    );
  }
}

class SectionTitle extends StatelessWidget {
  const SectionTitle(this.text, {super.key, this.trailing});
  final String text;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.m, Gaps.m, Gaps.xs),
      child: Row(
        children: [
          Expanded(
            child: Text(
              text.toUpperCase(),
              style: Theme.of(context).textTheme.labelSmall?.copyWith(
                    color: Pal.textFaint,
                    letterSpacing: 0.8,
                  ),
            ),
          ),
          ?trailing,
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
    this.active = false,
    this.size = 18,
  });

  final IconData icon;
  final String tooltip;
  final VoidCallback? onPressed;
  final bool active;
  final double size;

  @override
  Widget build(BuildContext context) {
    return IconButton(
      onPressed: onPressed,
      tooltip: tooltip,
      iconSize: size,
      visualDensity: VisualDensity.compact,
      style: IconButton.styleFrom(
        foregroundColor: active ? Pal.accent : Pal.textDim,
        backgroundColor: active ? Pal.accentSoft : Colors.transparent,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.s)),
        minimumSize: const Size(36, 34),
        padding: EdgeInsets.zero,
      ),
      icon: Icon(icon),
    );
  }
}

/// Badge carré d'icône utilisé dans les en-têtes de panneaux.
class PanelIconBadge extends StatelessWidget {
  const PanelIconBadge({
    super.key,
    required this.icon,
    this.size = 30,
    this.iconSize = 16,
  });

  final IconData icon;
  final double size;
  final double iconSize;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        color: Pal.accentSoft,
        borderRadius: BorderRadius.circular(Radii.s),
      ),
      child: Icon(icon, size: iconSize, color: Pal.accent),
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
    this.iconColor = Pal.accent,
    this.margin = const EdgeInsets.all(Gaps.m),
  });

  final IconData icon;
  final String message;
  final Widget? trailing;
  final Color iconColor;
  final EdgeInsetsGeometry margin;

  @override
  Widget build(BuildContext context) {
    return Container(
      margin: margin,
      padding: const EdgeInsets.all(Gaps.m),
      decoration: BoxDecoration(
        color: Pal.surfaceAlt,
        borderRadius: BorderRadius.circular(Radii.m),
        border: Border.all(color: Pal.border),
      ),
      child: Row(
        children: [
          Icon(icon, size: 18, color: iconColor),
          const SizedBox(width: Gaps.m),
          Expanded(
            child: Text(
              message,
              style: const TextStyle(fontSize: 11.5, color: Pal.textDim, height: 1.35),
            ),
          ),
          if (trailing != null) ...[
            const SizedBox(width: Gaps.s),
            trailing!,
          ],
        ],
      ),
    );
  }
}

/// Champ de recherche compact, style commun aux panneaux.
class PanelSearchField extends StatelessWidget {
  const PanelSearchField({super.key, required this.hint, required this.onChanged});

  final String hint;
  final ValueChanged<String> onChanged;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.all(Gaps.m),
      child: TextField(
        onChanged: onChanged,
        style: const TextStyle(fontSize: 12.5),
        decoration: InputDecoration(
          isDense: true,
          hintText: hint,
          hintStyle: const TextStyle(fontSize: 12.5, color: Pal.textFaint),
          prefixIcon: const Icon(Icons.search, size: 17, color: Pal.textFaint),
          filled: true,
          fillColor: Pal.surfaceAlt,
          contentPadding: const EdgeInsets.symmetric(vertical: 10),
          border: OutlineInputBorder(borderRadius: BorderRadius.circular(Radii.s), borderSide: BorderSide.none),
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
    this.labelWidth = 150,
    this.fontSize = 12,
    this.labelColor = Pal.textDim,
    this.valueColor = Pal.text,
  });

  final String label;
  final String value;
  final double labelWidth;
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
            width: labelWidth,
            child: Text(label, style: TextStyle(fontSize: fontSize, color: labelColor)),
          ),
          Expanded(child: Text(value, style: TextStyle(fontSize: fontSize, color: valueColor))),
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
    final modified = defaultValue != null && (value - defaultValue!).abs() > 1e-9;
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          InkWell(
            onDoubleTap: defaultValue == null ? null : () => onChanged(defaultValue!),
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
                thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 6.5),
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
    return InkWell(
      onTap: () => onChanged(!value),
      child: Padding(
        padding: const EdgeInsets.fromLTRB(Gaps.m, 2, Gaps.s, 2),
        child: Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(label, style: Theme.of(context).textTheme.bodyMedium),
                  if (hint != null)
                    Text(hint!, style: Theme.of(context).textTheme.bodySmall?.copyWith(fontSize: 11)),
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
  });

  final String label;
  final List<String> options;
  final String value;
  final ValueChanged<String> onChanged;
  final Map<String, IconData> icons;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(label, style: Theme.of(context).textTheme.bodySmall?.copyWith(color: Pal.textDim)),
          const SizedBox(height: 6),
          ChoicePillWrap(
            options: options,
            value: value,
            icons: icons,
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
    return InkWell(
      onTap: onTap,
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
                  Text(label, style: Theme.of(context).textTheme.bodyMedium),
                  if (subtitle != null)
                    Text(subtitle!, style: Theme.of(context).textTheme.bodySmall?.copyWith(fontSize: 11)),
                ],
              ),
            ),
            Text(
              hex,
              style: const TextStyle(fontSize: 11, color: Pal.textDim, fontFeatures: [FontFeature.tabularFigures()]),
            ),
          ],
        ),
      ),
    );
  }
}

class ActionRow extends StatelessWidget {
  const ActionRow({super.key, required this.label, required this.icon, required this.onTap, this.hint});

  final String label;
  final IconData icon;
  final VoidCallback onTap;
  final String? hint;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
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
                  Text(label, style: Theme.of(context).textTheme.bodyMedium),
                  if (hint != null)
                    Text(hint!, style: Theme.of(context).textTheme.bodySmall?.copyWith(fontSize: 11)),
                ],
              ),
            ),
            const Icon(Icons.chevron_right, size: 16, color: Pal.textFaint),
          ],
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
        style: TextStyle(fontSize: 9, fontWeight: FontWeight.w700, letterSpacing: 0.3, color: color),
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
  const EmptyState({super.key, required this.icon, required this.title, this.message});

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
            Text(title, textAlign: TextAlign.center, style: Theme.of(context).textTheme.titleSmall),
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
    this.applyLabel = 'Appliquer',
    this.applyIcon = Icons.check,
  });

  final VoidCallback onReset;
  final VoidCallback onApply;
  final String applyLabel;
  final IconData applyIcon;

  @override
  Widget build(BuildContext context) {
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
                  label: 'Réinitialiser',
                  icon: Icons.restart_alt,
                  onPressed: onReset,
                ),
              ),
              const SizedBox(width: Gaps.s),
              Expanded(
                flex: 2,
                child: PrimaryButton(
                  label: applyLabel,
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
  const PrimaryButton({super.key, required this.label, required this.onPressed, this.icon, this.expanded = false});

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
        padding: const EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.m),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.m)),
        textStyle: const TextStyle(fontFamily: UiFont.family, fontSize: 13.5, fontWeight: FontWeight.w600),
      ),
    );
    return expanded ? SizedBox(width: double.infinity, child: child) : child;
  }
}

class SecondaryButton extends StatelessWidget {
  const SecondaryButton({super.key, required this.label, required this.onPressed, this.icon});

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
        padding: const EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.m),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.m)),
        textStyle: const TextStyle(fontFamily: UiFont.family, fontSize: 13, fontWeight: FontWeight.w600),
      ),
    );
  }
}

void showToast(BuildContext context, String message) {
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(
      SnackBar(
        content: Text(message),
        duration: const Duration(seconds: 3),
        margin: const EdgeInsets.all(Gaps.m),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.m)),
      ),
    );
}
