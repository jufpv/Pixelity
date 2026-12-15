import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/session.dart';
import '../vector_tools.dart';
import 'control_list.dart';

/// Panneau de l'outil Forme : bibliothèque des dix formes vectorielles (M7)
/// puis réglages de la forme.
class ShapePresetPanel extends StatelessWidget {
  const ShapePresetPanel({super.key, required this.session, this.footer});

  final ImaginSession session;

  /// Sections optionnelles ajoutées sous les réglages (opérations booléennes).
  final Widget? footer;

  @override
  Widget build(BuildContext context) {
    final tool = catalog.toolById('shape')!;
    return ListView(
      key: const ValueKey('shape-preset-list'),
      padding: const EdgeInsets.only(bottom: Gaps.l),
      children: [
        const SectionTitle('Bibliothèque de formes'),
        Padding(
          padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, 0),
          child: ValueListenableBuilder<String>(
            valueListenable: selectedShapeKind,
            builder: (context, selected, _) {
              return Wrap(
                key: const ValueKey('shape-presets'),
                spacing: 6,
                runSpacing: 6,
                children: [
                  for (final spec in vectorShapeLibrary)
                    _ShapeLibraryChip(
                      key: ValueKey('shape-preset-${spec.label}'),
                      spec: spec,
                      selected: spec.kind == selected,
                    ),
                ],
              );
            },
          ),
        ),
        const SectionTitle('Personnaliser la forme'),
        ControlList(
          key: const ValueKey('shape-customize'),
          session: session,
          ownerId: catalog.toolOwnerId('shape'),
          controls: tool.options,
        ),
        ?footer,
      ],
    );
  }
}

class _ShapeLibraryChip extends StatelessWidget {
  const _ShapeLibraryChip({
    super.key,
    required this.spec,
    required this.selected,
  });

  final VectorShapeSpec spec;
  final bool selected;

  @override
  Widget build(BuildContext context) {
    final fg = selected ? Pal.accent : Pal.textDim;
    return Semantics(
      button: true,
      selected: selected,
      label: 'Forme ${spec.label}',
      child: SizedBox(
        width: 64,
        height: 56,
        child: Material(
          color: selected ? Pal.accentSoft : Pal.surfaceHigh,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(Radii.s),
            side: BorderSide(color: selected ? Pal.accent : Pal.border),
          ),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            key: ValueKey('shape-chip-${spec.kind}'),
            onTap: () => selectedShapeKind.value = spec.kind,
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Icon(spec.icon, size: 19, color: fg),
                const SizedBox(height: 3),
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 2),
                  child: Text(
                    spec.label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    textAlign: TextAlign.center,
                    style: TextStyle(
                      fontSize: 9,
                      fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
                      color: fg,
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
