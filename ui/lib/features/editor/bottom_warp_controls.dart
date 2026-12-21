import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'bottom_option_controls.dart';
import 'warp_tool_controller.dart';

/// Pilule d'options de l'outil racine **Déformation** : sens de déformation,
/// taille et force du pinceau.
class BottomWarpOptionsControls extends StatelessWidget {
  const BottomWarpOptionsControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    const ownerId = 'tool:warp';
    final controls = toolById('warp')?.options ?? session.activeTool.options;
    final mode = controlById(controls, 'mode');
    return BottomPillLayout(
      children: [
        if (mode != null)
          BottomOptionChoiceButtons(
            session: session,
            ownerId: ownerId,
            control: mode,
          ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: ownerId,
          controlIds: const ['size', 'strength'],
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

  final PixelitySession session;
  final WarpToolController? controller;

  Widget _buttons(BuildContext context) {
    final grid = controller?.isGrid ?? true;
    return BottomPillLayout(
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
              if (controller == null) {
                showToast(context, 'Déformation réinitialisée');
              }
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
