import 'package:material_ui/material_ui.dart';

import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_tool_controls.dart';

/// Contrôles compacts de l'outil de sélection unifié (`select`) dans la
/// pastille horizontale du bas : forme et mode, réglages, puis actions sur la
/// sélection active.
class BottomSelectControls extends StatelessWidget {
  const BottomSelectControls({super.key, required this.session});

  final ImaginSession session;

  static const String _ownerId = 'tool:$selectToolId';

  static const Set<String> _shapeModeIds = {'shape', 'mode'};
  static const Set<String> _settingIds = {
    'feather',
    'antialias',
    'smooth',
    'growRadius',
  };
  static const List<String> _actionIds = [
    'invert',
    'grow',
    'shrink',
    'featherSelection',
    'mask',
    'clearSelection',
  ];

  static const Map<String, IconData> _actionIcons = {
    'invert': Icons.swap_horiz,
    'grow': Icons.add_circle_outline,
    'shrink': Icons.remove_circle_outline,
    'featherSelection': Icons.blur_on,
    'mask': Icons.visibility_off_outlined,
    'clearSelection': Icons.deselect,
  };

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final controls =
            toolById(selectToolId)?.options ?? session.activeTool.options;
        final shapeMode = controls
            .where((c) => _shapeModeIds.contains(c.id))
            .toList(growable: false);
        final settings = controls
            .where((c) => _settingIds.contains(c.id))
            .toList(growable: false);
        final byId = <String, ControlSpec>{for (final c in controls) c.id: c};
        final actions = <ControlSpec>[
          for (final id in _actionIds)
            if (byId[id] != null) byId[id]!,
        ];

        final children = <Widget>[];
        if (shapeMode.isNotEmpty) {
          children.add(
            BottomControlList(
              session: session,
              ownerId: _ownerId,
              controls: shapeMode,
            ),
          );
        }
        if (settings.isNotEmpty) {
          if (children.isNotEmpty) children.add(const BottomControlDivider());
          children.add(
            BottomControlList(
              session: session,
              ownerId: _ownerId,
              controls: settings,
            ),
          );
        }
        if (actions.isNotEmpty) {
          if (children.isNotEmpty) children.add(const BottomControlDivider());
          for (final spec in actions) {
            children.add(
              BottomActionControl(
                key: ValueKey('control-action-$_ownerId-${spec.id}'),
                label: spec.label,
                icon: _actionIcons[spec.id] ?? Icons.play_circle_outline,
                enabled: session.hasSelection,
                onTap: () {
                  session.runToolAction(_ownerId, spec.id);
                  showToast(context, spec.label);
                },
              ),
            );
          }
        }

        return Row(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: children,
        );
      },
    );
  }
}
