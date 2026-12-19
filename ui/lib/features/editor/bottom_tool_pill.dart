import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import 'bottom_pill_layout.dart';
import 'flexible_pill_column.dart';
import 'sidebar_fade.dart';

/// Pilule de verre horizontale individuelle des options d'outil.
///
/// Ses contrôles sont alignés en ligne (capsule horizontale de 46 px de haut).
/// Lorsqu'il y a plusieurs pilules, c'est la rangée [BottomToolPill] qui gère
/// le défilement horizontal de l'ensemble.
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
        child: BottomPillAxisScope(
          axis: Axis.horizontal,
          child: Padding(padding: Pill.defaultPadding, child: child),
        ),
      ),
    );
  }
}

/// Rangée horizontale flottante des options de l'outil actif.
///
/// En mode [pills], les pilules sont alignées horizontalement dans une unique
/// zone de défilement horizontal, placée par `EditorScreen` juste au-dessus
/// de la barre d'outils du bas. Aucune pilule ne défile pour elle-même. Le
/// mode historique [children] reste disponible pour les aperçus isolés (une
/// seule pilule horizontale).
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

  Widget _horizontalZone(BuildContext context) {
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
    final content = Row(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: items,
    );
    return LayoutBuilder(
      builder: (context, constraints) {
        final maxWidth = constraints.hasBoundedWidth
            ? constraints.maxWidth
            : 0.0;
        return _noOverscroll(
          context,
          SingleChildScrollView(
            key: const ValueKey('bottom-tool-pill-scroll'),
            scrollDirection: Axis.horizontal,
            physics: const ClampingScrollPhysics(),
            clipBehavior: Clip.none,
            child: ConstrainedBox(
              constraints: BoxConstraints(minWidth: maxWidth),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                mainAxisAlignment: MainAxisAlignment.center,
                children: [content],
              ),
            ),
          ),
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final hasPills = pills != null;
    if (hasPills && pills!.isEmpty) return const SizedBox.shrink();
    if (!hasPills && children!.isEmpty) return const SizedBox.shrink();

    if (hasPills) return _horizontalZone(context);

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
