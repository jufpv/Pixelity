import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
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
    id: 'font-size',
    label: 'Corps',
    kind: ControlKind.slider,
    min: 6,
    max: 400,
    step: 1,
    defaultValue: 48,
    unit: 'px',
  ),
  ControlSpec(
    id: 'weight',
    label: 'Graisse',
    kind: ControlKind.choice,
    options: _weightLabels.keys.toList(growable: false),
    defaultChoice: 'Regular 400',
    hideLabel: false,
  ),
  const ControlSpec(
    id: 'align',
    label: 'Alignement',
    kind: ControlKind.choice,
    options: catalog.textAlignOptions,
    defaultChoice: 'Gauche',
  ),
  const ControlSpec(
    id: 'tracking',
    label: 'Interlettrage',
    kind: ControlKind.slider,
    min: -0.1,
    max: 0.5,
    step: 0.01,
    defaultValue: 0,
    unit: 'em',
  ),
  const ControlSpec(
    id: 'line-height',
    label: 'Interligne',
    kind: ControlKind.slider,
    min: 0.8,
    max: 2.4,
    step: 0.05,
    defaultValue: 1.2,
    unit: '×',
  ),
  const ControlSpec(
    id: 'ligatures',
    label: 'Ligatures',
    hint: 'Ligatures typographiques optionnelles',
    kind: ControlKind.toggle,
    defaultValue: 1,
  ),
];

