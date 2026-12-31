import 'package:material_ui/material_ui.dart';

import '../../core/blender_select_icons.dart';
import '../../core/pill.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
import 'tool_choice_switch.dart';

Map<String, Widget Function(Color)> _blenderSelectModeIconBuilders() => {
  'Nouveau': (color) => BlenderSelectIcon(
    kind: BlenderSelectIconKind.selectSet,
    size: 18,
    color: color,
  ),
  'Ajouter': (color) => BlenderSelectIcon(
    kind: BlenderSelectIconKind.selectExtend,
    size: 18,
    color: color,
  ),
  'Soustraire': (color) => BlenderSelectIcon(
    kind: BlenderSelectIconKind.selectSubtract,
    size: 18,
    color: color,
  ),
};

/// Interrupteur segmenté en tête de l'outil Sélection : forme de sélection
/// Rectangle ou Couleur. La forme Couleur partage ensuite exactement les
/// contrôles de mode et les actions de la sélection.
class BottomSelectShapeSwitch extends StatelessWidget {
  const BottomSelectShapeSwitch({super.key, required this.session});

  final PixelitySession session;

  static const String _ownerId = 'tool:$selectToolId';

  @override
  Widget build(BuildContext context) {
    return ToolChoiceSwitch(
      session: session,
      ownerId: _ownerId,
      controlId: 'shape',
      toolId: selectToolId,
      switchKey: const ValueKey('select-shape-switch'),
      optionKeyPrefix: 'select-shape-',
      fallbackOptions: const ['Rectangle', 'Couleur'],
      fallbackChoice: 'Rectangle',
    );
  }
}

/// Contrôles de l'outil Sélection dans la pilule du bas : modes Blender
/// (select_set, select_extend, select_subtract) en icônes seules.
class BottomSelectControls extends StatelessWidget {
  const BottomSelectControls({super.key, required this.session});

  final PixelitySession session;

  static const String _ownerId = 'tool:$selectToolId';

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final controls =
            toolById(selectToolId)?.options ?? session.activeTool.options;
        final mode = controlById(controls, 'mode');
        return BottomPillLayout(
          children: [
            if (mode != null)
              BottomOptionChoiceButtons(
                session: session,
                ownerId: _ownerId,
                control: mode,
                icons: const {},
                iconBuilders: _blenderSelectModeIconBuilders(),
              ),
          ],
        );
      },
    );
  }
}

/// Bouton d'action contextuelle de l'outil Sélection dans sa propre pilule.
class _BottomSelectActionControls extends StatelessWidget {
  const _BottomSelectActionControls({
    required this.session,
    required this.controlId,
    required this.fallbackIcon,
    required this.fallbackLabel,
  });

  final PixelitySession session;
  final String controlId;
  final IconData fallbackIcon;
  final String fallbackLabel;

  static const String _ownerId = 'tool:$selectToolId';

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final spec = controlById(
          toolById(selectToolId)?.options ?? session.activeTool.options,
          controlId,
        );
        final label = spec?.label ?? fallbackLabel;
        return BottomPillLayout(
          children: [
            SizedBox(
              width: PillButton.width,
              child: PillButton(
                key: ValueKey('control-action-tool:select-$controlId'),
                icon: spec?.icon ?? fallbackIcon,
                tooltip: label,
                active: false,
                onTap: session.hasSelection
                    ? () {
                        session.runToolAction(_ownerId, controlId);
                        showToast(context, label);
                      }
                    : null,
              ),
            ),
          ],
        );
      },
    );
  }
}

/// Bouton « Effacer la sélection » isolé dans sa propre pilule standard,
/// placée sous le bouton rouge « Fermer » de la colonne d'options.
class BottomSelectClearSelectionControls extends StatelessWidget {
  const BottomSelectClearSelectionControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return _BottomSelectActionControls(
      session: session,
      controlId: 'clearSelection',
      fallbackIcon: Icons.deselect,
      fallbackLabel: 'Effacer la sélection',
    );
  }
}

/// Bouton « Inverser la sélection » isolé dans sa propre pilule standard,
/// placée tout en bas de la colonne d'options.
class BottomSelectInvertControls extends StatelessWidget {
  const BottomSelectInvertControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return _BottomSelectActionControls(
      session: session,
      controlId: 'invert',
      fallbackIcon: Icons.swap_horiz,
      fallbackLabel: 'Inverser la sélection',
    );
  }
}
