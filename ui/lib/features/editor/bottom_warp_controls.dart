import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'bottom_option_controls.dart';
import 'warp_tool_controller.dart';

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

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    // La Déformation vit désormais dans Disposition (mode Déformation) ; on
    // conserve le propriétaire historique `tool:warp` pour les appels
    // programmatiques hérités.
    final ownerId = session.activeToolId == 'warp'
        ? 'tool:warp'
        : 'tool:arrange';
    final toolId = ownerId.substring('tool:'.length);
    final controls = toolById(toolId)?.options ?? session.activeTool.options;
    final mode = controlById(
      controls,
      ownerId == 'tool:arrange' ? 'warpMode' : 'mode',
    );
    return BottomPillLayout(
      children: [
        if (mode != null)
          BottomOptionChoiceButtons(
            session: session,
            ownerId: ownerId,
            control: mode,
            icons: _warpModeIcons,
          ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: ownerId,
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
