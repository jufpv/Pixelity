import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'theme.dart';

/// Ancre une pilule flottante (curseur, choix, préréglages) **sous** son
/// bouton déclencheur, en la recalant horizontalement dans l'écran.
///
/// Les pilules d'options vivent dans le dock de droite de l'éditeur : les
/// ouvrir au-dessus du bouton les ferait sortir de l'écran. Le placement
/// latéral ou sous le déclencheur conserve l'aperçu rond au-dessus de la
/// pilule de curseur.
class PillPopupFollower extends StatelessWidget {
  const PillPopupFollower({
    super.key,
    required this.link,
    required this.triggerKey,
    required this.popupWidth,
    required this.popupHeight,
    required this.child,
  });

  final LayerLink link;
  final GlobalKey triggerKey;

  /// Largeur attendue de la pilule, pour la maintenir dans les bords de
  /// l'écran. Les pilules de curseur mesurent 198 px, les listes variables
  /// passent leur largeur calculée.
  final double popupWidth;

  /// Hauteur estimée de la pilule, pour choisir le dessous ou le dessus du
  /// déclencheur selon la place disponible.
  final double popupHeight;
  final Widget child;

  static const double _screenInset = 8;

  Offset _placement(BuildContext context) {
    final triggerContext = triggerKey.currentContext;
    final box = triggerContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.attached || !box.hasSize) {
      return const Offset(Gaps.s, 0);
    }
    final screen = MediaQuery.sizeOf(context);
    final origin = box.localToGlobal(Offset.zero);
    final right = origin.dx + box.size.width;
    final bottom = origin.dy + box.size.height;
    final maxLeft = math.max(
      _screenInset,
      screen.width - _screenInset - popupWidth,
    );
    final maxTop = math.max(
      _screenInset,
      screen.height - _screenInset - popupHeight,
    );

    // Dock à droite : le popup s'ouvre à droite du bouton s'il reste de la
    // place, sinon à gauche sans masquer les contrôles voisins.
    if (right + Gaps.s + popupWidth <= screen.width - _screenInset) {
      final top = (bottom - popupHeight).clamp(_screenInset, maxTop).toDouble();
      return Offset(box.size.width + Gaps.s, top - origin.dy);
    }
    if (origin.dx - Gaps.s - popupWidth >= _screenInset) {
      final top = (bottom - popupHeight).clamp(_screenInset, maxTop).toDouble();
      return Offset(-popupWidth - Gaps.s, top - origin.dy);
    }

    // Popup large (ex. modes de fusion) : sous le bouton, sinon au-dessus, en
    // le maintenant dans l'écran.
    final left = origin.dx.clamp(_screenInset, maxLeft).toDouble();
    final below = bottom + Gaps.s;
    if (below + popupHeight <= screen.height - _screenInset) {
      return Offset(left - origin.dx, Gaps.s);
    }
    final above = origin.dy - Gaps.s - popupHeight;
    if (above >= _screenInset) {
      return Offset(left - origin.dx, -popupHeight - Gaps.s);
    }
    final top = below.clamp(_screenInset, maxTop).toDouble();
    return Offset(left - origin.dx, top - origin.dy);
  }

  @override
  Widget build(BuildContext context) {
    return CompositedTransformFollower(
      link: link,
      showWhenUnlinked: false,
      targetAnchor: Alignment.topLeft,
      followerAnchor: Alignment.topLeft,
      offset: _placement(context),
      child: child,
    );
  }
}
