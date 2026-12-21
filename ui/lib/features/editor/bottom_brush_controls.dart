import 'package:material_ui/material_ui.dart';

import '../../core/eraser_icon.dart';
import '../../core/smudge_icon.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
import 'brush_type_selector.dart';
import 'tool_choice_switch.dart';

const String _drawOwnerId = 'tool:draw';

ControlSpec? _drawControl(String id) =>
    controlById(toolById('draw')?.options ?? const [], id);

String _drawMode(PixelitySession session) {
  final control = _drawControl('mode');
  if (control == null) return 'Peinture';
  final value = session.choiceValue(_drawOwnerId, control);
  return value.isEmpty ? control.defaultChoice : value;
}

/// Pilule des réglages principaux de l'outil Dessin, dans l'ordre : type de
/// pinceau, taille, opacité, dureté puis couleur. Flux, stabilisation et
/// espacement restent stockés dans la session mais sont portés par le type
/// de pinceau choisi et masqués ici.
class BottomDrawControls extends StatelessWidget {
  const BottomDrawControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    final color = _drawControl('color');
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final fillMode = _drawMode(session) == 'Remplissage';
        return BottomPillLayout(
          children: [
            if (!fillMode) ...[
              BrushTypeSelector(session: session),
              BottomDrawSlidersControls(
                session: session,
                controlIds: const ['size', 'opacity', 'hardness'],
              ),
            ] else if (color != null)
              BottomOptionColorButton(
                session: session,
                ownerId: _drawOwnerId,
                control: color,
                icon: Icons.format_color_fill,
              ),
            if (fillMode)
              BottomDrawSlidersControls(
                session: session,
                controlIds: const ['opacity'],
              ),
            if (!fillMode && color != null)
              BottomOptionColorButton(
                session: session,
                ownerId: _drawOwnerId,
                control: color,
                icon: Icons.brush,
              ),
          ],
        );
      },
    );
  }
}

/// Interrupteur segmenté du mode de dessin : Peinture, Estompe, Gomme, etc.
class BottomDrawModeSwitch extends StatelessWidget {
  const BottomDrawModeSwitch({super.key, required this.session});

  final PixelitySession session;

  Widget Function(Color)? _iconBuilder(String option) {
    if (option == 'Estompe') {
      return (color) => SmudgeIcon(
        key: const ValueKey('draw-mode-smudge-icon'),
        size: 18,
        color: color,
      );
    }
    if (option == 'Gomme') {
      return (color) => EraserIcon(
        key: const ValueKey('draw-mode-eraser-icon'),
        size: 18,
        color: color,
      );
    }
    return null;
  }

  @override
  Widget build(BuildContext context) {
    final modeControl = _drawControl('mode');
    return ToolChoiceSwitch(
      session: session,
      ownerId: _drawOwnerId,
      controlId: 'mode',
      switchKey: const ValueKey('draw-mode-switch'),
      optionKeyPrefix: 'draw-mode-',
      fallbackOptions: const ['Peinture', 'Estompe', 'Gomme'],
      fallbackChoice: 'Peinture',
      iconBuilderFor: (color, option) {
        final builder = _iconBuilder(option);
        return builder == null
            ? Icon(
                modeControl?.optionIcons[option] ?? Icons.brush,
                size: 18,
                color: color,
              )
            : builder(color);
      },
    );
  }
}

/// Boutons de réglages numériques de l'outil Dessin. Chaque bouton ouvre la
/// pilule réutilisable [PillSlider] sous lui.
class BottomDrawSlidersControls extends StatelessWidget {
  const BottomDrawSlidersControls({
    super.key,
    required this.session,
    required this.controlIds,
  });

  final PixelitySession session;
  final List<String> controlIds;

  @override
  Widget build(BuildContext context) {
    return BottomOptionSliderButtons(
      session: session,
      ownerId: _drawOwnerId,
      controlIds: controlIds,
      keyPrefix: 'draw',
      previewControlId: 'size',
      previewKey: 'draw-size-preview',
      previewColor: (session) => previewColorForControl(
        session,
        ownerId: _drawOwnerId,
        toolId: 'draw',
        controlId: 'color',
      ),
    );
  }
}
