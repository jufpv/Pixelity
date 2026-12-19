import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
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
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            for (final control in controls)
              SizedBox(
                width: 40,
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
