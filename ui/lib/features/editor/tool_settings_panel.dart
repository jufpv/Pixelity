import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/session.dart';
import 'panels/control_list.dart';

/// Réglages de l'outil actif, en volet vertical défilant.
///
/// Remplace la barre contextuelle horizontale : les contrôles sont empilés
/// (sliders, bascules, choix) et défilent verticalement, dans un panneau
/// étroit placé à gauche du rail d'outils.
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
        Padding(
          padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.m, Gaps.s, Gaps.s),
          child: Row(
            children: [
              Container(
                width: 30,
                height: 30,
                decoration: BoxDecoration(
                  color: Pal.accentSoft,
                  borderRadius: BorderRadius.circular(Radii.s),
                ),
                child: Icon(tool.icon, size: 16, color: Pal.accent),
              ),
              const SizedBox(width: Gaps.s),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(tool.name, style: Theme.of(context).textTheme.titleSmall, maxLines: 1, overflow: TextOverflow.ellipsis),
                    Text(
                      [tool.group, if (tool.shortcut != null) 'Raccourci ${tool.shortcut}'].join(' · '),
                      style: Theme.of(context).textTheme.bodySmall?.copyWith(fontSize: 10.5),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ],
                ),
              ),
              IconAction(
                icon: Icons.restart_alt,
                tooltip: 'Réinitialiser les réglages',
                onPressed: options.isEmpty ? null : () => session.resetOwner(owner),
              ),
              if (onClose != null)
                IconAction(icon: Icons.close, tooltip: 'Fermer', onPressed: onClose),
            ],
          ),
        ),
        const Divider(height: 1),
        Expanded(
          child: options.isEmpty
              ? const EmptyState(
                  icon: Icons.tune,
                  title: 'Aucun réglage',
                  message: 'Cet outil n\'a pas d\'options.',
                )
              : ListView(
                  padding: const EdgeInsets.only(top: Gaps.xs, bottom: Gaps.l),
                  children: [
                    ControlList(session: session, ownerId: owner, controls: options),
                  ],
                ),
        ),
      ],
    );
  }
}
