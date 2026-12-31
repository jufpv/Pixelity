import 'package:material_ui/material_ui.dart';

import '../../../core/format.dart';
import '../../../core/theme.dart';
import '../../../domain/catalog.dart';
import '../../../domain/controls.dart';
import '../../../domain/session.dart';
import '../brush_type_selector.dart';
import 'color_picker.dart';

const String _drawOwnerId = 'tool:draw';

String _drawMode(PixelitySession session) {
  final control = controlById(toolById('draw')?.options ?? const [], 'mode');
  if (control == null) return 'Peinture';
  final value = session.choiceValue(_drawOwnerId, control);
  return value.isEmpty ? control.defaultChoice : value;
}

/// Panneau Propriétés de l'outil Dessin, compact : une icône à gauche et le
/// curseur ou l'option correspondante à droite, sans libellés superflus.
class DrawPropertiesPanel extends StatelessWidget {
  const DrawPropertiesPanel({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final fillMode = _drawMode(session) == 'Remplissage';
        final options = toolById('draw')?.options ?? const <ControlSpec>[];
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
            ),
          );
        }
        return SingleChildScrollView(
          key: const ValueKey('draw-properties-panel'),
          padding: const EdgeInsets.fromLTRB(8, 6, 10, 8),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: rows,
          ),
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

class _DrawSliderRow extends StatelessWidget {
  const _DrawSliderRow({
    super.key,
    required this.session,
    required this.control,
  });

  final PixelitySession session;
  final ControlSpec control;

  @override
  Widget build(BuildContext context) {
    final value = session.numberValue(_drawOwnerId, control).toDouble();
    final modified = (value - control.defaultValue).abs() > 1e-9;
    final divisions = ((control.max - control.min) / control.step)
        .round()
        .clamp(1, 100000);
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
          Expanded(
            child: SliderTheme(
              data: SliderTheme.of(context).copyWith(
                trackHeight: 3,
                thumbShape: const RoundSliderThumbShape(
                  enabledThumbRadius: 6.5,
                ),
              ),
              child: Slider(
                value: value.clamp(control.min, control.max).toDouble(),
                min: control.min,
                max: control.max,
                divisions: divisions,
                onChanged: (v) =>
                    session.setNumber(_drawOwnerId, control.id, v),
              ),
            ),
          ),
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
