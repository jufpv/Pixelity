import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/pill_popup.dart';
import '../../core/pill_switch.dart';
import '../../core/pill_slider.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
import 'panels/color_picker.dart';

const String _textOwnerId = 'tool:text';
const String _pathTextOwnerId = 'tool:pathText';

/// Interrupteur segmenté de l'outil Texte : texte libre ou texte attaché à un
/// tracé vectoriel, derrière un seul bouton dans le rail.
class BottomTextModeSwitch extends StatelessWidget {
  const BottomTextModeSwitch({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    final onPath = session.activeToolId == 'pathText';
    return PillSwitch<String>(
      key: const ValueKey('text-mode-switch'),
      value: onPath ? 'Texte sur tracé' : 'Texte',
      axis: BottomPillAxisScope.of(context),
      options: const [
        PillSwitchOption<String>(
          value: 'Texte',
          icon: Icons.title,
          tooltip: 'Texte',
          key: ValueKey('text-mode-Texte'),
        ),
        PillSwitchOption<String>(
          value: 'Texte sur tracé',
          icon: Icons.text_rotation_none,
          tooltip: 'Texte sur tracé',
          key: ValueKey('text-mode-Texte sur tracé'),
        ),
      ],
      onChanged: (value) {
        final next = value == 'Texte sur tracé' ? 'pathText' : 'text';
        if (session.activeToolId != next) session.selectTool(next);
      },
    );
  }
}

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
    switch (ownerId == _pathTextOwnerId ? 'pathText:$id' : 'text:$id') {
      case 'text:size':
        return data.fontSize;
      case 'text:tracking':
        return data.tracking;
      case 'text:lineHeight':
        return data.lineHeight;
      case 'pathText:startOffset':
        return data.pathOffset;
      case 'pathText:spacing':
        return data.pathSpacing;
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
  final next = switch (ownerId == _pathTextOwnerId
      ? 'pathText:$id'
      : 'text:$id') {
    'text:size' => data.copyWith(fontSize: value.roundToDouble()),
    'text:tracking' => data.copyWith(tracking: value),
    'text:lineHeight' => data.copyWith(lineHeight: value),
    'pathText:startOffset' => data.copyWith(pathOffset: value),
    'pathText:spacing' => data.copyWith(pathSpacing: value),
    _ => data,
  };
  session.updateTextLayer(layer.id, next);
}

bool _textPathFlip(PixelitySession session) {
  final layer = _selectedTextLayer(session);
  if (layer != null) return (layer.text ?? const TextData()).pathFlip;
  final control = _controlFor(_pathTextOwnerId, 'flip');
  return control != null &&
      session.numberValue(_pathTextOwnerId, control) > 0.5;
}

void _setTextPathFlip(PixelitySession session, bool value) {
  final control = _controlFor(_pathTextOwnerId, 'flip');
  if (control != null) {
    session.setNumber(_pathTextOwnerId, 'flip', value ? 1 : 0);
  }
  final layer = _selectedTextLayer(session);
  if (layer == null) return;
  final data = layer.text ?? const TextData();
  session.updateTextLayer(layer.id, data.copyWith(pathFlip: value));
}

/// Première pilule de l'outil Texte : modifier le contenu et choisir la
/// couleur (celle du calque texte sélectionné, sinon la valeur par défaut de
/// l'outil pour le prochain texte).
class BottomTextActions extends StatelessWidget {
  const BottomTextActions({
    super.key,
    required this.session,
    this.onEditText,
    this.textPanelActive = false,
  });

  final PixelitySession session;
  final VoidCallback? onEditText;
  final bool textPanelActive;

  @override
  Widget build(BuildContext context) {
    final colorControl = _controlFor(_textOwnerId, 'color');
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final layer = _selectedTextLayer(session);
        final colorArgb =
            layer?.text?.colorArgb ??
            (colorControl == null
                ? defaultToolColor
                : session.numberValue(_textOwnerId, colorControl).toInt());
        return BottomPillLayout(
          children: [
            SizedBox(
              width: PillButton.width,
              child: PillButton(
                key: const ValueKey('text-edit-button'),
                icon: Icons.edit_note,
                tooltip: 'Modifier le texte',
                active: textPanelActive,
                onTap: onEditText,
              ),
            ),
            if (colorControl != null)
              BottomOptionColorButton(
                session: session,
                ownerId: _textOwnerId,
                control: colorControl,
                icon: Icons.format_color_text,
                swatchBuilder: (_, argb) => PillColorSwatch(argb: argb),
                initialColorFor: (_) => colorArgb,
                onTap: (context, _) => showColorPicker(
                  context,
                  title: colorControl.label,
                  initialColor: colorArgb,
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
          ],
        );
      },
    );
  }
}

/// Seconde pilule de l'outil Texte : réglages typographiques rapides (corps,
/// interlettrage, interligne), chaque bouton ouvrant son curseur flottant.
class BottomTextValues extends StatelessWidget {
  const BottomTextValues({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return _BottomTextSliderButtons(
      session: session,
      ownerId: _textOwnerId,
      controlIds: const ['size', 'tracking', 'lineHeight'],
      icons: const {
        'size': Icons.format_size,
        'tracking': Icons.space_bar,
        'lineHeight': Icons.format_line_spacing,
      },
      keyPrefix: 'text',
    );
  }
}

/// Action d'édition du texte sur tracé.
class BottomPathTextActions extends StatelessWidget {
  const BottomPathTextActions({
    super.key,
    this.onEditText,
    this.textPanelActive = false,
  });

