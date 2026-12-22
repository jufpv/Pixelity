import 'package:material_ui/material_ui.dart';

import '../../core/pill.dart';
import '../../core/pill_popup.dart';
import '../../core/pill_slider.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'canvas_zoom.dart';
import 'panels/color_picker.dart';
import 'vector_tools.dart';

ControlSpec? _toolControl(String ownerId, String id) {
  if (ownerId == 'tool:shape') return shapeControlById(id);
  if (!ownerId.startsWith('tool:')) return null;
  return controlById(toolById(ownerId.substring(5))?.options ?? const [], id);
}

/// Couleur d'aperçu d'épaisseur d'un outil, dérivée de son contrôle couleur
/// actif (blanc si la couleur est transparente).
Color previewColorForControl(
  PixelitySession session, {
  required String ownerId,
  required String toolId,
  required String controlId,
}) {
  final control = toolId == 'shape'
      ? shapeControlById(controlId)
      : controlById(toolById(toolId)?.options ?? const [], controlId);
  final argb = control == null
      ? defaultToolColor
      : session.numberValue(ownerId, control).toInt();
  final color = Color(argb);
  return color.a == 0 ? Colors.white : color;
}

/// Pastille de couleur 19 × 19 : remplissage plein ou anneau de contour,
/// avec dégradé optionnel pour les couleurs de l'outil Forme.
class PillColorSwatch extends StatelessWidget {
  const PillColorSwatch({
    super.key,
    required this.argb,
    this.stroke = false,
    this.gradient,
  });

  final int argb;
  final bool stroke;
  final Gradient? gradient;

  @override
  Widget build(BuildContext context) {
    final color = Color(argb);
    if (stroke) {
      if (gradient != null) {
        return Container(
          width: 19,
          height: 19,
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            gradient: gradient,
            border: Border.all(color: Colors.white, width: 2.5),
          ),
        );
      }
      return Container(
        width: 19,
        height: 19,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          border: Border.all(
            color: color.a == 0 ? Pal.textFaint : color,
            width: 3,
          ),
        ),
      );
    }
    return Container(
      width: 19,
      height: 19,
      decoration: BoxDecoration(
        color: gradient == null ? color : null,
        gradient: gradient,
        shape: BoxShape.circle,
        border: Border.all(color: Colors.white70, width: 1.5),
      ),
    );
  }
}

/// Bouton de couleur 40 × 40 d'une option d'outil dans une pilule du bas.
class BottomOptionColorButton extends StatelessWidget {
  const BottomOptionColorButton({
    super.key,
    required this.session,
    required this.ownerId,
    required this.control,
    this.icon = Icons.format_color_fill,
    this.stroke = false,
    this.forceOpaqueInitial = false,
    this.initialColorFor,
    this.swatchBuilder,
    this.onTap,
  });

  final PixelitySession session;
  final String ownerId;
  final ControlSpec control;
  final IconData icon;
  final bool stroke;

  /// Pour un remplissage transparent par défaut, ouvre le sélecteur sur une
  /// couleur opaque afin qu'un choix de teinte soit réellement visible.
  final bool forceOpaqueInitial;
  final int Function(int argb)? initialColorFor;
  final Widget Function(BuildContext context, int argb)? swatchBuilder;
  final void Function(BuildContext context, int argb)? onTap;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final argb = session.numberValue(ownerId, control).toInt();
        final initialColor =
            initialColorFor?.call(argb) ??
            (forceOpaqueInitial && ((argb >>> 24) & 0xFF) == 0
                ? ((argb & 0x00FFFFFF) | 0xFF000000)
                : argb);
        return SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: ValueKey('control-color-$ownerId-${control.id}'),
            icon: icon,
            tooltip: control.label,
            active: false,
            iconBuilder: (_) =>
                swatchBuilder?.call(context, argb) ??
                PillColorSwatch(argb: argb, stroke: stroke),
            onTap: onTap == null
                ? () => showColorPicker(
                    context,
                    title: control.label,
                    initialColor: initialColor,
                    onChanged: (value) =>
                        session.setNumber(ownerId, control.id, value),
                  )
                : () => onTap!(context, argb),
          ),
        );
      },
    );
  }
}

/// Rangée de boutons d'options numériques d'un outil dans une pilule du bas.
///
/// Chaque bouton 40 × 40 ouvre la pilule réutilisable [PillSlider] sous lui ;
/// aucune piste de curseur n'est affichée en permanence.
class BottomOptionSliderButtons extends StatefulWidget {
  const BottomOptionSliderButtons({
    super.key,
    required this.session,
    required this.ownerId,
    required this.controlIds,
    this.icons = const {},
    required this.keyPrefix,
  });

