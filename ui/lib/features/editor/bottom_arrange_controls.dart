import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'tool_choice_switch.dart';
import 'warp_tool_controller.dart';

const String _arrangeOwnerId = 'tool:arrange';

/// Interrupteur segmenté en tête de l'outil Disposition : fonctionnement
/// classique (déplacement, alignement, transformations) ou mode Déformation
/// par grille manipulable directement sur le canevas.
class BottomArrangeModeSwitch extends StatelessWidget {
  const BottomArrangeModeSwitch({
    super.key,
    required this.session,
    this.controller,
  });

  final PixelitySession session;
  final WarpToolController? controller;

  @override
  Widget build(BuildContext context) {
    final controls = toolById('arrange')?.options ?? session.activeTool.options;
    final modeControl = controlById(controls, 'mode');
    String currentMode() {
      if (modeControl == null) return 'Classique';
      final value = session.choiceValue(_arrangeOwnerId, modeControl);
      return value.isEmpty ? modeControl.defaultChoice : value;
    }

    return ToolChoiceSwitch(
      session: session,
      ownerId: _arrangeOwnerId,
      controlId: 'mode',
      switchKey: const ValueKey('arrange-mode-switch'),
      optionKeyPrefix: 'arrange-mode-',
      fallbackOptions: const ['Classique', 'Déformation'],
      fallbackChoice: 'Classique',
      onChanged: (value) {
        if (currentMode() == value) return;
        if (value == 'Classique') {
          session.commitLayerWarp();
        }
        session.setChoice(_arrangeOwnerId, 'mode', value);
        controller?.setMode(WarpToolMode.grid);
      },
    );
  }
}

/// Actions de l'outil Disposition dans la pilule du bas : boutons standard
/// de pilule, en icônes seules, sans séparateurs verticaux.
class BottomArrangeControls extends StatelessWidget {
  const BottomArrangeControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final controls =
            toolById('arrange')?.options ?? session.activeTool.options;
        return BottomPillLayout(
          children: [
            for (final control in controls)
              if (control.kind == ControlKind.action)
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
