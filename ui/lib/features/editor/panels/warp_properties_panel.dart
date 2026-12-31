import 'package:material_ui/material_ui.dart';

import '../../../core/widgets.dart';
import '../../../domain/catalog.dart';
import '../../../domain/controls.dart';
import '../../../domain/session.dart';
import '../bottom_warp_controls.dart';
import '../warp_tool_controller.dart';
import 'property_carousel.dart';

const String _warpOwnerId = 'tool:warp';

/// Panneau Propriétés de l'outil Déformation : carrousel des sens de
/// déformation, curseurs Taille et Force, puis actions grille/pinceau,
/// réinitialisation et validation.
class WarpPropertiesPanel extends StatelessWidget {
  const WarpPropertiesPanel({
    super.key,
    required this.session,
    this.controller,
  });

  final PixelitySession session;
  final WarpToolController? controller;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final tool = toolById('warp') ?? session.activeTool;
        final options = tool.options;
        final mode = controlById(options, 'mode');
        final modeValue = mode == null
            ? ''
            : session.choiceValue(_warpOwnerId, mode);
        final sliders = <Widget>[];
        for (final id in const ['size', 'strength']) {
          final control = controlById(options, id);
          if (control == null) continue;
          final value = session.numberValue(_warpOwnerId, control).toDouble();
          sliders.add(
            SliderRow(
              key: ValueKey('control-slider-tool:warp-${control.id}'),
              label: control.label,
              value: value,
              min: control.min,
              max: control.max,
              step: control.step,
              display: control.format(value),
              defaultValue: control.defaultValue,
              onChanged: (v) => session.setNumber(_warpOwnerId, control.id, v),
            ),
          );
        }
        return SingleChildScrollView(
          key: const ValueKey('warp-properties-panel'),
          padding: const EdgeInsets.fromLTRB(8, 6, 10, 8),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (mode != null)
                KeyedSubtree(
                  key: const ValueKey('control-choice-tool:warp-mode'),
                  child: PropertyCarousel(
                    switchKey: const ValueKey('warp-options-switch'),
                    carouselKey: const ValueKey('warp-options-carousel'),
                    fadeKey: const ValueKey('warp-options-fade'),
                    children: [
                      for (final option in mode.options)
                        PropertyCarouselButton(
                          buttonKey: ValueKey(
                            'control-option-tool:warp-mode-$option',
                          ),
                          icon: mode.optionIcons[option] ?? Icons.waves,
                          tooltip: option,
                          active: option == modeValue,
                          onTap: () =>
                              session.setChoice(_warpOwnerId, mode.id, option),
                        ),
                    ],
                  ),
                ),
              const SizedBox(height: 4),
              ...sliders,
              const SizedBox(height: 4),
              Align(
                alignment: Alignment.centerLeft,
                child: BottomWarpActionsControls(
                  session: session,
                  controller: controller,
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}
