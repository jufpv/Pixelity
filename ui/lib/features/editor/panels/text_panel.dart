import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/format.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';

/// Polices OFL disponibles pour les calques texte (M7).
const List<String> kTextFontFamilies = <String>[
  'Inter',
  'Roboto',
  'Open Sans',
  'Lato',
  'Montserrat',
  'Poppins',
  'Nunito',
  'Raleway',
  'Merriweather',
  'Playfair Display',
  'Source Serif 4',
  'Libre Baskerville',
  'JetBrains Mono',
  'Fira Code',
  'IBM Plex Mono',
  'Space Grotesk',
  'Work Sans',
  'DM Sans',
  'Oswald',
  'Bebas Neue',
];

const Map<String, int> _weightLabels = <String, int>{
  'Light 300': 300,
  'Regular 400': 400,
  'Medium 500': 500,
  'Semibold 600': 600,
  'Bold 700': 700,
  'Black 900': 900,
};

const Map<String, String> _alignLabels = <String, String>{
  'Gauche': 'left',
  'Centré': 'center',
  'Droite': 'right',
  'Justifié': 'justify',
};

/// Panneau d'édition des calques texte et du texte sur tracé.
class TextPanel extends StatefulWidget {
  const TextPanel({super.key, required this.session, this.onClose});

  final ImaginSession session;
  final VoidCallback? onClose;

  @override
  State<TextPanel> createState() => _TextPanelState();
}

class _TextPanelState extends State<TextPanel> {
  final TextEditingController _controller = TextEditingController();
  final FocusNode _focusNode = FocusNode();
  String? _syncedLayerId;
  String? _lastSentContent;

  ImaginSession get _session => widget.session;

  @override
  void initState() {
    super.initState();
    _session.addListener(_onSessionChanged);
    _syncFromSession();
  }

