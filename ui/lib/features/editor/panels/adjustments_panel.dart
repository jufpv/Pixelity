import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/controls.dart';
import '../../../domain/session.dart';
import 'category_icons.dart';
import 'control_list.dart';
import 'curve_editor.dart';
import 'histogram_view.dart';

/// Presse-papiers de réglages en session (ADJ-14).
///
/// Copie les valeurs courantes d'un réglage appliqué ou d'un brouillon, et les
/// recolle sur un autre propriétaire en respectant les identifiants de
/// contrôles communs.
class AdjustmentClipboard {
  AdjustmentClipboard._();

  static AdjustmentSpec? _spec;
  static Map<String, num> _numbers = const {};
  static Map<String, String> _choices = const {};

  static bool get hasData => _spec != null;
  static AdjustmentSpec? get spec => _spec;
  static int get count => _numbers.length + _choices.length;

  static void clear() {
    _spec = null;
    _numbers = const {};
    _choices = const {};
  }

  static void copy(ImaginSession session, String ownerId, AdjustmentSpec spec) {
    final values = _valuesOf(session, ownerId, spec);
    _spec = spec;
    _numbers = Map.unmodifiable(values.numbers);
    _choices = Map.unmodifiable(values.choices);
  }

  /// Colle les valeurs compatibles sur [ownerId] et renvoie le nombre de
  /// contrôles écrits.
  static int paste(ImaginSession session, String ownerId, AdjustmentSpec target) {
    if (_spec == null) return 0;
    var applied = 0;
    for (final control in target.controls) {
      switch (control.kind) {
        case ControlKind.choice:
          final value = _choices[control.id];
          if (value != null) {
            session.setChoice(ownerId, control.id, value);
            applied++;
          }
        case ControlKind.slider:
        case ControlKind.toggle:
        case ControlKind.color:
          final value = _numbers[control.id];
          if (value != null) {
            session.setNumber(ownerId, control.id, value);
            applied++;
          }
        case ControlKind.action:
          break;
      }
    }
    return applied;
  }
}

({Map<String, num> numbers, Map<String, String> choices}) _valuesOf(
  ImaginSession session,
  String ownerId,
  AdjustmentSpec spec,
) {
  final numbers = <String, num>{};
  final choices = <String, String>{};
  for (final control in spec.controls) {
    switch (control.kind) {
      case ControlKind.slider:
      case ControlKind.toggle:
      case ControlKind.color:
        numbers[control.id] = session.numberValue(ownerId, control);
      case ControlKind.choice:
        choices[control.id] = session.choiceValue(ownerId, control);
      case ControlKind.action:
        break;
    }
  }
  return (numbers: numbers, choices: choices);
}

class AdjustmentsPanel extends StatefulWidget {
  const AdjustmentsPanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  State<AdjustmentsPanel> createState() => _AdjustmentsPanelState();
}

class _AdjustmentsPanelState extends State<AdjustmentsPanel> {
  AdjustmentSpec? _open;
  String? _openInstanceId;
  String _category = 'Toutes';
  String _query = '';
  final List<catalog.AdjustmentPreset> _customPresets = [];
  int _customPresetSeq = 0;
  String? _activePresetId;

  ImaginSession get _session => widget.session;

  @override
  void initState() {
    super.initState();
    widget.session.addListener(_onSessionChanged);
  }

