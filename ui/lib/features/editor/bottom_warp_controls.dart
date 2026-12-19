import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'warp_tool_controller.dart';

const String _warpOwnerId = 'tool:warp';

ControlSpec? _warpOption(List<ControlSpec> options, String id) {
  for (final option in options) {
    if (option.id == id) return option;
  }
  return null;
}

const Map<String, IconData> _warpModeIcons = {
  'Pousser': Icons.arrow_forward,
  'Tirer': Icons.arrow_back,
  'Contracter': Icons.unfold_less,
  'Expanser': Icons.unfold_more,
  'Tourner': Icons.rotate_right,
};

const Map<String, IconData> _warpSliderIcons = {
  'size': Icons.line_weight,
  'strength': Icons.water_drop_outlined,
};

/// Pilule de la **Déformation par pinceau** : conservée en second mode avec
/// tous les réglages historiques convertis en boutons de pilule (taille,
/// force, sens de déformation).
class BottomWarpOptionsControls extends StatelessWidget {
  const BottomWarpOptionsControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final controls =
        toolById('warp')?.options ?? session.activeTool.options;
    final mode = _warpOption(controls, 'mode');
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        if (mode != null)
          ListenableBuilder(
            listenable: session,
            builder: (context, _) {
              final value = session.choiceValue(_warpOwnerId, mode);
              return Column(
                key: const ValueKey('control-choice-tool:warp-mode'),
                mainAxisSize: MainAxisSize.min,
                children: [
                  for (final option in mode.options)
                    SizedBox(
                      width: PillButton.width,
                      child: PillButton(
                        key: ValueKey(
                          'control-option-tool:warp-mode-$option',
                        ),
                        icon: mode.optionIcons[option] ??
                            _warpModeIcons[option] ??
                            Icons.circle_outlined,
                        tooltip: option,
                        active: option == value,
                        onTap: () =>
                            session.setChoice(_warpOwnerId, mode.id, option),
                      ),
                    ),
                ],
              );
            },
          ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: _warpOwnerId,
          controlIds: const ['size', 'strength'],
          icons: _warpSliderIcons,
          keyPrefix: 'warp',
        ),
      ],
    );
  }
}

/// Pilule de commande de la **Déformation** : bascule Grille / Pinceau,
/// réinitialisation et validation de la grille.
class BottomWarpActionsControls extends StatelessWidget {
  const BottomWarpActionsControls({
    super.key,
    required this.session,
    this.controller,
  });

  final ImaginSession session;
  final WarpToolController? controller;

  Widget _buttons(BuildContext context) {
    final grid = controller?.isGrid ?? true;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: const ValueKey('warp-mode-grid'),
            icon: Icons.grid_on,
            tooltip: 'Déformation par grille (4 coins + centre)',
            active: grid,
            onTap: () {
              if (grid) return;
              session.commitLayerWarp();
              controller?.setMode(WarpToolMode.grid);
            },
          ),
        ),
        SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: const ValueKey('warp-mode-brush'),
            icon: Icons.brush,
            tooltip: 'Déformation par pinceau',
            active: !grid,
            onTap: () {
              if (!grid) return;
              session.commitLayerWarp();
              controller?.setMode(WarpToolMode.brush);
            },
          ),
        ),
        SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: const ValueKey('warp-reset-button'),
            icon: Icons.restart_alt,
            tooltip: 'Réinitialiser la déformation',
            active: false,
            onTap: () {
              session.cancelLayerWarp();
              controller?.requestGridReset();
              if (controller == null) showToast(context, 'Déformation réinitialisée');
            },
          ),
        ),
        SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: const ValueKey('warp-validate-button'),
            icon: Icons.check,
            tooltip: 'Valider la déformation',
            active: false,
            onTap: () {
              session.commitLayerWarp();
              controller?.requestGridReset();
              if (controller == null) showToast(context, 'Déformation validée');
            },
          ),
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final current = controller;
    if (current == null) return _buttons(context);
    return ListenableBuilder(
      listenable: current,
      builder: (context, _) => _buttons(context),
    );
  }
}
