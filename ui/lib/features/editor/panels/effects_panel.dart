import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/controls.dart';
import '../../../domain/session.dart';
import 'category_icons.dart';
import 'control_list.dart';

class EffectsPanel extends StatefulWidget {
  const EffectsPanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  State<EffectsPanel> createState() => _EffectsPanelState();
}

class _EffectsPanelState extends State<EffectsPanel> {
  EffectSpec? _open;
  String _category = 'Toutes';
  String _query = '';

  @override
  Widget build(BuildContext context) {
    return Column(
      children: [
        if (_open == null)
          PanelHeader(
            title: 'Effets',
            subtitle: '${catalog.effects.length} effets · ${catalog.effects.map((e) => e.category).toSet().length} catégories',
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
        Expanded(child: _open == null ? _buildBrowser(context) : _buildDetail(context, _open!)),
      ],
    );
  }

  Widget _buildBrowser(BuildContext context) {
    final categories = ['Toutes', ...{for (final e in catalog.effects) e.category}];
    final q = _query.trim().toLowerCase();
    final filtered = catalog.effects
        .where((e) => (_category == 'Toutes' || e.category == _category) && (q.isEmpty || e.name.toLowerCase().contains(q)))
        .toList();

    return Column(
      children: [
        PanelSearchField(
          hint: 'Rechercher un effet',
          onChanged: (v) => setState(() => _query = v),
        ),
        ChoicePillScroller(
          options: categories,
          value: _category,
          fontSize: 10.5,
          onChanged: (c) => setState(() => _category = c),
        ),
        const SizedBox(height: Gaps.s),
        Expanded(
          child: filtered.isEmpty
              ? const EmptyState(icon: Icons.search_off, title: 'Aucun effet')
              : GridView.builder(
                  padding: const EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.xl),
                  gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
                    maxCrossAxisExtent: 160,
                    mainAxisSpacing: Gaps.s,
                    crossAxisSpacing: Gaps.s,
                    childAspectRatio: 1.3,
                  ),
                  itemCount: filtered.length,
                  itemBuilder: (context, i) => _EffectCard(
                    spec: filtered[i],
                    onTap: () => setState(() => _open = filtered[i]),
                  ),
                ),
        ),
      ],
    );
  }

  Widget _buildDetail(BuildContext context, EffectSpec spec) {
    final session = widget.session;
    final owner = 'effect:${spec.id}';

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
                    Icon(effectCategoryIcon(spec.category), size: 18, color: Pal.accent),
                    const SizedBox(width: Gaps.m),
                    Expanded(
                      child: Text(
                        'Aperçu en direct du viewport · appliqué comme effet non destructif',
                        style: const TextStyle(fontSize: 11.5, color: Pal.textDim, height: 1.35),
                      ),
                    ),
                    BadgeTag('NON DESTRUCTIF', color: Pal.good),
                  ],
                ),
              ),
              ControlList(session: session, ownerId: owner, controls: spec.controls),
              const SectionTitle('Options'),
              ControlList(
                session: session,
                ownerId: 'effectMeta:${spec.id}',
                controls: [
                  sld('opacity', 'Opacité', 0, 1, 1, unit: '%'),
                  cho('blend', 'Mode de fusion', catalog.blendModes),
                  tog('mask', 'Limiter au masque du calque', value: true),
                ],
              ),
            ],
          ),
        ),
        PanelApplyBar(
          applyIcon: Icons.auto_awesome,
          onReset: () => session.resetOwner(owner),
          onApply: () {
            session.pushHistory('Effet — ${spec.name}', Icons.auto_awesome);
            setState(() => _open = null);
            showToast(context, 'Effet « ${spec.name} » ajouté au calque actif');
          },
        ),
      ],
    );
  }

}

class _EffectCard extends StatelessWidget {
  const _EffectCard({required this.spec, required this.onTap});

  final EffectSpec spec;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Pal.surfaceAlt,
      borderRadius: BorderRadius.circular(Radii.m),
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(Radii.m),
        child: Container(
          padding: const EdgeInsets.all(9),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(Radii.m),
            border: Border.all(color: Pal.border),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Container(
                height: 28,
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(6),
                  gradient: LinearGradient(
                    begin: Alignment.topLeft,
                    end: Alignment.bottomRight,
                    colors: [
                      Pal.accent.withValues(alpha: 0.35),
                      Pal.surfaceHigh,
                    ],
                  ),
                ),
                child: Center(
                  child: Icon(
                    effectCategoryIcon(spec.category),
                    size: 15,
                    color: Pal.text,
                  ),
                ),
              ),
              const SizedBox(height: 4),
              Text(
                spec.name,
                style: const TextStyle(fontSize: 11, fontWeight: FontWeight.w600, height: 1.15),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
              const SizedBox(height: 1),
              Text(
                spec.category,
                style: const TextStyle(fontSize: 9, color: Pal.textFaint, height: 1.1),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ],
          ),
        ),
      ),
    );
  }
}
