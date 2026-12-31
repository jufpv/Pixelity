import 'package:material_ui/material_ui.dart';

import '../../../core/elastic_slider.dart';
import '../../../core/format.dart';
import '../../../core/pill_slider.dart';
import '../../../core/theme.dart';
import '../../../domain/catalog.dart';
import '../../../domain/controls.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import '../canvas_zoom.dart';
import '../shape_fill_picker.dart';
import '../vector_tools.dart';

/// Panneau Propriétés de l'outil Plume (modes Plume et Formes), compact :
/// une icône à gauche et la couleur ou le curseur d'épaisseur à droite.
class PenPropertiesPanel extends StatelessWidget {
  const PenPropertiesPanel({super.key, required this.session, this.zoom});

  final PixelitySession session;

  /// Zoom courant du canevas pour dimensionner l'aperçu d'épaisseur.
  final CanvasZoom? zoom;

  Gradient? _shapeGradient(
    bool stroke,
    PixelityLayer? layer, {
    required bool shapesMode,
  }) {
    final isVector = layer != null && layer.kind == LayerKind.vector;
    final sessionGradient = stroke
        ? (shapesMode ? session.shapeStrokeGradient : session.penStrokeGradient)
        : (shapesMode ? session.shapeFillGradient : session.penFillGradient);
    return shapeFillPreviewGradient(
      sessionGradient ??
          ShapeFillGradientData.fromFill(
            stroke
                ? (isVector ? layer.vector?.stroke?.gradient : null)
                : (isVector ? layer.vector?.fill : null),
          ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<bool>(
      valueListenable: penShapeMode,
      builder: (context, shapesMode, _) {
        final tool = toolById('pen');
        final options = tool?.options ?? const <ControlSpec>[];
        final fill = shapesMode
            ? shapeControlById('fill')
            : controlById(options, 'fill');
        final stroke = shapesMode
            ? shapeControlById('stroke')
            : controlById(options, 'stroke');
        final strokeWidth = shapesMode
            ? shapeControlById('strokeWidth')
            : controlById(options, 'strokeWidth');
        final ownerId = shapesMode ? 'tool:shape' : 'tool:pen';
        final listenable = zoom == null
            ? session
            : Listenable.merge([session, zoom]);
        return ListenableBuilder(
          listenable: listenable,
          builder: (context, _) {
            final layer = session.selectedLayer;
            final zoomScale = zoom?.scale ?? 1.0;
            final displayScale = zoomScale.isFinite && zoomScale > 0
                ? zoomScale
                : 1.0;
            final strokeArg = stroke == null
                ? defaultToolColor
                : session.numberValue(ownerId, stroke).toInt();
            final rows = <Widget>[];
            if (fill != null) {
              rows.add(
                _PenColorRow(
                  key: ValueKey('control-color-$ownerId-fill'),
                  ownerId: ownerId,
                  control: fill,
                  icon: Icons.format_color_fill,
                  argb: session.numberValue(ownerId, fill).toInt(),
                  gradient: _shapeGradient(
                    false,
                    layer,
                    shapesMode: shapesMode,
                  ),
                  onTap: () => showShapeFillPicker(
                    context,
                    session: session,
                    title: fill.label,
                    penMode: !shapesMode,
                  ),
                ),
              );
            }
            if (stroke != null) {
              rows.add(
                _PenColorRow(
                  key: ValueKey('control-color-$ownerId-stroke'),
                  ownerId: ownerId,
                  control: stroke,
                  icon: Icons.border_color,
                  stroke: true,
                  argb: session.numberValue(ownerId, stroke).toInt(),
                  gradient: _shapeGradient(true, layer, shapesMode: shapesMode),
                  onTap: () => showShapeStrokePicker(
                    context,
                    session: session,
                    title: stroke.label,
                    penMode: !shapesMode,
                  ),
                ),
              );
            }
            if (strokeWidth != null) {
              rows.add(
                _PenSliderRow(
                  key: ValueKey('control-slider-$ownerId-strokeWidth'),
                  control: strokeWidth,
                  value: session.numberValue(ownerId, strokeWidth).toDouble(),
                  previewKey: shapesMode
                      ? const ValueKey('shape-stroke-width-preview')
                      : const ValueKey('pen-stroke-width-preview'),
                  previewColor: Color(strokeArg).a == 0
                      ? Colors.white
                      : Color(strokeArg),
                  displayScale: displayScale,
                  onChanged: (value) =>
                      session.setNumber(ownerId, strokeWidth.id, value),
                ),
              );
            }
            return SingleChildScrollView(
              key: const ValueKey('pen-properties-panel'),
              padding: const EdgeInsets.fromLTRB(8, 6, 10, 8),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: rows,
              ),
            );
          },
        );
      },
    );
  }
}

class _PropertyLeadingIcon extends StatelessWidget {
  const _PropertyLeadingIcon({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    return SizedBox(width: 28, height: 24, child: Center(child: child));
  }
}

class _PenColorRow extends StatelessWidget {
  const _PenColorRow({
    super.key,
    required this.ownerId,
    required this.control,
    required this.icon,
    required this.argb,
    required this.gradient,
    required this.onTap,
    this.stroke = false,
  });

