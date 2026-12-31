import 'package:material_ui/material_ui.dart';

import '../../../core/l10n.dart';
import '../../../core/theme.dart';
import '../../../domain/catalog.dart';
import '../../../domain/controls.dart';
import '../../../domain/session.dart';
import 'property_carousel.dart';

const String _cropOwnerId = 'tool:crop';

/// Vert du bouton de validation du rognage.
const Color cropValidateButtonColor = Color(0xFF2ECC71);

/// Panneau Propriétés de l'outil Rognage : carrousel des formats de
/// proportions en haut et bouton vert de validation en dessous.
class CropPropertiesPanel extends StatelessWidget {
  const CropPropertiesPanel({
    super.key,
    required this.session,
    required this.onValidate,
  });

  final PixelitySession session;
  final VoidCallback onValidate;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final tool = toolById('crop') ?? session.activeTool;
        final ratio = controlById(tool.options, 'ratio');
        final ratioValue = ratio == null
            ? ''
            : session.choiceValue(_cropOwnerId, ratio);
        final validateLabel = AppStrings.of(context).t('cropValidate');
        final canValidate = session.canCropSelectedLayer;
        return SingleChildScrollView(
          key: const ValueKey('crop-properties-panel'),
          padding: const EdgeInsets.fromLTRB(8, 6, 10, 8),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (ratio != null)
                KeyedSubtree(
                  key: const ValueKey('control-choice-tool:crop-ratio'),
                  child: PropertyCarousel(
                    switchKey: const ValueKey('crop-options-switch'),
                    carouselKey: const ValueKey('crop-options-carousel'),
                    fadeKey: const ValueKey('crop-options-carousel-fade'),
                    children: [
                      for (final option in ratio.options)
                        PropertyCarouselButton(
                          buttonKey: ValueKey(
                            'control-option-tool:crop-ratio-$option',
                          ),
                          icon: ratio.optionIcons[option] ?? Icons.crop,
                          tooltip: option,
                          active: option == ratioValue,
                          onTap: () =>
                              session.setChoice(_cropOwnerId, ratio.id, option),
                          iconBuilder: ratio.optionIcons.containsKey(option)
                              ? null
                              : (color) => Text(
                                  option,
                                  style: TextStyle(
                                    fontFamily: UiFont.family,
                                    fontSize: option.length >= 4 ? 9.5 : 10.5,
                                    fontWeight: FontWeight.w600,
                                    height: 1,
                                    color: color,
                                    fontFeatures: const [
                                      FontFeature.tabularFigures(),
                                    ],
                                  ),
                                ),
                        ),
                    ],
                  ),
                ),
              const SizedBox(height: 8),
              SizedBox(
                key: const ValueKey('crop-validate-pill'),
                height: 40,
                width: double.infinity,
                child: FilledButton.icon(
                  key: const ValueKey('crop-validate-button'),
                  onPressed: canValidate ? onValidate : null,
                  icon: const Icon(Icons.check, size: 18),
                  label: Text(validateLabel),
                  style: FilledButton.styleFrom(
                    backgroundColor: cropValidateButtonColor,
                    foregroundColor: const Color(0xFF06281B),
                    disabledBackgroundColor: Pal.surfaceHigh,
                    disabledForegroundColor: Pal.textFaint,
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(8),
                    ),
                    textStyle: const TextStyle(
                      fontFamily: UiFont.family,
                      fontSize: 13,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}
