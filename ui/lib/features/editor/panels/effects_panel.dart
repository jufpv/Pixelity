import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/session_listenable.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/controls.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import 'catalog_browser.dart';
import 'category_icons.dart';
import 'control_list.dart';
import 'panel_scaffold.dart';

/// Options communes à tous les effets (propriétaire `effectMeta:<id>`).
const List<ControlSpec> _effectMetaControls = [
  ControlSpec(
    id: 'opacity',
    label: 'Opacité',
    kind: ControlKind.slider,
    min: 0,
    max: 1,
    defaultValue: 1,
    step: 0.01,
    unit: '%',
  ),
  ControlSpec(
    id: 'blend',
    label: 'Mode de fusion',
    kind: ControlKind.choice,
    options: catalog.blendModes,
    defaultChoice: 'Normal',
  ),
  ControlSpec(
    id: 'mask',
    label: 'Limiter au masque du calque',
    kind: ControlKind.toggle,
    defaultValue: 1,
  ),
];

class EffectsPanel extends StatefulWidget {
  const EffectsPanel({
    super.key,
    required this.session,
    this.onClose,
    this.floating = false,
  });

  final PixelitySession session;
  final VoidCallback? onClose;

  /// Rend le panneau sous forme de carte flottante (sans en-tête de panneau
  /// latéral) pour être hébergé dans une `FloatingWindow`.
  final bool floating;

  @override
  State<EffectsPanel> createState() => _EffectsPanelState();
}

final List<String> _effectCategories = List<String>.unmodifiable(
  catalogCategories(catalog.effects.map((effect) => effect.category)),
);

class _EffectsPanelState extends State<EffectsPanel> {
  final CatalogBrowserController _browser = CatalogBrowserController();
  EffectSpec? _open;
  String _filterKey = '';
  List<EffectSpec> _filteredEffects = const [];

  @override
  void dispose() {
    _browser.dispose();
    super.dispose();
  }

  void _resetBrowserFilters() {
    _browser.reset();
  }

  /// Revient au navigateur en gardant champ et filtres synchronisés.
  void _backToBrowser() {
    setState(() {
      _open = null;
      _resetBrowserFilters();
    });
  }

  String _signature(PixelitySession session) {
    final layer = session.selectedLayer;
    final buffer = StringBuffer()
      ..write('open:${_open?.id ?? ''}|')
      ..write('layer:${layer?.id ?? ''}:${layer?.name ?? ''}|');
    if (layer != null) {
      for (final fx in layer.effects) {
        buffer.write('${fx.id}:${fx.effectId}:${fx.enabled ? 1 : 0};');
      }
    }
    final open = _open;
    if (open != null) {
      _writeControlSignature(buffer, session, 'effect:${open.id}', open.controls);
      _writeControlSignature(
        buffer,
        session,
        'effectMeta:${open.id}',
        _effectMetaControls,
      );
    }
    return buffer.toString();
  }

  static void _writeControlSignature(
    StringBuffer buffer,
    PixelitySession session,
    String ownerId,
    List<ControlSpec> controls,
  ) {
    for (final control in controls) {
      buffer
        ..write(ownerId)
        ..write('/')
        ..write(control.id)
        ..write('=');
      if (control.kind == ControlKind.choice) {
        buffer.write(session.choiceValue(ownerId, control));
      } else if (control.kind != ControlKind.action) {
        buffer.write(session.numberValue(ownerId, control));
      }
      buffer.write(';');
    }
  }

  @override
  Widget build(BuildContext context) {
    return SessionListenableBuilder(
      session: widget.session,
      signature: _signature,
      builder: _buildContent,
    );
  }

  Widget _buildContent(BuildContext context) {
    final title = _open?.name ?? 'Effets';
    final subtitle = _open == null
        ? '${catalog.effects.length} effets · ${catalog.effects.map((e) => e.category).toSet().length} catégories'
        : _open!.category;
    final actions = <Widget>[
      if (_open != null)
        IconAction(
          icon: Icons.arrow_back,
          tooltip: 'Retour',
          onPressed: _backToBrowser,
        ),
    ];
    final content = _open == null
        ? _buildBrowser(context)
        : _buildDetail(context, _open!);
    return PanelScaffold(
      title: title,
      subtitle: subtitle,
      actions: actions,
      onClose: widget.onClose,
      floating: widget.floating,
      floatingPanelId: 'Effets',
      child: content,
    );
  }

