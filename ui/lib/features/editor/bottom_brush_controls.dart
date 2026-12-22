import 'package:material_ui/material_ui.dart';

import '../../core/eraser_icon.dart';
import '../../core/floating_card.dart';
import '../../core/floating_window.dart';
import '../../core/pill.dart';
import '../../core/pill_switch.dart';
import '../../core/smudge_icon.dart';
import '../../core/theme.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
import 'canvas_zoom.dart';
import 'brush_type_selector.dart';

const String _drawOwnerId = 'tool:draw';

ControlSpec? _drawControl(String id) =>
    controlById(toolById('draw')?.options ?? const [], id);

String _drawMode(PixelitySession session) {
  final control = _drawControl('mode');
  if (control == null) return 'Peinture';
  final value = session.choiceValue(_drawOwnerId, control);
  return value.isEmpty ? control.defaultChoice : value;
}

/// Pilule des réglages principaux de l'outil Dessin, dans l'ordre : type de
/// pinceau, taille, couleur, opacité puis dureté. Flux, stabilisation et
/// espacement restent stockés dans la session mais sont portés par le type
/// de pinceau choisi et masqués ici.
class BottomDrawControls extends StatelessWidget {
  const BottomDrawControls({super.key, required this.session, this.zoom});

  final PixelitySession session;
  final CanvasZoom? zoom;

  @override
  Widget build(BuildContext context) {
    final color = _drawControl('color');
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final fillMode = _drawMode(session) == 'Remplissage';
        return BottomPillLayout(
          children: [
            if (!fillMode) ...[
              BrushTypeSelector(session: session),
              BottomDrawSlidersControls(
                session: session,
                controlIds: const ['size'],
                zoom: zoom,
              ),
              if (color != null)
                BottomOptionColorButton(
                  session: session,
                  ownerId: _drawOwnerId,
                  control: color,
                  icon: Icons.brush,
                ),
              BottomDrawSlidersControls(
                session: session,
                controlIds: const ['opacity', 'hardness'],
                zoom: zoom,
              ),
            ] else if (color != null)
              BottomOptionColorButton(
                session: session,
                ownerId: _drawOwnerId,
                control: color,
                icon: Icons.format_color_fill,
              ),
            if (fillMode)
              BottomDrawSlidersControls(
                session: session,
                controlIds: const ['opacity'],
                zoom: zoom,
              ),
          ],
        );
      },
    );
  }
}

/// Modes de dessin affichés directement dans la pilule.
const List<String> _primaryDrawModes = [
  'Peinture',
  'Estompe',
  'Remplissage',
  'Gomme',
];

/// Modes secondaires regroupés dans la fenêtre flottante « … ».
const List<String> _moreDrawModes = [
  'Netteté',
  'Adoucir',
  'Exposition',
  'Saturer',
  'Clonage',
  'Réparation',
];

Widget _drawModeIcon(String option, Color color, ControlSpec? modeControl) {
  if (option == 'Estompe') {
    return SmudgeIcon(
      key: const ValueKey('draw-mode-smudge-icon'),
      size: 18,
      color: color,
    );
  }
  if (option == 'Gomme') {
    return EraserIcon(
      key: const ValueKey('draw-mode-eraser-icon'),
      size: 18,
      color: color,
    );
  }
  return Icon(
    modeControl?.optionIcons[option] ?? Icons.brush,
    size: 18,
    color: color,
  );
}

/// Interrupteur du mode de dessin : Peinture, Estompe, Remplissage et Gomme,
/// suivis d'un bouton « … » ouvrant les autres modes dans une fenêtre.
class BottomDrawModeSwitch extends StatelessWidget {
  const BottomDrawModeSwitch({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    final modeControl = _drawControl('mode');
    final axis = BottomPillAxisScope.of(context);
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final selected = _drawMode(session);
        return BottomPillLayout(
          children: [
            PillSwitch<String>(
              key: const ValueKey('draw-mode-switch'),
              value: selected,
              axis: axis,
              options: [
                for (final option in _primaryDrawModes)
                  PillSwitchOption<String>(
                    value: option,
                    icon: modeControl?.optionIcons[option] ?? Icons.brush,
                    tooltip: option,
                    key: ValueKey('draw-mode-$option'),
                    iconBuilder: (color) =>
                        _drawModeIcon(option, color, modeControl),
                  ),
              ],
              onChanged: (value) =>
                  session.setChoice(_drawOwnerId, 'mode', value),
            ),
            _DrawMoreButton(session: session, modeControl: modeControl),
          ],
        );
      },
    );
  }
}

