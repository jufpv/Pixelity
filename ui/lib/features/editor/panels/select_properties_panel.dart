import 'package:material_ui/material_ui.dart';

import '../../../core/blender_select_icons.dart';
import '../../../domain/catalog.dart';
import '../../../domain/controls.dart';
import '../../../domain/session.dart';
import '../bottom_select_controls.dart';
import 'property_carousel.dart';

const String _selectOwnerId = 'tool:$selectToolId';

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

/// Panneau Propriétés de l'outil Sélection de pixels : forme Rectangle ou
/// Couleur, modes Blender et actions Inverser / Effacer la sélection.
class SelectPropertiesPanel extends StatelessWidget {
  const SelectPropertiesPanel({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final tool = toolById(selectToolId) ?? session.activeTool;
        final mode = controlById(tool.options, 'mode');
        final modeValue = mode == null
            ? ''
            : session.choiceValue(_selectOwnerId, mode);
        return SingleChildScrollView(
          key: const ValueKey('select-properties-panel'),
          padding: const EdgeInsets.fromLTRB(8, 6, 10, 8),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Align(
                alignment: Alignment.centerLeft,
                child: BottomSelectShapeSwitch(session: session),
              ),
              const SizedBox(height: 4),
              if (mode != null)
                KeyedSubtree(
                  key: const ValueKey('control-choice-tool:select-mode'),
                  child: PropertyCarousel(
                    switchKey: const ValueKey('select-options-switch'),
                    carouselKey: const ValueKey('select-options-carousel'),
                    fadeKey: const ValueKey('select-options-fade'),
                    children: [
                      for (final option in mode.options)
                        PropertyCarouselButton(
                          buttonKey: ValueKey(
                            'control-option-tool:select-mode-$option',
                          ),
                          icon: mode.optionIcons[option] ?? Icons.select_all,
                          tooltip: option,
                          active: option == modeValue,
                          onTap: () => session.setChoice(
                            _selectOwnerId,
                            mode.id,
                            option,
                          ),
                          iconBuilder: _modeIconBuilder(option),
                        ),
                    ],
                  ),
                ),
              const SizedBox(height: 6),
              Row(
                children: [
                  SizedBox(
                    width: 40,
                    height: 40,
                    child: BottomSelectInvertControls(session: session),
                  ),
                  const SizedBox(width: 6),
                  SizedBox(
                    width: 40,
                    height: 40,
                    child: BottomSelectClearSelectionControls(session: session),
                  ),
                ],
              ),
            ],
          ),
        );
      },
    );
  }
}
