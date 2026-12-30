import 'package:material_ui/material_ui.dart';

import '../../core/mirror_icons.dart';
import '../../core/pill.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';

/// Actions de l'outil Disposition dans la pilule du bas : boutons standard
/// de pilule, en icônes seules, sans séparateurs verticaux.
/// « Réinitialiser la transformation » vit dans sa propre pilule sous Fermer.
class BottomArrangeControls extends StatelessWidget {
  const BottomArrangeControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final controls =
            toolById('arrange')?.options ?? session.activeTool.options;
        return BottomPillLayout(
          children: [
            for (final control in controls)
              if (control.kind == ControlKind.action &&
                  control.id != 'resetTransform')
                SizedBox(
                  width: 40,
                  child: PillButton(
                    key: ValueKey('control-action-tool:arrange-${control.id}'),
                    icon: control.icon ?? Icons.play_circle_outline,
                    tooltip: control.label,
                    active: false,
                    iconBuilder: switch (control.id) {
                      'flipH' => (color) => MirrorHorizontalIcon(
                        size: 18,
                        color: color,
                      ),
                      'flipV' => (color) => MirrorVerticalIcon(
                        size: 18,
                        color: color,
                      ),
                      _ => null,
                    },
                    onTap: () {
                      session.runToolAction('tool:arrange', control.id);
                      showToast(context, control.label);
                    },
                  ),
                ),
          ],
        );
      },
    );
  }
}

/// Bouton « Réinitialiser la transformation » isolé dans sa propre pilule
/// standard, placée juste sous le bouton rouge « Fermer ».
class BottomArrangeResetControls extends StatelessWidget {
  const BottomArrangeResetControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final control = controlById(
          toolById('arrange')?.options ?? session.activeTool.options,
          'resetTransform',
        );
        final label = control?.label ?? 'Réinitialiser la transformation';
        return BottomPillLayout(
          children: [
            SizedBox(
              width: PillButton.width,
              child: PillButton(
                key: const ValueKey(
                  'control-action-tool:arrange-resetTransform',
                ),
                icon: control?.icon ?? Icons.restart_alt,
                tooltip: label,
                active: false,
                onTap: () {
                  session.runToolAction('tool:arrange', 'resetTransform');
                  showToast(context, label);
                },
              ),
            ),
          ],
        );
      },
    );
  }
}
