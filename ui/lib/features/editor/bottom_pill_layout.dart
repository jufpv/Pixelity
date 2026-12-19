import 'package:material_ui/material_ui.dart';

/// Orientation des contrôles contenus dans une pilule d'options.
///
/// La barre d'options étant placée horizontalement au-dessus de la barre
/// d'outils, les contrôles s'alignent en ligne ; l'héritage conserve un
/// empilement vertical par défaut pour les aperçus isolés.
class BottomPillAxisScope extends InheritedWidget {
  const BottomPillAxisScope({
    super.key,
    required this.axis,
    required super.child,
  });

  final Axis axis;

  static Axis of(BuildContext context) =>
      context
          .dependOnInheritedWidgetOfExactType<BottomPillAxisScope>()
          ?.axis ??
      Axis.horizontal;

  @override
  bool updateShouldNotify(covariant BottomPillAxisScope oldWidget) =>
      oldWidget.axis != axis;
}

/// Disposition flexible des contrôles d'une pilule d'options.
class BottomPillLayout extends StatelessWidget {
  const BottomPillLayout({
    super.key,
    required this.children,
    this.mainAxisSize = MainAxisSize.min,
    this.crossAxisAlignment = CrossAxisAlignment.center,
  });

  final List<Widget> children;
  final MainAxisSize mainAxisSize;
  final CrossAxisAlignment crossAxisAlignment;

  @override
  Widget build(BuildContext context) {
    final axis = BottomPillAxisScope.of(context);
    return Flex(
      direction: axis,
      mainAxisSize: mainAxisSize,
      crossAxisAlignment: crossAxisAlignment,
      children: children,
    );
  }
}
