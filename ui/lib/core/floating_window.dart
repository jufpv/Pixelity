import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'widgets.dart';

/// Fenêtre flottante réutilisable : contenu centré à l'ouverture, déplaçable
/// par un en-tête marqué avec [FloatingWindowDragHandle], maintenu dans les
/// limites de l'écran (zones sûres incluses), avec possibilité de masquer la
/// fenêtre ou de superposer un widget plein écran (par exemple une loupe).
///
/// Le fond est personnalisable via [surfaceBuilder] ; par défaut la fenêtre
/// reprend le verre des panneaux flottants ([GlassPanel]).
class FloatingWindow extends StatefulWidget {
  const FloatingWindow({
    super.key,
    required this.child,
    this.windowKey,
    this.surfaceBuilder,
    this.visible = true,
    this.overlay,
    this.margin = 8,
  });

  /// Contenu de la fenêtre (doit se dimensionner lui-même ou être contraint).
  final Widget child;

  /// Clé appliquée à la surface visible (utile pour les tests de géométrie).
  final Key? windowKey;

  /// Habillage de la surface ; par défaut un panneau en verre.
  final Widget Function(BuildContext context, Widget child)? surfaceBuilder;

  /// Masque la fenêtre sans la démonter (les gestes déjà actifs continuent).
  final bool visible;

  /// Superposition plein écran rendue au-dessus de la fenêtre (ex. loupe).
  final Widget? overlay;

  /// Marge minimale conservée entre la fenêtre et les limites de l'écran.
  final double margin;

  @override
  State<FloatingWindow> createState() => _FloatingWindowState();
}

class _FloatingWindowState extends State<FloatingWindow> {
  final GlobalKey _panelKey = GlobalKey();
  Offset _drag = Offset.zero;
  Offset _baseTopLeft = Offset.zero;
  bool _dragging = false;

  void _handleDragStart() {
    final box = _panelKey.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.hasSize) return;
    // Plusieurs événements de glissement peuvent arriver avant la frame
    // suivante : on se base sur la position centrée de référence plutôt que
    // sur la transformée peinte, encore ancienne.
    _baseTopLeft = box.localToGlobal(Offset.zero) - _drag;
    _dragging = true;
  }

  void _handleDragUpdate(Offset delta) {
    if (!_dragging) _handleDragStart();
    if (!_dragging) return;
    final box = _panelKey.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.hasSize) return;
    final screen = MediaQuery.sizeOf(context);
    final insets = MediaQuery.paddingOf(context);
    final target = _baseTopLeft + _drag + delta;
    final margin = widget.margin;
    final minX = margin;
    final maxX = math.max(minX, screen.width - box.size.width - margin);
    final minY = insets.top + margin;
    final maxY = math.max(
      minY,
      screen.height - insets.bottom - box.size.height - margin,
    );
    final clamped = Offset(
      target.dx.clamp(minX, maxX).toDouble(),
      target.dy.clamp(minY, maxY).toDouble(),
    );
    final next = clamped - _baseTopLeft;
    if (next == _drag) return;
    setState(() => _drag = next);
  }

  void _handleDragEnd() {
    _dragging = false;
  }

  Widget _defaultSurface(BuildContext context, Widget child) =>
      GlassPanel(radius: 18, blur: 22, child: child);

  @override
  Widget build(BuildContext context) {
    final surface = (widget.surfaceBuilder ?? _defaultSurface)(
      context,
      widget.child,
    );
    return FloatingWindowScope(
      onDragStart: _handleDragStart,
      onDragUpdate: _handleDragUpdate,
      onDragEnd: _handleDragEnd,
      child: SizedBox.expand(
        child: Stack(
          children: [
            Positioned.fill(
              child: Center(
                child: Transform.translate(
                  offset: _drag,
                  child: Offstage(
                    offstage: !widget.visible,
                    child: KeyedSubtree(
                      key: widget.windowKey,
                      child: KeyedSubtree(key: _panelKey, child: surface),
                    ),
                  ),
                ),
              ),
            ),
            if (widget.overlay != null) widget.overlay!,
          ],
        ),
      ),
    );
  }
}

/// Expose les callbacks de déplacement aux en-têtes de [FloatingWindow].
class FloatingWindowScope extends InheritedWidget {
  const FloatingWindowScope({
    super.key,
    required this.onDragStart,
    required this.onDragUpdate,
    required this.onDragEnd,
    required super.child,
  });

  final VoidCallback onDragStart;
  final ValueChanged<Offset> onDragUpdate;
  final VoidCallback onDragEnd;

  static FloatingWindowScope? maybeOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<FloatingWindowScope>();

  @override
  bool updateShouldNotify(FloatingWindowScope oldWidget) =>
      oldWidget.onDragStart != onDragStart ||
      oldWidget.onDragUpdate != onDragUpdate ||
      oldWidget.onDragEnd != onDragEnd;
}

/// Zone de préhension d'une [FloatingWindow] : glisser cet enfant déplace la
/// fenêtre. Sans [FloatingWindow] ancêtre, se comporte comme un simple
/// conteneur inerte.
class FloatingWindowDragHandle extends StatelessWidget {
  const FloatingWindowDragHandle({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final scope = FloatingWindowScope.maybeOf(context);
    if (scope == null) return child;
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onPanStart: (_) => scope.onDragStart(),
      onPanUpdate: (details) => scope.onDragUpdate(details.delta),
      onPanEnd: (_) => scope.onDragEnd(),
      onPanCancel: scope.onDragEnd,
      child: child,
    );
  }
}
