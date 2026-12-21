import 'package:material_ui/material_ui.dart';

import '../../../core/widgets.dart';
import '../../../domain/controls.dart';
import '../../../domain/session.dart';
import '../shape_fill_picker.dart';
import 'color_picker.dart';

/// Rend une liste de descripteurs. Ajouter un réglage côté cœur revient à
/// ajouter un descripteur : aucun widget à écrire.
class ControlList extends StatelessWidget {
  const ControlList({
    super.key,
    required this.session,
    required this.ownerId,
    required this.controls,
  });

  final PixelitySession session;
  final String ownerId;
  final List<ControlSpec> controls;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [for (final c in controls) _buildControl(context, c)],
    );
  }

  Widget _buildControl(BuildContext context, ControlSpec control) {
    switch (control.kind) {
      case ControlKind.slider:
        final value = session.numberValue(ownerId, control).toDouble();
        return SliderRow(
          key: ValueKey('control-slider-$ownerId-${control.id}'),
          label: control.label,
          value: value,
          min: control.min,
          max: control.max,
          step: control.step,
          display: control.format(value),
          defaultValue: control.defaultValue,
          onChanged: (v) => session.setNumber(ownerId, control.id, v),
        );

      case ControlKind.toggle:
        final on = session.numberValue(ownerId, control) > 0;
        return ToggleRow(
          key: ValueKey('control-toggle-$ownerId-${control.id}'),
          label: control.label,
          hint: control.hint,
          value: on,
          onChanged: (v) => session.setNumber(ownerId, control.id, v ? 1 : 0),
        );

      case ControlKind.choice:
        return ChoiceRow(
          key: ValueKey('control-choice-$ownerId-${control.id}'),
          label: control.label,
          options: control.options,
          icons: control.optionIcons,
          value: session.choiceValue(ownerId, control),
          onChanged: (v) => session.setChoice(ownerId, control.id, v),
        );

      case ControlKind.color:
        final argb = session.numberValue(ownerId, control).toInt();
        final isShapeFill = ownerId == 'tool:shape' && control.id == 'fill';
        final isShapeStroke = ownerId == 'tool:shape' && control.id == 'stroke';
        return ColorRow(
          key: ValueKey('control-color-$ownerId-${control.id}'),
          label: control.label,
          color: Color(argb),
          subtitle: 'Toucher pour choisir',
          onTap: () {
            if (isShapeFill) {
              showShapeFillPicker(
                context,
                session: session,
                title: control.label,
              );
            } else if (isShapeStroke) {
              showShapeStrokePicker(
                context,
                session: session,
                title: control.label,
              );
            } else {
              showColorPicker(
                context,
                title: control.label,
                initialColor: argb,
                onChanged: (picked) =>
                    session.setNumber(ownerId, control.id, picked),
              );
            }
          },
        );

      case ControlKind.action:
        return ActionRow(
          key: ValueKey('control-action-$ownerId-${control.id}'),
          label: control.label,
          hint: control.hint,
          icon: Icons.play_circle_outline,
          onTap: () {
            session.runToolAction(ownerId, control.id);
            showToast(context, control.label);
          },
        );
    }
  }
}
