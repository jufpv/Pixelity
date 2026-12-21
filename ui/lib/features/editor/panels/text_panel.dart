import 'package:material_ui/material_ui.dart';

import '../../../core/session_listenable.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart' as catalog;
import '../../../domain/controls.dart';
import '../../../domain/model_digest.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import '../text_tool_controller.dart';
import 'model_controls.dart';
import 'panel_scaffold.dart';

/// Polices OFL disponibles pour les calques texte (M7).
const List<String> kTextFontFamilies = catalog.textFontFamilies;

const Map<String, int> _weightLabels = <String, int>{
  'Light 300': 300,
  'Regular 400': 400,
  'Medium 500': 500,
  'Semibold 600': 600,
  'Bold 700': 700,
  'Black 900': 900,
};

final List<ControlSpec> _textTypographyControls = [
  const ControlSpec(
    id: 'align',
    label: 'Alignement',
    kind: ControlKind.choice,
    options: catalog.textAlignOptions,
    defaultChoice: 'Gauche',
  ),
  const ControlSpec(
    id: 'ligatures',
    label: 'Ligatures',
    hint: 'Ligatures typographiques optionnelles',
    kind: ControlKind.toggle,
    defaultValue: 1,
  ),
];

final List<ControlSpec> _textPositionControls = [
  const ControlSpec(
    id: 'pos-x',
    label: 'Position X',
    kind: ControlKind.slider,
    min: 0,
    max: 4000,
    step: 1,
    defaultValue: 0,
    unit: 'px',
  ),
  const ControlSpec(
    id: 'pos-y',
    label: 'Position Y',
    kind: ControlKind.slider,
    min: 0,
    max: 4000,
    step: 1,
    defaultValue: 0,
    unit: 'px',
  ),
];

/// Panneau des options avancées des calques texte (« Plus d'options »).
///
/// La couleur, le corps, l'interlettrage et l'interligne sont édités depuis la
/// pilule de l'outil, le contenu directement dans le canevas ; le panneau ne
/// répète pas ces contrôles.
class TextPanel extends StatefulWidget {
  const TextPanel({
    super.key,
    required this.session,
    this.onClose,
    this.controller,
  });

  final PixelitySession session;
  final VoidCallback? onClose;

  /// Demandes d'édition de contenu (création au tap, double-tap…).
  final TextToolController? controller;

  @override
  State<TextPanel> createState() => _TextPanelState();
}

class _TextPanelState extends State<TextPanel> {
  PixelitySession get _session => widget.session;

  PixelityLayer? get _selected {
    final layer = _session.selectedLayer;
    if (layer == null || layer.kind != LayerKind.text) return null;
    return layer;
  }

  TextData _dataOf(PixelityLayer layer) => layer.text ?? const TextData();

  void _update(TextData data) {
    final layer = _selected;
    if (layer == null) return;
    _session.updateTextLayer(layer.id, data);
  }

  void _updateWith(TextData Function(TextData) transform) {
    final layer = _selected;
    if (layer == null) return;
    _update(transform(_dataOf(layer)));
  }

  void _addText() {
    _session.addTextLayer(const TextData(x: 40, y: 80));
    showToast(context, 'Calque texte ajouté');
  }

  String _signature(PixelitySession session) {
    final layer = session.selectedLayer;
    final selected = layer != null && layer.kind == LayerKind.text
        ? layer
        : null;
    final doc = session.document;
    final buffer = StringBuffer()
      ..write(selected?.id ?? '')
      ..write('|')
      ..write(textDigest(selected?.text))
      ..write('|doc:${doc?.width ?? 0}x${doc?.height ?? 0}');
    return buffer.toString();
  }

  @override
  Widget build(BuildContext context) {
    return SessionListenableBuilder(
      session: _session,
      signature: _signature,
      builder: _buildContent,
    );
  }

  Widget _buildContent(BuildContext context) {
    final layer = _selected;
    final data = layer == null ? null : _dataOf(layer);
    return PanelScaffold(
      title: 'Plus d\'options',
      panelId: 'Texte',
      subtitle: layer == null
          ? 'Typographie et mise en forme'
          : '${data!.fontFamily} · ${data.fontSize.round()} px',
      onClose: widget.onClose,
      child: layer == null || data == null
          ? _NoTextLayer(onAdd: _addText)
          : _buildEditor(context, layer, data),
    );
  }

  ModelControlBinding _bindingFor(TextData data) {
    return ModelControlBinding(
      numberValue: (id) => switch (id) {
        'ligatures' => data.ligatures ? 1 : 0,
        'pos-x' => data.x,
        'pos-y' => data.y,
        _ => 0,
      },
      choiceValue: (id) => switch (id) {
        'align' =>
          catalog.textAlignValues.entries
              .firstWhere(
                (entry) => entry.value == data.align,
                orElse: () => const MapEntry('Gauche', 'left'),
              )
              .key,
        _ => '',
      },
      setNumber: (id, value) {
        switch (id) {
          case 'ligatures':
            _updateWith((d) => d.copyWith(ligatures: value > 0.5));
          case 'pos-x':
            _updateWith((d) => d.copyWith(x: value.roundToDouble()));
          case 'pos-y':
            _updateWith((d) => d.copyWith(y: value.roundToDouble()));
        }
      },
      setChoice: (id, value) {
        if (id == 'align') {
          final align = catalog.textAlignValues[value];
          if (align != null) {
            _updateWith((d) => d.copyWith(align: align));
          }
        }
      },
    );
  }

  String? _displayFor(ControlSpec control, num value) {
    if (control.id == 'pos-x' || control.id == 'pos-y') {
      return '${value.round()} px';
    }
    return null;
  }