class _DrawMoreButton extends StatefulWidget {
  const _DrawMoreButton({required this.session, required this.modeControl});

  final PixelitySession session;
  final ControlSpec? modeControl;

  @override
  State<_DrawMoreButton> createState() => _DrawMoreButtonState();
}

class _DrawMoreButtonState extends State<_DrawMoreButton> {
  final OverlayPortalController _portal = OverlayPortalController();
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

  void _select(String option) {
    widget.session.setChoice(_drawOwnerId, 'mode', option);
    _close();
  }

  Widget _popup(BuildContext overlayContext) {
    if (!_open) return const SizedBox.shrink();
    final sizing = FloatingCardSizing.compact(context);
    final halfScreen = MediaQuery.sizeOf(context).height * 0.5;
    final maxHeight = halfScreen < sizing.maxHeight
        ? halfScreen
        : sizing.maxHeight;
    return ListenableBuilder(
      listenable: widget.session,
      builder: (context, _) {
        final selected = _drawMode(widget.session);
        return FloatingWindow(
          windowKey: const ValueKey('draw-more-window'),
          surfaceBuilder: (context, child) => child,
          child: FloatingCard(
            title: 'Plus de modes',
            width: sizing.width,
            maxHeight: maxHeight,
            dragHandleKey: const ValueKey('draw-more-window-drag-handle'),
            closeButtonKey: const ValueKey('draw-more-window-close'),
            onClose: _close,
            contentPadding: const EdgeInsets.fromLTRB(
              Gaps.m,
              0,
              Gaps.m,
              Gaps.m,
            ),
            child: SingleChildScrollView(
              padding: const EdgeInsets.only(bottom: Gaps.m),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  for (final option in _moreDrawModes)
                    _DrawMoreOption(
                      key: ValueKey('draw-mode-$option'),
                      label: option,
                      icon: _drawModeIcon(
                        option,
                        selected == option ? Colors.white : Pal.text,
                        widget.modeControl,
                      ),
                      selected: selected == option,
                      onTap: () => _select(option),
                    ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.session,
      builder: (context, _) {
        final selectedMore = _moreDrawModes.contains(_drawMode(widget.session));
        return OverlayPortal(
          controller: _portal,
          overlayChildBuilder: _popup,
          child: SizedBox(
            width: PillButton.width,
            child: PillButton(
              key: const ValueKey('draw-more-button'),
              icon: Icons.more_horiz,
              tooltip: 'Plus de modes',
              active: _open || selectedMore,
              onTap: _toggle,
            ),
          ),
        );
      },
    );
  }
}

class _DrawMoreOption extends StatelessWidget {
  const _DrawMoreOption({
    super.key,
    required this.label,
    required this.icon,
    required this.selected,
    required this.onTap,
  });

  final String label;
  final Widget icon;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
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
            padding: const EdgeInsets.symmetric(horizontal: 8),
            child: Row(
              children: [
                IconTheme(
                  data: IconThemeData(
                    size: 20,
                    color: selected ? Colors.white : Pal.text,
                  ),
                  child: icon,
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: Text(
                    label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontFamily: UiFont.family,
                      fontSize: 12,
                      fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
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
    this.zoom,
  });

  final PixelitySession session;
  final List<String> controlIds;
  final CanvasZoom? zoom;

  @override
  Widget build(BuildContext context) {
    final hasSize = controlIds.contains('size');
    final otherIds = [
      for (final id in controlIds)
        if (id != 'size') id,
    ];
    if (!hasSize) {
      return BottomOptionSliderButtons(
        session: session,
        ownerId: _drawOwnerId,
        controlIds: otherIds,
        keyPrefix: 'draw',
      );
    }
    return BottomPillLayout(
      children: [
        BottomStrokeWidthControl(
          session: session,
          ownerId: _drawOwnerId,
          controlId: 'size',
          keyPrefix: 'draw',
          previewKey: 'draw-size-preview',
          previewColor: (session) => previewColorForControl(
            session,
            ownerId: _drawOwnerId,
            toolId: 'draw',
            controlId: 'color',
          ),
          zoom: zoom,
        ),
        if (otherIds.isNotEmpty)
          BottomOptionSliderButtons(
            session: session,
            ownerId: _drawOwnerId,
            controlIds: otherIds,
            keyPrefix: 'draw',
          ),
      ],
    );
  }
}
