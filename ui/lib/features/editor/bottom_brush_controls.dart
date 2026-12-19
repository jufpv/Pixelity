import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/choice_pill.dart';
import '../../core/pill.dart';
import '../../core/pill_popup.dart';
import '../../core/pill_slider.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'brush_type_selector.dart';
import 'panels/color_picker.dart';

const String _brushOwnerId = 'tool:brush';

ControlSpec? _brushControl(String id) {
  final tool = toolById('brush');
  if (tool == null) return null;
  for (final control in tool.options) {
    if (control.id == id) return control;
  }
  return null;
}

const Map<String, IconData> _brushControlIcons = {
  'size': Icons.line_weight,
  'hardness': Icons.blur_on,
  'opacity': Icons.opacity,
  'flow': Icons.water_drop_outlined,
  'pressure': Icons.speed,
  'smoothing': Icons.gesture,
  'spacing': Icons.drag_indicator,
  'tilt': Icons.edit,
  'blend': Icons.merge_type,
};

/// Première pilule de l'outil Pinceau : type de pinceau, couleur et mode de
/// fusion. Tous les boutons sont des `PillButton` 40 × 40 à icône seule.
class BottomBrushControls extends StatelessWidget {
  const BottomBrushControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final color = _brushControl('color');
    final blend = _brushControl('blend');
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        BrushTypeSelector(session: session),
        if (color != null) _BrushColorButton(control: color, session: session),
        if (blend != null)
          _BrushBlendSelector(control: blend, session: session),
      ],
    );
  }
}

class _BrushColorButton extends StatelessWidget {
  const _BrushColorButton({required this.control, required this.session});

  final ControlSpec control;
  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final argb = session.numberValue(_brushOwnerId, control).toInt();
        return SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: const ValueKey('control-color-tool:brush-color'),
            icon: Icons.brush,
            tooltip: control.label,
            active: false,
            iconBuilder: (_) => Container(
              width: 19,
              height: 19,
              decoration: BoxDecoration(
                color: Color(argb),
                shape: BoxShape.circle,
                border: Border.all(color: Colors.white70, width: 1.5),
              ),
            ),
            onTap: () => showColorPicker(
              context,
              title: control.label,
              initialColor: argb,
              onChanged: (value) =>
                  session.setNumber(_brushOwnerId, control.id, value),
            ),
          ),
        );
      },
    );
  }
}

/// Sélecteur du mode de fusion du pinceau dans une pilule flottante sous le bouton.
class _BrushBlendSelector extends StatefulWidget {
  const _BrushBlendSelector({required this.control, required this.session});

  final ControlSpec control;
  final ImaginSession session;

  @override
  State<_BrushBlendSelector> createState() => _BrushBlendSelectorState();
}