  final String ownerId;
  final ControlSpec control;
  final IconData icon;
  final int argb;
  final Gradient? gradient;
  final VoidCallback onTap;
  final bool stroke;

  @override
  Widget build(BuildContext context) {
    final color = Color(argb);
    return SizedBox(
      height: 40,
      child: Row(
        children: [
          _PropertyLeadingIcon(
            child: Tooltip(
              message: control.label,
              child: Icon(icon, size: 20, color: Pal.textDim),
            ),
          ),
          const SizedBox(width: 6),
          Expanded(
            child: Semantics(
              button: true,
              label: '${control.label} ${hexOf(color)}',
              excludeSemantics: true,
              child: Material(
                color: Colors.transparent,
                borderRadius: BorderRadius.circular(8),
                clipBehavior: Clip.antiAlias,
                child: Ink(
                  height: 28,
                  decoration: BoxDecoration(
                    color: stroke
                        ? Pal.surface.withValues(alpha: 0.4)
                        : (gradient == null ? color : null),
                    gradient: stroke ? null : gradient,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(
                      color: stroke ? Pal.glassBorder : Pal.border,
                    ),
                  ),
                  child: InkWell(
                    key: ValueKey('pen-color-option-$ownerId-${control.id}'),
                    onTap: onTap,
                    child: stroke
                        ? Center(
                            child: Container(
                              height: 4,
                              margin: const EdgeInsets.symmetric(
                                horizontal: 12,
                              ),
                              decoration: BoxDecoration(
                                color: gradient == null ? color : null,
                                gradient: gradient,
                                borderRadius: BorderRadius.circular(2),
                              ),
                            ),
                          )
                        : const SizedBox.expand(),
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

class _PenSliderRow extends StatelessWidget {
  const _PenSliderRow({
    super.key,
    required this.control,
    required this.value,
    required this.onChanged,
    this.previewKey,
    this.previewColor = Colors.white,
    this.displayScale = 1.0,
  });

  final ControlSpec control;
  final double value;
  final ValueChanged<double> onChanged;
  final Key? previewKey;
  final Color previewColor;
  final double displayScale;

  @override
  Widget build(BuildContext context) {
    final modified = (value - control.defaultValue).abs() > 1e-9;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (previewKey != null)
          Row(
            children: [
              const SizedBox(width: 34),
              Expanded(
                child: SizedBox(
                  height: StrokeSizePreview.height,
                  child: IgnorePointer(
                    child: StrokeSizePreview(
                      key: previewKey,
                      value: value,
                      min: control.min,
                      max: control.max,
                      color: previewColor,
                      displayScale: displayScale,
                      valueLabel: control.format(value),
                    ),
                  ),
                ),
              ),
              if (previewKey == null) const SizedBox(width: 48),
            ],
          ),
        SizedBox(
          height: 40,
          child: Row(
            children: [
              _PropertyLeadingIcon(
                child: Tooltip(
                  message: control.label,
                  child: Icon(
                    control.icon ?? Icons.tune,
                    size: 20,
                    color: modified ? Pal.accent : Pal.textDim,
                  ),
                ),
              ),
              const SizedBox(width: 6),
              Expanded(
                child: ElasticSlider(
                  value: value,
                  min: control.min,
                  max: control.max,
                  step: control.step,
                  semanticLabel: '${control.label} ${control.format(value)}',
                  onChanged: onChanged,
                ),
              ),
              if (previewKey == null) ...[
                const SizedBox(width: 4),
                SizedBox(
                  width: 44,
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
            ],
          ),
        ),
      ],
    );
  }
}
