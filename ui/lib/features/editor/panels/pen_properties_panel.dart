import 'package:material_ui/material_ui.dart';

import '../../../core/elastic_slider.dart';
import '../../../core/format.dart';
import '../../../core/stroke_size_preview_overlay.dart';
import '../../../core/theme.dart';
import '../../../domain/catalog.dart';
import '../../../domain/controls.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';
import '../bottom_nodes_controls.dart';
import '../bottom_pen_controls.dart';
import '../canvas_zoom.dart';
import '../shape_fill_picker.dart';
import '../vector_tools.dart';
import 'property_carousel.dart';

/// Panneau Propriétés de l'outil Plume : carrousel d'actions de nœuds en haut
/// puis réglages compacts de remplissage, contour et épaisseur.
class PenPropertiesPanel extends StatelessWidget {
  const PenPropertiesPanel({
    super.key,
    required this.session,
    this.zoom,
    this.draft,
  });

  final PixelitySession session;

  /// Zoom courant du canevas pour dimensionner l'aperçu d'épaisseur.
  final CanvasZoom? zoom;

  /// Ébauche de tracé courante : pilote le bouton « Terminer tracé ».
  final PenDraftController? draft;

  @override
  Widget build(BuildContext context) {
    return _VectorPropertiesPanel(
      session: session,
      zoom: zoom,
      toolId: 'pen',
      panelKey: const ValueKey('pen-properties-panel'),
      header: PropertyCarousel(
        switchKey: const ValueKey('pen-options-switch'),
        carouselKey: const ValueKey('pen-options-carousel'),
        fadeKey: const ValueKey('pen-options-carousel-fade'),
        children: [BottomNodesControls(session: session)],
      ),
      footer: _PenFinishButton(draft: draft),
    );
  }
}

/// Panneau Propriétés de l'outil Forme : carrousel de toutes les formes en
/// haut puis réglages compacts de remplissage, contour et épaisseur.
class ShapePropertiesPanel extends StatelessWidget {
  const ShapePropertiesPanel({super.key, required this.session, this.zoom});

  final PixelitySession session;

  /// Zoom courant du canevas pour dimensionner l'aperçu d'épaisseur.
  final CanvasZoom? zoom;

  @override
  Widget build(BuildContext context) {
    return _VectorPropertiesPanel(
      session: session,
      zoom: zoom,
      toolId: 'shape',
      panelKey: const ValueKey('shape-properties-panel'),
      header: ValueListenableBuilder<String>(
        valueListenable: selectedShapeKind,
        builder: (context, selected, _) => PropertyCarousel(
          switchKey: const ValueKey('shape-options-switch'),
          carouselKey: const ValueKey('shape-options-carousel'),
          fadeKey: const ValueKey('shape-options-carousel-fade'),
          children: [
            for (final spec in vectorShapeLibrary)
              PropertyCarouselButton(
                buttonKey: ValueKey('shape-chip-${spec.kind}'),
                icon: spec.icon,
                tooltip: spec.label,
                active: selected == spec.kind,
                onTap: () => selectedShapeKind.value = spec.kind,
              ),
          ],
        ),
      ),
    );
  }
}

class _VectorPropertiesPanel extends StatelessWidget {
  const _VectorPropertiesPanel({
    required this.session,
    required this.zoom,
    required this.toolId,
    required this.panelKey,
    this.header,
    this.footer,
  });

  final PixelitySession session;
  final CanvasZoom? zoom;
  final String toolId;
  final Key panelKey;
  final Widget? header;
  final Widget? footer;

  String get _ownerId => 'tool:$toolId';

