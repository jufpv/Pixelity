import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';

const String _lightOwnerId = 'tool:lightBrush';
const String _detailOwnerId = 'tool:detailBrush';
const String _patchOwnerId = 'tool:patch';

ControlSpec? _optionById(List<ControlSpec> options, String id) {
  for (final option in options) {
    if (option.id == id) return option;
  }
  return null;
}

Widget _choiceButtons({
  required ImaginSession session,
  required String ownerId,
  required ControlSpec control,
  required Map<String, IconData> icons,
}) {
  return ListenableBuilder(
    listenable: session,
    builder: (context, _) {
      final value = session.choiceValue(ownerId, control);
      return Column(
        key: ValueKey('control-choice-$ownerId-${control.id}'),
        mainAxisSize: MainAxisSize.min,
        children: [
          for (final option in control.options)
            SizedBox(
              width: PillButton.width,
              child: PillButton(
                key: ValueKey(
                  'control-option-$ownerId-${control.id}-$option',
                ),
                icon:
                    control.optionIcons[option] ??
                    icons[option] ??
                    Icons.circle_outlined,
                tooltip: option,
                active: option == value,
                onTap: () => session.setChoice(ownerId, control.id, option),
              ),
            ),
        ],
      );
    },
  );
}

const Map<String, IconData> _lightSliderIcons = {
  'size': Icons.line_weight,
  'exposure': Icons.exposure,
};

const Map<String, IconData> _detailSliderIcons = {
  'size': Icons.line_weight,
  'strength': Icons.water_drop_outlined,
};

const Map<String, IconData> _patchSliderIcons = {
  'size': Icons.line_weight,
  'hardness': Icons.blur_on,
};

const Map<String, IconData> _patchToggleIcons = {
  'aligned': Icons.straighten,
  'sampleAll': Icons.layers_outlined,
};

const Map<String, IconData> _patchModeIcons = {
  'Clonage': Icons.content_copy,
  'Objet': Icons.auto_fix_high,
  'Réparation': Icons.healing,
  'Correcteur': Icons.edit,
};

const Map<String, IconData> _lightModeIcons = {
  'Éclaircir': Icons.brightness_high,
  'Assombrir': Icons.brightness_low,
};

const Map<String, IconData> _detailModeIcons = {
  'Netteté': Icons.details,
  'Adoucir': Icons.blur_on,
  'Saturer': Icons.palette,
};

const Map<String, IconData> _lightRangeIcons = {
  'Tons moyens': Icons.brightness_medium,
  'Ombres': Icons.brightness_low,
  'Hautes lumières': Icons.brightness_high,
};

/// Première pilule d'**Éclaircir / Assombrir** : mode, taille et exposition.
class BottomLightBrushControls extends StatelessWidget {
  const BottomLightBrushControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final controls = toolById('lightBrush')?.options ?? session.activeTool.options;
    final mode = _optionById(controls, 'mode');
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        if (mode != null)
          _choiceButtons(
            session: session,
            ownerId: _lightOwnerId,
            control: mode,
            icons: _lightModeIcons,
          ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: _lightOwnerId,
          controlIds: const ['size', 'exposure'],
          icons: _lightSliderIcons,
          keyPrefix: 'lightBrush',
        ),
      ],
    );
  }
}

/// Deuxième pilule d'**Éclaircir / Assombrir** : plage tonale ciblée.
class BottomLightBrushRangeControls extends StatelessWidget {
  const BottomLightBrushRangeControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final controls = toolById('lightBrush')?.options ?? session.activeTool.options;
    final range = _optionById(controls, 'range');
    if (range == null) return const SizedBox.shrink();
    return _choiceButtons(
      session: session,
      ownerId: _lightOwnerId,
      control: range,
      icons: _lightRangeIcons,
    );
  }
}

/// Pilule de **Détails** : mode (Netteté, Adoucir, Saturer), taille et force.
class BottomDetailBrushControls extends StatelessWidget {
  const BottomDetailBrushControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final controls = toolById('detailBrush')?.options ?? session.activeTool.options;
    final mode = _optionById(controls, 'mode');
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        if (mode != null)
          _choiceButtons(
            session: session,
            ownerId: _detailOwnerId,
            control: mode,
            icons: _detailModeIcons,
          ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: _detailOwnerId,
          controlIds: const ['size', 'strength'],
          icons: _detailSliderIcons,
          keyPrefix: 'detailBrush',
        ),
      ],
    );
  }
}

/// Première pilule de **Tampon & réparation** : mode, taille et dureté.
class BottomPatchControls extends StatelessWidget {
  const BottomPatchControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final controls = toolById('patch')?.options ?? session.activeTool.options;
    final mode = _optionById(controls, 'mode');
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        if (mode != null)
          _choiceButtons(
            session: session,
            ownerId: _patchOwnerId,
            control: mode,
            icons: _patchModeIcons,
          ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: _patchOwnerId,
          controlIds: const ['size', 'hardness'],
          icons: _patchSliderIcons,
          keyPrefix: 'patch',
        ),
      ],
    );
  }
}

/// Deuxième pilule de **Tampon & réparation** : source alignée et
/// échantillonnage de tous les calques.
class BottomPatchOptionsControls extends StatelessWidget {
  const BottomPatchOptionsControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return BottomOptionToggleButtons(
      session: session,
      ownerId: _patchOwnerId,
      controlIds: const ['aligned', 'sampleAll'],
      icons: _patchToggleIcons,
    );
  }
}