  final VoidCallback? onEditText;
  final bool textPanelActive;

  @override
  Widget build(BuildContext context) {
    return BottomPillLayout(
      children: [
        SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: const ValueKey('path-text-edit-button'),
            icon: Icons.edit_note,
            tooltip: 'Modifier le texte',
            active: textPanelActive,
            onTap: onEditText,
          ),
        ),
      ],
    );
  }
}

/// Réglages du texte sur tracé : départ, espacement et inversion du sens.
class BottomPathTextValues extends StatelessWidget {
  const BottomPathTextValues({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final flipControl = _controlFor(_pathTextOwnerId, 'flip');
        final flip = _textPathFlip(session);
        return BottomPillLayout(
          children: [
            _BottomTextSliderButtons(
              session: session,
              ownerId: _pathTextOwnerId,
              controlIds: const ['startOffset', 'spacing'],
              icons: const {
                'startOffset': Icons.play_arrow_outlined,
                'spacing': Icons.space_bar,
              },
              keyPrefix: 'path-text',
            ),
            if (flipControl != null)
              SizedBox(
                width: PillButton.width,
                child: PillButton(
                  key: const ValueKey('control-toggle-tool:pathText-flip'),
                  icon: Icons.swap_horiz,
                  tooltip: flipControl.label,
                  active: flip,
                  onTap: () => _setTextPathFlip(session, !flip),
                ),
              ),
          ],
        );
      },
    );
  }
}

class _BottomTextSliderButtons extends StatefulWidget {
  const _BottomTextSliderButtons({
    required this.session,
    required this.ownerId,
    required this.controlIds,
    required this.icons,
    required this.keyPrefix,
  });

  final PixelitySession session;
  final String ownerId;
  final List<String> controlIds;
  final Map<String, IconData> icons;
  final String keyPrefix;

  @override
  State<_BottomTextSliderButtons> createState() =>
      _BottomTextSliderButtonsState();
}

class _BottomTextSliderButtonsState extends State<_BottomTextSliderButtons>
    with SharedBackdropGroupState<_BottomTextSliderButtons> {
  final OverlayPortalController _portal = OverlayPortalController();
  final Map<String, LayerLink> _links = {};
  final Map<String, GlobalKey> _triggerKeys = {};
  final Object _tapGroup = Object();
  String? _openId;

  void _toggle(String id) {
    if (_openId == id && _portal.isShowing) {
      _close();
      return;
    }
    setState(() => _openId = id);
    _portal.show();
  }

  void _close() {
    if (_openId == null && !_portal.isShowing) return;
    _portal.hide();
    if (mounted) setState(() => _openId = null);
  }

  Widget _trigger(String id, ControlSpec control) {
    final icon = widget.icons[id] ?? control.icon ?? Icons.tune;
    final link = _links.putIfAbsent(id, LayerLink.new);
    final triggerKey = _triggerKeys.putIfAbsent(id, GlobalKey.new);
    return CompositedTransformTarget(
      key: triggerKey,
      link: link,
      child: TapRegion(
        groupId: _tapGroup,
        child: SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: ValueKey('control-slider-${widget.ownerId}-$id'),
            icon: icon,
            tooltip: control.label,
            active: _openId == id,
            onTap: () => _toggle(id),
          ),
        ),
      ),
    );
  }

  Widget _popup(BuildContext overlayContext) {
    final activeId = _openId;
    if (activeId == null || !widget.controlIds.contains(activeId)) {
      return const SizedBox.shrink();
    }
    final control = _controlFor(widget.ownerId, activeId);
    final link = _links[activeId];
    final triggerKey = _triggerKeys[activeId];
    if (control == null || link == null || triggerKey == null) {
      return const SizedBox.shrink();
    }
    final icon = widget.icons[activeId] ?? control.icon ?? Icons.tune;
    return Align(
      alignment: Alignment.topLeft,
      child: PillPopupFollower(
        link: link,
        triggerKey: triggerKey,
        popupWidth: PillSlider.defaultWidth + 6,
        popupHeight: PillButton.height + 6,
        child: TapRegion(
          groupId: _tapGroup,
          onTapOutside: (_) => _close(),
          child: ListenableBuilder(
            listenable: widget.session,
            builder: (context, _) {
              final value = _textNumericValue(
                widget.session,
                widget.ownerId,
                activeId,
              );
              final prefix = widget.keyPrefix;
              return inSharedBackdropGroup(
                KeyedSubtree(
                  key: ValueKey('$prefix-slider-pill'),
                  child: Pill(
                    key: ValueKey('$prefix-value-slider-pill'),
                    child: PillSlider(
                      key: ValueKey('$prefix-value-slider-$activeId'),
                      icon: icon,
                      label: control.label,
                      value: value,
                      min: control.min,
                      max: control.max,
                      step: control.step,
                      defaultValue: control.defaultValue,
                      valueFormatter: control.format,
                      onChanged: (v) => _setTextNumericValue(
                        widget.session,
                        widget.ownerId,
                        activeId,
                        v,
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
    return OverlayPortal(
      controller: _portal,
      overlayChildBuilder: _popup,
      child: ListenableBuilder(
        listenable: widget.session,
        builder: (context, _) => BottomPillLayout(
          children: [
            for (final id in widget.controlIds)
              if (_controlFor(widget.ownerId, id) case final control?)
                _trigger(id, control),
          ],
        ),
      ),
    );
  }
}
