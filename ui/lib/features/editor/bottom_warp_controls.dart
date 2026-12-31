import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pill.dart';
import '../../core/theme.dart';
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

/// Vert du bouton de validation de la déformation.
const Color warpValidateButtonColor = Color(0xFF2ECC71);

/// Rouge du bouton de réinitialisation de la déformation.
const Color warpResetButtonColor = Color(0xFFE5484D);

/// Bascule de mode de la **Déformation** : grille (4 coins + centre) ou
/// pinceau. Affichée tout en haut du panneau Propriétés.
class BottomWarpModeControls extends StatelessWidget {
  const BottomWarpModeControls({
    super.key,
    required this.session,
    this.controller,
  });

  final PixelitySession session;
  final WarpToolController? controller;

  Widget _buttons() {
    final grid = controller?.isGrid ?? true;
    return Row(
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
        const SizedBox(width: 6),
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
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final current = controller;
    if (current == null) return _buttons();
    return ListenableBuilder(
      listenable: current,
      builder: (context, _) => _buttons(),
    );
  }
}

/// Commandes de validation de la **Déformation** : ligne inférieure avec
/// réinitialisation (rouge) et validation (vert) côte à côte.
class BottomWarpActionsControls extends StatelessWidget {
  const BottomWarpActionsControls({
    super.key,
    required this.session,
    this.controller,
  });

  final PixelitySession session;
  final WarpToolController? controller;

  @override
  Widget build(BuildContext context) {
    final strings = AppStrings.of(context);
    return Row(
      children: [
        Expanded(
          child: _WarpActionButton(
            buttonKey: const ValueKey('warp-reset-button'),
            label: strings.t('reset'),
            icon: Icons.restart_alt,
            backgroundColor: warpResetButtonColor,
            foregroundColor: Colors.white,
            onPressed: () {
              session.cancelLayerWarp();
              controller?.requestGridReset();
              if (controller == null) {
                showToast(context, 'Déformation réinitialisée');
              }
            },
          ),
        ),
        const SizedBox(width: 8),
        Expanded(
          child: _WarpActionButton(
            buttonKey: const ValueKey('warp-validate-button'),
            label: strings.t('penValidate'),
            icon: Icons.check,
            backgroundColor: warpValidateButtonColor,
            foregroundColor: const Color(0xFF06281B),
            onPressed: () {
              session.commitLayerWarp();
              controller?.requestGridReset();
              if (controller == null) {
                showToast(context, 'Déformation validée');
              }
            },
          ),
        ),
      ],
    );
  }
}

class _WarpActionButton extends StatelessWidget {
  const _WarpActionButton({
    required this.buttonKey,
    required this.label,
    required this.icon,
    required this.backgroundColor,
    required this.foregroundColor,
    required this.onPressed,
  });

  final Key buttonKey;
  final String label;
  final IconData icon;
  final Color backgroundColor;
  final Color foregroundColor;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: 40,
      child: FilledButton(
        key: buttonKey,
        onPressed: onPressed,
        style: FilledButton.styleFrom(
          backgroundColor: backgroundColor,
          foregroundColor: foregroundColor,
          padding: const EdgeInsets.symmetric(horizontal: 6),
          minimumSize: const Size(0, 40),
          tapTargetSize: MaterialTapTargetSize.shrinkWrap,
          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
          textStyle: const TextStyle(
            fontFamily: UiFont.family,
            fontSize: 12,
            fontWeight: FontWeight.w600,
          ),
        ),
        child: Row(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Icon(icon, size: 16),
            const SizedBox(width: 4),
            Flexible(
              child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis),
            ),
          ],
        ),
      ),
    );
  }
}