  final PixelitySession session;
  final String ownerId;
  final List<String> controlIds;
  final Map<String, IconData> icons;

  /// Préfixe des clés de la pilule flottante (`fill`, `erase`…).
  final String keyPrefix;

  @override
  State<BottomOptionSliderButtons> createState() =>
      _BottomOptionSliderButtonsState();
}

class _BottomOptionSliderButtonsState extends State<BottomOptionSliderButtons>
    with SharedBackdropGroupState<BottomOptionSliderButtons> {
  final OverlayPortalController _portal = OverlayPortalController();
  final Map<String, LayerLink> _links = {};
  final Map<String, GlobalKey> _triggerKeys = {};
  final Object _tapGroup = Object();
  String? _openId;

  PixelitySession get _session => widget.session;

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
    final control = _toolControl(widget.ownerId, activeId);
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
        popupWidth: PillSliderWithPreview.slotWidth,
        popupHeight: PillButton.height + 6,
        child: TapRegion(
          groupId: _tapGroup,
          onTapOutside: (_) => _close(),
          child: ListenableBuilder(
            listenable: _session,
            builder: (context, _) {
              final value = _session
                  .numberValue(widget.ownerId, control)
                  .toDouble();
              final prefix = widget.keyPrefix;
              final pill = Pill(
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
                  onChanged: (v) =>
                      _session.setNumber(widget.ownerId, control.id, v),
                ),
              );
              return inSharedBackdropGroup(
                KeyedSubtree(key: ValueKey('$prefix-slider-pill'), child: pill),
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
        listenable: _session,
        builder: (context, _) => BottomPillLayout(
          children: [
            for (final id in widget.controlIds)
              if (_toolControl(widget.ownerId, id) case final control?)
                _trigger(id, control),
          ],
        ),
      ),
    );
  }
}

/// Contrôle unique d'épaisseur de trait partagé par toutes les pilules qui
/// définissent une taille de trait (Dessin, Plume, Formes).
///
/// Ouvre une pilule contenant un [CenterReturnSlider] et un aperçu circulaire
/// fixe centré au-dessus, dont le diamètre reflète la taille réelle du trait
/// à l'échelle du zoom courant du canevas.
class BottomStrokeWidthControl extends StatefulWidget {
  const BottomStrokeWidthControl({
    super.key,
    required this.session,
    required this.ownerId,
    required this.controlId,
    required this.keyPrefix,
    required this.previewKey,
    this.previewColor,
    this.zoom,
  });

  final PixelitySession session;
  final String ownerId;
  final String controlId;
  final String keyPrefix;
  final String previewKey;
  final Color Function(PixelitySession session)? previewColor;
  final CanvasZoom? zoom;

  @override
  State<BottomStrokeWidthControl> createState() =>
      _BottomStrokeWidthControlState();
}

