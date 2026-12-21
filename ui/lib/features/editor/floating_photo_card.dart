import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/floating_card.dart';
import '../../core/l10n.dart';

/// Carte flottante des panneaux Photo (Effets, Styles, Automatique,
/// Réglages) : même composant opaque, déplaçable et refermable que le
/// sélecteur de couleur et le type de pinceau.
class PhotoFloatingCard extends StatelessWidget {
  const PhotoFloatingCard({
    super.key,
    required this.panelId,
    required this.title,
    required this.child,
    this.subtitle,
    this.actions = const [],
    this.onClose,
  });

  /// Identifiant du panneau ('Effets', 'Styles', 'Automatique', 'Réglages').
  final String panelId;

  final String title;
  final String? subtitle;
  final List<Widget> actions;
  final Widget child;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    final sizing = FloatingCardSizing.insetAware(context);
    final panelWidth = sizing.width;
    final maxHeight = sizing.maxHeight;
    // Réserve la hauteur de l'en-tête (titre, sous-titre, actions et croix)
    // pour que le contenu tienne toujours dans la fenêtre, y compris en
    // paysage sur téléphone.
    final bodyHeight = math.max(160.0, math.min(560.0, maxHeight - 72));
    return FloatingCard(
      key: ValueKey('photo-panel-$panelId'),
      title: title,
      subtitle: subtitle,
      actions: actions,
      onClose: onClose,
      width: panelWidth,
      maxHeight: maxHeight,
      dragHandleKey: ValueKey('photo-panel-drag-$panelId'),
      closeButtonKey: ValueKey('photo-panel-close-$panelId'),
      closeTooltip: AppStrings.of(context).t('close'),
      contentPadding: EdgeInsets.zero,
      child: SizedBox(height: bodyHeight, child: child),
    );
  }
}
