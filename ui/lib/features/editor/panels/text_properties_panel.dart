import 'package:material_ui/material_ui.dart';

import '../../../core/floating_card.dart';
import '../../../core/floating_window.dart';
import '../../../core/format.dart';
import '../../../core/pill.dart';
import '../../../core/pill_popup.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/catalog.dart';
import '../../../domain/controls.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import '../bottom_pill_layout.dart';
import 'color_picker.dart';
import '../rich_text_controls.dart';

const String _textOwnerId = 'tool:text';

PixelityLayer? _selectedTextLayer(PixelitySession session) {
  final layer = session.selectedLayer;
  if (layer == null || layer.kind != LayerKind.text) return null;
  return layer;
}

ControlSpec? _controlFor(String ownerId, String id) {
  final toolId = ownerId.startsWith('tool:') ? ownerId.substring(5) : '';
  return controlById(toolById(toolId)?.options ?? const [], id);
}

double _textNumericValue(PixelitySession session, String ownerId, String id) {
  final layer = _selectedTextLayer(session);
  if (layer != null) {
    final data = layer.text ?? const TextData();
    switch (id) {
      case 'size':
        return data.fontSize;
      case 'tracking':
        return data.tracking;
      case 'lineHeight':
        return data.lineHeight;
    }
  }
  final control = _controlFor(ownerId, id);
  return control == null ? 0 : session.numberValue(ownerId, control).toDouble();
}

void _setTextNumericValue(
  PixelitySession session,
  String ownerId,
  String id,
  double value,
) {
  final control = _controlFor(ownerId, id);
  if (control != null) session.setNumber(ownerId, id, value);
  final layer = _selectedTextLayer(session);
  if (layer == null) return;
  final data = layer.text ?? const TextData();
  final next = switch (id) {
    'size' => data.copyWith(fontSize: value.roundToDouble()),
    'tracking' => data.copyWith(tracking: value),
    'lineHeight' => data.copyWith(lineHeight: value),
    _ => data,
  };
  session.updateTextLayer(layer.id, next);
}

const List<(String, String, IconData)> _textAlignments = [
  ('left', 'Gauche', Icons.format_align_left),
  ('center', 'Centré', Icons.format_align_center),
  ('right', 'Droite', Icons.format_align_right),
  ('justify', 'Justifié', Icons.format_align_justify),
];

IconData _alignmentIcon(String value) {
  for (final (alignValue, _, icon) in _textAlignments) {
    if (alignValue == value) return icon;
  }
  return Icons.format_align_left;
}

String _alignmentLabel(String value) {
  for (final (alignValue, label, _) in _textAlignments) {
    if (alignValue == value) return label;
  }
  return 'Gauche';
}

const Map<String, int> _textWeightLabels = <String, int>{
  'Light 300': 300,
  'Regular 400': 400,
  'Medium 500': 500,
  'Semibold 600': 600,
  'Bold 700': 700,
  'Black 900': 900,
};

String _weightLabelFor(int weight) => _textWeightLabels.entries
    .firstWhere(
      (entry) => entry.value == weight,
      orElse: () => const MapEntry('Regular 400', 400),
    )
    .key;

TextData _currentTextData(PixelitySession session) =>
    _selectedTextLayer(session)?.text ?? const TextData();

void _applyTextFont(PixelitySession session, String font) {
  session.setChoice(_textOwnerId, 'font', font);
  final layer = _selectedTextLayer(session);
  if (layer == null) return;
  session.updateTextLayer(
    layer.id,
    (layer.text ?? const TextData()).copyWith(fontFamily: font),
  );
}

void _applyTextWeight(PixelitySession session, String label, int weight) {
  final simple = label.split(' ').first;
  session.setChoice(_textOwnerId, 'weight', simple);
  final layer = _selectedTextLayer(session);
  if (layer == null) return;
  session.updateTextLayer(
    layer.id,
    (layer.text ?? const TextData()).copyWith(fontWeight: weight),
  );
}

void _applyTextAlign(PixelitySession session, String label, String value) {
  session.setChoice(_textOwnerId, 'align', label);
  final layer = _selectedTextLayer(session);
  if (layer == null) return;
  final data = layer.text ?? const TextData();
  // L'alignement agit à l'intérieur de la boîte texte : la zone reste fixe.
  session.updateTextLayer(layer.id, data.copyWith(align: value));
}

void _toggleTextLigatures(PixelitySession session) {
  final layer = _selectedTextLayer(session);
  if (layer == null) return;
  final data = layer.text ?? const TextData();
  session.updateTextLayer(layer.id, data.copyWith(ligatures: !data.ligatures));
}