class _BrushBlendSelectorState extends State<_BrushBlendSelector>
    with SharedBackdropGroupState<_BrushBlendSelector> {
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

  String _currentValue() {
    final raw = widget.session.choiceValue(_brushOwnerId, widget.control);
    return raw.isEmpty ? 'Normal' : raw;
  }

  Widget _popup(BuildContext overlayContext) {
    if (!_open) return const SizedBox.shrink();
    final width = math.min(
      360.0,
      math.max(80.0, MediaQuery.sizeOf(overlayContext).width - 24),
    );
    return Align(
      alignment: Alignment.topLeft,
      child: PillPopupFollower(
        link: _link,
        triggerKey: _triggerKey,
        popupWidth: width,
        popupHeight: 190,
        child: TapRegion(
          groupId: _tapGroup,
          onTapOutside: (_) => _close(),
          child: ListenableBuilder(
            listenable: widget.session,
            builder: (context, _) {
              final selected = _currentValue();
              return inSharedBackdropGroup(
                KeyedSubtree(
                  key: const ValueKey('brush-blend-pill'),
                  child: Pill(
                    key: const ValueKey('brush-blend-options-pill'),
                    child: SizedBox(
                      width: width,
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(maxHeight: 190),
                        child: SingleChildScrollView(
                          child: Wrap(
                            spacing: Gaps.xs,
                            runSpacing: Gaps.xs,
                            children: [
                              for (final mode in widget.control.options)
                                ChoicePill(
                                  key: ValueKey('brush-blend-$mode'),
                                  label: mode,
                                  selected: mode == selected,
                                  fontSize: 10.5,
                                  onSelected: () {
                                    widget.session.setChoice(
                                      _brushOwnerId,
                                      widget.control.id,
                                      mode,
                                    );
                                    _close();
                                  },
                                ),
                            ],
                          ),
                        ),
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
      child: CompositedTransformTarget(
        key: _triggerKey,
        link: _link,
        child: TapRegion(
          groupId: _tapGroup,
          child: SizedBox(
            width: PillButton.width,
            child: PillButton(
              key: const ValueKey('control-choice-tool:brush-blend'),
              icon: Icons.merge_type,
              tooltip: widget.control.label,
              active: _open,
              onTap: _toggle,
            ),
          ),
        ),
      ),
    );
  }
}

/// Boutons de réglages numériques du Pinceau. Chaque bouton ouvre la pilule
/// réutilisable [PillSlider] sous lui.
class BottomBrushSlidersControls extends StatefulWidget {
  const BottomBrushSlidersControls({
    super.key,
    required this.session,
    required this.controlIds,
  });

  final ImaginSession session;
  final List<String> controlIds;

  @override
  State<BottomBrushSlidersControls> createState() =>
      _BottomBrushSlidersControlsState();
}

class _BottomBrushSlidersControlsState
    extends State<BottomBrushSlidersControls>
    with SharedBackdropGroupState<BottomBrushSlidersControls> {
  final OverlayPortalController _portal = OverlayPortalController();
  final Map<String, LayerLink> _links = {};
  final Map<String, GlobalKey> _triggerKeys = {};
  final Object _tapGroup = Object();
  String? _openId;

  ImaginSession get _session => widget.session;

  @override
  void initState() {
    super.initState();
    for (final id in widget.controlIds) {
      _links[id] = LayerLink();
    }
  }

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
    final icon = _brushControlIcons[id] ?? Icons.tune;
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
            key: ValueKey('control-slider-$_brushOwnerId-$id'),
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
    if (activeId == null) return const SizedBox.shrink();
    final control = _brushControl(activeId);
    final link = _links[activeId];
    final triggerKey = _triggerKeys[activeId];
    if (control == null || link == null || triggerKey == null) {
      return const SizedBox.shrink();
    }
    final icon = _brushControlIcons[activeId] ?? Icons.tune;
    final colorControl = _brushControl('color');
    final brushArgb = colorControl == null
        ? 0xFFF2E6D8
        : _session.numberValue(_brushOwnerId, colorControl).toInt();
    final previewColor = Color(brushArgb).a == 0
        ? Colors.white
        : Color(brushArgb);
    return Align(
      alignment: Alignment.topLeft,
      child: PillPopupFollower(
        link: link,
        triggerKey: triggerKey,
        popupWidth: PillSliderWithPreview.slotWidth,
        popupHeight: activeId == 'size'
            ? StrokeSizePreview.height + 4 + PillButton.height + 6
            : PillButton.height + 6,
        child: TapRegion(
          groupId: _tapGroup,
          onTapOutside: (_) => _close(),
          child: ListenableBuilder(
            listenable: _session,
            builder: (context, _) {
              final value = _session
                  .numberValue(_brushOwnerId, control)
                  .toDouble();
              final pill = Pill(
                key: const ValueKey('brush-value-slider-pill'),
                child: PillSlider(
                  key: ValueKey('brush-value-slider-$activeId'),
                  icon: icon,
                  label: control.label,
                  value: value,
                  min: control.min,
                  max: control.max,
                  step: control.step,
                  defaultValue: control.defaultValue,
                  valueFormatter: control.format,
                  onChanged: (v) =>
                      _session.setNumber(_brushOwnerId, control.id, v),
                ),
              );
              final content = activeId == 'size'
                  ? PillSliderWithPreview(
                      preview: StrokeSizePreview(
                        key: const ValueKey('brush-size-preview'),
                        value: value,
                        min: control.min,
                        max: control.max,
                        color: previewColor,
                      ),
                      child: pill,
                    )
                  : pill;
              return inSharedBackdropGroup(
                KeyedSubtree(
                  key: const ValueKey('brush-slider-pill'),
                  child: content,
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
    final controls = {for (final c in toolById('brush')?.options ?? const <ControlSpec>[]) c.id: c};
    return OverlayPortal(
      controller: _portal,
      overlayChildBuilder: _popup,
      child: ListenableBuilder(
        listenable: _session,
        builder: (context, _) => Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            for (final id in widget.controlIds)
              if (controls[id] != null) _trigger(id, controls[id]!),
          ],
        ),
      ),
    );
  }
}
