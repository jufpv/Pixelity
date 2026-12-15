import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/selection_frame_icon.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/session.dart';

/// Actions de l'outil Disposition dans la pilule du bas : boutons standard
/// de pilule, en icônes seules, sans séparateurs verticaux.
class BottomArrangeControls extends StatelessWidget {
  const BottomArrangeControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final controls =
            toolById('arrange')?.options ?? session.activeTool.options;
        final selectionActive =
            session.numberValue('tool:arrange', arrangeSelectionModeControl) >
            0;
        return Row(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            SizedBox(
              width: 46,
              child: PillButton(
                key: const ValueKey('arrange-selection-toggle'),
                icon: Icons.crop_square,
                iconBuilder: (color) => SelectionFrameIcon(
                  key: const ValueKey('arrange-selection-icon'),
                  size: 18,
                  color: color,
                ),
                tooltip: arrangeSelectionModeControl.label,
                active: selectionActive,
                onTap: () => session.setNumber(
                  'tool:arrange',
                  arrangeSelectionModeControl.id,
                  selectionActive ? 0 : 1,
                ),
              ),
            ),
            for (final control in controls)
              SizedBox(
                width: 46,
                child: PillButton(
                  key: ValueKey('control-action-tool:arrange-${control.id}'),
                  icon: control.icon ?? Icons.play_circle_outline,
                  tooltip: control.label,
                  active: false,
                  onTap: () {
                    session.runToolAction('tool:arrange', control.id);
                    showToast(context, control.label);
                  },
                ),
              ),
          ],
        );
      },
    );
  }
}
