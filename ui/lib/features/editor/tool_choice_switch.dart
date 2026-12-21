import 'package:material_ui/material_ui.dart';

import '../../core/pill_switch.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';

/// Interrupteur segmenté piloté par un descripteur `choice` du catalogue.
///
/// Le libellé, les options et leurs icônes viennent du [ControlSpec] ; les
/// appelants ne fournissent que les surcharges propres à leur présentation.
class ToolChoiceSwitch extends StatelessWidget {
  const ToolChoiceSwitch({
    super.key,
    required this.session,
    required this.ownerId,
    required this.controlId,
    required this.switchKey,
    required this.optionKeyPrefix,
    this.toolId,
    this.fallbackOptions = const [],
    this.fallbackChoice = '',
    this.onChanged,
    this.iconBuilderFor,
  });

  final PixelitySession session;
  final String ownerId;
  final String controlId;
  final Key switchKey;
  final String optionKeyPrefix;

  /// Outil portant le descripteur (`toolId` sinon déduit de [ownerId]).
  final String? toolId;
  final List<String> fallbackOptions;
  final String fallbackChoice;
  final ValueChanged<String>? onChanged;
  final Widget Function(Color color, String option)? iconBuilderFor;

  ControlSpec? get _control {
    final id = toolId ?? (ownerId.startsWith('tool:') ? ownerId.substring(5) : '');
    return controlById(toolById(id)?.options ?? const [], controlId);
  }

  String _value(ControlSpec? control) {
    if (control == null) return fallbackChoice;
    final value = session.choiceValue(ownerId, control);
    if (value.isNotEmpty) return value;
    return control.defaultChoice.isNotEmpty
        ? control.defaultChoice
        : fallbackChoice;
  }

  @override
  Widget build(BuildContext context) {
    final control = _control;
    final options = control?.options ?? fallbackOptions;
    final axis = BottomPillAxisScope.of(context);
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        return PillSwitch<String>(
          key: switchKey,
          value: _value(control),
          axis: axis,
          options: [
            for (final option in options)
              PillSwitchOption<String>(
                value: option,
                icon:
                    control?.optionIcons[option] ??
                    control?.icon ??
                    Icons.circle_outlined,
                tooltip: option,
                key: ValueKey('$optionKeyPrefix$option'),
                iconBuilder: iconBuilderFor == null
                    ? null
                    : (color) => iconBuilderFor!(color, option),
              ),
          ],
          onChanged: (value) {
            final handler = onChanged;
            if (handler != null) {
              handler(value);
            } else {
              session.setChoice(ownerId, controlId, value);
            }
          },
        );
      },
    );
  }
}
