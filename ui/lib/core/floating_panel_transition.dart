import 'package:material_ui/material_ui.dart';

/// Enveloppe animée commune des panneaux flottants (sélecteur de couleur,
/// type de pinceau) : fondu et légère mise à l'échelle à l'ouverture, inversés
/// à la fermeture avant de retirer la fenêtre.
class FloatingPanelTransition extends StatefulWidget {
  const FloatingPanelTransition({
    super.key,
    required this.onDismissed,
    required this.child,
  });

  /// Appelé une fois l'animation de fermeture terminée.
  final VoidCallback onDismissed;
  final Widget child;

  static FloatingPanelTransitionState? maybeOf(BuildContext context) =>
      context.findAncestorStateOfType<FloatingPanelTransitionState>();

  static void maybeClose(BuildContext context) => maybeOf(context)?.close();

  @override
  State<FloatingPanelTransition> createState() =>
      FloatingPanelTransitionState();
}

class FloatingPanelTransitionState extends State<FloatingPanelTransition>
    with SingleTickerProviderStateMixin {
  late final AnimationController _controller;
  late final Animation<double> _curve;
  bool _closing = false;

  @override
  void initState() {
    super.initState();
    _controller = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 160),
    )..forward();
    _curve = CurvedAnimation(
      parent: _controller,
      curve: Curves.easeOutCubic,
      reverseCurve: Curves.easeInCubic,
    );
  }

  /// Lance la fermeture animée puis notifie [FloatingPanelTransition.onDismissed].
  void close() {
    if (_closing || !mounted) return;
    _closing = true;
    _controller.reverse().whenComplete(() {
      if (mounted) widget.onDismissed();
    });
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return FadeTransition(
      key: const ValueKey('floating-panel-fade'),
      opacity: _curve,
      child: ScaleTransition(
        key: const ValueKey('floating-panel-scale'),
        scale: Tween<double>(begin: 0.96, end: 1.0).animate(_curve),
        child: widget.child,
      ),
    );
  }
}
