import 'package:material_ui/material_ui.dart';

import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'bottom_option_controls.dart';

const String _detailOwnerId = 'tool:detailBrush';
const String _patchOwnerId = 'tool:patch';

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

/// Pilule de **Saturer** : taille et force.
class BottomDetailBrushControls extends StatelessWidget {
  const BottomDetailBrushControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return BottomOptionSliderButtons(
      session: session,
      ownerId: _detailOwnerId,
      controlIds: const ['size', 'strength'],
      icons: _detailSliderIcons,
      keyPrefix: 'detailBrush',
    );
  }
}

/// Première pilule de **Tampon & réparation** : mode, taille et dureté.
class BottomPatchControls extends StatelessWidget {
  const BottomPatchControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    final controls = toolById('patch')?.options ?? session.activeTool.options;
    final mode = controlById(controls, 'mode');
    return BottomPillLayout(
      children: [
        if (mode != null)
          BottomOptionChoiceButtons(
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

  final PixelitySession session;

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
