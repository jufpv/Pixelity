import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';

/// Teinte verte de la pilule dédiée à la validation du rognage.
const Color cropValidatePillTint = Color(0x6B2DD4BF);
const Color cropValidatePillBorder = Color(0x8C2DD4BF);

/// Contrôles de l'outil Rognage dans la pilule du bas : proportions en
/// icônes ou texte court. La validation vit dans sa propre pilule verte.
class BottomCropControls extends StatelessWidget {
  const BottomCropControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    final tool = toolById('crop') ?? session.activeTool;
    final ratio = controlById(tool.options, 'ratio');
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final ratioValue = ratio == null
            ? ''
            : session.choiceValue('tool:crop', ratio);
        return BottomPillLayout(
          children: [
            if (ratio != null)
              BottomPillLayout(
                key: const ValueKey('control-choice-tool:crop-ratio'),
                mainAxisSize: MainAxisSize.min,
                children: [
                  for (final option in ratio.options)
                    SizedBox(
                      width: 40,
                      child: PillButton(
                        key: ValueKey('control-option-tool:crop-ratio-$option'),
                        icon: ratio.optionIcons[option] ?? Icons.crop,
                        tooltip: option,
                        active: option == ratioValue,
                        onTap: () =>
                            session.setChoice('tool:crop', ratio.id, option),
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
                    ),
                ],
              ),
          ],
        );
      },
    );
  }
}

/// Bouton « Valider le rognage » isolé dans sa propre pilule verte, placée en
/// bas de la colonne d'options de Rognage.
class BottomCropValidateControls extends StatelessWidget {
  const BottomCropValidateControls({
    super.key,
    required this.session,
    required this.onValidate,
  });

  final PixelitySession session;
  final VoidCallback onValidate;

  @override
  Widget build(BuildContext context) {
    final validateLabel = AppStrings.of(context).t('cropValidate');
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final canValidate = session.canCropSelectedLayer;
        return BottomPillLayout(
          children: [
            SizedBox(
              width: 40,
              child: PillButton(
                key: const ValueKey('crop-validate-button'),
                icon: Icons.check,
                tooltip: validateLabel,
                active: false,
                onTap: canValidate ? onValidate : null,
                iconBuilder: (color) => Icon(
                  Icons.check,
                  size: 18,
                  color: canValidate ? color : Pal.textFaint,
                ),
              ),
            ),
          ],
        );
      },
    );
  }
}
