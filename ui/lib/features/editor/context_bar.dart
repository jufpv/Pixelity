import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';

/// Barre contextuelle : les options de l'outil actif, générées à partir des
/// descripteurs (aucune UI écrite à la main par outil).
class ContextBar extends StatelessWidget {
  const ContextBar({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final tool = session.activeTool;
    final owner = 'tool:${tool.id}';

    return Container(
      height: 56,
      decoration: const BoxDecoration(
        color: Pal.surface,
        border: Border(bottom: BorderSide(color: Pal.border)),
      ),
      child: Row(
        children: [
          const SizedBox(width: Gaps.s),
          Tooltip(
            message: tool.shortcut == null ? tool.name : '${tool.name} (${tool.shortcut})',
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
              decoration: BoxDecoration(
                color: Pal.accentSoft,
                borderRadius: BorderRadius.circular(Radii.s),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(tool.icon, size: 15, color: Pal.accent),
                  const SizedBox(width: 6),
                  ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 120),
                    child: Text(
                      tool.name,
                      style: const TextStyle(fontSize: 11.5, fontWeight: FontWeight.w600),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(width: Gaps.s),
          const SizedBox(height: 26, child: VerticalDivider(color: Pal.border, width: 12)),
          Expanded(
            child: ListView.separated(
              scrollDirection: Axis.horizontal,
              padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: 4),
              itemCount: tool.options.length,
              separatorBuilder: (_, _) => const SizedBox(width: Gaps.m),
              itemBuilder: (context, i) {
                final control = tool.options[i];
                return _ControlItem(control: control, session: session, owner: owner);
              },
            ),
          ),
          if (tool.options.isNotEmpty) ...[
            const SizedBox(height: 26, child: VerticalDivider(color: Pal.border, width: 12)),
            IconButton(
              tooltip: 'Réinitialiser les options',
              onPressed: () => session.resetOwner(owner),
              icon: const Icon(Icons.restart_alt, size: 16),
              visualDensity: VisualDensity.compact,
            ),
          ],
          const SizedBox(width: Gaps.xs),
        ],
      ),
    );
  }
}

class _ControlItem extends StatelessWidget {
  const _ControlItem({required this.control, required this.session, required this.owner});

  final ControlSpec control;
  final ImaginSession session;
  final String owner;

  @override
  Widget build(BuildContext context) {
    switch (control.kind) {
      case ControlKind.slider:
        final value = session.numberValue(owner, control).toDouble();
        return SizedBox(
          width: 150,
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              Row(
                children: [
                  Expanded(
                    child: Text(
                      control.label,
                      style: const TextStyle(fontSize: 10.5, color: Pal.textDim),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  Text(
                    control.format(value),
                    style: const TextStyle(
                      fontSize: 10.5,
                      color: Pal.text,
                      fontFeatures: [FontFeature.tabularFigures()],
                    ),
                  ),
                ],
              ),
              SizedBox(
                height: 22,
                child: SliderTheme(
                  data: SliderTheme.of(context).copyWith(
                    trackHeight: 2,
                    thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 5),
                    overlayShape: const RoundSliderOverlayShape(overlayRadius: 12),
                  ),
                  child: Slider(
                    value: value.clamp(control.min, control.max),
                    min: control.min,
                    max: control.max,
                    divisions: ((control.max - control.min) / control.step).round().clamp(1, 100000),
                    onChanged: (v) => session.setNumber(owner, control.id, v),
                  ),
                ),
              ),
            ],
          ),
        );

      case ControlKind.choice:
        final value = session.choiceValue(owner, control);
        return PopupMenuButton<String>(
          tooltip: control.label,
          onSelected: (v) => session.setChoice(owner, control.id, v),
          color: Pal.surfaceHigh,
          itemBuilder: (_) => [
            for (final o in control.options)
              PopupMenuItem(
                value: o,
                height: 34,
                child: Row(
                  children: [
                    Icon(
                      o == value ? Icons.check : Icons.circle,
                      size: o == value ? 15 : 5,
                      color: o == value ? Pal.accent : Pal.textFaint,
                    ),
                    const SizedBox(width: 8),
                    Text(o, style: const TextStyle(fontSize: 12)),
                  ],
                ),
              ),
          ],
          child: Container(
            padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 6),
            decoration: BoxDecoration(
              color: Pal.surfaceAlt,
              borderRadius: BorderRadius.circular(Radii.s),
              border: Border.all(color: Pal.border),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 110),
                  child: Text(
                    '${control.label} · $value',
                    style: const TextStyle(fontSize: 11, color: Pal.text),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
                const SizedBox(width: 3),
                const Icon(Icons.expand_more, size: 13, color: Pal.textFaint),
              ],
            ),
          ),
        );

      case ControlKind.toggle:
        final on = session.numberValue(owner, control) > 0;
        return InkWell(
          onTap: () => session.setNumber(owner, control.id, on ? 0 : 1),
          borderRadius: BorderRadius.circular(Radii.s),
          child: Container(
            padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 7),
            decoration: BoxDecoration(
              color: on ? Pal.accentSoft : Pal.surfaceAlt,
              borderRadius: BorderRadius.circular(Radii.s),
              border: Border.all(color: on ? Pal.accent : Pal.border),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(on ? Icons.check_circle : Icons.circle_outlined, size: 13, color: on ? Pal.accent : Pal.textFaint),
                const SizedBox(width: 5),
                Text(
                  control.label,
                  style: TextStyle(fontSize: 11, color: on ? Pal.text : Pal.textDim),
                ),
              ],
            ),
          ),
        );

      case ControlKind.color:
        final argb = session.numberValue(owner, control).toInt();
        return Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Text('Couleur', style: TextStyle(fontSize: 10.5, color: Pal.textDim)),
            const SizedBox(width: 6),
            Container(
              width: 24,
              height: 24,
              decoration: BoxDecoration(
                color: Color(argb),
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: Pal.border),
              ),
            ),
          ],
        );

      case ControlKind.action:
        return TextButton(
          onPressed: () => _showActionHint(context, control),
          style: TextButton.styleFrom(
            foregroundColor: Pal.accent,
            visualDensity: VisualDensity.compact,
            textStyle: const TextStyle(fontFamily: UiFont.family, fontSize: 11, fontWeight: FontWeight.w600),
          ),
          child: Text(control.label),
        );

      case ControlKind.info:
        return Text(control.label, style: const TextStyle(fontSize: 11, color: Pal.textDim));
    }
  }

  void _showActionHint(BuildContext context, ControlSpec control) {
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(
        SnackBar(
          content: Text('${control.label} — action branchée en M2 sur le cœur Rust'),
          duration: const Duration(seconds: 2),
          behavior: SnackBarBehavior.floating,
          margin: const EdgeInsets.all(Gaps.m),
        ),
      );
  }
}