  Widget _buildEditor(
    BuildContext context,
    PixelityLayer layer,
    TextData data,
  ) {
    final doc = _session.document;
    final maxX = doc?.width.toDouble() ?? 2000;
    final maxY = doc?.height.toDouble() ?? 2000;

    return SingleChildScrollView(
      padding: const EdgeInsets.only(bottom: Gaps.xl),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const SizedBox(height: Gaps.s),
          const SectionTitle('Typographie'),
          _TextSelectDropdown(
            fieldKey: const ValueKey('text-font-choice'),
            dropdownKey: const ValueKey('text-font-dropdown'),
            label: 'Police',
            value: data.fontFamily,
            options: kTextFontFamilies,
            onChanged: (v) => _updateWith((d) => d.copyWith(fontFamily: v)),
          ),
          _TextSelectDropdown(
            fieldKey: const ValueKey('text-weight-choice'),
            dropdownKey: const ValueKey('text-weight-dropdown'),
            label: 'Graisse',
            value: _weightLabelFor(data.fontWeight),
            options: _weightLabels.keys.toList(growable: false),
            onChanged: (v) {
              final weight = _weightLabels[v];
              if (weight != null) {
                _updateWith((d) => d.copyWith(fontWeight: weight));
              }
            },
          ),
          ModelControlList(
            controls: _textTypographyControls,
            binding: _bindingFor(data),
            keyPrefix: 'text',
            choiceKeySuffix: '-choice',
            displayFor: _displayFor,
          ),
          const SectionTitle('Position'),
          ModelControlList(
            controls: [
              for (final control in _textPositionControls)
                control.id == 'pos-x'
                    ? ControlSpec(
                        id: control.id,
                        label: control.label,
                        kind: control.kind,
                        min: control.min,
                        max: maxX,
                        step: control.step,
                        defaultValue: control.defaultValue,
                        unit: control.unit,
                      )
                    : ControlSpec(
                        id: control.id,
                        label: control.label,
                        kind: control.kind,
                        min: control.min,
                        max: maxY,
                        step: control.step,
                        defaultValue: control.defaultValue,
                        unit: control.unit,
                      ),
            ],
            binding: _bindingFor(data),
            keyPrefix: 'text',
            displayFor: _displayFor,
          ),
          const Divider(height: Gaps.l),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
            child: SecondaryButton(
              key: const ValueKey('text-convert-outline'),
              label: 'Convertir en contour',
              icon: Icons.gesture,
              onPressed: () {
                _session.convertTextToVector(layer.id);
                showToast(context, 'Texte converti en contour vectoriel');
              },
            ),
          ),
        ],
      ),
    );
  }
}

String _weightLabelFor(int weight) => _weightLabels.entries
    .firstWhere(
      (entry) => entry.value == weight,
      orElse: () => const MapEntry('Regular 400', 400),
    )
    .key;

class _TextSelectDropdown extends StatelessWidget {
  const _TextSelectDropdown({
    required this.fieldKey,
    required this.dropdownKey,
    required this.label,
    required this.value,
    required this.options,
    required this.onChanged,
  });

  final Key fieldKey;
  final Key dropdownKey;
  final String label;
  final String value;
  final List<String> options;
  final ValueChanged<String> onChanged;

  @override
  Widget build(BuildContext context) {
    final selected = options.contains(value) ? value : options.first;
    return Padding(
      key: fieldKey,
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(label, style: const TextStyle(fontSize: 11, color: Pal.textDim)),
          const SizedBox(height: 6),
          DecoratedBox(
            decoration: BoxDecoration(
              color: Pal.surfaceAlt,
              borderRadius: BorderRadius.circular(Radii.s),
              border: Border.all(color: Pal.border),
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: Gaps.s),
              child: DropdownButtonHideUnderline(
                child: DropdownButton<String>(
                  key: dropdownKey,
                  value: selected,
                  isExpanded: true,
                  isDense: true,
                  dropdownColor: Pal.surfaceHigh,
                  borderRadius: BorderRadius.circular(Radii.s),
                  menuMaxHeight: 480,
                  icon: const Icon(
                    Icons.expand_more,
                    size: 18,
                    color: Pal.textDim,
                  ),
                  style: const TextStyle(
                    fontFamily: UiFont.family,
                    fontSize: 12,
                    color: Pal.text,
                  ),
                  items: [
                    for (final option in options)
                      DropdownMenuItem<String>(
                        value: option,
                        child: Text(
                          option,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                            fontFamily: UiFont.family,
                            fontSize: 12,
                            color: Pal.text,
                          ),
                        ),
                      ),
                  ],
                  onChanged: (next) {
                    if (next != null) onChanged(next);
                  },
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _NoTextLayer extends StatelessWidget {
  const _NoTextLayer({required this.onAdd});

  final VoidCallback onAdd;

  @override
  Widget build(BuildContext context) {
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(Gaps.xl),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Icon(Icons.title, size: 34, color: Pal.textFaint),
            const SizedBox(height: Gaps.m),
            Text(
              'Aucun calque texte sélectionné',
              textAlign: TextAlign.center,
              style: Theme.of(context).textTheme.titleSmall,
            ),
            const SizedBox(height: Gaps.xs),
            Text(
              'Ajoutez un texte pour le mettre en forme et le placer.',
              textAlign: TextAlign.center,
              style: Theme.of(context).textTheme.bodySmall,
            ),
            const SizedBox(height: Gaps.l),
            PrimaryButton(
              key: const ValueKey('text-add'),
              label: 'Ajouter un texte',
              icon: Icons.add,
              expanded: true,
              onPressed: onAdd,
            ),
          ],
        ),
      ),
    );
  }
}
