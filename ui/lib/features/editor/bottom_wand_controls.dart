import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'bottom_option_controls.dart';

const String _wandOwnerId = 'tool:wand';

const Map<String, IconData> _wandSliderIcons = {
  'tolerance': Icons.tune,
  'smoothness': Icons.blur_on,
  'feather': Icons.blur_circular,
  'growRadius': Icons.open_in_full,
};

const Map<String, IconData> _wandToggleIcons = {
  'contiguous': Icons.join_inner,
  'sampleAll': Icons.layers_outlined,
};

const Map<String, IconData> _wandModeIcons = {
  'Nouveau': Icons.drag_handle,
  'Ajouter': Icons.add,
  'Soustraire': Icons.remove,
  'Intersection': Icons.join_inner,
};

const Map<String, IconData> _wandActionIcons = {
  'invert': Icons.swap_horiz,
  'grow': Icons.open_in_full,
  'shrink': Icons.close_fullscreen,
  'featherSelection': Icons.blur_on,
  'mask': Icons.masks_outlined,
  'clearSelection': Icons.deselect,
};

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
          icons: _wandSliderIcons,
          keyPrefix: 'wand',
        ),
        BottomOptionToggleButtons(
          session: session,
          ownerId: _wandOwnerId,
          controlIds: const ['contiguous'],
          icons: _wandToggleIcons,
        ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: _wandOwnerId,
          controlIds: const ['smoothness'],
          icons: _wandSliderIcons,
          keyPrefix: 'wand',
        ),
        BottomOptionToggleButtons(
          session: session,
          ownerId: _wandOwnerId,
          controlIds: const ['sampleAll'],
          icons: _wandToggleIcons,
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
            icons: _wandModeIcons,
          ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: _wandOwnerId,
          controlIds: const ['feather', 'growRadius'],
          icons: _wandSliderIcons,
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
                    icon: _wandActionIcons[id] ?? Icons.play_circle_outline,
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
