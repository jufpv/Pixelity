import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';

/// Pilule de verre individuelle de la zone d'actions du bas.
///
/// Elle ne défile jamais en interne : lorsqu'il y a plusieurs pilules, c'est
/// la zone [BottomToolPill] qui assure le défilement horizontal de l'ensemble.
class BottomPill extends StatelessWidget {
  const BottomPill({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    return GlassPanel(
      radius: 28,
      blur: 22,
      tint: Pal.pillTint,
      grouped: true,
      child: Padding(padding: Pill.defaultPadding, child: child),
    );
  }
}

/// Zone horizontale flottante des actions du bas de l'éditeur.
///
/// En mode [pills], les pilules sont côte à côte dans une unique zone de
/// défilement horizontal, centrée entre les marges de sécurité et les
/// panneaux latéraux (`leftObstruction`/`rightObstruction`). Aucune pilule ne
/// défile pour elle-même. Le mode historique [children] reste disponible pour
/// les aperçus isolés (une seule pilule à défilement interne).
class BottomToolPill extends StatelessWidget {
  const BottomToolPill({
    super.key,
    this.pills,
    this.children,
    this.maxWidth = 920,
    this.leftObstruction = 0,
    this.rightObstruction = 0,
  }) : assert(pills != null || children != null);

  /// Pilules individuelles (chacune sans défilement interne).
  final List<Widget>? pills;

  /// Contenu historique d'une pilule unique à défilement interne.
  final List<Widget>? children;

  final double maxWidth;

  /// Largeur supplémentaire à réserver à gauche (panneau Calques).
  final double leftObstruction;

  /// Largeur supplémentaire à réserver à droite (rail d'outils).
  final double rightObstruction;

  ScrollConfiguration _noOverscroll(BuildContext context, Widget child) {
    return ScrollConfiguration(
      behavior: ScrollConfiguration.of(context)
          .copyWith(overscroll: false, scrollbars: false),
      child: child,
    );
  }

  Widget _legacyPill(BuildContext context) {
    final content = Row(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: children!,
    );
    return Center(
      heightFactor: 1,
      child: ConstrainedBox(
        constraints: BoxConstraints(maxWidth: maxWidth),
        child: GlassPanel(
          key: const ValueKey('bottom-tool-pill-surface'),
          radius: 28,
          blur: 22,
          tint: Pal.pillTint,
          grouped: true,
          child: Padding(
            padding: Pill.defaultPadding,
            child: _noOverscroll(
              context,
              SingleChildScrollView(
                key: const ValueKey('bottom-tool-pill-scroll'),
                scrollDirection: Axis.horizontal,
                physics: const ClampingScrollPhysics(),
                clipBehavior: Clip.none,
                child: content,
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _scrollZone(BuildContext context) {
    final items = <Widget>[];
    for (var i = 0; i < pills!.length; i++) {
      if (i > 0) items.add(const SizedBox(width: Gaps.s));
      items.add(
        KeyedSubtree(
          key: ValueKey(
            i == 0 ? 'bottom-tool-pill-surface' : 'bottom-tool-pill-surface-$i',
          ),
          child: pills![i],
        ),
      );
    }
    // Pas de largeur minimale forcée : la zone se dimensionne sur son contenu
    // tant qu'il tient dans l'espace central, et ne l'intercepte donc pas
    // au-delà des pilules. Au-delà, le viewport plafonne et devient défilable.
    return _noOverscroll(
      context,
      SingleChildScrollView(
        key: const ValueKey('bottom-tool-pill-scroll'),
        scrollDirection: Axis.horizontal,
        physics: const ClampingScrollPhysics(),
        clipBehavior: Clip.none,
        child: Row(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: items,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final hasPills = pills != null;
    if (hasPills && pills!.isEmpty) return const SizedBox.shrink();
    if (!hasPills && children!.isEmpty) return const SizedBox.shrink();

    final insets = MediaQuery.viewPaddingOf(context);
    final navBottom = insets.bottom;
    final safeLeft = insets.left;
    final safeRight = insets.right;
    final zone = hasPills ? _scrollZone(context) : _legacyPill(context);

    return Padding(
      padding: EdgeInsets.fromLTRB(
        Gaps.m + safeLeft + (hasPills ? leftObstruction : 0),
        0,
        Gaps.m + safeRight + (hasPills ? rightObstruction : 0),
        Gaps.m + navBottom,
      ),
      child: Align(
        alignment: Alignment.bottomCenter,
        widthFactor: 1,
        heightFactor: 1,
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: maxWidth),
          child: zone,
        ),
      ),
    );
  }
}
