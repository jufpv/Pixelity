import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'bottom_option_controls.dart';

const String _wandOwnerId = 'tool:wand';

List<ControlSpec> _wandControls(PixelitySession session) =>
    toolById('wand')?.options ?? session.activeTool.options;

/// Première pilule de **Sélection par couleur** : tolérance, contiguïté,
/// adoucissement et échantillonnage de tous les calques.
class BottomWandControls extends StatelessWidget {
  const BottomWandControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return BottomPillLayout(
      children: [
        BottomOptionSliderButtons(
          session: session,
          ownerId: _wandOwnerId,
          controlIds: const ['tolerance'],
          keyPrefix: 'wand',
        ),
        BottomOptionToggleButtons(
          session: session,
          ownerId: _wandOwnerId,
          controlIds: const ['contiguous'],
        ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: _wandOwnerId,
          controlIds: const ['smoothness'],
          keyPrefix: 'wand',
        ),
        BottomOptionToggleButtons(
          session: session,
          ownerId: _wandOwnerId,
          controlIds: const ['sampleAll'],
        ),
      ],
    );
  }
}

/// Deuxième pilule de **Sélection par couleur** : mode de sélection puis
/// contour progressif et rayon de modification.
class BottomWandModeControls extends StatelessWidget {
  const BottomWandModeControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    final mode = controlById(_wandControls(session), 'mode');
    return BottomPillLayout(
      children: [
        if (mode != null)
          BottomOptionChoiceButtons(
            session: session,
            ownerId: _wandOwnerId,
            control: mode,
          ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: _wandOwnerId,
          controlIds: const ['feather', 'growRadius'],
          keyPrefix: 'wand',
        ),
      ],
    );
  }
}

/// Troisième pilule de **Sélection par couleur** : actions de modification de
/// la sélection active.
class BottomWandActionControls extends StatelessWidget {
  const BottomWandActionControls({super.key, required this.session});

  final PixelitySession session;

  static const List<String> _actionIds = [
    'invert',
    'grow',
    'shrink',
    'featherSelection',
    'mask',
    'clearSelection',
  ];

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final controls = _wandControls(session);
        return BottomPillLayout(
          children: [
            for (final id in _actionIds)
              if (controlById(controls, id) case final control?)
                SizedBox(
                  width: PillButton.width,
                  child: PillButton(
                    key: ValueKey('control-action-tool:wand-$id'),
                    icon: control.icon ?? Icons.play_circle_outline,
                    tooltip: control.label,
                    active: false,
                    onTap: () {
                      session.runToolAction(_wandOwnerId, id);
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
