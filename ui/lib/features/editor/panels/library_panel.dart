import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/session.dart';

/// Bibliothèque de formes : la sélection de pinceaux est désormais intégrée au
/// panneau de l'outil Pinceau.
class LibraryPanel extends StatelessWidget {
  const LibraryPanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    return Column(
      children: [
        PanelHeader(
          title: 'Bibliothèque',
          subtitle: '${catalog.shapes.length} formes',
          onClose: onClose,
        ),
        const Divider(height: 1),
        Expanded(
          child: GridView.builder(
            key: const ValueKey('library-shapes'),
            padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.m, Gaps.m, Gaps.xl),
            gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
              maxCrossAxisExtent: 98,
              mainAxisSpacing: Gaps.s,
              crossAxisSpacing: Gaps.s,
              childAspectRatio: 0.92,
            ),
            itemCount: catalog.shapes.length,
            itemBuilder: (context, i) {
              final shape = catalog.shapes[i];
              return Material(
                key: ValueKey('library-shape-${shape.name}'),
                color: Pal.surfaceAlt,
                borderRadius: BorderRadius.circular(Radii.m),
                child: InkWell(
                  onTap: () {
                    session.pushHistory(
                      'Forme — ${shape.name}',
                      Icons.category_outlined,
                    );
                    showToast(context, 'Forme « ${shape.name} » insérée au centre');
                  },
                  borderRadius: BorderRadius.circular(Radii.m),
                  child: Container(
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(Radii.m),
                      border: Border.all(color: Pal.border),
                    ),
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        Icon(shape.icon, size: 24, color: Pal.textDim),
                        const SizedBox(height: 6),
                        Text(
                          shape.name,
                          style: const TextStyle(fontSize: 9.5, color: Pal.textDim),
                          textAlign: TextAlign.center,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ],
                    ),
                  ),
                ),
              );
            },
          ),
        ),
      ],
    );
  }
}
