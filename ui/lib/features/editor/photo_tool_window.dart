import 'package:material_ui/material_ui.dart';

import '../../core/floating_panel_transition.dart';
import '../../core/floating_window.dart';
import '../../domain/session.dart';
import 'panels/adjustments_panel.dart';
import 'panels/auto_actions_panel.dart';
import 'panels/effects_panel.dart';
import 'panels/style_panel.dart';

/// Panneaux Photo hébergés dans la même fenêtre flottante que le sélecteur de
/// couleur et le type de pinceau : carte opaque centrée, déplaçable, avec
/// transition d'ouverture et de fermeture.
class PhotoToolWindow extends StatefulWidget {
  const PhotoToolWindow({
    super.key,
    required this.panelId,
    required this.session,
    required this.onClosed,
  });

  /// Identifiant du panneau : `Effets`, `Styles`, `Automatique` ou `Réglages`.
  final String panelId;

  final PixelitySession session;
  final VoidCallback onClosed;

  @override
  State<PhotoToolWindow> createState() => _PhotoToolWindowState();
}

class _PhotoToolWindowState extends State<PhotoToolWindow> {
  final GlobalKey<FloatingPanelTransitionState> _transitionKey = GlobalKey();

  void _close() {
    final transition = _transitionKey.currentState;
    if (transition != null) {
      transition.close();
      return;
    }
    widget.onClosed();
  }

  Widget _panel() {
    final session = widget.session;
    final onClose = _close;
    return switch (widget.panelId) {
      'Effets' => EffectsPanel(
        session: session,
        onClose: onClose,
        floating: true,
      ),
      'Styles' => StylePanel(
        session: session,
        onClose: onClose,
        floating: true,
      ),
      'Automatique' => AutoActionsPanel(
        session: session,
        onClose: onClose,
        floating: true,
      ),
      'Réglages' => AdjustmentsPanel(
        session: session,
        onClose: onClose,
        floating: true,
      ),
      _ => const SizedBox.shrink(),
    };
  }

  @override
  Widget build(BuildContext context) {
    return FloatingPanelTransition(
      key: _transitionKey,
      onDismissed: widget.onClosed,
      child: FloatingWindow(
        windowKey: ValueKey('photo-panel-sheet-${widget.panelId}'),
        surfaceBuilder: (context, child) => child,
        child: ListenableBuilder(
          listenable: widget.session,
          builder: (context, _) => _panel(),
        ),
      ),
    );
  }
}
