import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/floating_card.dart';
import '../../core/floating_window.dart';
import '../../core/l10n.dart';

/// Indique qu'un panneau est hébergé dans un conteneur (panneau Propriétés)
/// au lieu de flotter dans sa propre fenêtre : il remplit alors l'espace
/// disponible sans plafond de hauteur ni carte flottante.
class EmbeddedPanelScope extends InheritedWidget {
  const EmbeddedPanelScope({
    super.key,
    required this.embedded,
    required super.child,
  });

  final bool embedded;

  static bool of(BuildContext context) =>
      context
          .dependOnInheritedWidgetOfExactType<EmbeddedPanelScope>()
          ?.embedded ??
      false;

  @override
  bool updateShouldNotify(EmbeddedPanelScope oldWidget) =>
      embedded != oldWidget.embedded;
}

/// Carte flottante commune des panneaux de l'éditeur (Photo, Texte,
/// Historique, Outils) : même composant opaque, déplaçable et refermable que
/// le sélecteur de couleur et le type de pinceau.
class FloatingPanelCard extends StatelessWidget {
  const FloatingPanelCard({
    super.key,
    required this.panelId,
    required this.title,
    required this.child,
    this.subtitle,
    this.leading,
    this.actions = const [],
    this.onClose,
  });

  /// Identifiant stable du panneau ('Effets', 'Texte', 'Historique', 'Outil'…).
  final String panelId;

  final String title;
  final String? subtitle;
  final Widget? leading;
  final List<Widget> actions;
  final Widget child;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    final embedded = EmbeddedPanelScope.of(context);
    if (embedded) {
      return FloatingCard(
        key: ValueKey('photo-panel-$panelId'),
        title: title,
        subtitle: subtitle,
        leading: leading,
        actions: actions,
        onClose: onClose,
        width: null,
        maxHeight: null,
        embedded: true,
        dragHandleKey: ValueKey('photo-panel-drag-$panelId'),
        closeButtonKey: ValueKey('photo-panel-close-$panelId'),
        closeTooltip: AppStrings.of(context).t('close'),
        contentPadding: EdgeInsets.zero,
        child: child,
      );
    }
    final sizing = FloatingCardSizing.insetAware(context);
    final inWindow = FloatingWindowScope.maybeOf(context) != null;
    final panelWidth = inWindow ? sizing.width : null;
    final maxHeight = sizing.maxHeight;
    // Dans une fenêtre flottante, réserve la hauteur de l'en-tête (titre,
    // sous-titre, actions et croix) pour que le contenu tienne toujours dans
    // la fenêtre, y compris en paysage sur téléphone. Hors fenêtre (panneau
    // isolé), le panneau peut utiliser toute la largeur et la hauteur utiles.
    final available = maxHeight - 72;
    final bodyHeight = inWindow
        ? math.max(160.0, math.min(560.0, available))
        : math.max(160.0, available);
    return FloatingCard(
      key: ValueKey('photo-panel-$panelId'),
      title: title,
      subtitle: subtitle,
      leading: leading,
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
