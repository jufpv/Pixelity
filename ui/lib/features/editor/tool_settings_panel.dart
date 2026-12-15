import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'panels/brush_preset_panel.dart';
import 'panels/control_list.dart';
import 'panels/shape_preset_panel.dart';

/// Réglages de l'outil actif, en volet vertical défilant.
///
/// Remplace la barre contextuelle horizontale : les contrôles sont empilés
/// (sliders, bascules, choix) et défilent verticalement dans le panneau
/// flottant unique, à gauche du rail d'outils (ADR-0014).
class ToolSettingsPanel extends StatelessWidget {
  const ToolSettingsPanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    final tool = session.activeTool;
    final owner = 'tool:${tool.id}';
    final options = tool.options;

    return Column(
      children: [
        PanelHeader(
          leading: PanelIconBadge(icon: tool.icon),
          title: tool.name,
          subtitle: [tool.group, if (tool.shortcut != null) 'Raccourci ${tool.shortcut}'].join(' · '),
          onClose: onClose,
          actions: [
            IconAction(
              icon: Icons.restart_alt,
              tooltip: 'Réinitialiser les réglages',
              onPressed: options.isEmpty ? null : () => session.resetOwner(owner),
            ),
          ],
        ),
        const Divider(height: 1),
        Expanded(child: _content(tool, owner)),
      ],
    );
  }

  Widget _content(ToolSpec tool, String owner) {
    switch (tool.id) {
      case 'brush':
        return BrushPresetPanel(session: session);
      case 'shape':
        return ShapePresetPanel(session: session);
    }
    final options = tool.options;
    if (options.isEmpty) {
      return const EmptyState(
        icon: Icons.tune,
        title: 'Aucun réglage',
        message: 'Cet outil n\'a pas d\'options.',
      );
    }
    return ListView(
      padding: const EdgeInsets.only(top: Gaps.xs, bottom: Gaps.l),
      children: [
        ControlList(session: session, ownerId: owner, controls: options),
      ],
    );
  }
}
