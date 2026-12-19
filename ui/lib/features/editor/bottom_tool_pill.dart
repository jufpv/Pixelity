import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';

/// Pilule de verre individuelle des options d'outil.
///
/// Elle ne défile jamais en interne dans le sens vertical : lorsqu'il y a
/// plusieurs pilules, c'est la colonne [BottomToolPill] qui gère le défilement
/// vertical de l'ensemble. Une pilule trop large pour l'écran (ex. les dix
/// formes sur téléphone) garde son contenu accessible par un défilement
/// horizontal interne, sans élargir la colonne au-delà de l'espace disponible.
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
      child: Padding(
        padding: Pill.defaultPadding,
        child: ScrollConfiguration(
          behavior: ScrollConfiguration.of(context).copyWith(
            overscroll: false,
            scrollbars: false,
          ),
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            physics: const ClampingScrollPhysics(),
            clipBehavior: Clip.none,
            child: child,
          ),
        ),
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
    this.leftObstruction = 0,
    this.rightObstruction = 0,
  }) : assert(pills != null || children != null);

  /// Pilules individuelles (chacune sans défilement interne).
  final List<Widget>? pills;

  /// Contenu historique d'une pilule unique à défilement interne.
  final List<Widget>? children;

  final double maxWidth;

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
    // La colonne se dimensionne sur son contenu tant qu'il tient dans l'espace
    // disponible, et devient défilable verticalement au-delà.
    return ConstrainedBox(
      constraints: BoxConstraints(maxWidth: maxWidth),
      child: _noOverscroll(
        context,
        SingleChildScrollView(
          key: const ValueKey('bottom-tool-pill-scroll'),
          scrollDirection: Axis.vertical,
          physics: const ClampingScrollPhysics(),
          clipBehavior: Clip.none,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: items,
          ),
        ),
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
