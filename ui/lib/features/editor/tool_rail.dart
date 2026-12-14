import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/models.dart';
import '../../domain/session.dart';

class ToolRail extends StatelessWidget {
  const ToolRail({super.key, required this.session, this.onPickColor});

  final ImaginSession session;
  final VoidCallback? onPickColor;

  @override
  Widget build(BuildContext context) {
    final groups = <String, List<ToolSpec>>{};
    for (final tool in catalog.tools) {
      groups.putIfAbsent(tool.group, () => []).add(tool);
    }

    return Container(
      width: 52,
      decoration: const BoxDecoration(
        color: Pal.surface,
        border: Border(right: BorderSide(color: Pal.border)),
      ),
      child: Column(
        children: [
          Expanded(
            child: ListView(
              padding: const EdgeInsets.symmetric(vertical: Gaps.s),
              children: [
                for (final entry in groups.entries) ...[
                  for (final tool in entry.value)
                    _ToolButton(
                      tool: tool,
                      active: session.activeToolId == tool.id,
                      onTap: () => session.selectTool(tool.id),
                    ),
                  if (entry.key != groups.keys.last)
                    const Padding(
                      padding: EdgeInsets.symmetric(horizontal: 14, vertical: 4),
                      child: Divider(height: 1),
                    ),
                ],
              ],
            ),
          ),
          const Divider(height: 1),
          Padding(
            padding: const EdgeInsets.symmetric(vertical: Gaps.s),
            child: Column(
              children: [
                _ColorChip(color: const Color(0xFFF2E6D8), onTap: onPickColor),
                const SizedBox(height: 4),
                _ColorChip(color: const Color(0xFF1A1C24), onTap: onPickColor, outlined: true),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _ToolButton extends StatelessWidget {
  const _ToolButton({required this.tool, required this.active, required this.onTap});

  final ToolSpec tool;
  final bool active;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tool.shortcut == null ? tool.name : '${tool.name}  ·  ${tool.shortcut}',
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 1, horizontal: 6),
        child: Material(
          color: active ? Pal.accentSoft : Colors.transparent,
          borderRadius: BorderRadius.circular(Radii.s),
          child: InkWell(
            onTap: onTap,
            borderRadius: BorderRadius.circular(Radii.s),
            child: SizedBox(
              height: 38,
              child: Icon(
                tool.icon,
                size: 19,
                color: active ? Pal.accent : Pal.textDim,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _ColorChip extends StatelessWidget {
  const _ColorChip({required this.color, this.onTap, this.outlined = false});

  final Color color;
  final VoidCallback? onTap;
  final bool outlined;

  @override
  Widget build(BuildContext context) {
    return GestureDetector(
      onTap: onTap,
      child: Container(
        width: 24,
        height: 24,
        decoration: BoxDecoration(
          color: color,
          shape: BoxShape.circle,
          border: Border.all(color: outlined ? Pal.border : Colors.white24, width: 1.5),
        ),
      ),
    );
  }
}
