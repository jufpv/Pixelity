import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/session.dart';
import 'control_list.dart';

/// Panneau de l'outil Forme : formes prédéfinies puis réglages de la forme.
class ShapePresetPanel extends StatelessWidget {
  const ShapePresetPanel({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final tool = catalog.tools.firstWhere((t) => t.id == 'shape');
    return ListView(
      key: const ValueKey('shape-preset-list'),
      padding: const EdgeInsets.only(bottom: Gaps.l),
      children: [
        GridView.builder(
          key: const ValueKey('shape-presets'),
          shrinkWrap: true,
          physics: const NeverScrollableScrollPhysics(),
          padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.m, Gaps.m, 0),
          gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
            maxCrossAxisExtent: 86,
            mainAxisSpacing: Gaps.s,
            crossAxisSpacing: Gaps.s,
            childAspectRatio: 0.92,
          ),
          itemCount: catalog.shapes.length,
          itemBuilder: (context, i) {
            final shape = catalog.shapes[i];
            return Material(
              key: ValueKey('shape-preset-${shape.name}'),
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
        const SectionTitle('Personnaliser la forme'),
        ControlList(
          key: const ValueKey('shape-customize'),
          session: session,
          ownerId: 'tool:shape',
          controls: tool.options,
        ),
      ],
    );
  }
}
