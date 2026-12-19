import 'package:material_ui/material_ui.dart';

import '../../domain/catalog.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';

const String _fillOwnerId = 'tool:fill';
const String _eraseOwnerId = 'tool:erase';
const String _smudgeOwnerId = 'tool:smudge';

/// Pilule de l'outil Remplissage : couleur, tolérance, contiguïté,
/// échantillonnage de tous les calques et opacité.
class BottomFillControls extends StatelessWidget {
  const BottomFillControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final tool = toolById('fill');
    final color = tool?.options
        .where((control) => control.id == 'color')
        .firstOrNull;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        if (color != null)
          BottomOptionColorButton(
            session: session,
            ownerId: _fillOwnerId,
            control: color,
          ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: _fillOwnerId,
          controlIds: const ['tolerance'],
          icons: const {'tolerance': Icons.tune},
          keyPrefix: 'fill',
        ),
        BottomOptionToggleButtons(
          session: session,
          ownerId: _fillOwnerId,
          controlIds: const ['contiguous', 'sampleAll'],
          icons: const {
            'contiguous': Icons.join_inner,
            'sampleAll': Icons.layers_outlined,
          },
        ),
        BottomOptionSliderButtons(
          session: session,
          ownerId: _fillOwnerId,
          controlIds: const ['opacity'],
          icons: const {'opacity': Icons.opacity},
          keyPrefix: 'fill',
        ),
      ],
    );
  }
}

/// Première pilule de la Gomme : taille, dureté, opacité et flux.
class BottomEraseControls extends StatelessWidget {
  const BottomEraseControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return BottomOptionSliderButtons(
      session: session,
      ownerId: _eraseOwnerId,
      controlIds: const ['size', 'hardness', 'opacity', 'flow'],
      icons: const {
        'size': Icons.line_weight,
        'hardness': Icons.blur_on,
        'opacity': Icons.opacity,
        'flow': Icons.water_drop_outlined,
      },
      keyPrefix: 'erase',
    );
  }
}

/// Seconde pilule de la Gomme : pression, stabilisation, espacement et
/// restauration des pixels.
class BottomEraseAdvancedControls extends StatelessWidget {
  const BottomEraseAdvancedControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        BottomOptionSliderButtons(
          session: session,
          ownerId: _eraseOwnerId,
          controlIds: const ['pressure', 'smoothing', 'spacing'],
          icons: const {
            'pressure': Icons.speed,
            'smoothing': Icons.gesture,
            'spacing': Icons.drag_indicator,
          },
          keyPrefix: 'erase',
        ),
        BottomOptionToggleButtons(
          session: session,
          ownerId: _eraseOwnerId,
          controlIds: const ['restore'],
          icons: const {'restore': Icons.restore},
        ),
      ],
    );
  }
}


/// Pilule de l'outil Estompe : taille, force et mode « doigt ».
class BottomSmudgeControls extends StatelessWidget {
  const BottomSmudgeControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        BottomOptionSliderButtons(
          session: session,
          ownerId: _smudgeOwnerId,
          controlIds: const ['size', 'strength'],
          icons: const {
            'size': Icons.line_weight,
            'strength': Icons.water_drop_outlined,
          },
          keyPrefix: 'smudge',
        ),
        BottomOptionToggleButtons(
          session: session,
          ownerId: _smudgeOwnerId,
          controlIds: const ['finger'],
          icons: const {'finger': Icons.touch_app_outlined},
        ),
      ],
    );
  }
}
