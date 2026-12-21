import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pill.dart';
import 'bottom_pill_layout.dart';

/// Options de l'outil **Photo** : les boutons Effets, Styles, Automatique et
/// Réglages, auparavant affichés directement dans la pilule du rail.
class BottomPhotoOptionsControls extends StatelessWidget {
  const BottomPhotoOptionsControls({
    super.key,
    this.onEffects,
    this.onPanel,
    this.activePanels = const {},
  });

  final VoidCallback? onEffects;
  final ValueChanged<String>? onPanel;
  final Set<String> activePanels;

  @override
  Widget build(BuildContext context) {
    final l10n = AppStrings.of(context);
    Widget action({
      required String controlId,
      required String panelId,
      required IconData icon,
      required String tooltip,
      required VoidCallback? onTap,
    }) {
      return KeyedSubtree(
        key: ValueKey('control-action-tool:photo-$controlId'),
        child: SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: ValueKey('rail-panel-$panelId'),
            icon: icon,
            tooltip: tooltip,
            active: activePanels.contains(panelId),
            onTap: onTap,
          ),
        ),
      );
    }

    return BottomPillLayout(
      children: [
        action(
          controlId: 'effects',
          panelId: 'Effets',
          icon: Icons.auto_awesome,
          tooltip: l10n.t('effects'),
          onTap: onEffects,
        ),
        action(
          controlId: 'styles',
          panelId: 'Styles',
          icon: Icons.auto_awesome,
          tooltip: l10n.t('moreStyles'),
          onTap: onPanel == null ? null : () => onPanel!('Styles'),
        ),
        action(
          controlId: 'automatic',
          panelId: 'Automatique',
          icon: Icons.auto_fix_high,
          tooltip: l10n.t('moreAuto'),
          onTap: onPanel == null ? null : () => onPanel!('Automatique'),
        ),
        action(
          controlId: 'settings',
          panelId: 'Réglages',
          icon: Icons.tune,
          tooltip: l10n.t('settings'),
          onTap: onPanel == null ? null : () => onPanel!('Réglages'),
        ),
      ],
    );
  }
}