  @override
  void didUpdateWidget(AdjustmentsPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
    }
  }

  @override
  void dispose() {
    widget.session.removeListener(_onSessionChanged);
    super.dispose();
  }

  void _onSessionChanged() {
    if (mounted) setState(() {});
  }

  AppliedAdjustment? _findApplied(String? instanceId) {
    if (instanceId == null) return null;
    for (final applied in _session.appliedAdjustments) {
      if (applied.instanceId == instanceId) return applied;
    }
    return null;
  }

  void _openDraft(AdjustmentSpec spec) {
    _session.resetOwner('draft:${spec.id}');
    _session.resetOwner('draftLayer:${spec.id}');
    setState(() {
      _open = spec;
      _openInstanceId = null;
      _activePresetId = null;
    });
  }

  void _openApplied(AppliedAdjustment applied) {
    setState(() {
      _open = applied.spec;
      _openInstanceId = applied.instanceId;
      _activePresetId = null;
    });
  }

  void _closeDetail() {
    setState(() {
      _open = null;
      _openInstanceId = null;
      _activePresetId = null;
    });
  }

  void _applyPreset(catalog.AdjustmentPreset preset) {
    final spec = preset.spec;
    _session.applyAdjustmentWithControls(
      spec,
      numbers: preset.numbers,
      choices: preset.choices,
    );
    setState(() => _activePresetId = preset.id);
    showToast(context, 'Preset « ${preset.name} » appliqué');
  }

  void _savePreset(AdjustmentSpec spec, String ownerId) {
    final values = _valuesOf(_session, ownerId, spec);
    final sequence = ++_customPresetSeq;
    final preset = catalog.AdjustmentPreset(
      id: 'custom-$sequence',
      name: sequence == 1 ? 'Mon ${spec.name}' : 'Mon ${spec.name} $sequence',
      group: 'Personnalisé',
      description: 'Créé depuis ${spec.name}',
      adjustmentId: spec.id,
      numbers: Map.unmodifiable(values.numbers),
      choices: Map.unmodifiable(values.choices),
    );
    setState(() {
      _customPresets.add(preset);
      _activePresetId = preset.id;
    });
    showToast(context, 'Preset « ${preset.name} » enregistré');
  }

  void _copyValues(String ownerId, AdjustmentSpec spec) {
    AdjustmentClipboard.copy(_session, ownerId, spec);
    setState(() {});
    showToast(context, 'Réglages de « ${spec.name} » copiés');
  }

  void _pasteValues(String ownerId, AdjustmentSpec spec) {
    final count = AdjustmentClipboard.paste(_session, ownerId, spec);
    setState(() {});
    showToast(
      context,
      count == 0
          ? 'Aucun réglage compatible à coller'
          : 'Réglages collés sur « ${spec.name} »',
    );
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final open = _open;
    final applied = _findApplied(_openInstanceId);
    final showDetail = open != null && (_openInstanceId == null || applied != null);

    if (showDetail) {
      return Column(
        children: [
          PanelHeader(
            title: open.name,
            subtitle: applied != null ? '${open.category} · appliqué' : '${open.category} · aperçu',
            onClose: widget.onClose,
            actions: [
              _PreviewBypassButton(session: session),
              IconAction(
                key: const ValueKey('adjustments-detail-back'),
                icon: Icons.arrow_back,
                tooltip: 'Retour',
                onPressed: _closeDetail,
              ),
            ],
          ),
          const Divider(height: 1),
          Expanded(
            child: _buildDetail(context, open, applied),
          ),
        ],
      );
    }

    final appliedCount = session.appliedAdjustments.length;
    return Column(
      children: [
        PanelHeader(
          title: 'Réglages',
          subtitle:
              '${catalog.adjustments.length} disponibles · $appliedCount ${appliedCount > 1 ? 'appliqués' : 'appliqué'}',
          onClose: widget.onClose,
        ),
        const Divider(height: 1),
        Expanded(child: _buildList(context)),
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
    final presets = [...catalog.adjustmentPresets, ..._customPresets];
    final seenInstances = <String, int>{};

    String appliedKey(AppliedAdjustment applied) {
      final count = (seenInstances[applied.instanceId] ?? 0) + 1;
      seenInstances[applied.instanceId] = count;
      return count == 1
          ? 'applied-adjustment-${applied.instanceId}'
          : 'applied-adjustment-${applied.instanceId}-$count';
    }

    return ListView(
      padding: const EdgeInsets.only(bottom: Gaps.xl),
      children: [
        const SizedBox(height: Gaps.s),
        HistogramView(session: session),
        Padding(
          padding: const EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.s),
          child: Row(
            children: [
              const Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text('Comparaison avant / après', style: TextStyle(fontSize: 11.5, color: Pal.textDim)),
                    Text('Masque temporairement les réglages appliqués', style: TextStyle(fontSize: 10.5, color: Pal.textFaint)),
                  ],
                ),
              ),
              _PreviewBypassButton(session: session),
            ],
          ),
        ),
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
              key: ValueKey(appliedKey(applied)),
              applied: applied,
              session: session,
              onOpen: () => _openApplied(applied),
            ),
        ],
        const SectionTitle('Presets'),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
          child: Wrap(
            spacing: Gaps.xs,
            runSpacing: Gaps.xs,
            children: [
              for (final preset in presets)
                Tooltip(
                  message: '${preset.group} · ${preset.description}',
                  child: ChoicePill(
                    key: ValueKey('preset-${preset.id}'),
                    label: preset.name,
                    selected: _activePresetId == preset.id,
                    fontSize: 10.5,
                    onSelected: () => _applyPreset(preset),
                  ),
                ),
            ],
          ),
        ),
        const SectionTitle('Bibliothèque'),
        for (final a in filtered)
          _AdjustmentTile(
            key: ValueKey('adjustment-tile-${a.id}'),
            spec: a,
            onTap: () => _openDraft(a),
          ),
        if (filtered.isEmpty)
          const EmptyState(icon: Icons.search_off, title: 'Aucun réglage', message: 'Modifie la recherche ou la catégorie.'),
      ],
    );
  }

  Widget _buildDetail(BuildContext context, AdjustmentSpec spec, AppliedAdjustment? applied) {
    final session = widget.session;
    final owner = applied != null ? 'adj:${applied.instanceId}' : 'draft:${spec.id}';
    final layerOwner = applied != null ? 'adjLayer:${applied.instanceId}' : 'draftLayer:${spec.id}';
    final isCurves = spec.id == 'curves';

    double numberFor(String id, double fallback) {
      for (final control in spec.controls) {
        if (control.id == id) return session.numberValue(owner, control).toDouble();
      }
      return fallback;
    }

    String choiceFor(String id, String fallback) {
      for (final control in spec.controls) {
        if (control.id == id) return session.choiceValue(owner, control);
      }
      return fallback;
    }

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
                    const SizedBox(width: Gaps.s),
                    BadgeTag(
                      applied != null ? 'APPLIQUÉ' : 'APERÇU',
                      color: applied != null ? Pal.good : Pal.textFaint,
                    ),
                  ],
                ),
              ),
              if (isCurves)
                CurveEditor(
                  key: const ValueKey('curve-editor'),
                  strength: numberFor('strength', 0),
                  blackPoint: numberFor('blackPoint', 0),
                  whitePoint: numberFor('whitePoint', 1),
                  channel: choiceFor('channel', 'RVB'),
                ),
              ControlList(session: session, ownerId: owner, controls: spec.controls),
              const SectionTitle('Actions du réglage'),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    SecondaryButton(
                      key: const ValueKey('adjustments-copy'),
                      label: 'Copier les réglages',
                      icon: Icons.copy,
                      onPressed: () => _copyValues(owner, spec),
                    ),
                    const SizedBox(height: Gaps.s),
                    SecondaryButton(
                      key: const ValueKey('adjustments-paste'),
                      label: 'Coller les réglages',
                      icon: Icons.paste,
                      onPressed: AdjustmentClipboard.hasData
                          ? () => _pasteValues(owner, spec)
                          : null,
                    ),
                    const SizedBox(height: Gaps.s),
                    SecondaryButton(
                      key: const ValueKey('adjustments-save-preset'),
                      label: 'Enregistrer comme preset',
                      icon: Icons.bookmark_add_outlined,
                      onPressed: () => _savePreset(spec, owner),
                    ),
                  ],
                ),
              ),
              const SectionTitle('Options du calque de réglage'),
              ControlList(
                session: session,
                ownerId: layerOwner,
                controls: [
                  ControlSpec(
                    id: 'blend',
                    label: 'Mode de fusion',
                    kind: ControlKind.choice,
                    options: catalog.blendModes,
                    defaultChoice: 'Normal',
                  ),
                  sld('opacity', 'Opacité', 0, 1, 1, unit: '%'),
                  tog('clip', 'Écréter sur le calque inférieur'),
                ],
              ),
            ],
          ),
        ),
        PanelApplyBar(
          applyLabel: applied != null ? 'Terminé' : 'Appliquer',
          onReset: () {
            session.resetOwner(owner);
            if (applied == null) session.resetOwner(layerOwner);
            showToast(context, 'Réglage réinitialisé');
          },
          onApply: () {
            if (applied != null) {
              _closeDetail();
              showToast(context, 'Réglage « ${spec.name} » mis à jour');
              return;
            }
            final values = _valuesOf(session, owner, spec);
            session.applyAdjustmentWithControls(
              spec,
              numbers: values.numbers,
              choices: values.choices,
            );
            _closeDetail();
            showToast(context, 'Calque de réglage « ${spec.name} » ajouté');
          },
        ),
      ],
    );
  }
}

