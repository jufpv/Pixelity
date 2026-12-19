import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import 'bottom_pill_layout.dart';
import 'flexible_pill_column.dart';
import 'sidebar_fade.dart';

/// Largeur de la colonne verticale des options d'outil à droite.
const double toolOptionsColumnWidth = 104;

/// Pilule de verre individuelle des options d'outil.
///
/// Ses contrôles suivent l'axe du [BottomPillAxisScope] parent : en ligne
/// dans l'aperçu horizontal historique, en colonne dans la barre verticale.
class BottomPill extends StatelessWidget {
  const BottomPill({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final axis = BottomPillAxisScope.of(context);
    return FadingPill(
      builder: (context, fadeMask, blurFactor) => GlassPanel(
        radius: 28,
        blur: Pal.pillBlur,
        tint: Pal.pillTint,
        fadeMask: fadeMask,
        blurFactor: blurFactor,
        grouped: true,
        child: BottomPillAxisScope(
          axis: axis,
          child: Padding(padding: Pill.defaultPadding, child: child),
        ),
      ),
    );
  }
}

/// Rangée horizontale flottante des options de l'outil actif.
///
/// En mode [pills], les pilules sont alignées horizontalement dans une unique
/// zone de défilement horizontal, placée par `EditorScreen` en bas de
/// l'écran. Aucune pilule ne défile pour elle-même. Le mode historique
/// [children] reste disponible pour les aperçus isolés (une seule pilule
/// horizontale).
class BottomToolPill extends StatelessWidget {
  const BottomToolPill({
    super.key,
    this.pills,
    this.children,
    this.axis = Axis.horizontal,
    this.maxWidth = 920,
    this.columnWidth = pillColumnWidth,
    this.leftObstruction = 0,
    this.rightObstruction = 0,
  }) : assert(pills != null || children != null);

  /// Orientation de la pile de pilules : horizontale historique ou verticale
  /// dans le dock de droite.
  final Axis axis;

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
    final content = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: items,
    );
    return BottomPillAxisScope(
      axis: Axis.vertical,
      child: LayoutBuilder(
        builder: (context, constraints) {
          final width = constraints.hasBoundedWidth
              ? constraints.maxWidth
              : toolOptionsColumnWidth;
          return FlexiblePillColumn(
            scrollKey: const ValueKey('bottom-tool-pill-scroll'),
            width: width,
            child: content,
          );
        },
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final hasPills = pills != null;
    if (hasPills && pills!.isEmpty) return const SizedBox.shrink();
    if (!hasPills && children!.isEmpty) return const SizedBox.shrink();

    if (hasPills) {
      return axis == Axis.vertical
          ? _verticalZone(context)
          : _horizontalZone(context);
    }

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

/// Bouton « Fermer » de la barre verticale d'options : revient aux outils.
class OptionsClosePill extends StatelessWidget {
  const OptionsClosePill({super.key, required this.onTap});

  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Pill(
      key: const ValueKey('bottom-options-close'),
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          key: const ValueKey('bottom-options-close-button'),
          borderRadius: BorderRadius.circular(20),
          onTap: onTap,
          child: SizedBox(
            width: toolOptionsColumnWidth - 6,
            height: PillButton.height,
            child: Center(
              child: FittedBox(
                fit: BoxFit.scaleDown,
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: const [
                    Icon(Icons.close, size: 17, color: Colors.white),
                    SizedBox(width: 6),
                    Text(
                      'Fermer',
                      style: TextStyle(
                        fontFamily: UiFont.family,
                        fontSize: 12,
                        fontWeight: FontWeight.w600,
                        color: Colors.white,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