  Gradient? _gradient(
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
    final shapesMode = toolId == 'shape';
    final options = toolById(toolId)?.options ?? const <ControlSpec>[];
    final fill = controlById(options, 'fill');
    final stroke = controlById(options, 'stroke');
    final strokeWidth = controlById(options, 'strokeWidth');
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
            : session.numberValue(_ownerId, stroke).toInt();
        final rows = <Widget>[];
        if (fill != null) {
          rows.add(
            _PenColorRow(
              key: ValueKey('control-color-$_ownerId-fill'),
              ownerId: _ownerId,
              control: fill,
              icon: Icons.format_color_fill,
              argb: session.numberValue(_ownerId, fill).toInt(),
              gradient: _gradient(false, layer, shapesMode: shapesMode),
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
              key: ValueKey('control-color-$_ownerId-stroke'),
              ownerId: _ownerId,
              control: stroke,
              icon: Icons.border_color,
              stroke: true,
              argb: session.numberValue(_ownerId, stroke).toInt(),
              gradient: _gradient(true, layer, shapesMode: shapesMode),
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
              key: ValueKey('control-slider-$_ownerId-strokeWidth'),
              control: strokeWidth,
              value: session.numberValue(_ownerId, strokeWidth).toDouble(),
              previewKey: shapesMode
                  ? const ValueKey('shape-stroke-width-preview')
                  : const ValueKey('pen-stroke-width-preview'),
              previewColor: Color(strokeArg).a == 0
                  ? Colors.white
                  : Color(strokeArg),
              displayScale: displayScale,
              onChanged: (value) =>
                  session.setNumber(_ownerId, strokeWidth.id, value),
            ),
          );
        }
        final header = this.header;
        final footer = this.footer;
        return SingleChildScrollView(
          key: panelKey,
          padding: const EdgeInsets.fromLTRB(8, 6, 10, 8),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (header != null) ...[header, const SizedBox(height: 4)],
              ...rows,
              if (footer != null) ...[const SizedBox(height: 4), footer],
            ],
          ),
        );
      },
    );
  }
}

class _PenFinishButton extends StatelessWidget {
  const _PenFinishButton({required this.draft});

  final PenDraftController? draft;

  Widget _button(VoidCallback? onTap) {
    return Padding(
      padding: const EdgeInsets.only(top: 2),
      child: SizedBox(
        key: const ValueKey('pen-terminate-path'),
        height: 40,
        width: double.infinity,
        child: FilledButton(
          key: const ValueKey('pen-validate-path'),
          onPressed: onTap,
          style: FilledButton.styleFrom(
            backgroundColor: Pal.accent,
            foregroundColor: Colors.white,
            disabledBackgroundColor: Pal.surfaceHigh,
            disabledForegroundColor: Pal.textFaint,
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(8),
            ),
            textStyle: const TextStyle(
              fontFamily: UiFont.family,
              fontSize: 13,
              fontWeight: FontWeight.w600,
            ),
          ),
          child: const Text('Terminer tracé'),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final controller = draft;
    if (controller == null) return _button(null);
    return ListenableBuilder(
      listenable: controller,
      builder: (context, _) => _button(controller.onValidate),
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

class _PenSliderRow extends StatefulWidget {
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
  State<_PenSliderRow> createState() => _PenSliderRowState();
}

class _PenSliderRowState extends State<_PenSliderRow> {
  bool _adjusting = false;

  void _setAdjusting(bool value) {
    if (_adjusting == value) return;
    setState(() => _adjusting = value);
  }

  @override
  Widget build(BuildContext context) {
    final control = widget.control;
    final value = widget.value;
    final modified = (value - control.defaultValue).abs() > 1e-9;
    final slider = ElasticSlider(
      value: value,
      min: control.min,
      max: control.max,
      step: control.step,
      semanticLabel: '${control.label} ${control.format(value)}',
      onChangeStart: widget.previewKey == null
          ? null
          : () => _setAdjusting(true),
      onChangeEnd: widget.previewKey == null
          ? null
          : () => _setAdjusting(false),
      onChanged: widget.onChanged,
    );
    final track = widget.previewKey == null
        ? slider
        : StrokeSizePreviewOverlay(
            visible: _adjusting && widget.previewKey != null,
            value: value,
            min: control.min,
            max: control.max,
            previewKey: widget.previewKey,
            color: widget.previewColor,
            displayScale: widget.displayScale,
            valueLabel: control.format(value),
            child: slider,
          );
    return SizedBox(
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
          Expanded(child: track),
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
      ),
    );
  }
}
