import 'package:material_ui/material_ui.dart';

import '../../core/l10n.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'panels/brush_preset_panel.dart';
import 'panels/control_list.dart';
import 'panels/shape_preset_panel.dart';
import 'vector_tools.dart';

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
              tooltip: AppStrings.of(context).t('resetToolSettings'),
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
        return ShapePresetPanel(
          session: session,
          footer: _BooleanActions(session: session),
        );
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

class _BooleanActions extends StatelessWidget {
  const _BooleanActions({required this.session});
  final ImaginSession session;

  void _run(BuildContext context, String operation) {
    final ok = applyBooleanOperation(session, operation);
    if (ok) return;
    final selected = session.selectedLayer;
    final message = selected == null ||
            selected.kind != LayerKind.vector ||
            selected.vector == null
        ? 'Sélectionnez un calque vectoriel'
        : 'Aucun calque vectoriel en dessous dans la pile';
    showVectorToast(context, message);
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SectionTitle('Opérations booléennes'),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              _PanelActionButton(
                key: const ValueKey('vector-boolean-union'),
                icon: Icons.join_full,
                label: 'Union',
                onTap: () => _run(context, 'union'),
              ),
              const SizedBox(height: 6),
              _PanelActionButton(
                key: const ValueKey('vector-boolean-subtract'),
                icon: Icons.remove,
                label: 'Soustraction',
                onTap: () => _run(context, 'subtract'),
              ),
              const SizedBox(height: 6),
              _PanelActionButton(
                key: const ValueKey('vector-boolean-intersect'),
                icon: Icons.join_inner,
                label: 'Intersection',
                onTap: () => _run(context, 'intersect'),
              ),
              const SizedBox(height: 6),
              _PanelActionButton(
                key: const ValueKey('vector-boolean-exclude'),
                icon: Icons.join_left,
                label: 'Exclusion',
                onTap: () => _run(context, 'exclude'),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class _PanelActionButton extends StatelessWidget {
  const _PanelActionButton({
    super.key,
    required this.icon,
    required this.label,
    required this.onTap,
  });

  final IconData icon;
  final String label;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final enabled = onTap != null;
    return SizedBox(
      height: 48,
      child: OutlinedButton.icon(
        onPressed: onTap,
        style: OutlinedButton.styleFrom(
          minimumSize: const Size(0, 48),
          padding: const EdgeInsets.symmetric(horizontal: 10),
          alignment: Alignment.centerLeft,
          foregroundColor: enabled ? Pal.text : Pal.textFaint,
          side: BorderSide(color: enabled ? Pal.border : Pal.border.withValues(alpha: 0.5)),
          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.s)),
        ),
        icon: Icon(icon, size: 16),
        label: Text(
          label,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600),
        ),
      ),
    );
  }
}