String _currentTextAlign(PixelitySession session) {
  final layer = _selectedTextLayer(session);
  if (layer != null) return layer.text?.align ?? 'left';
  final control = _controlFor(_textOwnerId, 'align');
  if (control != null) {
    final label = session.choiceValue(_textOwnerId, control);
    final value = textAlignValues[label];
    if (value != null) return value;
  }
  return 'left';
}

/// Panneau Propriétés de l'outil Texte : lignes compactes icône à gauche et
/// réglage à droite (couleur, corps, police, graisse, alignement,
/// interlettrage, interligne et ligatures).
class TextPropertiesPanel extends StatefulWidget {
  const TextPropertiesPanel({super.key, required this.session});

  final PixelitySession session;

  @override
  State<TextPropertiesPanel> createState() => _TextPropertiesPanelState();
}

class _TextPropertiesPanelState extends State<TextPropertiesPanel> {
  final OverlayPortalController _windowPortal = OverlayPortalController();
  String? _openWindow;

  PixelitySession get session => widget.session;

  void _toggleWindow(String kind) {
    if (_openWindow == kind && _windowPortal.isShowing) {
      _closeWindow();
      return;
    }
    setState(() => _openWindow = kind);
    if (!_windowPortal.isShowing) _windowPortal.show();
  }

  void _closeWindow() {
    if (_openWindow == null && !_windowPortal.isShowing) return;
    _windowPortal.hide();
    if (mounted) setState(() => _openWindow = null);
  }

  @override
  Widget build(BuildContext context) {
    return OverlayPortal(
      controller: _windowPortal,
      overlayChildBuilder: (context) {
        final kind = _openWindow;
        if (kind == null) return const SizedBox.shrink();
        return _TextOptionWindow(
          session: session,
          kind: kind,
          onClose: _closeWindow,
          onOpenRichText: () {
            if (mounted) setState(() => _openWindow = 'rich');
          },
        );
      },
      child: ListenableBuilder(
        listenable: session,
        builder: (context, _) {
          final layer = _selectedTextLayer(session);
          final data = layer?.text ?? const TextData();
          final options = toolById('text')?.options ?? const <ControlSpec>[];
          final colorControl = controlById(options, 'color');
          final rows = <Widget>[];
          if (colorControl != null) {
            final argb =
                layer?.text?.colorArgb ??
                session.numberValue(_textOwnerId, colorControl).toInt();
            rows.add(
              _TextColorRow(
                key: const ValueKey('control-color-tool:text-color'),
                color: Color(argb),
                onTap: () => showColorPicker(
                  context,
                  title: colorControl.label,
                  initialColor: argb,
                  onChanged: (value) {
                    session.setNumber(_textOwnerId, colorControl.id, value);
                    final target = _selectedTextLayer(session);
                    if (target != null) {
                      session.updateTextLayer(
                        target.id,
                        (target.text ?? const TextData()).copyWith(
                          colorArgb: value,
                        ),
                      );
                    }
                  },
                ),
              ),
            );
          }
          final sizeControl = controlById(options, 'size');
          if (sizeControl != null) {
            rows.add(
              _TextSliderRow(
                key: const ValueKey('control-slider-tool:text-size'),
                control: sizeControl,
                icon: Icons.format_size,
                value: _textNumericValue(session, _textOwnerId, 'size'),
                onChanged: (v) =>
                    _setTextNumericValue(session, _textOwnerId, 'size', v),
              ),
            );
          }
          rows.add(
            _TextOptionRowButton(
              key: const ValueKey('text-font-button'),
              icon: Icons.text_format,
              value: data.fontFamily,
              valueFontFamily: data.fontFamily,
              onTap: () => _toggleWindow('font'),
            ),
          );
          rows.add(
            _TextOptionRowButton(
              key: const ValueKey('text-weight-button'),
              icon: Icons.format_bold,
              value: _weightLabelFor(data.fontWeight),
              onTap: () => _toggleWindow('weight'),
            ),
          );
          rows.add(_TextAlignPropertyRow(session: session));
          for (final (id, icon) in const [
            ('tracking', Icons.space_bar),
            ('lineHeight', Icons.format_line_spacing),
          ]) {
            final control = controlById(options, id);
            if (control == null) continue;
            rows.add(
              _TextSliderRow(
                key: ValueKey('control-slider-tool:text-$id'),
                control: control,
                icon: icon,
                value: _textNumericValue(session, _textOwnerId, id),
                onChanged: (v) =>
                    _setTextNumericValue(session, _textOwnerId, id, v),
              ),
            );
          }
          rows.add(
            _TextLigaturesRow(
              key: const ValueKey('text-ligatures-row'),
              value: data.ligatures,
              onChanged: (_) => _toggleTextLigatures(session),
            ),
          );
          return SingleChildScrollView(
            key: const ValueKey('text-properties-panel'),
            padding: const EdgeInsets.fromLTRB(8, 6, 10, 8),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: rows,
            ),
          );
        },
      ),
    );
  }
}

