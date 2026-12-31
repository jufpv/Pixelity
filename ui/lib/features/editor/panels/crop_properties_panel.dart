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

/// Rouge du bouton d'annulation du rognage.
const Color cropCancelButtonColor = Color(0xFFE5484D);

/// Panneau Propriétés de l'outil Rognage : carrousel des formats de
/// proportions en haut et bouton vert de validation en dessous.
class CropPropertiesPanel extends StatelessWidget {
  const CropPropertiesPanel({
    super.key,
    required this.session,
    required this.onValidate,
    this.onCancel,
  });

  final PixelitySession session;
  final VoidCallback onValidate;
  final VoidCallback? onCancel;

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
        final strings = AppStrings.of(context);
        final validateLabel = strings.t('cropValidate');
        final cancelLabel = strings.t('cropCancel');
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
              Row(
                children: [
                  Expanded(
                    child: SizedBox(
                      key: const ValueKey('crop-cancel-pill'),
                      height: 40,
                      child: _CropActionButton(
                        buttonKey: const ValueKey('crop-cancel-button'),
                        label: cancelLabel,
                        icon: Icons.close,
                        backgroundColor: cropCancelButtonColor,
                        foregroundColor: Colors.white,
                        disabledBackgroundColor: cropCancelButtonColor,
                        disabledForegroundColor: Colors.white,
                        onPressed: onCancel ?? () {},
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: SizedBox(
                      key: const ValueKey('crop-validate-pill'),
                      height: 40,
                      child: _CropActionButton(
                        buttonKey: const ValueKey('crop-validate-button'),
                        label: validateLabel,
                        icon: Icons.check,
                        backgroundColor: cropValidateButtonColor,
                        foregroundColor: const Color(0xFF06281B),
                        disabledBackgroundColor: Pal.surfaceHigh,
                        disabledForegroundColor: Pal.textFaint,
                        onPressed: canValidate ? onValidate : null,
                      ),
                    ),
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

class _CropActionButton extends StatelessWidget {
  const _CropActionButton({
    required this.buttonKey,
    required this.label,
    required this.icon,
    required this.backgroundColor,
    required this.foregroundColor,
    required this.disabledBackgroundColor,
    required this.disabledForegroundColor,
    required this.onPressed,
  });

  final Key buttonKey;
  final String label;
  final IconData icon;
  final Color backgroundColor;
  final Color foregroundColor;
  final Color disabledBackgroundColor;
  final Color disabledForegroundColor;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) {
    return FilledButton(
      key: buttonKey,
      onPressed: onPressed,
      style: FilledButton.styleFrom(
        backgroundColor: backgroundColor,
        foregroundColor: foregroundColor,
        disabledBackgroundColor: disabledBackgroundColor,
        disabledForegroundColor: disabledForegroundColor,
        padding: const EdgeInsets.symmetric(horizontal: 6),
        minimumSize: const Size(0, 40),
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
        textStyle: const TextStyle(
          fontFamily: UiFont.family,
          fontSize: 12,
          fontWeight: FontWeight.w600,
        ),
      ),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          Icon(icon, size: 16),
          const SizedBox(width: 4),
          Flexible(
            child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis),
          ),
        ],
      ),
    );
  }
}
