import 'package:material_ui/material_ui.dart';

import '../../../core/eraser_icon.dart';
import '../../../core/format.dart';
import '../../../core/pill.dart';
import '../../../core/smudge_icon.dart';
import '../../../core/stroke_size_preview_overlay.dart';
import '../../../core/theme.dart';
import '../../../domain/catalog.dart';
import '../../../domain/controls.dart';
import '../../../domain/session.dart';
import '../brush_type_selector.dart';
import '../canvas_zoom.dart';
import 'color_picker.dart';

const String _drawOwnerId = 'tool:draw';

/// Tous les modes de dessin, affichés dans le carrousel horizontal du panneau.
const List<String> _drawModes = [
  'Peinture',
  'Estompe',
  'Netteté',
  'Adoucir',
  'Exposition',
  'Saturer',
  'Clonage',
  'Réparation',
  'Remplissage',
  'Gomme',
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

String _drawMode(PixelitySession session) {
  final control = controlById(toolById('draw')?.options ?? const [], 'mode');
  if (control == null) return 'Peinture';
  final value = session.choiceValue(_drawOwnerId, control);
  return value.isEmpty ? control.defaultChoice : value;
}

/// Panneau Propriétés de l'outil Dessin, compact : une icône à gauche et le
/// curseur ou l'option correspondante à droite, sans libellés superflus.
class DrawPropertiesPanel extends StatelessWidget {
  const DrawPropertiesPanel({super.key, required this.session, this.zoom});

  final PixelitySession session;

  /// Zoom courant du canevas pour dimensionner l'aperçu de taille.
  final CanvasZoom? zoom;

  @override
  Widget build(BuildContext context) {
    final listenable = zoom == null
        ? session
        : Listenable.merge([session, zoom]);
    return ListenableBuilder(
      listenable: listenable,
      builder: (context, _) {
        final mode = _drawMode(session);
        final fillMode = mode == 'Remplissage';
        final options = toolById('draw')?.options ?? const <ControlSpec>[];
        final modeControl = controlById(options, 'mode');
        final zoomScale = zoom?.scale ?? 1.0;
        final displayScale = zoomScale.isFinite && zoomScale > 0
            ? zoomScale
            : 1.0;
        final colorControl = controlById(options, 'color');
        final colorArgb = colorControl == null
            ? defaultToolColor
            : session.numberValue(_drawOwnerId, colorControl).toInt();
        final previewColor = Color(colorArgb).a == 0
            ? Colors.white
            : Color(colorArgb);
        final rows = <Widget>[];
        if (!fillMode) {
          rows.add(
            _BrushTypePropertyRow(
              key: const ValueKey('draw-properties-brush-row'),
              session: session,
            ),
          );
        }
        final color = controlById(options, 'color');
        if (color != null) {
          rows.add(
            _DrawColorRow(
              key: const ValueKey('control-color-tool:draw-color'),
              session: session,
              control: color,
            ),
          );
        }
        final sliderIds = fillMode
            ? const ['opacity']
            : const ['size', 'opacity', 'hardness'];
        for (final id in sliderIds) {
          final control = controlById(options, id);
          if (control == null) continue;
          rows.add(
            _DrawSliderRow(
              key: ValueKey('control-slider-tool:draw-${control.id}'),
              session: session,
              control: control,
              previewKey: control.id == 'size'
                  ? const ValueKey('draw-size-preview')
                  : null,
              previewColor: previewColor,
              displayScale: displayScale,
            ),
          );
        }
        return SingleChildScrollView(
          key: const ValueKey('draw-properties-panel'),
          padding: const EdgeInsets.fromLTRB(8, 6, 10, 8),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              _DrawModeCarousel(
                session: session,
                modeControl: modeControl,
                selected: mode,
              ),
              const SizedBox(height: 4),
              ...rows,
            ],
          ),
        );
      },
    );
  }
}

class _DrawModeCarousel extends StatelessWidget {
  const _DrawModeCarousel({
    required this.session,
    required this.modeControl,
    required this.selected,
  });

  final PixelitySession session;
  final ControlSpec? modeControl;
  final String selected;