class _TextPropertyLeadingIcon extends StatelessWidget {
  const _TextPropertyLeadingIcon({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    return SizedBox(width: 28, height: 24, child: Center(child: child));
  }
}

class _TextColorRow extends StatelessWidget {
  const _TextColorRow({super.key, required this.color, required this.onTap});

  final Color color;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: 40,
      child: Row(
        children: [
          _TextPropertyLeadingIcon(
            child: Tooltip(
              message: 'Couleur',
              child: Icon(
                Icons.format_color_text,
                size: 20,
                color: Pal.textDim,
              ),
            ),
          ),
          const SizedBox(width: 6),
          Expanded(
            child: Semantics(
              button: true,
              label: 'Couleur ${hexOf(color)}',
              excludeSemantics: true,
              child: Material(
                color: color,
                shape: RoundedRectangleBorder(
                  borderRadius: BorderRadius.circular(8),
                  side: const BorderSide(color: Pal.border),
                ),
                clipBehavior: Clip.antiAlias,
                child: InkWell(
                  key: const ValueKey('text-color-option'),
                  onTap: onTap,
                  child: const SizedBox(height: 28),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _TextSliderRow extends StatelessWidget {
  const _TextSliderRow({
    super.key,
    required this.control,
    required this.icon,
    required this.value,
    required this.onChanged,
  });

  final ControlSpec control;
  final IconData icon;
  final double value;
  final ValueChanged<double> onChanged;

  @override
  Widget build(BuildContext context) {
    final modified = (value - control.defaultValue).abs() > 1e-9;
    final divisions = ((control.max - control.min) / control.step)
        .round()
        .clamp(1, 100000);
    return SizedBox(
      height: 40,
      child: Row(
        children: [
          _TextPropertyLeadingIcon(
            child: Tooltip(
              message: control.label,
              child: Icon(
                icon,
                size: 20,
                color: modified ? Pal.accent : Pal.textDim,
              ),
            ),
          ),
          const SizedBox(width: 6),
          Expanded(
            child: SliderTheme(
              data: SliderTheme.of(context).copyWith(
                trackHeight: 3,
                thumbShape: const RoundSliderThumbShape(
                  enabledThumbRadius: 6.5,
                ),
              ),
              child: Slider(
                value: value.clamp(control.min, control.max).toDouble(),
                min: control.min,
                max: control.max,
                divisions: divisions,
                onChanged: onChanged,
              ),
            ),
          ),
          const SizedBox(width: 4),
          SizedBox(
            width: 52,
            child: Text(
              control.format(value),
              textAlign: TextAlign.right,
              maxLines: 1,
              style: TextStyle(
                fontSize: 11,
                color: modified ? Pal.accent : Pal.textDim,
                fontFeatures: const [FontFeature.tabularFigures()],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _TextOptionRowButton extends StatelessWidget {
  const _TextOptionRowButton({
    super.key,
    required this.icon,
    required this.value,
    required this.onTap,
    this.valueFontFamily,
  });

  final IconData icon;
  final String value;
  final VoidCallback onTap;
  final String? valueFontFamily;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: 40,
      child: Row(
        children: [
          _TextPropertyLeadingIcon(
            child: Icon(icon, size: 20, color: Pal.textDim),
          ),
          const SizedBox(width: 6),
          Expanded(
            child: Material(
              color: Pal.surface.withValues(alpha: 0.35),
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(8),
                side: const BorderSide(color: Pal.border),
              ),
              clipBehavior: Clip.antiAlias,
              child: InkWell(
                onTap: onTap,
                child: SizedBox(
                  height: 28,
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 8),
                    child: Row(
                      children: [
                        Expanded(
                          child: Text(
                            value,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontFamily: valueFontFamily ?? UiFont.family,
                              fontSize: 12,
                              fontWeight: FontWeight.w600,
                              color: Pal.text,
                            ),
                          ),
                        ),
                        const Icon(
                          Icons.expand_more,
                          size: 18,
                          color: Pal.textDim,
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _TextAlignPropertyRow extends StatefulWidget {
  const _TextAlignPropertyRow({required this.session});

  final PixelitySession session;

  @override
  State<_TextAlignPropertyRow> createState() => _TextAlignPropertyRowState();
}

class _TextAlignPropertyRowState extends State<_TextAlignPropertyRow>
    with SharedBackdropGroupState<_TextAlignPropertyRow> {
  final OverlayPortalController _portal = OverlayPortalController();
  final LayerLink _link = LayerLink();
  final GlobalKey _triggerKey = GlobalKey();
  final Object _tapGroup = Object();
  bool _open = false;

  void _toggle() {
    if (_open && _portal.isShowing) {
      _close();
      return;
    }
    setState(() => _open = true);
    _portal.show();
  }

  void _close() {
    if (!_open && !_portal.isShowing) return;
    _portal.hide();
    if (mounted) setState(() => _open = false);
  }

  void _select(String label, String value) {
    _applyTextAlign(widget.session, label, value);
    _close();
  }

  Widget _popup(BuildContext overlayContext) {
    if (!_open) return const SizedBox.shrink();
    const popupWidth = 4 * PillButton.width + 6;
    const popupHeight = PillButton.height + 6;
    return Align(
      alignment: Alignment.topLeft,
      child: PillPopupFollower(
        link: _link,
        triggerKey: _triggerKey,
        popupWidth: popupWidth,
        popupHeight: popupHeight,
        child: TapRegion(
          groupId: _tapGroup,
          onTapOutside: (_) => _close(),
          child: ListenableBuilder(
            listenable: widget.session,
            builder: (context, _) {
              final current = _currentTextAlign(widget.session);
              return inSharedBackdropGroup(
                KeyedSubtree(
                  key: const ValueKey('text-align-popup'),
                  child: Pill(
                    key: const ValueKey('bottom-pill-text-align'),
                    axis: Axis.horizontal,
                    child: BottomPillAxisScope(
                      axis: Axis.horizontal,
                      child: BottomPillLayout(
                        children: [
                          for (final (value, label, icon) in _textAlignments)
                            KeyedSubtree(
                              key: ValueKey('text-align-$label'),
                              child: SizedBox(
                                width: PillButton.width,
                                child: PillButton(
                                  key: ValueKey('text-align-$value'),
                                  icon: icon,
                                  tooltip: label,
                                  active: current == value,
                                  onTap: () => _select(label, value),
                                ),
                              ),
                            ),
                        ],
                      ),
                    ),
                  ),
                ),
              );
            },
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.session,
      builder: (context, _) {
        final current = _currentTextAlign(widget.session);
        return OverlayPortal(
          controller: _portal,
          overlayChildBuilder: _popup,
          child: CompositedTransformTarget(
            key: _triggerKey,
            link: _link,
            child: TapRegion(
              groupId: _tapGroup,
              child: _TextOptionRowButton(
                key: const ValueKey('text-align-button'),
                icon: _alignmentIcon(current),
                value: _alignmentLabel(current),
                onTap: _toggle,
              ),
            ),
          ),
        );
      },
    );
  }
}

class _TextLigaturesRow extends StatelessWidget {
  const _TextLigaturesRow({
    super.key,
    required this.value,
    required this.onChanged,
  });

  final bool value;
  final ValueChanged<bool> onChanged;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: 40,
      child: Row(
        children: [
          const _TextPropertyLeadingIcon(
            child: Tooltip(
              message: 'Ligatures',
              child: Icon(Icons.link, size: 20, color: Pal.textDim),
            ),
          ),
          const Spacer(),
          SizedBox(
            height: 28,
            child: FittedBox(
              fit: BoxFit.contain,
              child: Switch(
                key: const ValueKey('text-ligatures'),
                value: value,
                onChanged: onChanged,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _TextOptionWindow extends StatelessWidget {
  const _TextOptionWindow({
    required this.session,
    required this.kind,
    required this.onClose,
    required this.onOpenRichText,
  });

  final PixelitySession session;
  final String kind;
  final VoidCallback onClose;
  final VoidCallback onOpenRichText;

  String get _title => switch (kind) {
    'font' => 'Police',
    'weight' => 'Graisse',
    'rich' => 'Texte riche',
    _ => '',
  };

  @override
  Widget build(BuildContext context) {
    final sizing = FloatingCardSizing.compact(context);
    final maxHeight = sizing.maxHeight;
    final isRich = kind == 'rich';
    return FloatingWindow(
      windowKey: ValueKey(isRich ? 'rich-text-window' : 'text-$kind-window'),
      surfaceBuilder: (context, child) => child,
      child: FloatingCard(
        title: _title,
        width: sizing.width,
        maxHeight: maxHeight,
        dragHandleKey: ValueKey(
          isRich ? 'rich-text-drag-handle' : 'text-$kind-window-drag-handle',
        ),
        closeButtonKey: ValueKey(
          isRich ? 'rich-text-close' : 'text-$kind-window-close',
        ),
        onClose: onClose,
        contentPadding: const EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.m),
        child: ListenableBuilder(
          listenable: session,
          builder: (context, _) {
            if (isRich) {
              return RichTextControls(
                key: const ValueKey('rich-text-editor-panel'),
                session: session,
              );
            }
            final data = _currentTextData(session);
            final richEntry = _selectedTextLayer(session) == null
                ? null
                : _RichTextEntryRow(onTap: onOpenRichText);
            if (kind == 'font') {
              return _TextOptionList(
                key: const ValueKey('text-font-choice'),
                optionKeyPrefix: 'text-font-option-',
                options: textFontFamilies,
                selected: data.fontFamily,
                previewFontFamily: true,
                header: richEntry,
                onSelected: (value) {
                  _applyTextFont(session, value);
                  onClose();
                },
              );
            }
            final selected = _weightLabelFor(data.fontWeight);
            return _TextOptionList(
              key: const ValueKey('text-weight-choice'),
              optionKeyPrefix: 'text-weight-option-',
              options: _textWeightLabels.keys.toList(growable: false),
              selected: selected,
              header: richEntry,
              onSelected: (value) {
                final weight = _textWeightLabels[value];
                if (weight != null) {
                  _applyTextWeight(session, value, weight);
                }
                onClose();
              },
            );
          },
        ),
      ),
    );
  }
}

class _RichTextEntryRow extends StatelessWidget {
  const _RichTextEntryRow({required this.onTap});

  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: 'Texte riche — plages de caractères et de paragraphes',
      child: Material(
        color: Pal.accentSoft,
        shape: StadiumBorder(
          side: BorderSide(color: Pal.accent.withValues(alpha: 0.55)),
        ),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          key: const ValueKey('rich-text-open-button'),
          onTap: onTap,
          customBorder: const StadiumBorder(),
          hoverColor: Colors.white.withValues(alpha: 0.12),
          child: SizedBox(
            height: 40,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 10),
              child: Row(
                children: [
                  const Icon(Icons.text_fields, size: 16, color: Colors.white),
                  const SizedBox(width: 6),
                  const Expanded(
                    child: Text(
                      'Texte riche',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontFamily: UiFont.family,
                        fontSize: 12,
                        fontWeight: FontWeight.w600,
                        color: Colors.white,
                      ),
                    ),
                  ),
                  const Icon(Icons.chevron_right, size: 16, color: Pal.textDim),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _TextOptionList extends StatelessWidget {
  const _TextOptionList({
    super.key,
    required this.optionKeyPrefix,
    required this.options,
    required this.selected,
    required this.onSelected,
    this.previewFontFamily = false,
    this.header,
  });

  final String optionKeyPrefix;
  final List<String> options;
  final String selected;
  final ValueChanged<String> onSelected;
  final bool previewFontFamily;
  final Widget? header;

  @override
  Widget build(BuildContext context) {
    return SingleChildScrollView(
      padding: const EdgeInsets.only(bottom: Gaps.m),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (header != null) ...[header!, const SizedBox(height: Gaps.xs)],
          for (final option in options)
            _TextOptionRow(
              key: ValueKey('$optionKeyPrefix$option'),
              label: option,
              selected: option == selected,
              fontFamily: previewFontFamily ? option : null,
              onTap: () => onSelected(option),
            ),
        ],
      ),
    );
  }
}

class _TextOptionRow extends StatelessWidget {
  const _TextOptionRow({
    super.key,
    required this.label,
    required this.selected,
    required this.onTap,
    this.fontFamily,
  });

  final String label;
  final bool selected;
  final VoidCallback onTap;
  final String? fontFamily;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: label,
      child: Material(
        color: selected ? Pal.accentSoft : Colors.transparent,
        shape: StadiumBorder(
          side: BorderSide(
            color: selected
                ? Pal.accent.withValues(alpha: 0.55)
                : Colors.transparent,
          ),
        ),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: onTap,
          customBorder: const StadiumBorder(),
          hoverColor: Colors.white.withValues(alpha: 0.12),
          child: SizedBox(
            height: 40,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 10),
              child: Row(
                children: [
                  Expanded(
                    child: Text(
                      label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontFamily: fontFamily ?? UiFont.family,
                        fontSize: 12,
                        fontWeight: selected
                            ? FontWeight.w600
                            : FontWeight.w500,
                        color: selected ? Colors.white : Pal.text,
                      ),
                    ),
                  ),
                  if (selected)
                    const Icon(Icons.check, size: 15, color: Colors.white),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
