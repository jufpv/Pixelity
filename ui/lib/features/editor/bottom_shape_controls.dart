import 'package:material_ui/material_ui.dart';

import '../../core/boolean_icons.dart';
import '../../core/pill.dart';
import '../../core/pill_popup.dart';
import '../../core/pill_slider.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'shape_fill_picker.dart';
import 'vector_tools.dart';

const String _shapeOwnerId = 'tool:shape';

ControlSpec? _shapeControl(String id) {
  final tool = toolById('shape');
  if (tool == null) return null;
  for (final control in tool.options) {
    if (control.id == id) return control;
  }
  return null;
}

/// Pilule « Formes » : bibliothèque des dix formes, en icônes seules 40 × 40.
class BottomShapeShapesControls extends StatelessWidget {
  const BottomShapeShapesControls({super.key});

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<String>(
      valueListenable: selectedShapeKind,
      builder: (context, selected, _) {
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            for (final spec in vectorShapeLibrary)
              SizedBox(
                width: 40,
                child: PillButton(
                  key: ValueKey('shape-chip-${spec.kind}'),
                  icon: spec.icon,
                  tooltip: spec.label,
                  active: selected == spec.kind,
                  onTap: () => selectedShapeKind.value = spec.kind,
                ),
              ),
          ],
        );
      },
    );
  }
}

/// Pilule « Couleurs » : contour puis remplissage, en pastilles d'icônes.
class BottomShapeColorsControls extends StatelessWidget {
  const BottomShapeColorsControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    final stroke = _shapeControl('stroke');
    final fill = _shapeControl('fill');
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            if (fill != null)
              SizedBox(
                width: 40,
                child: _ShapeColorButton(
                  buttonKey: const ValueKey('control-color-tool:shape-fill'),
                  control: fill,
                  ownerId: _shapeOwnerId,
                  session: session,
                  stroke: false,
                ),
              ),
            if (stroke != null)
              SizedBox(
                width: 40,
                child: _ShapeColorButton(
                  buttonKey: const ValueKey('control-color-tool:shape-stroke'),
                  control: stroke,
                  ownerId: _shapeOwnerId,
                  session: session,
                  stroke: true,
                ),
              ),
          ],
        );
      },
    );
  }
}

class _ShapeColorButton extends StatelessWidget {
  const _ShapeColorButton({
    required this.buttonKey,
    required this.control,
    required this.ownerId,
    required this.session,
    required this.stroke,
  });

  final Key buttonKey;
  final ControlSpec control;
  final String ownerId;
  final ImaginSession session;
  final bool stroke;

  @override
  Widget build(BuildContext context) {
    final argb = session.numberValue(ownerId, control).toInt();
    final layer = session.selectedLayer;
    final isVector = layer != null && layer.kind == LayerKind.vector;
    final previewGradient = shapeFillPreviewGradient(
      stroke
          ? (session.shapeStrokeGradient ??
                ShapeFillGradientData.fromFill(
                  isVector ? layer.vector?.stroke?.gradient : null,
                ))
          : (session.shapeFillGradient ??
                ShapeFillGradientData.fromFill(
                  isVector ? layer.vector?.fill : null,
                )),
    );
    return PillButton(
      key: buttonKey,
      icon: stroke ? Icons.border_color : Icons.format_color_fill,
      tooltip: control.label,
      active: false,
      iconBuilder: (_) => _ShapePaintSwatch(
        argb: argb,
        stroke: stroke,
        gradient: previewGradient,
      ),
      onTap: () {
        if (stroke) {
          showShapeStrokePicker(
            context,
            session: session,
            title: control.label,
          );
        } else {
          showShapeFillPicker(context, session: session, title: control.label);
        }
      },
    );
  }
}

