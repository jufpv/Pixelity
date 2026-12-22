import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pill.dart';
import '../../domain/catalog.dart' as catalog;
import 'bottom_pill_layout.dart';
import 'panels/category_icons.dart';

/// Options principales de l'outil **Photo** : les boutons Effets, Styles et
/// Automatique. Le bouton Réglages vit en tête de la pilule des réglages
/// directs, juste en dessous.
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
      ],
    );
  }
}

/// Raccourcis des réglages (Exposition → Super résolution) directement dans
/// les options de l'outil Photo. Chaque bouton ouvre le détail du réglage
/// correspondant dans la fenêtre Réglages.
class BottomPhotoAdjustmentsControls extends StatelessWidget {
  const BottomPhotoAdjustmentsControls({
    super.key,
    this.onAdjustment,
    this.activeAdjustmentId,
    this.onPanel,
    this.activePanels = const {},
  });

  final ValueChanged<String>? onAdjustment;
  final String? activeAdjustmentId;
  final ValueChanged<String>? onPanel;
  final Set<String> activePanels;

  @override
  Widget build(BuildContext context) {
    final l10n = AppStrings.of(context);
    return BottomPillLayout(
      children: [
        KeyedSubtree(
          key: const ValueKey('control-action-tool:photo-settings'),
          child: SizedBox(
            width: PillButton.width,
            child: PillButton(
              key: const ValueKey('rail-panel-Réglages'),
              icon: Icons.tune,
              tooltip: l10n.t('settings'),
              active: activePanels.contains('Réglages'),
              onTap: onPanel == null ? null : () => onPanel!('Réglages'),
            ),
          ),
        ),
        for (final spec in catalog.adjustments)
          SizedBox(
            width: PillButton.width,
            child: PillButton(
              key: ValueKey('photo-adjustment-${spec.id}'),
              icon: adjustmentIcon(spec),
              tooltip: spec.name,
              active: activeAdjustmentId == spec.id,
              onTap: onAdjustment == null ? null : () => onAdjustment!(spec.id),
            ),
          ),
      ],
    );
  }
}
