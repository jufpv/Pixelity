import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pill.dart';

/// Bouton standard d'ouverture d'un panneau Photo, affiché seul dans sa
/// propre pilule d'options.
class BottomPhotoPanelButton extends StatelessWidget {
  const BottomPhotoPanelButton({
    super.key,
    required this.controlId,
    required this.panelId,
    required this.icon,
    required this.tooltipKey,
    required this.active,
    required this.onTap,
  });

  final String controlId;
  final String panelId;
  final IconData icon;
  final String tooltipKey;
  final bool active;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final l10n = AppStrings.of(context);
    return KeyedSubtree(
      key: ValueKey('control-action-tool:photo-$controlId'),
      child: SizedBox(
        width: PillButton.width,
        child: PillButton(
          key: ValueKey('rail-panel-$panelId'),
          icon: icon,
          tooltip: l10n.t(tooltipKey),
          active: active,
          onTap: onTap,
        ),
      ),
    );
  }
}
