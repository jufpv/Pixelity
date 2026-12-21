import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'panels/control_list.dart';
import 'panels/panel_scaffold.dart';

/// Réglages de l'outil actif, dans la carte flottante opaque commune aux
/// autres panneaux de l'éditeur.
class ToolSettingsPanel extends StatelessWidget {
  const ToolSettingsPanel({super.key, required this.session, this.onClose});

  final PixelitySession session;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    final tool = session.activeTool;
    final owner = 'tool:${tool.id}';
    final options = tool.options;

    return PanelScaffold(
      panelId: 'Outil',
      leading: PanelIconBadge(icon: tool.icon),
      title: tool.name,
      subtitle: [
        tool.group,
        if (tool.shortcut != null) 'Raccourci ${tool.shortcut}',
      ].join(' · '),
      onClose: onClose,
      actions: [
        IconAction(
          icon: Icons.restart_alt,
          tooltip: AppStrings.of(context).t('resetToolSettings'),
          onPressed: options.isEmpty ? null : () => session.resetOwner(owner),
        ),
      ],
      child: _content(tool, owner),
    );
  }

  Widget _content(ToolSpec tool, String owner) {
    final options = tool.options;
    return ListView(
      padding: const EdgeInsets.only(top: Gaps.xs, bottom: Gaps.l),
      children: [
        ControlList(session: session, ownerId: owner, controls: options),
      ],
    );
  }
}
