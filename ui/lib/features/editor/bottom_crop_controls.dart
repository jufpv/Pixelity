import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../domain/catalog.dart';
import '../../domain/session.dart';

/// Contrôles de l'outil Rognage dans la pilule du bas : boutons standard de
/// pilule (40 × 40), proportions en icônes ou texte court puis validation.
class BottomCropControls extends StatelessWidget {
  const BottomCropControls({
    super.key,
    required this.session,
    required this.onValidate,
  });

  final ImaginSession session;
  final VoidCallback onValidate;

  @override
  Widget build(BuildContext context) {
    final strings = AppStrings.of(context);
    final validateLabel = strings.t('cropValidate');
    final tool = toolById('crop') ?? session.activeTool;
    final ratio = tool.options.where((o) => o.id == 'ratio').firstOrNull;
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final canValidate = session.canCropSelectedLayer;
        final ratioValue = ratio == null
            ? ''
            : session.choiceValue('tool:crop', ratio);
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            if (ratio != null)
              Column(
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
