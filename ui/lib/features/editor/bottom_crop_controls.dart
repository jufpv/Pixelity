import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/theme.dart';
import '../../domain/catalog.dart';
import '../../domain/session.dart';
import 'bottom_tool_controls.dart';

/// Contrôles de l'outil Rognage : boutons de ratio et validation verte,
/// inactive tant qu'un seul calque de contenu n'est pas sélectionné.
class BottomCropControls extends StatelessWidget {
  const BottomCropControls({
    super.key,
    required this.session,
    required this.onValidate,
  });

  final ImaginSession session;
  final VoidCallback onValidate;

  @override
  Widget build(BuildContext context) {
    final strings = AppStrings.of(context);
    final validateLabel = strings.t('cropValidate');
    final controls =
        toolById('crop')?.options ?? session.activeTool.options;
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final canValidate = session.canCropSelectedLayer;
        return Row(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            BottomControlList(
              session: session,
              ownerId: 'tool:crop',
              controls: controls,
            ),
            const BottomControlDivider(),
            Tooltip(
              message: validateLabel,
              child: Semantics(
                button: true,
                enabled: canValidate,
                label: validateLabel,
                excludeSemantics: true,
                child: Material(
                  color: canValidate
                      ? const Color(0xFF2ECC71)
                      : Pal.surfaceHigh,
                  shape: const CircleBorder(),
                  clipBehavior: Clip.antiAlias,
                  child: InkWell(
                    key: const ValueKey('crop-validate-button'),
                    customBorder: const CircleBorder(),
                    onTap: canValidate ? onValidate : null,
                    focusColor: Pal.accent.withValues(alpha: 0.48),
                    hoverColor: Colors.white.withValues(alpha: 0.16),
                    child: SizedBox(
                      width: 48,
                      height: 48,
                      child: Icon(
                        Icons.check,
                        size: 24,
                        color: canValidate ? Colors.black : Pal.textFaint,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ],
        );
      },
    );
  }
}
