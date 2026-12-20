import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/choice_pill.dart';
import '../../core/eraser_icon.dart';
import '../../core/pill.dart';
import '../../core/pill_popup.dart';
import '../../core/pill_switch.dart';
import '../../core/smudge_icon.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
import 'brush_type_selector.dart';

const String _drawOwnerId = 'tool:draw';

ControlSpec? _drawControl(String id) =>
    controlById(toolById('draw')?.options ?? const [], id);

String _drawMode(ImaginSession session) {
  final control = _drawControl('mode');
  if (control == null) return 'Peinture';
  final value = session.choiceValue(_drawOwnerId, control);
  return value.isEmpty ? control.defaultChoice : value;
}

const Map<String, IconData> _drawControlIcons = {
  'size': Icons.line_weight,
  'hardness': Icons.blur_on,
  'opacity': Icons.opacity,
  'pressure': Icons.speed,
  'strength': Icons.water_drop_outlined,
};

/// Pilule des réglages principaux de l'outil Dessin, dans l'ordre : type de
/// pinceau, taille, opacité, dureté puis couleur. Flux, stabilisation et
/// espacement restent stockés dans la session mais sont portés par le type
/// de pinceau choisi et masqués ici.
class BottomDrawControls extends StatelessWidget {
  const BottomDrawControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final color = _drawControl('color');
    return BottomPillLayout(
      children: [
        BrushTypeSelector(session: session),
        BottomDrawSlidersControls(
          session: session,
          controlIds: const ['size', 'opacity', 'hardness'],
        ),
        if (color != null)
          BottomOptionColorButton(
            session: session,
            ownerId: _drawOwnerId,
            control: color,
            icon: Icons.brush,
          ),
      ],
    );
  }
}

/// Interrupteur segmenté du mode de dessin : Peinture, Estompe ou Gomme.
class BottomDrawModeSwitch extends StatelessWidget {
  const BottomDrawModeSwitch({super.key, required this.session});

  final ImaginSession session;

  IconData _icon(String option) => switch (option) {
    'Estompe' => Icons.blur_on,
    'Gomme' => Icons.cleaning_services_outlined,
    _ => Icons.brush,
  };

  Widget Function(Color)? _iconBuilder(String option) {
    if (option == 'Estompe') {
      return (color) => SmudgeIcon(
        key: const ValueKey('draw-mode-smudge-icon'),
        size: 18,
        color: color,
      );
    }
    if (option == 'Gomme') {
      return (color) => EraserIcon(
        key: const ValueKey('draw-mode-eraser-icon'),
        size: 18,
        color: color,
      );
    }
    return null;
  }

  @override
  Widget build(BuildContext context) {
    final modeControl = _drawControl('mode');
    final options =
        modeControl?.options ?? const ['Peinture', 'Estompe', 'Gomme'];
    final axis = BottomPillAxisScope.of(context);
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        return PillSwitch<String>(
          key: const ValueKey('draw-mode-switch'),
          value: _drawMode(session),
          axis: axis,
          options: [
            for (final option in options)
              PillSwitchOption<String>(
                value: option,
                icon: _icon(option),
                tooltip: option,
                key: ValueKey('draw-mode-$option'),
                iconBuilder: _iconBuilder(option),
              ),
          ],
          onChanged: (value) => session.setChoice(_drawOwnerId, 'mode', value),
        );
      },
    );
  }
}

/// Sélecteur du mode de fusion du dessin dans une pilule flottante sous le
/// bouton.
class _DrawBlendSelector extends StatefulWidget {
  const _DrawBlendSelector({required this.control, required this.session});

  final ControlSpec control;
  final ImaginSession session;

  @override
  State<_DrawBlendSelector> createState() => _DrawBlendSelectorState();
}

class _DrawBlendSelectorState extends State<_DrawBlendSelector>
    with SharedBackdropGroupState<_DrawBlendSelector> {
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
    final raw = widget.session.choiceValue(_drawOwnerId, widget.control);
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
                  key: const ValueKey('draw-blend-pill'),
                  child: Pill(
                    key: const ValueKey('draw-blend-options-pill'),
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
                                  key: ValueKey('draw-blend-$mode'),
                                  label: mode,
                                  selected: mode == selected,
                                  fontSize: 10.5,
                                  onSelected: () {
                                    widget.session.setChoice(
                                      _drawOwnerId,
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
              key: const ValueKey('control-choice-tool:draw-blend'),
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

/// Boutons de réglages numériques de l'outil Dessin. Chaque bouton ouvre la
/// pilule réutilisable [PillSlider] sous lui.
class BottomDrawSlidersControls extends StatelessWidget {
  const BottomDrawSlidersControls({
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
      ownerId: _drawOwnerId,
      controlIds: controlIds,
      icons: _drawControlIcons,
      keyPrefix: 'draw',
      previewControlId: 'size',
      previewKey: 'draw-size-preview',
      previewColor: (session) => previewColorForControl(
        session,
        ownerId: _drawOwnerId,
        toolId: 'draw',
        controlId: 'color',
      ),
    );
  }
}

/// Pilule des options propres au mode actif : mode de fusion pour la
/// Peinture, force pour l'Estompe, pression et restauration pour la Gomme.
class BottomDrawOptionsControls extends StatelessWidget {
  const BottomDrawOptionsControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final mode = _drawMode(session);
        final blend = _drawControl('blend');
        return BottomPillLayout(
          children: [
            if (mode == 'Peinture' && blend != null)
              _DrawBlendSelector(control: blend, session: session),
            if (mode == 'Estompe')
              BottomOptionSliderButtons(
                session: session,
                ownerId: _drawOwnerId,
                controlIds: const ['strength'],
                icons: _drawControlIcons,
                keyPrefix: 'draw',
              ),
            if (mode == 'Gomme') ...[
              BottomOptionSliderButtons(
                session: session,
                ownerId: _drawOwnerId,
                controlIds: const ['pressure'],
                icons: _drawControlIcons,
                keyPrefix: 'draw',
              ),
              BottomOptionToggleButtons(
                session: session,
                ownerId: _drawOwnerId,
                controlIds: const ['restore'],
                icons: const {'restore': Icons.restore},
              ),
            ],
          ],
        );
      },
    );
  }
}