const List<ControlSpec> _textColorControls = [
  ControlSpec(
    id: 'color',
    label: 'Couleur',
    kind: ControlKind.color,
    defaultValue: 0xFFFFFFFF,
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

const List<ControlSpec> _textPathControls = [
  ControlSpec(
    id: 'path-offset',
    label: 'Départ sur le tracé',
    kind: ControlKind.slider,
    min: 0,
    max: 1,
    step: 0.01,
    defaultValue: 0,
    unit: '%',
  ),
  ControlSpec(
    id: 'path-spacing',
    label: 'Espacement des lettres',
    kind: ControlKind.slider,
    min: -0.2,
    max: 1,
    step: 0.01,
    defaultValue: 0,
    unit: 'em',
  ),
  ControlSpec(
    id: 'path-flip',
    label: 'Inverser le sens',
    hint: 'Retourne le sens de parcours du tracé',
    kind: ControlKind.toggle,
    defaultValue: 0,
  ),
];

/// Panneau d'édition des calques texte et du texte sur tracé.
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
  final TextEditingController _controller = TextEditingController();
  final TextEditingController _fontSearchController = TextEditingController();
  final FocusNode _focusNode = FocusNode();
  String? _syncedLayerId;
  String? _lastSentContent;
  String _fontQuery = '';

  PixelitySession get _session => widget.session;

  @override
  void initState() {
    super.initState();
    _syncFromSession();
    widget.controller?.addListener(_onEditRequested);
    if (widget.controller?.consumeContentEdit() ?? false) {
      _scheduleFocus();
    }
  }

  @override
  void didUpdateWidget(TextPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller?.removeListener(_onEditRequested);
      widget.controller?.addListener(_onEditRequested);
      if (widget.controller?.consumeContentEdit() ?? false) {
        _scheduleFocus();
      }
    }
    if (oldWidget.session != widget.session) {
      _syncedLayerId = null;
      _syncFromSession();
    }
  }

  @override
  void dispose() {
    widget.controller?.removeListener(_onEditRequested);
    _fontSearchController.dispose();
    _controller.dispose();
    _focusNode.dispose();
    super.dispose();
  }

  void _onEditRequested() {
    if (widget.controller?.consumeContentEdit() ?? false) {
      _scheduleFocus();
    }
  }

  void _scheduleFocus() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _syncFromSession();
      final text = _controller.text;
      _controller.selection = TextSelection(
        baseOffset: 0,
        extentOffset: text.length,
      );
      _focusNode.requestFocus();
    });
  }

  PixelityLayer? get _selected {
    final layer = _session.selectedLayer;
    if (layer == null || layer.kind != LayerKind.text) return null;
    return layer;
  }

  TextData _dataOf(PixelityLayer layer) => layer.text ?? const TextData();

  void _syncFromSession() {
    final layer = _selected;
    if (layer == null) {
      _syncedLayerId = null;
      return;
    }
    final data = _dataOf(layer);
    if (layer.id != _syncedLayerId) {
      _syncedLayerId = layer.id;
      _lastSentContent = data.content;
      if (_controller.text != data.content) {
        _controller.value = TextEditingValue(
          text: data.content,
          selection: TextSelection.collapsed(offset: data.content.length),
        );
      }
      return;
    }
    // Changement externe (annuler, conversion, autre panneau) : on resynchronise
    // sans écraser la frappe en cours (déjà renvoyée via _lastSentContent).
    if (_controller.text != data.content && data.content != _lastSentContent) {
      _controller.value = TextEditingValue(
        text: data.content,
        selection: TextSelection.collapsed(offset: data.content.length),
      );
    }
    _lastSentContent = data.content;
  }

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
    _scheduleFocus();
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
      ..write('|doc:${doc?.width ?? 0}x${doc?.height ?? 0}|vectors:');
    for (final l in session.layers) {
      if (l.kind == LayerKind.vector) buffer.write('${l.id}:${l.name};');
    }
    return buffer.toString();
  }

  @override
  Widget build(BuildContext context) {
    return SessionListenableBuilder(
      session: _session,
      signature: _signature,
      onSessionChanged: (_) => _syncFromSession(),
      builder: _buildContent,
    );
  }

  Widget _buildContent(BuildContext context) {
    final layer = _selected;
    final data = layer == null ? null : _dataOf(layer);
    return PanelScaffold(
      title: 'Texte',
      subtitle: layer == null
          ? 'Typographie et texte sur tracé'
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
        'font-size' => data.fontSize,
        'tracking' => data.tracking,
        'line-height' => data.lineHeight,
        'ligatures' => data.ligatures ? 1 : 0,
        'color' => data.colorArgb,
        'pos-x' => data.x,
        'pos-y' => data.y,
        'path-offset' => data.pathOffset,
        'path-spacing' => data.pathSpacing,
        'path-flip' => data.pathFlip ? 1 : 0,
        _ => 0,
      },
      choiceValue: (id) => switch (id) {
        'weight' =>
          _weightLabels.entries
              .firstWhere(
                (entry) => entry.value == data.fontWeight,
                orElse: () => const MapEntry('Regular 400', 400),
              )
              .key,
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
          case 'font-size':
            _updateWith((d) => d.copyWith(fontSize: value.roundToDouble()));
          case 'tracking':
            _updateWith((d) => d.copyWith(tracking: value.toDouble()));
          case 'line-height':
            _updateWith((d) => d.copyWith(lineHeight: value.toDouble()));
          case 'ligatures':
            _updateWith((d) => d.copyWith(ligatures: value > 0.5));
          case 'color':
            _updateWith((d) => d.copyWith(colorArgb: value.toInt()));
          case 'pos-x':
            _updateWith((d) => d.copyWith(x: value.roundToDouble()));
          case 'pos-y':
            _updateWith((d) => d.copyWith(y: value.roundToDouble()));
          case 'path-offset':
            _updateWith((d) => d.copyWith(pathOffset: value.toDouble()));
          case 'path-spacing':
            _updateWith((d) => d.copyWith(pathSpacing: value.toDouble()));
          case 'path-flip':
            _updateWith((d) => d.copyWith(pathFlip: value > 0.5));
        }
      },
      setChoice: (id, value) {
        if (id == 'weight') {
          final weight = _weightLabels[value];
          if (weight != null) {
            _updateWith((d) => d.copyWith(fontWeight: weight));
          }
        } else if (id == 'align') {
          final align = catalog.textAlignValues[value];
          if (align != null) {
            _updateWith((d) => d.copyWith(align: align));
          }
        }
      },
    );
  }

  String? _displayFor(ControlSpec control, num value) {
    if (control.id == 'path-offset') {
      return '${(value * 100).round()} %';
    }
    if (control.id == 'pos-x' || control.id == 'pos-y') {
      return '${value.round()} px';
    }
    if (control.id == 'path-spacing') {
      return '${value.toStringAsFixed(2)} em';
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
    final vectors = _session.layers
        .where((l) => l.kind == LayerKind.vector)
        .toList(growable: false);
    final pathId = data.pathLayerId;
    String selectedPathName = 'Aucun';
    for (final v in vectors) {
      if (v.id == pathId) {
        selectedPathName = v.name;
        break;
      }
    }

    return SingleChildScrollView(
      padding: const EdgeInsets.only(bottom: Gaps.xl),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const SizedBox(height: Gaps.s),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
            child: TextField(
              key: const ValueKey('text-content-field'),
              controller: _controller,
              focusNode: _focusNode,
              onChanged: (value) {
                _lastSentContent = value;
                _updateWith((d) => d.copyWith(content: value));
              },
              minLines: 3,
              maxLines: null,
              style: const TextStyle(fontSize: 13),
              decoration: InputDecoration(
                isDense: true,
                hintText: 'Votre texte…',
                hintStyle: const TextStyle(fontSize: 13, color: Pal.textFaint),
                filled: true,
                fillColor: Pal.surfaceAlt,
                contentPadding: const EdgeInsets.all(Gaps.s + 2),
                border: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(Radii.s),
                  borderSide: const BorderSide(color: Pal.border),
                ),
                enabledBorder: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(Radii.s),
                  borderSide: const BorderSide(color: Pal.border),
                ),
                focusedBorder: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(Radii.s),
                  borderSide: const BorderSide(color: Pal.accent),
                ),
              ),
            ),
          ),
          const SectionTitle('Typographie'),
          Padding(
            padding: const EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.xs),
            child: TextField(
              key: const ValueKey('text-font-search'),
              controller: _fontSearchController,
              onChanged: (value) => setState(() => _fontQuery = value),
              style: const TextStyle(fontSize: 12),
              decoration: InputDecoration(
                isDense: true,
                hintText: 'Rechercher une police',
                hintStyle: const TextStyle(fontSize: 12, color: Pal.textFaint),
                prefixIcon: const Icon(
                  Icons.search,
                  size: 16,
                  color: Pal.textFaint,
                ),
                filled: true,
                fillColor: Pal.surfaceAlt,
                contentPadding: const EdgeInsets.symmetric(vertical: 8),
                border: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(Radii.s),
                  borderSide: const BorderSide(color: Pal.border),
                ),
                enabledBorder: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(Radii.s),
                  borderSide: const BorderSide(color: Pal.border),
                ),
                focusedBorder: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(Radii.s),
                  borderSide: const BorderSide(color: Pal.accent),
                ),
              ),
            ),
          ),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
            child: ChoicePillWrap(
              key: const ValueKey('text-font-choice'),
              options: [
                for (final family in kTextFontFamilies)
                  if (_fontQuery.trim().isEmpty ||
                      family.toLowerCase().contains(
                        _fontQuery.trim().toLowerCase(),
                      ))
                    family,
              ],
              value: data.fontFamily,
              fontSize: 10.5,
              onChanged: (v) => _updateWith((d) => d.copyWith(fontFamily: v)),
            ),
          ),
          ModelControlList(
            controls: _textTypographyControls,
            binding: _bindingFor(data),
            keyPrefix: 'text',
            choiceKeySuffix: '-choice',
            displayFor: _displayFor,
          ),
          const SectionTitle('Couleur'),
          ModelControlList(
            controls: _textColorControls,
            binding: _bindingFor(data),
            keyPrefix: 'text',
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
          const SectionTitle('Texte sur tracé'),
          if (vectors.isEmpty)
            const Padding(
              padding: EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
              child: Text(
                'Ajoutez un calque vectoriel pour placer ce texte sur un tracé.',
                style: TextStyle(fontSize: 11, color: Pal.textFaint),
              ),
            )
          else ...[
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
              child: ChoicePillWrap(
                key: const ValueKey('text-path-choice'),
                options: ['Aucun', ...vectors.map((v) => v.name)],
                value: selectedPathName,
                fontSize: 10.5,
                onChanged: (label) {
                  if (label == 'Aucun') {
                    _updateWith((d) => d.copyWith(clearPath: true));
                    return;
                  }
                  final match = vectors.where((v) => v.name == label);
                  if (match.isNotEmpty) {
                    final id = match.first.id;
                    _updateWith((d) => d.copyWith(pathLayerId: id));
                  }
                },
              ),
            ),
            if (pathId != null) ...[
              ModelControlList(
                controls: _textPathControls,
                binding: _bindingFor(data),
                keyPrefix: 'text',
                displayFor: _displayFor,
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(
                  Gaps.m,
                  Gaps.xs,
                  Gaps.m,
                  Gaps.xs,
                ),
                child: SecondaryButton(
                  key: const ValueKey('text-path-detach'),
                  label: 'Détacher le tracé',
                  icon: Icons.link_off,
                  onPressed: () =>
                      _updateWith((d) => d.copyWith(clearPath: true)),
                ),
              ),
            ],
          ],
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
              'Ajoutez un texte pour le mettre en forme, le placer ou le courber sur un tracé.',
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
