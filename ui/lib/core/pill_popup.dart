import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'theme.dart';

/// Ancre une pilule flottante (curseur, choix, préréglages) **sous** son
/// bouton déclencheur, en la recalant horizontalement dans l'écran.
///
/// Les pilules d'options vivent désormais en haut à gauche de l'éditeur : les
/// ouvrir au-dessus du bouton les ferait sortir de l'écran. Le placement sous
/// le déclencheur conserve l'aperçu rond au-dessus de la pilule de curseur.
class PillPopupFollower extends StatelessWidget {
  const PillPopupFollower({
    super.key,
    required this.link,
    required this.triggerKey,
    required this.popupWidth,
    required this.child,
  });

  final LayerLink link;
  final GlobalKey triggerKey;

  /// Largeur attendue de la pilule, pour la maintenir dans les bords de
  /// l'écran. Les pilules de curseur mesurent 198 px, les listes variables
  /// passent leur largeur calculée.
  final double popupWidth;
  final Widget child;

  static const double _screenInset = 8;

  Offset _offset(BuildContext context) {
    final triggerContext = triggerKey.currentContext;
    final box = triggerContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.attached || !box.hasSize) {
      return const Offset(0, Gaps.s);
    }
    final screenWidth = MediaQuery.sizeOf(context).width;
    final origin = box.localToGlobal(Offset.zero);
    final maxLeft = math.max(_screenInset, screenWidth - _screenInset - popupWidth);
    final left = origin.dx.clamp(_screenInset, maxLeft).toDouble();
    return Offset(left - origin.dx, Gaps.s);
  }

  @override
  Widget build(BuildContext context) {
    return CompositedTransformFollower(
      link: link,
      showWhenUnlinked: false,
      targetAnchor: Alignment.bottomLeft,
      followerAnchor: Alignment.topLeft,
      offset: _offset(context),
      child: child,
    );
  }
}