class _PreviewBypassButton extends StatelessWidget {
  const _PreviewBypassButton({required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final active = session.previewBypass;
    return Tooltip(
      message: active ? 'Afficher le rendu final' : 'Afficher l\'image avant réglages',
      child: Semantics(
        button: true,
        toggled: active,
        label: 'Avant / après',
        child: Material(
          color: active ? Pal.accent : Pal.surfaceAlt,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(Radii.pill),
            side: BorderSide(color: active ? Pal.accent : Pal.border),
          ),
          child: InkWell(
            key: const ValueKey('adjustments-preview-bypass'),
            onTap: () => session.setPreviewBypass(!session.previewBypass),
            borderRadius: BorderRadius.circular(Radii.pill),
            child: ConstrainedBox(
              constraints: const BoxConstraints(minWidth: 56, minHeight: 48),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 10),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  mainAxisAlignment: MainAxisAlignment.center,
                  children: [
                    Icon(
                      Icons.compare,
                      size: 15,
                      color: active ? Colors.white : Pal.textDim,
                    ),
                    const SizedBox(width: 4),
                    Text(
                      'Avant',
                      style: TextStyle(
                        fontSize: 11.5,
                        fontWeight: FontWeight.w600,
                        color: active ? Colors.white : Pal.textDim,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _AppliedRow extends StatelessWidget {
  const _AppliedRow({
    super.key,
    required this.applied,
    required this.session,
    required this.onOpen,
  });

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
  const _AdjustmentTile({super.key, required this.spec, required this.onTap});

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