  @override
  void didUpdateWidget(TextPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
      _syncedLayerId = null;
      _syncFromSession();
    }
  }

  @override
  void dispose() {
    _session.removeListener(_onSessionChanged);
    _controller.dispose();
    _focusNode.dispose();
    super.dispose();
  }

  ImaginLayer? get _selected {
    final layer = _session.selectedLayer;
    if (layer == null || layer.kind != LayerKind.text) return null;
    return layer;
  }

  TextData _dataOf(ImaginLayer layer) => layer.text ?? const TextData();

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

  void _onSessionChanged() {
    if (!mounted) return;
    _syncFromSession();
    setState(() {});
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
  }

  @override
  Widget build(BuildContext context) {
    final layer = _selected;
    final data = layer == null ? null : _dataOf(layer);
    return Column(
      children: [
        PanelHeader(
          title: 'Texte',
          subtitle: layer == null
              ? 'Typographie et texte sur tracé'
              : '${data!.fontFamily} · ${data.fontSize.round()} px',
          onClose: widget.onClose,
        ),
        const Divider(height: 1),
        Expanded(
          child: layer == null || data == null
              ? _NoTextLayer(onAdd: _addText)
              : _buildEditor(context, layer, data),
        ),
      ],
    );
  }

  Widget _buildEditor(BuildContext context, ImaginLayer layer, TextData data) {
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
    final weightLabel = _weightLabels.entries
        .firstWhere((e) => e.value == data.fontWeight, orElse: () => const MapEntry<String, int>('Regular 400', 400))
        .key;
    final alignLabel = _alignLabels.entries
        .firstWhere((e) => e.value == data.align, orElse: () => const MapEntry<String, String>('Gauche', 'left'))
        .key;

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
            padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
            child: ChoicePillWrap(
              key: const ValueKey('text-font-choice'),
              options: kTextFontFamilies,
              value: data.fontFamily,
              fontSize: 10.5,
              onChanged: (v) => _updateWith((d) => d.copyWith(fontFamily: v)),
            ),
          ),
          SliderRow(
            key: const ValueKey('text-font-size'),
            label: 'Corps',
            value: data.fontSize,
            min: 6,
            max: 400,
            step: 1,
            display: '${data.fontSize.round()} px',
            defaultValue: 48,
            onChanged: (v) => _updateWith((d) => d.copyWith(fontSize: v.roundToDouble())),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text('Graisse', style: TextStyle(fontSize: 11, color: Pal.textDim)),
                const SizedBox(height: 6),
                ChoicePillWrap(
                  key: const ValueKey('text-weight-choice'),
                  options: _weightLabels.keys.toList(),
                  value: weightLabel,
                  fontSize: 10.5,
                  onChanged: (label) {
                    final weight = _weightLabels[label];
                    if (weight != null) {
                      _updateWith((d) => d.copyWith(fontWeight: weight));
                    }
                  },
                ),
              ],
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text('Alignement', style: TextStyle(fontSize: 11, color: Pal.textDim)),
                const SizedBox(height: 6),
                ChoicePillWrap(
                  key: const ValueKey('text-align-choice'),
                  options: _alignLabels.keys.toList(),
                  value: alignLabel,
                  fontSize: 10.5,
                  onChanged: (label) {
                    final align = _alignLabels[label];
                    if (align != null) {
                      _updateWith((d) => d.copyWith(align: align));
                    }
                  },
                ),
              ],
            ),
          ),
          SliderRow(
            key: const ValueKey('text-tracking'),
            label: 'Interlettrage',
            value: data.tracking,
            min: -0.1,
            max: 0.5,
            step: 0.01,
            display: '${data.tracking.toStringAsFixed(2)} em',
            defaultValue: 0,
            onChanged: (v) => _updateWith((d) => d.copyWith(tracking: v)),
          ),
          SliderRow(
            key: const ValueKey('text-line-height'),
            label: 'Interligne',
            value: data.lineHeight,
            min: 0.8,
            max: 2.4,
            step: 0.05,
            display: '${data.lineHeight.toStringAsFixed(2)} ×',
            defaultValue: 1.2,
            onChanged: (v) => _updateWith((d) => d.copyWith(lineHeight: v)),
          ),
          ToggleRow(
            key: const ValueKey('text-ligatures'),
            label: 'Ligatures',
            hint: 'Ligatures typographiques optionnelles',
            value: data.ligatures,
            onChanged: (v) => _updateWith((d) => d.copyWith(ligatures: v)),
          ),
          const SectionTitle('Couleur'),
          _ColorSwatchRow(
            prefix: 'text-color',
            colorArgb: data.colorArgb,
            onPick: (argb) => _updateWith((d) => d.copyWith(colorArgb: argb)),
          ),
          const SectionTitle('Position'),
          SliderRow(
            key: const ValueKey('text-pos-x'),
            label: 'Position X',
            value: data.x,
            min: 0,
            max: maxX,
            step: 1,
            display: '${data.x.round()} px',
            onChanged: (v) => _updateWith((d) => d.copyWith(x: v.roundToDouble())),
          ),
          SliderRow(
            key: const ValueKey('text-pos-y'),
            label: 'Position Y',
            value: data.y,
            min: 0,
            max: maxY,
            step: 1,
            display: '${data.y.round()} px',
            onChanged: (v) => _updateWith((d) => d.copyWith(y: v.roundToDouble())),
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
              SliderRow(
                key: const ValueKey('text-path-offset'),
                label: 'Départ sur le tracé',
                value: data.pathOffset,
                min: 0,
                max: 1,
                step: 0.01,
                display: '${(data.pathOffset * 100).round()} %',
                defaultValue: 0,
                onChanged: (v) => _updateWith((d) => d.copyWith(pathOffset: v)),
              ),
              SliderRow(
                key: const ValueKey('text-path-spacing'),
                label: 'Espacement des lettres',
                value: data.pathSpacing,
                min: -0.2,
                max: 1,
                step: 0.01,
                display: '${data.pathSpacing.toStringAsFixed(2)} em',
                defaultValue: 0,
                onChanged: (v) => _updateWith((d) => d.copyWith(pathSpacing: v)),
              ),
              ToggleRow(
                key: const ValueKey('text-path-flip'),
                label: 'Inverser le sens',
                hint: 'Retourne le sens de parcours du tracé',
                value: data.pathFlip,
                onChanged: (v) => _updateWith((d) => d.copyWith(pathFlip: v)),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.xs),
                child: SecondaryButton(
                  key: const ValueKey('text-path-detach'),
                  label: 'Détacher le tracé',
                  icon: Icons.link_off,
                  onPressed: () => _updateWith((d) => d.copyWith(clearPath: true)),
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

/// Rangée de pastilles de couleur (nuancier commun + noir et blanc).
class _ColorSwatchRow extends StatelessWidget {
  const _ColorSwatchRow({
    required this.prefix,
    required this.colorArgb,
    required this.onPick,
  });

  final String prefix;
  final int colorArgb;
  final ValueChanged<int> onPick;

  @override
  Widget build(BuildContext context) {
    final colors = <Color>[
      ...Pal.swatches,
      Colors.black,
      Colors.white,
    ];
    final current = 0xFF000000 | colorArgb;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Container(
                width: 22,
                height: 22,
                decoration: BoxDecoration(
                  color: Color(colorArgb),
                  borderRadius: BorderRadius.circular(5),
                  border: Border.all(color: Pal.border),
                ),
              ),
              const SizedBox(width: Gaps.s),
              Text(
                hexOf(Color(colorArgb)),
                style: const TextStyle(
                  fontSize: 11,
                  color: Pal.textDim,
                  fontFeatures: [FontFeature.tabularFigures()],
                ),
              ),
            ],
          ),
          const SizedBox(height: Gaps.s),
          Wrap(
            spacing: Gaps.s,
            runSpacing: Gaps.s,
            children: [
              for (final c in colors)
                GestureDetector(
                  key: ValueKey('$prefix-${c.toARGB32()}'),
                  onTap: () => onPick(0xFF000000 | c.toARGB32()),
                  child: Container(
                    width: 24,
                    height: 24,
                    decoration: BoxDecoration(
                      color: c,
                      shape: BoxShape.circle,
                      border: Border.all(
                        color: c.toARGB32() == current ? Pal.accent : Pal.border,
                        width: c.toARGB32() == current ? 2.2 : 1,
                      ),
                    ),
                  ),
                ),
            ],
          ),
        ],
      ),
    );
  }
}
