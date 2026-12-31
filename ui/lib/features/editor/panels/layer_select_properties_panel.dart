import 'package:material_ui/material_ui.dart';

import '../../../core/blender_select_icons.dart';
import '../../../core/theme.dart';
import '../../../domain/catalog.dart';
import '../../../domain/controls.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import 'fill_layer_editor.dart';
import 'property_carousel.dart';

const String _layerSelectOwnerId = 'tool:$layerSelectToolId';

Widget Function(Color)? _modeIconBuilder(String option) => switch (option) {
  'Nouveau' => (color) => BlenderSelectIcon(
    kind: BlenderSelectIconKind.selectSet,
    size: 18,
    color: color,
  ),
  'Ajouter' => (color) => BlenderSelectIcon(
    kind: BlenderSelectIconKind.selectExtend,
    size: 18,
    color: color,
  ),
  'Soustraire' => (color) => BlenderSelectIcon(
    kind: BlenderSelectIconKind.selectSubtract,
    size: 18,
    color: color,
  ),
  _ => null,
};

/// Panneau Propriétés de l'outil Sélection de calque : carrousel des modes
/// Blender (sélection simple, ajout, soustraction) et action contextuelle
/// d'édition d'un calque de remplissage.
class LayerSelectPropertiesPanel extends StatelessWidget {
  const LayerSelectPropertiesPanel({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final tool = toolById(layerSelectToolId) ?? session.activeTool;
        final options = tool.options;
        final mode = controlById(options, 'mode');
        final modeValue = mode == null
            ? ''
            : session.choiceValue(_layerSelectOwnerId, mode);
        final selected = session.selectedLayer;
        final fillSelected =
            selected != null && selected.kind == LayerKind.fill;
        return SingleChildScrollView(
          key: const ValueKey('layer-select-properties-panel'),
          padding: const EdgeInsets.fromLTRB(8, 6, 10, 8),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (mode != null)
                KeyedSubtree(
                  key: const ValueKey('control-choice-tool:layerSelect-mode'),
                  child: PropertyCarousel(
                    switchKey: const ValueKey('layer-select-options-switch'),
                    carouselKey: const ValueKey(
                      'layer-select-options-carousel',
                    ),
                    fadeKey: const ValueKey('layer-select-options-fade'),
                    children: [
                      for (final option in mode.options)
                        PropertyCarouselButton(
                          buttonKey: ValueKey(
                            'control-option-tool:layerSelect-mode-$option',
                          ),
                          icon: mode.optionIcons[option] ?? Icons.select_all,
                          tooltip: option,
                          active: option == modeValue,
                          onTap: () => session.setChoice(
                            _layerSelectOwnerId,
                            mode.id,
                            option,
                          ),
                          iconBuilder: _modeIconBuilder(option),
                        ),
                    ],
                  ),
                ),
              if (fillSelected) ...[
                const SizedBox(height: 8),
                SizedBox(
                  height: 40,
                  width: double.infinity,
                  child: OutlinedButton.icon(
                    key: const ValueKey('layer-select-edit-fill'),
                    onPressed: () =>
                        showFillLayerEditorDialog(context, session),
                    icon: const Icon(
                      Icons.format_color_fill_outlined,
                      size: 18,
                    ),
                    label: const Text('Modifier le remplissage'),
                    style: OutlinedButton.styleFrom(
                      foregroundColor: Pal.text,
                      side: const BorderSide(color: Pal.glassBorder),
                      shape: RoundedRectangleBorder(
                        borderRadius: BorderRadius.circular(8),
                      ),
                      textStyle: const TextStyle(
                        fontFamily: UiFont.family,
                        fontSize: 12.5,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                ),
              ],
            ],
          ),
        );
      },
    );
  }
}
