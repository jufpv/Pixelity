import 'package:material_ui/material_ui.dart';

import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'bottom_option_controls.dart';

const String _fillOwnerId = 'tool:fill';

/// Pilule de l'outil Remplissage : couleur et opacité. La tolérance est
/// pilotée par le geste dans le canevas ; le remplissage cible uniquement le
/// calque actif en mode contigu.
class BottomFillControls extends StatelessWidget {
  const BottomFillControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    final color = controlById(toolById('fill')?.options ?? const [], 'color');
    return BottomPillLayout(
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
          controlIds: const ['opacity'],
          icons: const {'opacity': Icons.opacity},
          keyPrefix: 'fill',
        ),
      ],
    );
  }
}
