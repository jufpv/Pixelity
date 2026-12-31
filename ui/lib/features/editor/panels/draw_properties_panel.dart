import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../domain/brush_presets.dart';
import '../../../domain/catalog.dart';
import '../../../domain/controls.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import '../brush_type_selector.dart';
import 'control_list.dart';

const String _drawOwnerId = 'tool:draw';

String _drawMode(PixelitySession session) {
  final control = controlById(toolById('draw')?.options ?? const [], 'mode');
  if (control == null) return 'Peinture';
  final value = session.choiceValue(_drawOwnerId, control);
  return value.isEmpty ? control.defaultChoice : value;
}

/// Panneau Propriétés de l'outil Dessin : type de pinceau, couleur, taille,
/// opacité et dureté. Les propriétés vivent ici, plus dans la pilule d'outils.
class DrawPropertiesPanel extends StatelessWidget {
  const DrawPropertiesPanel({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final fillMode = _drawMode(session) == 'Remplissage';
        final options = toolById('draw')?.options ?? const <ControlSpec>[];
        final ids = fillMode
            ? const ['color', 'opacity']
            : const ['color', 'size', 'opacity', 'hardness'];
        final controls = <ControlSpec>[];
        for (final id in ids) {
          final control = controlById(options, id);
          if (control != null) controls.add(control);
        }
        return SingleChildScrollView(
          key: const ValueKey('draw-properties-panel'),
          padding: const EdgeInsets.fromLTRB(12, 10, 12, 12),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  const Expanded(
                    child: Text(
                      'Propriétés du dessin',
                      style: TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w700,
                        color: Pal.text,
                      ),
                    ),
                  ),
                  Text(
                    _drawMode(session),
                    key: const ValueKey('draw-properties-mode'),
                    style: const TextStyle(fontSize: 11, color: Pal.textDim),
                  ),
                ],
              ),
              const SizedBox(height: 8),
              if (!fillMode) _BrushTypeRow(session: session),
              ControlList(
                session: session,
                ownerId: _drawOwnerId,
                controls: controls,
              ),
            ],
          ),
        );
      },
    );
  }
}

class _BrushTypeRow extends StatelessWidget {
  const _BrushTypeRow({required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    BrushSpec? current;
    for (final brush in brushes) {
      if (brushPresetMatches(session, _drawOwnerId, brush)) {
        current = brush;
        break;
      }
    }
    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Row(
        children: [
          Expanded(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text(
                  'Type de pinceau',
                  style: TextStyle(fontSize: 11, color: Pal.textDim),
                ),
                const SizedBox(height: 2),
                Text(
                  current?.name ?? 'Personnalisé',
                  key: const ValueKey('draw-properties-brush-name'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontSize: 13,
                    fontWeight: FontWeight.w600,
                    color: Pal.text,
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(width: 8),
          BrushTypeSelector(session: session),
        ],
      ),
    );
  }
}
