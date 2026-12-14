import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/controls.dart';
import '../../../domain/session.dart';
import 'category_icons.dart';
import 'control_list.dart';

class AdjustmentsPanel extends StatefulWidget {
  const AdjustmentsPanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  State<AdjustmentsPanel> createState() => _AdjustmentsPanelState();
}

class _AdjustmentsPanelState extends State<AdjustmentsPanel> {
  AdjustmentSpec? _open;
  String _category = 'Toutes';
  String _query = '';

  @override
  Widget build(BuildContext context) {
    return Column(
      children: [
        if (_open == null)
          PanelHeader(
            title: 'Réglages',
            subtitle: '${catalog.adjustments.length} disponibles · ${widget.session.appliedAdjustments.length} ${widget.session.appliedAdjustments.length > 1 ? 'appliqués' : 'appliqué'}',
            onClose: widget.onClose,
          )
        else
          PanelHeader(
            title: _open!.name,
            subtitle: _open!.category,
            onClose: widget.onClose,
            actions: [
              IconAction(icon: Icons.arrow_back, tooltip: 'Retour', onPressed: () => setState(() => _open = null)),
            ],
          ),
        const Divider(height: 1),
        Expanded(
          child: _open == null ? _buildList(context) : _buildDetail(context, _open!),
        ),
      ],
    );
  }

  Widget _buildList(BuildContext context) {
    final session = widget.session;
    final categories = ['Toutes', ...{for (final a in catalog.adjustments) a.category}];
    final query = _query.trim().toLowerCase();
    final filtered = catalog.adjustments.where((a) {
      final byCategory = _category == 'Toutes' || a.category == _category;
      final byQuery = query.isEmpty || a.name.toLowerCase().contains(query) || a.summary.toLowerCase().contains(query);
      return byCategory && byQuery;
    }).toList();

    return ListView(
      padding: const EdgeInsets.only(bottom: Gaps.xl),
      children: [
        PanelSearchField(
          hint: 'Rechercher un réglage',
          onChanged: (v) => setState(() => _query = v),
        ),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
          child: ChoicePillWrap(
            options: categories,
            value: _category,
            fontSize: 10.5,
            onChanged: (c) => setState(() => _category = c),
          ),
        ),
        if (session.appliedAdjustments.isNotEmpty) ...[
          const SectionTitle('Appliqués au document'),
          for (final applied in session.appliedAdjustments)
            _AppliedRow(
              applied: applied,
              session: session,
              onOpen: () => setState(() => _open = applied.spec),
            ),
        ],
        const SectionTitle('Bibliothèque'),
        for (final a in filtered)
          _AdjustmentTile(
            spec: a,
            onTap: () => setState(() => _open = a),
          ),
        if (filtered.isEmpty)
          const EmptyState(icon: Icons.search_off, title: 'Aucun réglage', message: 'Modifie la recherche ou la catégorie.'),
      ],
    );
  }

  Widget _buildDetail(BuildContext context, AdjustmentSpec spec) {
    final session = widget.session;
    final owner = 'draft:${spec.id}';

    return Column(
      children: [
        Expanded(
          child: ListView(
            padding: const EdgeInsets.only(bottom: Gaps.m),
            children: [
              Container(
                margin: const EdgeInsets.all(Gaps.m),
                padding: const EdgeInsets.all(Gaps.m),
                decoration: BoxDecoration(
                  color: Pal.surfaceAlt,
                  borderRadius: BorderRadius.circular(Radii.m),
                  border: Border.all(color: Pal.border),
                ),
                child: Row(
                  children: [
                    Icon(adjustmentCategoryIcon(spec.category), size: 18, color: Pal.accent),
                    const SizedBox(width: Gaps.m),
                    Expanded(
                      child: Text(
                        spec.summary.isEmpty ? spec.name : spec.summary,
                        style: const TextStyle(fontSize: 12, color: Pal.textDim, height: 1.35),
                      ),
                    ),
                  ],
                ),
              ),
              ControlList(session: session, ownerId: owner, controls: spec.controls),
              const SizedBox(height: Gaps.m),
              const SectionTitle('Options du calque de réglage'),
              ControlList(
                session: session,
                ownerId: 'draftLayer:${spec.id}',
                controls: [
                  ControlSpec(
                    id: 'blend',
                    label: 'Mode de fusion',
                    kind: ControlKind.choice,
                    options: catalog.blendModes,
                    defaultChoice: 'Normal',
                  ),
                  sld('opacity', 'Opacité', 0, 1, 1, unit: '%'),
                  tog('clip', 'Écrêter sur le calque inférieur'),
                ],
              ),
            ],
          ),
        ),
        PanelApplyBar(
          onReset: () => session.resetOwner(owner),
          onApply: () {
            session.applyAdjustment(spec);
            setState(() => _open = null);
            showToast(context, 'Calque de réglage « ${spec.name} » ajouté');
          },
        ),
      ],
    );
  }

}

class _AppliedRow extends StatelessWidget {
  const _AppliedRow({required this.applied, required this.session, required this.onOpen});

  final AppliedAdjustment applied;
  final ImaginSession session;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onOpen,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: Gaps.m, vertical: 6),
        child: Row(
          children: [
            const Icon(Icons.tune, size: 15, color: Pal.accent),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                applied.spec.name,
                style: TextStyle(fontSize: 12, color: applied.enabled ? Pal.text : Pal.textFaint),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            Transform.scale(
              scale: 0.7,
              child: Switch(
                value: applied.enabled,
                onChanged: (_) => session.toggleAdjustment(applied.instanceId),
              ),
            ),
            IconAction(
              icon: Icons.delete_outline,
              tooltip: 'Retirer',
              onPressed: () => session.removeAdjustment(applied.instanceId),
            ),
          ],
        ),
      ),
    );
  }
}

class _AdjustmentTile extends StatelessWidget {
  const _AdjustmentTile({required this.spec, required this.onTap});

  final AdjustmentSpec spec;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: Gaps.m, vertical: 7),
        child: Row(
          children: [
            Container(
              width: 30,
              height: 30,
              decoration: BoxDecoration(
                color: Pal.surfaceAlt,
                borderRadius: BorderRadius.circular(Radii.s),
                border: Border.all(color: Pal.border),
              ),
              child: Icon(
                adjustmentCategoryIcon(spec.category),
                size: 15,
                color: Pal.textDim,
              ),
            ),
            const SizedBox(width: Gaps.m),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(spec.name, style: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w500)),
                  if (spec.summary.isNotEmpty)
                    Text(spec.summary, style: const TextStyle(fontSize: 10.5, color: Pal.textFaint), maxLines: 1, overflow: TextOverflow.ellipsis),
                ],
              ),
            ),
            const Icon(Icons.chevron_right, size: 16, color: Pal.textFaint),
          ],
        ),
      ),
    );
  }
}
