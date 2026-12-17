import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';

/// Contrôles de l'outil Sélection dans la pilule du bas : modes (=, +, -) et
/// actions contextuelles en boutons standard de pilule, icônes seules.
class BottomSelectControls extends StatelessWidget {
  const BottomSelectControls({super.key, required this.session});

  final ImaginSession session;

  static const String _ownerId = 'tool:$selectToolId';

  static const List<String> _actionIds = ['invert', 'clearSelection'];

  static const Map<String, IconData> _actionIcons = {
    'invert': Icons.swap_horiz,
    'clearSelection': Icons.deselect,
  };

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final controls =
            toolById(selectToolId)?.options ?? session.activeTool.options;
        final byId = <String, ControlSpec>{for (final c in controls) c.id: c};
        final mode = byId['mode'];
        final actions = <ControlSpec>[
          for (final id in _actionIds)
            if (byId[id] != null) byId[id]!,
        ];
        final modeValue = mode == null
            ? ''
            : session.choiceValue(_ownerId, mode);

        return Row(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            if (mode != null)
              Row(
                key: const ValueKey('control-choice-tool:select-mode'),
                mainAxisSize: MainAxisSize.min,
                children: [
                  for (final option in mode.options)
                    SizedBox(
                      width: 40,
                      child: PillButton(
                        key: ValueKey(
                          'control-option-$_ownerId-${mode.id}-$option',
                        ),
                        icon: mode.optionIcons[option] ?? Icons.circle_outlined,
                        tooltip: option,
                        active: option == modeValue,
                        onTap: () =>
                            session.setChoice(_ownerId, mode.id, option),
                      ),
                    ),
                ],
              ),
            for (final spec in actions)
              SizedBox(
                width: 40,
                child: PillButton(
                  key: ValueKey('control-action-$_ownerId-${spec.id}'),
                  icon: _actionIcons[spec.id] ?? Icons.play_circle_outline,
                  tooltip: spec.label,
                  active: false,
                  onTap: session.hasSelection
                      ? () {
                          session.runToolAction(_ownerId, spec.id);
                          showToast(context, spec.label);
                        }
                      : null,
                ),
              ),
          ],
        );
      },
    );
  }
}
