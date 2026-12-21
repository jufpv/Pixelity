import 'package:material_ui/material_ui.dart';

import '../../core/boolean_icons.dart';
import '../../core/pill.dart';
import '../../domain/controls.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'bottom_option_controls.dart';
import 'bottom_pill_layout.dart';
import 'shape_fill_picker.dart';
import 'vector_tools.dart';

const String _shapeOwnerId = 'tool:shape';

ControlSpec? _shapeControl(String id) => shapeControlById(id);

/// Pilule « Formes » du mode Formes de la Plume : bibliothèque des neuf
/// formes, en icônes seules 40 × 40.
class BottomShapeShapesControls extends StatelessWidget {
  const BottomShapeShapesControls({super.key});

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([selectedShapeKind, penShapeMode]),
      builder: (context, _) {
        final selected = selectedShapeKind.value;
        final shapesMode = penShapeMode.value;
        return BottomPillLayout(
          children: [
            for (final spec in vectorShapeLibrary)
              SizedBox(
                width: 40,
                child: PillButton(
                  key: ValueKey('shape-chip-${spec.kind}'),
                  icon: spec.icon,
                  tooltip: spec.label,
                  active: shapesMode && selected == spec.kind,
                  onTap: () {
                    selectedShapeKind.value = spec.kind;
                    penShapeMode.value = true;
                  },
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

  final PixelitySession session;

  Gradient? _gradientFor(bool stroke, PixelityLayer? layer) {
    final isVector = layer != null && layer.kind == LayerKind.vector;
    return shapeFillPreviewGradient(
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
  }

  @override
  Widget build(BuildContext context) {
    final stroke = _shapeControl('stroke');
    final fill = _shapeControl('fill');
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final layer = session.selectedLayer;
        return BottomPillLayout(
          children: [
            if (fill != null)
              BottomOptionColorButton(
                session: session,
                ownerId: _shapeOwnerId,
                control: fill,
                icon: Icons.format_color_fill,
                swatchBuilder: (context, argb) => PillColorSwatch(
                  argb: argb,
                  gradient: _gradientFor(false, layer),
                ),
                onTap: (context, _) => showShapeFillPicker(
                  context,
                  session: session,
                  title: fill.label,
                ),
              ),
            if (stroke != null)
              BottomOptionColorButton(
                session: session,
                ownerId: _shapeOwnerId,
                control: stroke,
                icon: Icons.border_color,
                stroke: true,
                swatchBuilder: (context, argb) => PillColorSwatch(
                  argb: argb,
                  stroke: true,
                  gradient: _gradientFor(true, layer),
                ),
                onTap: (context, _) => showShapeStrokePicker(
                  context,
                  session: session,
                  title: stroke.label,
                ),
              ),
          ],
        );
      },
    );
  }
}

/// Pilule « Valeurs » : bouton d'icône pour l'épaisseur du trait. Le curseur
/// n'apparaît qu'après appui, dans une petite pilule flottante sous le bouton.
class BottomShapeValuesControls extends StatelessWidget {
  const BottomShapeValuesControls({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return BottomOptionSliderButtons(
      session: session,
      ownerId: _shapeOwnerId,
      controlIds: const ['strokeWidth'],
      keyPrefix: 'shape',
      previewControlId: 'strokeWidth',
      previewKey: 'shape-stroke-width-preview',
      previewColor: (session) => previewColorForControl(
        session,
        ownerId: _shapeOwnerId,
        toolId: 'shape',
        controlId: 'stroke',
      ),
    );
  }
}

/// Pilule « Opérations booléennes » de l'outil Sélection de calque : union,
/// soustraction, intersection et exclusion entre le calque actif (Vecteur ou
/// Pixel) et le calque compatible situé en dessous.
class BottomShapeBooleanControls extends StatelessWidget {
  const BottomShapeBooleanControls({super.key, required this.session});

  final PixelitySession session;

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
    final validSelection =
        selected != null &&
        (selected.kind == LayerKind.raster ||
            (selected.kind == LayerKind.vector && selected.vector != null));
    final message = !validSelection
        ? 'Sélectionnez un calque vectoriel ou pixel'
        : 'Aucun calque vectoriel ou pixel en dessous dans la pile';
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
