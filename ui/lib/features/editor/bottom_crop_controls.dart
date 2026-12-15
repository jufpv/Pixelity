import 'package:material_ui/material_ui.dart';

import '../../domain/catalog.dart';
import '../../domain/session.dart';
import 'bottom_tool_controls.dart';

/// Contrôles de l'outil Recadrage : boutons de ratio et validation verte.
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
    final controls =
        toolById('crop')?.options ?? session.activeTool.options;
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
          message: 'Valider le recadrage',
          child: Semantics(
            button: true,
            label: 'Valider le recadrage',
            child: Material(
              color: const Color(0xFF2ECC71),
              shape: const CircleBorder(),
              clipBehavior: Clip.antiAlias,
              child: InkWell(
                key: const ValueKey('crop-validate-button'),
                customBorder: const CircleBorder(),
                onTap: onValidate,
                child: const SizedBox(
                  width: 40,
                  height: 40,
                  child: Icon(Icons.check, size: 24, color: Colors.black),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}
