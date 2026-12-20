import 'package:material_ui/material_ui.dart';

import '../../core/boolean_icons.dart';
import '../../core/pill.dart';
import '../../core/theme.dart';
import '../../domain/catalog.dart';
import '../../domain/controls.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
import 'shape_fill_picker.dart';
import 'vector_tools.dart';

const String _shapeOwnerId = 'tool:shape';

ControlSpec? _shapeControl(String id) =>
    controlById(toolById('shape')?.options ?? const [], id);

/// Pilule « Formes » : bibliothèque des dix formes, en icônes seules 40 × 40.
class BottomShapeShapesControls extends StatelessWidget {
  const BottomShapeShapesControls({super.key});

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<String>(
      valueListenable: selectedShapeKind,
      builder: (context, selected, _) {
        return BottomPillLayout(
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
        return BottomPillLayout(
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

Color _shapePreviewColor(ImaginSession session) {
  final strokeColorControl = _shapeControl('stroke');
  final strokeArgb = strokeColorControl == null
      ? defaultToolColor
      : session.numberValue(_shapeOwnerId, strokeColorControl).toInt();
  final color = Color(strokeArgb);
  return color.a == 0 ? Colors.white : color;
}

/// Pilule « Valeurs » : boutons d'icônes pour l'épaisseur du trait et
/// l'arrondi. Le curseur n'apparaît qu'après appui, dans une petite pilule
/// flottante sous le bouton.
class BottomShapeValuesControls extends StatelessWidget {
  const BottomShapeValuesControls({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return BottomOptionSliderButtons(
      session: session,
      ownerId: _shapeOwnerId,
      controlIds: const ['strokeWidth', 'cornerRadius'],
      icons: const {
        'strokeWidth': Icons.line_weight,
        'cornerRadius': Icons.rounded_corner,
      },
      keyPrefix: 'shape',
      previewControlId: 'strokeWidth',
      previewKey: 'shape-stroke-width-preview',
      previewColor: _shapePreviewColor,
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
        return BottomPillLayout(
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
