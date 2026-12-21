import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/controls.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import '../floating_photo_card.dart';
import 'category_icons.dart';
import 'control_list.dart';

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

const Map<String, String> _foldMap = {
  'à': 'a',
  'á': 'a',
  'â': 'a',
  'ä': 'a',
  'ã': 'a',
  'å': 'a',
  'æ': 'ae',
  'ç': 'c',
  'è': 'e',
  'é': 'e',
  'ê': 'e',
  'ë': 'e',
  'ì': 'i',
  'í': 'i',
  'î': 'i',
  'ï': 'i',
  'ñ': 'n',
  'ò': 'o',
  'ó': 'o',
  'ô': 'o',
  'ö': 'o',
  'õ': 'o',
  'œ': 'oe',
  'ù': 'u',
  'ú': 'u',
  'û': 'u',
  'ü': 'u',
  'ý': 'y',
  'ÿ': 'y',
};

/// Minuscule et sans accents, pour une recherche tolérante (« sepia » trouve
/// « Sépia »).
String _fold(String value) {
  final buffer = StringBuffer();
  for (final rune in value.toLowerCase().runes) {
    final ch = String.fromCharCode(rune);
    buffer.write(_foldMap[ch] ?? ch);
  }
  return buffer.toString();
}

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

class _EffectsPanelState extends State<EffectsPanel> {
  final TextEditingController _searchController = TextEditingController();
  EffectSpec? _open;
  String _category = 'Toutes';
  String _query = '';

  @override
  void initState() {
    super.initState();
    widget.session.addListener(_onSessionChanged);
  }

  @override
  void didUpdateWidget(covariant EffectsPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
    }
  }

  @override
  void dispose() {
    widget.session.removeListener(_onSessionChanged);
    _searchController.dispose();
    super.dispose();
  }

  void _onSessionChanged() {
    if (mounted) setState(() {});
  }

  void _resetBrowserFilters() {
    _category = 'Toutes';
    _query = '';
    _searchController.clear();
  }

  /// Revient au navigateur en gardant champ et filtres synchronisés.
  void _backToBrowser() {
    setState(() {
      _open = null;
      _resetBrowserFilters();
    });
  }

  @override
  Widget build(BuildContext context) {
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
    if (widget.floating) {
      return PhotoFloatingCard(
        panelId: 'Effets',
        title: title,
        subtitle: subtitle,
        actions: actions,
        onClose: widget.onClose,
        child: content,
      );
    }
    return Column(
      children: [
        PanelHeader(
          title: title,
          subtitle: subtitle,
          onClose: widget.onClose,
          actions: actions,
        ),
        const Divider(height: 1),
        Expanded(child: content),
      ],
    );
  }

  Widget _buildBrowser(BuildContext context) {
    final categories = [
      'Toutes',
      ...{for (final e in catalog.effects) e.category},
    ];
    final q = _fold(_query.trim());
    final filtered = catalog.effects
        .where(
          (e) =>
              (_category == 'Toutes' || e.category == _category) &&
              (q.isEmpty || _fold(e.name).contains(q)),
        )
        .toList();

    return Column(
      children: [
        _buildEffectStack(context),
        const Divider(height: 1),
        Padding(
          padding: const EdgeInsets.all(Gaps.m),
          child: TextField(
            key: const ValueKey('effects-search-field'),
            controller: _searchController,
            onChanged: (v) => setState(() => _query = v),
            textInputAction: TextInputAction.search,
            style: const TextStyle(fontSize: 12.5),
            decoration: InputDecoration(
              isDense: true,
              hintText: 'Rechercher un effet',
              hintStyle: const TextStyle(fontSize: 12.5, color: Pal.textFaint),
              prefixIcon: const Icon(
                Icons.search,
                size: 17,
                color: Pal.textFaint,
              ),
              suffixIcon: _query.isEmpty
                  ? null
                  : IconButton(
                      tooltip: 'Effacer la recherche',
                      icon: const Icon(Icons.close, size: 16),
                      color: Pal.textFaint,
                      onPressed: () {
                        _searchController.clear();
                        setState(() => _query = '');
                      },
                    ),
              filled: true,
              fillColor: Pal.surfaceAlt,
              contentPadding: const EdgeInsets.symmetric(vertical: 10),
              border: OutlineInputBorder(
                borderRadius: BorderRadius.circular(Radii.s),
                borderSide: BorderSide.none,
              ),
            ),
          ),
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