class _BottomStrokeWidthControlState extends State<BottomStrokeWidthControl>
    with SharedBackdropGroupState<BottomStrokeWidthControl> {
  final OverlayPortalController _portal = OverlayPortalController();
  final LayerLink _link = LayerLink();
  final GlobalKey _triggerKey = GlobalKey();
  final Object _tapGroup = Object();
  bool _open = false;

  PixelitySession get _session => widget.session;

  ControlSpec? get _control => _toolControl(widget.ownerId, widget.controlId);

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

  Widget _trigger(ControlSpec control) {
    return CompositedTransformTarget(
      key: _triggerKey,
      link: _link,
      child: TapRegion(
        groupId: _tapGroup,
        child: SizedBox(
          width: PillButton.width,
          child: PillButton(
            key: ValueKey(
              'control-slider-${widget.ownerId}-${widget.controlId}',
            ),
            icon: control.icon ?? Icons.line_weight,
            tooltip: control.label,
            active: _open,
            onTap: _toggle,
          ),
        ),
      ),
    );
  }

  Widget _popup(BuildContext overlayContext) {
    if (!_open) return const SizedBox.shrink();
    final control = _control;
    if (control == null) return const SizedBox.shrink();
    final zoom = widget.zoom;
    final listenable = zoom == null
        ? _session
        : Listenable.merge([_session, zoom]);
    return Align(
      alignment: Alignment.topLeft,
      child: PillPopupFollower(
        link: _link,
        triggerKey: _triggerKey,
        popupWidth: PillSliderWithPreview.slotWidth,
        popupHeight: StrokeSizePreview.height + 4 + PillButton.height + 6,
        child: TapRegion(
          groupId: _tapGroup,
          onTapOutside: (_) => _close(),
          child: ListenableBuilder(
            listenable: listenable,
            builder: (context, _) {
              final value = _session
                  .numberValue(widget.ownerId, control)
                  .toDouble();
              final prefix = widget.keyPrefix;
              final zoomScale = zoom?.scale ?? 1.0;
              final displayScale = zoomScale.isFinite && zoomScale > 0
                  ? zoomScale
                  : 1.0;
              final pill = Pill(
                key: ValueKey('$prefix-value-slider-pill'),
                child: PillSlider(
                  key: ValueKey('$prefix-value-slider-${widget.controlId}'),
                  icon: control.icon ?? Icons.line_weight,
                  label: control.label,
                  value: value,
                  min: control.min,
                  max: control.max,
                  step: control.step,
                  defaultValue: control.defaultValue,
                  valueFormatter: control.format,
                  centerReturn: true,
                  onChanged: (v) =>
                      _session.setNumber(widget.ownerId, control.id, v),
                ),
              );
              final content = PillSliderWithPreview(
                preview: StrokeSizePreview(
                  key: ValueKey(widget.previewKey),
                  value: value,
                  min: control.min,
                  max: control.max,
                  color: widget.previewColor?.call(_session) ?? Colors.white,
                  displayScale: displayScale,
                  valueLabel: control.format(value),
                ),
                child: pill,
              );
              return inSharedBackdropGroup(
                KeyedSubtree(
                  key: ValueKey('$prefix-slider-pill'),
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
    final control = _control;
    if (control == null) return const SizedBox.shrink();
    return OverlayPortal(
      controller: _portal,
      overlayChildBuilder: _popup,
      child: ListenableBuilder(
        listenable: _session,
        builder: (context, _) => _trigger(control),
      ),
    );
  }
}

/// Rangée de boutons bascules 40 × 40 d'options d'un outil dans une pilule.
class BottomOptionToggleButtons extends StatelessWidget {
  const BottomOptionToggleButtons({
    super.key,
    required this.session,
    required this.ownerId,
    required this.controlIds,
    this.icons = const {},
  });

  final PixelitySession session;
  final String ownerId;
  final List<String> controlIds;
  final Map<String, IconData> icons;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) => BottomPillLayout(
        children: [
          for (final id in controlIds)
            if (_toolControl(ownerId, id) case final control?)
              SizedBox(
                width: PillButton.width,
                child: PillButton(
                  key: ValueKey('control-toggle-$ownerId-$id'),
                  icon: icons[id] ?? control.icon ?? Icons.tune,
                  tooltip: control.label,
                  active: session.numberValue(ownerId, control) > 0,
                  onTap: () => session.setNumber(
                    ownerId,
                    id,
                    session.numberValue(ownerId, control) > 0 ? 0 : 1,
                  ),
                ),
              ),
        ],
      ),
    );
  }
}

/// Boutons de choix 40 × 40 d'une option de type `choice`, chacun illustré
/// par une icône et ouvrant la sélection [control].
class BottomOptionChoiceButtons extends StatelessWidget {
  const BottomOptionChoiceButtons({
    super.key,
    required this.session,
    required this.ownerId,
    required this.control,
    this.icons = const {},
    this.iconBuilders = const {},
  });

  final PixelitySession session;
  final String ownerId;
  final ControlSpec control;
  final Map<String, IconData> icons;
  final Map<String, Widget Function(Color color)> iconBuilders;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final value = session.choiceValue(ownerId, control);
        return BottomPillLayout(
          key: ValueKey('control-choice-$ownerId-${control.id}'),
          mainAxisSize: MainAxisSize.min,
          children: [
            for (final option in control.options)
              SizedBox(
                width: PillButton.width,
                child: PillButton(
                  key: ValueKey(
                    'control-option-$ownerId-${control.id}-$option',
                  ),
                  icon:
                      control.optionIcons[option] ??
                      icons[option] ??
                      control.icon ??
                      Icons.circle_outlined,
                  iconBuilder: iconBuilders[option],
                  tooltip: option,
                  active: option == value,
                  onTap: () => session.setChoice(ownerId, control.id, option),
                ),
              ),
          ],
        );
      },
    );
  }
}
