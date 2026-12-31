import 'package:material_ui/material_ui.dart';

import '../../core/eraser_icon.dart';
import '../../core/pill.dart';
import '../../core/pill_switch.dart';
import '../../core/smudge_icon.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';

const String _drawOwnerId = 'tool:draw';

ControlSpec? _drawControl(String id) =>
    controlById(toolById('draw')?.options ?? const [], id);

String _drawMode(PixelitySession session) {
  final control = _drawControl('mode');
  if (control == null) return 'Peinture';
  final value = session.choiceValue(_drawOwnerId, control);
  return value.isEmpty ? control.defaultChoice : value;
}

/// Tous les modes de dessin, regroupés dans la pillule des outils de base.
const List<String> _drawModes = [
  'Peinture',
  'Estompe',
  'Netteté',
  'Adoucir',
  'Exposition',
  'Saturer',
  'Clonage',
  'Réparation',
  'Remplissage',
];

Widget _drawModeIcon(String option, Color color, ControlSpec? modeControl) {
  if (option == 'Estompe') {
    return SmudgeIcon(
      key: const ValueKey('draw-mode-smudge-icon'),
      size: 18,
      color: color,
    );
  }
  if (option == 'Gomme') {
    return EraserIcon(
      key: const ValueKey('draw-mode-eraser-icon'),
      size: 18,
      color: color,
    );
  }
  return Icon(
    modeControl?.optionIcons[option] ?? Icons.brush,
    size: 18,
    color: color,
  );
}

/// Bouton Gomme indépendant, placé dans sa propre pilule tout en haut de la
/// colonne des options Dessin.
class BottomDrawEraserButton extends StatelessWidget {
  const BottomDrawEraserButton({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: PillButton.width,
      child: ListenableBuilder(
        listenable: session,
        builder: (context, _) {
          final active = _drawMode(session) == 'Gomme';
          return PillButton(
            key: const ValueKey('draw-mode-Gomme'),
            icon: Icons.cleaning_services_outlined,
            tooltip: 'Gomme',
            active: active,
            onTap: () => session.setChoice(_drawOwnerId, 'mode', 'Gomme'),
            iconBuilder: (color) => EraserIcon(
              key: const ValueKey('draw-mode-eraser-icon'),
              size: 18,
              color: color,
            ),
          );
        },
      ),
    );
  }
}

/// Interrupteur de tous les modes de dessin, dans la pilule des outils de
/// base (sans fenêtre flottante « Plus de modes »).
class BottomDrawModeSwitch extends StatelessWidget {
  const BottomDrawModeSwitch({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    final modeControl = _drawControl('mode');
    final axis = BottomPillAxisScope.of(context);
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final selected = _drawMode(session);
        return PillSwitch<String>(
          key: const ValueKey('draw-mode-switch'),
          value: selected,
          axis: axis,
          options: [
            for (final option in _drawModes)
              PillSwitchOption<String>(
                value: option,
                icon: modeControl?.optionIcons[option] ?? Icons.brush,
                tooltip: option,
                key: ValueKey('draw-mode-$option'),
                iconBuilder: (color) =>
                    _drawModeIcon(option, color, modeControl),
              ),
          ],
          onChanged: (value) => session.setChoice(_drawOwnerId, 'mode', value),
        );
      },
    );
  }
}
