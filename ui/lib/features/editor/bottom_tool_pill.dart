import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../core/widgets.dart';

/// Grande pilule horizontale flottante en verre, ancrée en bas de l'éditeur.
///
/// Elle se centre horizontalement, prend la largeur de son contenu sans
/// dépasser [maxWidth] et défile horizontalement si nécessaire. Sa marge
/// inférieure tient compte de la barre de navigation système
/// (`MediaQuery.viewPaddingOf(context).bottom`). Seule la surface de la
/// pilule intercepte les interactions : le reste de l'écran reste réactif.
class BottomToolPill extends StatelessWidget {
  const BottomToolPill({
    super.key,
    required this.children,
    this.maxWidth = 920,
  });

  final List<Widget> children;
  final double maxWidth;

  @override
  Widget build(BuildContext context) {
    if (children.isEmpty) return const SizedBox.shrink();

    final navBottom = MediaQuery.viewPaddingOf(context).bottom;

    return Padding(
      padding: EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.m + navBottom),
      child: Align(
        alignment: Alignment.bottomCenter,
        child: Center(
          heightFactor: 1,
          child: ConstrainedBox(
            constraints: BoxConstraints(maxWidth: maxWidth),
            child: GlassPanel(
              key: const ValueKey('bottom-tool-pill-surface'),
              radius: 28,
              blur: 22,
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: Gaps.s,
                  vertical: Gaps.xs,
                ),
                child: SingleChildScrollView(
                  key: const ValueKey('bottom-tool-pill-scroll'),
                  scrollDirection: Axis.horizontal,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: children,
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