  List<EffectSpec> _filtered() {
    final key = '${_browser.category}\u0001${_browser.query}';
    if (key != _filterKey) {
      _filterKey = key;
      _filteredEffects = catalog.effects
          .where(
            (effect) => _browser.matches(
              name: effect.name,
              category: effect.category,
            ),
          )
          .toList(growable: false);
    }
    return _filteredEffects;
  }

  Widget _buildBrowser(BuildContext context) {
    final categories = _effectCategories;
    final filtered = _filtered();

    return Column(
      children: [
        _buildEffectStack(context),
        const Divider(height: 1),
        PanelSearchField(
          fieldKey: const ValueKey('effects-search-field'),
          controller: _browser.searchController,
          clearable: true,
          hint: 'Rechercher un effet',
          onChanged: (v) => setState(() => _browser.query = v),
        ),
        ChoicePillScroller(
          options: categories,
          value: _browser.category,
          fontSize: 10.5,
          onChanged: (c) => setState(() => _browser.category = c),
        ),
        const SizedBox(height: Gaps.s),
        Expanded(
          child: filtered.isEmpty
              ? const EmptyState(icon: Icons.search_off, title: 'Aucun effet')
              : GridView.builder(
                  padding: const EdgeInsets.fromLTRB(
                    Gaps.m,
                    0,
                    Gaps.m,
                    Gaps.xl,
                  ),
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

  Widget _buildEffectStack(BuildContext context) {
    final session = widget.session;
    final layer = session.selectedLayer;
    final effects = layer?.effects ?? const <EffectInstance>[];

    return Container(
      key: const ValueKey('effects-stack'),
      width: double.infinity,
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.s, Gaps.s),
      color: Pal.surfaceAlt,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              const Icon(
                Icons.auto_awesome_outlined,
                size: 15,
                color: Pal.accent,
              ),
              const SizedBox(width: 6),
              Expanded(
                child: Text(
                  layer == null
                      ? 'Pile d\'effets'
                      : 'Pile d\'effets — ${layer.name}',
                  style: const TextStyle(
                    fontSize: 11.5,
                    fontWeight: FontWeight.w600,
                  ),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
              if (layer != null && effects.isNotEmpty)
                TextButton.icon(
                  key: const ValueKey('effects-rasterize'),
                  onPressed: () {
                    session.rasterizeEffects(layer.id);
                    showToast(
                      context,
                      'Effets rastérisés sur « ${layer.name} »',
                    );
                  },
                  icon: const Icon(Icons.layers_clear, size: 14),
                  label: const Text(
                    'Rastériser',
                    style: TextStyle(fontSize: 11),
                  ),
                  style: TextButton.styleFrom(
                    padding: const EdgeInsets.symmetric(horizontal: 8),
                    minimumSize: const Size(0, 28),
                    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                  ),
                ),
            ],
          ),
          if (layer == null)
            const Padding(
              padding: EdgeInsets.only(top: 4),
              child: Text(
                'Aucun calque sélectionné',
                style: TextStyle(fontSize: 10.5, color: Pal.textFaint),
              ),
            )
          else if (effects.isEmpty)
            const Padding(
              key: ValueKey('effects-stack-empty'),
              padding: EdgeInsets.only(top: 4),
              child: Text(
                'Aucun effet sur ce calque — choisissez un effet ci-dessous',
                style: TextStyle(fontSize: 10.5, color: Pal.textFaint),
              ),
            )
          else
            ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 176),
              child: ListView.separated(
                shrinkWrap: true,
                padding: const EdgeInsets.only(top: 4),
                itemCount: effects.length,
                separatorBuilder: (_, _) => const SizedBox(height: 3),
                itemBuilder: (context, i) => _buildStackItem(
                  context,
                  layer,
                  effects[i],
                  i,
                  effects.length,
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildStackItem(
    BuildContext context,
    PixelityLayer layer,
    EffectInstance fx,
    int index,
    int count,
  ) {
    final session = widget.session;
    final spec = catalog.effectById(fx.effectId);
    final name = spec?.name ?? 'Effet inconnu — ${fx.effectId}';
    final dim = !fx.enabled;

    return Container(
      key: ValueKey('effect-instance-${fx.id}'),
      padding: const EdgeInsets.fromLTRB(8, 2, 0, 2),
      decoration: BoxDecoration(
        color: Pal.surface,
        borderRadius: BorderRadius.circular(Radii.s),
        border: Border.all(color: Pal.border),
      ),
      child: Row(
        children: [
          IconButton(
            key: ValueKey('effect-toggle-${fx.id}'),
            tooltip: fx.enabled ? 'Désactiver' : 'Activer',
            onPressed: () => session.toggleEffect(layer.id, fx.id),
            icon: Icon(
              fx.enabled
                  ? Icons.visibility_outlined
                  : Icons.visibility_off_outlined,
              size: 15,
              color: fx.enabled ? Pal.textDim : Pal.textFaint,
            ),
            visualDensity: VisualDensity.compact,
            constraints: const BoxConstraints.tightFor(width: 28, height: 28),
            padding: EdgeInsets.zero,
          ),
          if (spec == null)
            const Padding(
              padding: EdgeInsets.only(right: 4),
              child: Tooltip(
                message: 'Effet inconnu du catalogue',
                child: Icon(
                  Icons.warning_amber_outlined,
                  size: 14,
                  color: Pal.warn,
                ),
              ),
            ),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(
                  name,
                  style: TextStyle(
                    fontSize: 11.5,
                    fontWeight: FontWeight.w500,
                    color: dim ? Pal.textFaint : Pal.text,
                    decoration: dim ? TextDecoration.lineThrough : null,
                  ),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
                if (spec == null)
                  const Text(
                    'Effet inconnu — conservé et annulable',
                    style: TextStyle(fontSize: 9.5, color: Pal.warn),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  )
                else if (!fx.enabled)
                  const Text(
                    'Désactivé',
                    style: TextStyle(fontSize: 9.5, color: Pal.textFaint),
                  ),
              ],
            ),
          ),
          IconButton(
            key: ValueKey('effect-up-${fx.id}'),
            tooltip: 'Monter',
            onPressed: index == 0
                ? null
                : () => session.moveEffect(layer.id, fx.id, -1),
            icon: const Icon(Icons.arrow_upward, size: 14),
            visualDensity: VisualDensity.compact,
            constraints: const BoxConstraints.tightFor(width: 26, height: 26),
            padding: EdgeInsets.zero,
          ),
          IconButton(
            key: ValueKey('effect-down-${fx.id}'),
            tooltip: 'Descendre',
            onPressed: index == count - 1
                ? null
                : () => session.moveEffect(layer.id, fx.id, 1),
            icon: const Icon(Icons.arrow_downward, size: 14),
            visualDensity: VisualDensity.compact,
            constraints: const BoxConstraints.tightFor(width: 26, height: 26),
            padding: EdgeInsets.zero,
          ),
          IconButton(
            key: ValueKey('effect-remove-${fx.id}'),
            tooltip: 'Supprimer',
            onPressed: () => session.removeEffect(layer.id, fx.id),
            icon: const Icon(Icons.delete_outline, size: 15),
            visualDensity: VisualDensity.compact,
            constraints: const BoxConstraints.tightFor(width: 26, height: 26),
            padding: EdgeInsets.zero,
          ),
        ],
      ),
    );
  }

  void _applyPreset(
    BuildContext context,
    EffectSpec spec,
    catalog.EffectPreset preset,
  ) {
    final owner = 'effect:${spec.id}';
    final session = widget.session;
    session.resetOwner(owner);
    for (final entry in preset.numbers.entries) {
      session.setNumber(owner, entry.key, entry.value);
    }
    for (final entry in preset.choices.entries) {
      session.setChoice(owner, entry.key, entry.value);
    }
    showToast(context, 'Preset « ${preset.name} » appliqué');
  }

  void _copyDraftToInstance(EffectSpec spec, String instanceId) {
    final session = widget.session;
    final source = 'effect:${spec.id}';
    final target = 'effect:$instanceId';
    for (final control in spec.controls) {
      switch (control.kind) {
        case ControlKind.slider:
        case ControlKind.toggle:
        case ControlKind.color:
          session.setNumber(
            target,
            control.id,
            session.numberValue(source, control),
          );
        case ControlKind.choice:
          session.setChoice(
            target,
            control.id,
            session.choiceValue(source, control),
          );
        case ControlKind.action:
          break;
      }
    }
    final metaSource = 'effectMeta:${spec.id}';
    final metaTarget = 'effectMeta:$instanceId';
    for (final control in _effectMetaControls) {
      switch (control.kind) {
        case ControlKind.choice:
          session.setChoice(
            metaTarget,
            control.id,
            session.choiceValue(metaSource, control),
          );
        case ControlKind.slider:
        case ControlKind.toggle:
        case ControlKind.color:
          session.setNumber(
            metaTarget,
            control.id,
            session.numberValue(metaSource, control),
          );
        case ControlKind.action:
          break;
      }
    }
  }

  Widget _buildDetail(BuildContext context, EffectSpec spec) {
    final session = widget.session;
    final owner = 'effect:${spec.id}';
    final metaOwner = 'effectMeta:${spec.id}';
    final presets = catalog.effectPresetsFor(spec.id);

    return Column(
      children: [
        Expanded(
          child: ListView(
            padding: const EdgeInsets.only(bottom: Gaps.m),
            children: [
              InfoCard(
                icon: effectCategoryIcon(spec.category),
                message: 'Aperçu en direct du viewport · appliqué comme effet non destructif',
                trailing: const BadgeTag('NON DESTRUCTIF', color: Pal.good),
              ),
              ControlList(
                session: session,
                ownerId: owner,
                controls: spec.controls,
              ),
              if (presets.isNotEmpty) ...[
                const SectionTitle('Presets'),
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                  child: Wrap(
                    spacing: Gaps.s,
                    runSpacing: Gaps.s,
                    children: [
                      for (final preset in presets)
                        OutlinedButton(
                          key: ValueKey('effect-preset-${preset.id}'),
                          onPressed: () => _applyPreset(context, spec, preset),
                          style: OutlinedButton.styleFrom(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 10,
                              vertical: 6,
                            ),
                            minimumSize: const Size(0, 30),
                            tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                            textStyle: const TextStyle(fontSize: 11.5),
                          ),
                          child: Text(preset.name),
                        ),
                    ],
                  ),
                ),
              ],
              const SectionTitle('Options'),
              ControlList(
                session: session,
                ownerId: metaOwner,
                controls: _effectMetaControls,
              ),
            ],
          ),
        ),
        PanelApplyBar(
          applyIcon: Icons.auto_awesome,
          onReset: () {
            session.resetOwner(owner);
            session.resetOwner(metaOwner);
          },
          onApply: () {
            final layer = session.selectedLayer;
            if (layer == null) {
              showToast(
                context,
                'Sélectionnez un calque pour ajouter l\'effet',
              );
              return;
            }
            final before = layer.effects.map((fx) => fx.id).toSet();
            session.addEffect(layer.id, spec.id);
            final added = layer.effects
                .where((fx) => !before.contains(fx.id))
                .toList();
            if (added.isEmpty) {
              showToast(context, 'Impossible d\'ajouter « ${spec.name} »');
              return;
            }
            _copyDraftToInstance(spec, added.last.id);
            setState(() {
              _open = null;
              _resetBrowserFilters();
            });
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
                style: const TextStyle(
                  fontSize: 11,
                  fontWeight: FontWeight.w600,
                  height: 1.15,
                ),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
              const SizedBox(height: 1),
              Text(
                spec.category,
                style: const TextStyle(
                  fontSize: 9,
                  color: Pal.textFaint,
                  height: 1.1,
                ),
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
