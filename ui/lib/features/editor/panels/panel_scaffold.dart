import 'package:material_ui/material_ui.dart';

import '../floating_panel_card.dart';

/// Cadre commun des panneaux de l'éditeur : carte flottante opaque avec
/// en-tête déplaçable (titre, sous-titre, actions et fermeture).
class PanelScaffold extends StatelessWidget {
  const PanelScaffold({
    super.key,
    required this.title,
    required this.child,
    this.panelId,
    this.subtitle,
    this.leading,
    this.actions = const [],
    this.onClose,
    this.topBanner,
  });

  final String title;
  final String? subtitle;
  final Widget? leading;
  final List<Widget> actions;
  final VoidCallback? onClose;
  final String? panelId;
  final Widget? topBanner;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final body = topBanner == null
        ? child
        : Column(
            children: [
              topBanner!,
              Expanded(child: child),
            ],
          );
    return FloatingPanelCard(
      panelId: panelId ?? title,
      title: title,
      subtitle: subtitle,
      leading: leading,
      actions: actions,
      onClose: onClose,
      child: body,
    );
  }
}
