import 'package:material_ui/material_ui.dart';

import '../../../core/widgets.dart';
import '../floating_photo_card.dart';

/// Cadre commun des panneaux de l'éditeur : en-tête latéral standard ou carte
/// flottante opaque pour les panneaux Photo.
class PanelScaffold extends StatelessWidget {
  const PanelScaffold({
    super.key,
    required this.title,
    required this.child,
    this.subtitle,
    this.leading,
    this.actions = const [],
    this.onClose,
    this.floating = false,
    this.floatingPanelId,
    this.topBanner,
  });

  final String title;
  final String? subtitle;
  final Widget? leading;
  final List<Widget> actions;
  final VoidCallback? onClose;
  final bool floating;
  final String? floatingPanelId;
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
    if (floating) {
      return PhotoFloatingCard(
        panelId: floatingPanelId ?? title,
        title: title,
        subtitle: subtitle,
        actions: actions,
        onClose: onClose,
        child: body,
      );
    }
    return Column(
      children: [
        PanelHeader(
          leading: leading,
          title: title,
          subtitle: subtitle,
          onClose: onClose,
          actions: actions,
        ),
        ?topBanner,
        const Divider(height: 1),
        Expanded(child: child),
      ],
    );
  }
}