class _ShapePaintSwatch extends StatelessWidget {
  const _ShapePaintSwatch({
    required this.argb,
    required this.stroke,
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

/// Pilule « Valeurs » : boutons d'icônes pour l'épaisseur du trait et
/// l'arrondi. Le curseur n'apparaît qu'après appui, dans une petite pilule
/// flottante sous le bouton.
class BottomShapeValuesControls extends StatefulWidget {
  const BottomShapeValuesControls({super.key, required this.session});

  final ImaginSession session;

  @override
  State<BottomShapeValuesControls> createState() =>
      _BottomShapeValuesControlsState();
}

class _BottomShapeValuesControlsState
    extends State<BottomShapeValuesControls>
    with SharedBackdropGroupState<BottomShapeValuesControls> {
  final OverlayPortalController _portal = OverlayPortalController();
  final LayerLink _strokeWidthLink = LayerLink();
  final LayerLink _cornerRadiusLink = LayerLink();
  final GlobalKey _strokeWidthKey = GlobalKey();
  final GlobalKey _cornerRadiusKey = GlobalKey();
  final Object _tapGroup = Object();
  String? _openId;

  ImaginSession get _session => widget.session;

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

  Widget _trigger({
    required String id,
    required ControlSpec control,
    required IconData icon,
    required LayerLink link,
    required GlobalKey triggerKey,
  }) {
    return CompositedTransformTarget(
      key: triggerKey,
      link: link,
      child: TapRegion(
        groupId: _tapGroup,
        child: SizedBox(
          width: 40,
          child: PillButton(
            key: ValueKey('control-slider-tool:shape-${control.id}'),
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
    final control = _shapeControl(activeId);
    if (control == null) return const SizedBox.shrink();
    final link = activeId == 'strokeWidth'
        ? _strokeWidthLink
        : _cornerRadiusLink;
    final triggerKey = activeId == 'strokeWidth'
        ? _strokeWidthKey
        : _cornerRadiusKey;
    final icon = activeId == 'strokeWidth'
        ? Icons.line_weight
        : Icons.rounded_corner;
    final strokeColorControl = _shapeControl('stroke');
    final strokeArgb = strokeColorControl == null
        ? 0xFFF2E6D8
        : _session.numberValue(_shapeOwnerId, strokeColorControl).toInt();
    final previewColor = Color(strokeArgb).a == 0
        ? Colors.white
        : Color(strokeArgb);
    // L'overlay impose des contraintes plein écran : l'alignement laisse le
    // follower prendre la taille naturelle de la pilule pour limiter sa zone
    // de clic et son ancrage à la seule pilule.
    return Align(
      alignment: Alignment.topLeft,
      child: PillPopupFollower(
        link: link,
        triggerKey: triggerKey,
        popupWidth: PillSliderWithPreview.slotWidth,
        popupHeight: activeId == 'strokeWidth'
            ? StrokeSizePreview.height + 4 + PillButton.height + 6
            : PillButton.height + 6,
        child: TapRegion(
          groupId: _tapGroup,
          onTapOutside: (_) => _close(),
          child: ListenableBuilder(
            listenable: _session,
            builder: (context, _) {
              final value = _session
                  .numberValue(_shapeOwnerId, control)
                  .toDouble();
              final pill = Pill(
                key: const ValueKey('shape-value-slider-pill'),
                child: PillSlider(
                  key: ValueKey('shape-value-slider-${control.id}'),
                  icon: icon,
                  label: control.label,
                  value: value,
                  min: control.min,
                  max: control.max,
                  step: control.step,
                  defaultValue: control.defaultValue,
                  valueFormatter: control.format,
                  onChanged: (v) =>
                      _session.setNumber(_shapeOwnerId, control.id, v),
                ),
              );
              if (activeId != 'strokeWidth') {
                return inSharedBackdropGroup(pill);
              }
              return inSharedBackdropGroup(
                PillSliderWithPreview(
                  preview: StrokeSizePreview(
                    key: const ValueKey('shape-stroke-width-preview'),
                    value: value,
                    min: control.min,
                    max: control.max,
                    color: previewColor,
                  ),
                  child: pill,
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
    final strokeWidth = _shapeControl('strokeWidth');
    final cornerRadius = _shapeControl('cornerRadius');
    return OverlayPortal(
      controller: _portal,
      overlayChildBuilder: _popup,
      child: ListenableBuilder(
        listenable: _session,
        builder: (context, _) {
          return Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.center,
            children: [
              if (strokeWidth != null)
                _trigger(
                  id: 'strokeWidth',
                  control: strokeWidth,
                  icon: Icons.line_weight,
                  link: _strokeWidthLink,
                  triggerKey: _strokeWidthKey,
                ),
              if (cornerRadius != null)
                _trigger(
                  id: 'cornerRadius',
                  control: cornerRadius,
                  icon: Icons.rounded_corner,
                  link: _cornerRadiusLink,
                  triggerKey: _cornerRadiusKey,
                ),
            ],
          );
        },
      ),
    );
  }
}

/// Pilule « Opérations booléennes » de l'outil Booléens : union, soustraction,
/// intersection et exclusion entre le calque vectoriel actif et le calque
/// situé en dessous.
class BottomShapeBooleanControls extends StatelessWidget {
  const BottomShapeBooleanControls({super.key, required this.session});

  final ImaginSession session;

  static const List<(String, IconData, String)> _actions = [
    ('union', Icons.join_full, 'Union'),
    ('subtract', Icons.circle_outlined, 'Soustraction'),
    ('intersect', Icons.join_inner, 'Intersection'),
    ('exclude', Icons.circle_outlined, 'Exclusion'),
  ];

  void _run(BuildContext context, String operation) {
    final ok = applyBooleanOperation(session, operation);
    if (ok) return;
    final selected = session.selectedLayer;
    final message =
        selected == null ||
            selected.kind != LayerKind.vector ||
            selected.vector == null
        ? 'Sélectionnez un calque vectoriel'
        : 'Aucun calque vectoriel en dessous dans la pile';
    showVectorToast(context, message);
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            for (final (id, icon, label) in _actions)
              SizedBox(
                width: 40,
                child: PillButton(
                  key: ValueKey('vector-boolean-$id'),
                  icon: icon,
                  iconBuilder: switch (id) {
                    'subtract' => (color) => BooleanSubtractIcon(
                      size: 18,
                      color: color,
                    ),
                    'exclude' => (color) => BooleanExclusionIcon(
                      size: 18,
                      color: color,
                    ),
                    _ => null,
                  },
                  tooltip: label,
                  active: false,
                  onTap: () => _run(context, id),
                ),
              ),
          ],
        );
      },
    );
  }
}
