import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/choice_pill.dart';
import '../../core/pill.dart';
import '../../core/pill_popup.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
import 'brush_type_selector.dart';

const String _brushOwnerId = 'tool:brush';

ControlSpec? _brushControl(String id) =>
    controlById(toolById('brush')?.options ?? const [], id);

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
    return BottomPillLayout(
      children: [
        BrushTypeSelector(session: session),
        if (color != null)
          BottomOptionColorButton(
            session: session,
            ownerId: _brushOwnerId,
            control: color,
            icon: Icons.brush,
          ),
        if (blend != null)
          _BrushBlendSelector(control: blend, session: session),
      ],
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

/// Aperçu coloré de taille de trait du Pinceau, d'après sa couleur active.
Color _brushPreviewColor(ImaginSession session) {
  final colorControl = _brushControl('color');
  final argb = colorControl == null
      ? defaultToolColor
      : session.numberValue(_brushOwnerId, colorControl).toInt();
  final color = Color(argb);
  return color.a == 0 ? Colors.white : color;
}

/// Boutons de réglages numériques du Pinceau. Chaque bouton ouvre la pilule
/// réutilisable [PillSlider] sous lui.
class BottomBrushSlidersControls extends StatelessWidget {
  const BottomBrushSlidersControls({
    super.key,
    required this.session,
    required this.controlIds,
  });

  final ImaginSession session;
  final List<String> controlIds;

  @override
  Widget build(BuildContext context) {
    return BottomOptionSliderButtons(
      session: session,
      ownerId: _brushOwnerId,
      controlIds: controlIds,
      icons: _brushControlIcons,
      keyPrefix: 'brush',
      previewControlId: 'size',
      previewKey: 'brush-size-preview',
      previewColor: _brushPreviewColor,
    );
  }
}
