import 'package:material_ui/material_ui.dart';

import 'floating_panel_transition.dart';
import 'floating_window.dart';

/// Contrôleur d'ouverture/fermeture d'un [FloatingPanelHost].
///
/// Permet à un bouton ou un écran parent de déclencher la fermeture animée
/// sans manipuler de `GlobalKey` ni de `FloatingPanelTransitionState`.
class FloatingPanelHostController {
  _FloatingPanelHostState? _state;

  void _attach(_FloatingPanelHostState state) => _state = state;
  void _detach(_FloatingPanelHostState state) {
    if (identical(_state, state)) _state = null;
  }

  /// Lance la fermeture animée ; sans hôte monté, exécute immédiatement le
  /// fallback fourni (souvent le callback de fermeture logique).
  void close({VoidCallback? fallback}) {
    final state = _state;
    if (state != null && state.mounted) {
      state._close();
      return;
    }
    fallback?.call();
  }
}

/// Enveloppe commune d'un panneau flottant : transition de fondu/échelle,
/// fenêtre déplaçable et surface opaque (carte fournie par l'enfant).
///
/// Centralise le cycle de vie partagé entre le sélecteur de couleur, le
/// sélecteur de type de pinceau et les panneaux Photo.
class FloatingPanelHost extends StatefulWidget {
  const FloatingPanelHost({
    super.key,
    required this.windowKey,
    required this.onDismissed,
    required this.child,
    this.controller,
    this.visible = true,
    this.overlay,
  });

  /// Clé de la fenêtre déplaçable (géométrie et tests).
  final Key? windowKey;

  /// Appelé une fois après la fin de l'animation de fermeture.
  final VoidCallback onDismissed;

  /// Contenu de la fenêtre (généralement une `FloatingCard`).
  final Widget child;
  final FloatingPanelHostController? controller;

  /// Masque la fenêtre sans la démonter (pipette couleur par exemple).
  final bool visible;

  /// Superposition plein écran au-dessus de la fenêtre (loupe pipette).
  final Widget? overlay;

  @override
  State<FloatingPanelHost> createState() => _FloatingPanelHostState();
}

class _FloatingPanelHostState extends State<FloatingPanelHost> {
  final GlobalKey<FloatingPanelTransitionState> _transitionKey = GlobalKey();

  @override
  void initState() {
    super.initState();
    widget.controller?._attach(this);
  }

  @override
  void didUpdateWidget(FloatingPanelHost oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller?._detach(this);
      widget.controller?._attach(this);
    }
  }

  @override
  void dispose() {
    widget.controller?._detach(this);
    super.dispose();
  }

  void _close() {
    final transition = _transitionKey.currentState;
    if (transition != null) {
      transition.close();
      return;
    }
    widget.onDismissed();
  }

  @override
  Widget build(BuildContext context) {
    return FloatingPanelTransition(
      key: _transitionKey,
      onDismissed: widget.onDismissed,
      child: FloatingWindow(
        windowKey: widget.windowKey,
        visible: widget.visible,
        surfaceBuilder: (context, child) => child,
        overlay: widget.overlay,
        child: widget.child,
      ),
    );
  }
}
