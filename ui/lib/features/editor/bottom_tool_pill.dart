import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import 'flexible_pill_column.dart';
import 'sidebar_fade.dart';

/// Pilule de verre verticale individuelle des options d'outil.
///
/// Ses contrôles sont empilés verticalement, comme dans le rail d'outils :
/// la pilule est une capsule étroite de 46 px. Lorsqu'il y a plusieurs
/// pilules, c'est la colonne [BottomToolPill] qui gère le défilement vertical
/// de l'ensemble.
class BottomPill extends StatelessWidget {
  const BottomPill({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    return FadingPill(
      builder: (context, fadeMask, blurFactor) => GlassPanel(
        radius: 28,
        blur: Pal.pillBlur,
        tint: Pal.pillTint,
        fadeMask: fadeMask,
        blurFactor: blurFactor,
        grouped: true,
        child: Padding(padding: Pill.defaultPadding, child: child),
      ),
    );
  }
}

/// Colonne verticale flottante des options de l'outil actif.
///
/// En mode [pills], les pilules sont empilées verticalement dans une unique
/// zone de défilement vertical, placée à gauche de l'éditeur par
/// `EditorScreen`, juste à droite des outils principaux. Aucune pilule ne
/// défile verticalement pour elle-même. Le mode historique [children] reste
/// disponible pour les aperçus isolés (une seule pilule horizontale).
class BottomToolPill extends StatelessWidget {
  const BottomToolPill({
    super.key,
    this.pills,
    this.children,
    this.maxWidth = 920,
    this.columnWidth = pillColumnWidth,
    this.leftObstruction = 0,
    this.rightObstruction = 0,
  }) : assert(pills != null || children != null);

  /// Pilules individuelles (chacune sans défilement interne).
  final List<Widget>? pills;

  /// Contenu historique d'une pilule unique à défilement interne.
  final List<Widget>? children;

  final double maxWidth;

  /// Largeur cible de la colonne flexible des pilules.
  final double columnWidth;

  /// Largeur supplémentaire à réserver à gauche (rail d'outils).
  final double leftObstruction;

  /// Largeur supplémentaire à réserver à droite (panneau Calques).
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
          blur: Pal.pillBlur,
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

  Widget _verticalZone(BuildContext context) {
    final items = <Widget>[];
    for (var i = 0; i < pills!.length; i++) {
      if (i > 0) items.add(const SizedBox(height: Gaps.s));
      items.add(
        KeyedSubtree(
          key: ValueKey(
            i == 0 ? 'bottom-tool-pill-surface' : 'bottom-tool-pill-surface-$i',
          ),
          child: pills![i],
        ),
      );
    }
    // Même colonne flexible, centrée tant qu'elle tient dans l'espace
    // disponible, puis défilable en bloc avec le même clipping que le rail.
    return FlexiblePillColumn(
      scrollKey: const ValueKey('bottom-tool-pill-scroll'),
      width: columnWidth,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: items,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final hasPills = pills != null;
    if (hasPills && pills!.isEmpty) return const SizedBox.shrink();
    if (!hasPills && children!.isEmpty) return const SizedBox.shrink();

    if (hasPills) return _verticalZone(context);

    final insets = MediaQuery.viewPaddingOf(context);
    final navBottom = insets.bottom;
    final safeLeft = insets.left;
    final safeRight = insets.right;
    final zone = _legacyPill(context);

    return Padding(
      padding: EdgeInsets.fromLTRB(
        Gaps.m + safeLeft + leftObstruction,
        0,
        Gaps.m + safeRight + rightObstruction,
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