  @override
  Widget build(BuildContext context) {
    return KeyedSubtree(
      key: const ValueKey('draw-mode-switch'),
      child: SizedBox(
        key: const ValueKey('draw-mode-carousel'),
        height: 40,
        child: ScrollConfiguration(
          behavior: ScrollConfiguration.of(context)
              .copyWith(overscroll: false, scrollbars: false),
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            physics: const ClampingScrollPhysics(),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                for (final option in _drawModes)
                  SizedBox(
                    width: PillButton.width,
                    child: PillButton(
                      key: ValueKey('draw-mode-$option'),
                      icon: modeControl?.optionIcons[option] ?? Icons.brush,
                      tooltip: option,
                      active: selected == option,
                      onTap: () =>
                          session.setChoice(_drawOwnerId, 'mode', option),
                      iconBuilder: (color) =>
                          _drawModeIcon(option, color, modeControl),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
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

class _BrushTypePropertyRow extends StatelessWidget {
  const _BrushTypePropertyRow({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: 40,
      child: Row(
        children: [
          _PropertyLeadingIcon(
            child: BrushTypeWaveIcon(
              key: const ValueKey('brush-type-wave-icon'),
              color: Pal.textDim,
            ),
          ),
          const SizedBox(width: 6),
          Expanded(child: BrushTypeSelector(session: session)),
        ],
      ),
    );
  }
}

class _DrawColorRow extends StatelessWidget {
  const _DrawColorRow({
    super.key,
    required this.session,
    required this.control,
  });

  final PixelitySession session;
  final ControlSpec control;

  @override
  Widget build(BuildContext context) {
    final argb = session.numberValue(_drawOwnerId, control).toInt();
    final color = Color(argb);
    return SizedBox(
      height: 40,
      child: Row(
        children: [
          _PropertyLeadingIcon(
            child: Tooltip(
              message: control.label,
              child: Icon(
                control.icon ?? Icons.format_color_fill,
                size: 20,
                color: Pal.textDim,
              ),
            ),
          ),
          const SizedBox(width: 6),
          Expanded(
            child: Semantics(
              button: true,
              label: '${control.label} ${hexOf(color)}',
              excludeSemantics: true,
              child: Material(
                color: color,
                shape: RoundedRectangleBorder(
                  borderRadius: BorderRadius.circular(8),
                  side: const BorderSide(color: Pal.border),
                ),
                clipBehavior: Clip.antiAlias,
                child: InkWell(
                  key: const ValueKey('draw-color-option'),
                  onTap: () => showColorPicker(
                    context,
                    title: control.label,
                    initialColor: argb,
                    onChanged: (picked) =>
                        session.setNumber(_drawOwnerId, control.id, picked),
                  ),
                  child: const SizedBox(height: 28),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _DrawSliderRow extends StatefulWidget {
  const _DrawSliderRow({
    super.key,
    required this.session,
    required this.control,
    this.previewKey,
    this.previewColor = Colors.white,
    this.displayScale = 1.0,
  });

  final PixelitySession session;
  final ControlSpec control;
  final Key? previewKey;
  final Color previewColor;
  final double displayScale;

  @override
  State<_DrawSliderRow> createState() => _DrawSliderRowState();
}

class _DrawSliderRowState extends State<_DrawSliderRow> {
  bool _adjusting = false;

  void _setAdjusting(bool value) {
    if (_adjusting == value) return;
    setState(() => _adjusting = value);
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final control = widget.control;
    final value = session.numberValue(_drawOwnerId, control).toDouble();
    final modified = (value - control.defaultValue).abs() > 1e-9;
    final divisions = ((control.max - control.min) / control.step)
        .round()
        .clamp(1, 100000);
    final slider = SliderTheme(
      data: SliderTheme.of(context).copyWith(
        trackHeight: 3,
        thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 6.5),
      ),
      child: Slider(
        value: value.clamp(control.min, control.max).toDouble(),
        min: control.min,
        max: control.max,
        divisions: divisions,
        onChangeStart: widget.previewKey == null
            ? null
            : (_) => _setAdjusting(true),
        onChangeEnd: widget.previewKey == null
            ? null
            : (_) => _setAdjusting(false),
        onChanged: (v) => session.setNumber(_drawOwnerId, control.id, v),
      ),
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
