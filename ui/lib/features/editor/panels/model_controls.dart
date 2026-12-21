import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/controls.dart';
import 'color_picker.dart';

/// Accès lecture/écriture d'un modèle local (calque texte, style…) au format
/// des descripteurs [ControlSpec].
class ModelControlBinding {
  const ModelControlBinding({
    required this.numberValue,
    required this.choiceValue,
    required this.setNumber,
    required this.setChoice,
  });

  final num Function(String id) numberValue;
  final String Function(String id) choiceValue;
  final void Function(String id, num value) setNumber;
  final void Function(String id, String value) setChoice;
}

/// Rend une liste de descripteurs [ControlSpec] sur un modèle local, avec les
/// mêmes widgets standard que [ControlList] (curseur, bascule, couleur, choix).
///
/// Les clés reprennent `keyPrefix-controlId` (et `choiceKeySuffix` pour les
/// choix) afin de conserver les clés historiques des panneaux spécifiques.
class ModelControlList extends StatelessWidget {
  const ModelControlList({
    super.key,
    required this.controls,
    required this.binding,
    required this.keyPrefix,
    this.choiceKeySuffix = '',
    this.displayFor,
  });

  final List<ControlSpec> controls;
  final ModelControlBinding binding;
  final String keyPrefix;
  final String choiceKeySuffix;
  final String? Function(ControlSpec control, num value)? displayFor;

  String _keyId(ControlSpec control) => '$keyPrefix-${control.id}';

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [for (final control in controls) _buildControl(control)],
    );
  }

  Widget _buildControl(ControlSpec control) {
    switch (control.kind) {
      case ControlKind.slider:
        final value = binding.numberValue(control.id).toDouble();
        return SliderRow(
          key: ValueKey(_keyId(control)),
          label: control.label,
          value: value,
          min: control.min,
          max: control.max,
          step: control.step,
          display: displayFor?.call(control, value) ?? control.format(value),
          defaultValue: control.defaultValue,
          onChanged: (v) => binding.setNumber(control.id, v),
        );
      case ControlKind.toggle:
        final on = binding.numberValue(control.id) > 0.5;
        return ToggleRow(
          key: ValueKey(_keyId(control)),
          label: control.label,
          hint: control.hint,
          value: on,
          onChanged: (v) => binding.setNumber(control.id, v ? 1 : 0),
        );
      case ControlKind.color:
        final argb = binding.numberValue(control.id).toInt();
        return ColorField(
          prefix: _keyId(control),
          colorArgb: argb,
          onChanged: (value) => binding.setNumber(control.id, value),
        );
      case ControlKind.choice:
        final field = ChoicePillWrap(
          key: ValueKey('${_keyId(control)}$choiceKeySuffix'),
          options: control.options,
          value: binding.choiceValue(control.id),
          fontSize: 10.5,
          onChanged: (v) => binding.setChoice(control.id, v),
        );
        if (control.hideLabel || control.label.isEmpty) {
          return Padding(
            padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
            child: field,
          );
        }
        return Padding(
          padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                control.label,
                style: const TextStyle(fontSize: 11, color: Pal.textDim),
              ),
              const SizedBox(height: 6),
              field,
            ],
          ),
        );
      case ControlKind.action:
        return ActionRow(
          key: ValueKey(_keyId(control)),
          label: control.label,
          hint: control.hint,
          icon: control.icon ?? Icons.play_circle_outline,
          onTap: () {},
        );
    }
  }
}
