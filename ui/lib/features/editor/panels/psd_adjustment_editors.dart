import 'package:material_ui/material_ui.dart';

import '../../../core/choice_pill.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/controls.dart';
import '../../../domain/session.dart';

/// Identifiants de réglages disposant d'éditeurs PSD structurés.
const Set<String> psdEditorAdjustmentIds = {
  'curves',
  'levels',
  'hsl',
  'channelMixer',
  'colorBalance',
  'monochrome',
};

/// Vrai si [adjustmentId] possède des contrôles PSD structurés éditables.
bool supportsPsdAdjustmentEditors(String adjustmentId) =>
    psdEditorAdjustmentIds.contains(adjustmentId);

const List<(String, String)> _curveChannels = [
  ('rgb', 'RVB'),
  ('red', 'Rouge'),
  ('green', 'Vert'),
  ('blue', 'Bleu'),
];

const List<(String, String, double, double, double)> _levelParams = [
  ('inBlack', 'Entrée noire', 0, 1, 0),
  ('inWhite', 'Entrée blanche', 0, 1, 1),
  ('gamma', 'Gamma', 0.1, 4, 1),
  ('outBlack', 'Sortie noire', 0, 1, 0),
  ('outWhite', 'Sortie blanche', 0, 1, 1),
];

const List<(String, String)> _hslBands = [
  ('master', 'Maître'),
  ('reds', 'Rouges'),
  ('yellows', 'Jaunes'),
  ('greens', 'Verts'),
  ('cyans', 'Cyans'),
  ('blues', 'Bleus'),
  ('magentas', 'Magentas'),
];

const List<(String, String, double, double, double)> _hslComponents = [
  ('hue', 'Teinte', -180, 180, 1),
  ('saturation', 'Saturation', -1, 1, 0.01),
  ('luminance', 'Luminance', -1, 1, 0.01),
];

const List<(String, String)> _rgbChannels = [
  ('red', 'Rouge'),
  ('green', 'Vert'),
  ('blue', 'Bleu'),
];

const List<(String, String)> _colorBalanceRanges = [
  ('shadows', 'Ombres'),
  ('midtones', 'Tons moyens'),
  ('highlights', 'Hautes lumières'),
];

const List<(String, String)> _colorBalanceComponents = [
  ('cyanRed', 'Cyan → Rouge'),
  ('magentaGreen', 'Magenta → Vert'),
  ('yellowBlue', 'Jaune → Bleu'),
];

const List<(String, String)> _bwRanges = [
  ('red', 'Rouge'),
  ('yellow', 'Jaune'),
  ('green', 'Vert'),
  ('cyan', 'Cyan'),
  ('blue', 'Bleu'),
  ('magenta', 'Magenta'),
];

ControlSpec _numberSpec(String id) => ControlSpec(
  id: id,
  label: id,
  kind: ControlKind.slider,
  defaultValue: double.nan,
);

double? _readNumber(PixelitySession session, String ownerId, String id) {
  final value = session.numberValue(ownerId, _numberSpec(id)).toDouble();
  return value.isNaN ? null : value;
}

/// Dérogations PSD explicitement stockées pour [ownerId] et [adjustmentId].
///
/// Sert à la signature de reconstruction du panneau et à la copie d'un
/// brouillon vers une instance appliquée : seules les clés réellement présentes
/// sont recopiées, les valeurs par défaut restant implicites.
Map<String, num> psdControlOverrides(
  PixelitySession session,
  String ownerId,
  String adjustmentId,
) {
  final values = <String, num>{};
  void add(String id) {
    final value = _readNumber(session, ownerId, id);
    if (value != null) values[id] = value;
  }

  switch (adjustmentId) {
    case 'curves':
      for (final (channel, _) in _curveChannels) {
        for (var index = 0; index < 64; index++) {
          final xId = 'psd.curves.$channel.$index.x';
          final yId = 'psd.curves.$channel.$index.y';
          final x = _readNumber(session, ownerId, xId);
          final y = _readNumber(session, ownerId, yId);
          if (x == null || y == null) break;
          values[xId] = x;
          values[yId] = y;
        }
      }
    case 'levels':
      for (final (channel, _) in _curveChannels) {
        for (final (param, _, _, _, _) in _levelParams) {
          add('psd.levels.$channel.$param');
        }
      }
    case 'hsl':
      for (final (band, _) in _hslBands) {
        for (final (component, _, _, _, _) in _hslComponents) {
          add('psd.hsl.$band.$component');
        }
      }
    case 'channelMixer':
      for (final (output, _) in _rgbChannels) {
        for (final (input, _) in _rgbChannels) {
          add('psd.mixer.$output.$input');
        }
      }
      for (final (input, _) in _rgbChannels) {
        add('psd.mixer.gray.$input');
      }
      add('psd.mixer.monochrome');
    case 'colorBalance':
      for (final (range, _) in _colorBalanceRanges) {
        for (final (component, _) in _colorBalanceComponents) {
          add('psd.colorBalance.$range.$component');
        }
      }
      add('psd.colorBalance.preserveLuminosity');
    case 'monochrome':
      for (final (range, _) in _bwRanges) {
        add('psd.bw.$range');
      }
  }
  return values;
}

/// Signature déterministe des contrôles PSD explicites pour reconstruire le
/// panneau Réglages quand l'un d'eux change ou est supprimé.
String psdControlsSignature(
  PixelitySession session,
  String ownerId,
  String adjustmentId,
) {
  final values = psdControlOverrides(session, ownerId, adjustmentId);
  final keys = values.keys.toList()..sort();
  return keys.map((key) => '$key=${values[key]}').join(',');
}

/// Sélecteurs et éditeurs des réglages PSD structurés d'un ajustement.
///
/// Chaque éditeur écrit directement les clés `psd.*` sous le propriétaire
/// courant (`draft:<id>` ou `adj:<instance>`). Les courbes utilisent
/// [PixelitySession.setControls] pour mettre à jour les points et retirer
/// atomiquement les clés obsolètes.
class PsdAdjustmentEditors extends StatelessWidget {
  const PsdAdjustmentEditors({
    super.key,
    required this.session,
    required this.ownerId,
    required this.adjustmentId,
  });

  final PixelitySession session;
  final String ownerId;
  final String adjustmentId;

  @override
  Widget build(BuildContext context) {
    final Widget? editor = switch (adjustmentId) {
      'curves' => _PsdCurvesEditor(session: session, ownerId: ownerId),
      'levels' => _PsdLevelsEditor(session: session, ownerId: ownerId),
      'hsl' => _PsdHslEditor(session: session, ownerId: ownerId),
      'channelMixer' => _PsdMixerEditor(session: session, ownerId: ownerId),
      'colorBalance' => _PsdColorBalanceEditor(
        session: session,
        ownerId: ownerId,
      ),
      'monochrome' => _PsdBwEditor(session: session, ownerId: ownerId),
      _ => null,
    };
    if (editor == null) return const SizedBox.shrink();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [const SectionTitle('Réglages PSD'), editor],
    );
  }
}

class _PsdGroupTitle extends StatelessWidget {
  const _PsdGroupTitle(this.label);

  final String label;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, 2),
      child: Text(
        label,
        style: const TextStyle(
          fontSize: 11,
          fontWeight: FontWeight.w600,
          color: Pal.textDim,
        ),
      ),
    );
  }
}

class _PsdPills extends StatelessWidget {
  const _PsdPills({
    required this.prefix,
    required this.options,
    required this.value,
    required this.onChanged,
  });

  final String prefix;
  final List<(String, String)> options;
  final String value;
  final ValueChanged<String> onChanged;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, 2, Gaps.m, 2),
      child: Wrap(
        spacing: Gaps.xs,
        runSpacing: Gaps.xs,
        children: [
          for (final (key, label) in options)
            ChoicePill(
              key: ValueKey('$prefix-$key'),
              label: label,
              selected: key == value,
              fontSize: 10.5,
              onSelected: () => onChanged(key),
            ),
        ],
      ),
    );
  }
}

String _percent(double value) => '${(value * 100).round()} %';
String _degrees(double value) => '${value.round()} °';
String _decimal(double value) => value.toStringAsFixed(2);

class _PsdNumberSlider extends StatelessWidget {
  const _PsdNumberSlider({
    super.key,
    required this.session,
    required this.ownerId,
    required this.controlId,
    required this.label,
    required this.min,
    required this.max,
    required this.step,
    required this.fallback,
    this.format,
  });

  final PixelitySession session;
  final String ownerId;
  final String controlId;
  final String label;
  final double min;
  final double max;
  final double step;
  final double fallback;
  final String Function(double value)? format;

  @override
  Widget build(BuildContext context) {
    final raw = _readNumber(session, ownerId, controlId) ?? fallback;
    final value = raw.clamp(min, max).toDouble();
    final formatter = format ?? _decimal;
    return SliderRow(
      label: label,
      value: value,
      min: min,
      max: max,
      step: step,
      defaultValue: fallback,
      display: formatter(value),
      onChanged: (next) => session.setNumber(ownerId, controlId, next),
    );
  }
}

String _formatLevel(double value) => value.toStringAsFixed(3);

class _PsdCurvesEditor extends StatefulWidget {
  const _PsdCurvesEditor({required this.session, required this.ownerId});

  final PixelitySession session;
  final String ownerId;

  @override
  State<_PsdCurvesEditor> createState() => _PsdCurvesEditorState();
}

class _PsdCurvesEditorState extends State<_PsdCurvesEditor> {
  String _channel = 'rgb';

  List<Offset> _readPoints() =>
      _readCurvePoints(widget.session, widget.ownerId, _channel);

  void _writePoints(List<Offset> points) {
    _writeCurvePoints(widget.session, widget.ownerId, _channel, points);
  }

  @override
  Widget build(BuildContext context) {
    final points = _readPoints();
    final color = switch (_channel) {
      'red' => const Color(0xFFFF5A6E),
      'green' => const Color(0xFF2DD4BF),
      'blue' => const Color(0xFF5B9CFF),
      _ => Pal.accent,
    };

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const _PsdGroupTitle('Courbes par canal'),
        _PsdPills(
          prefix: 'psd-curves-channel',
          options: _curveChannels,
          value: _channel,
          onChanged: (value) => setState(() => _channel = value),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, 0),
          child: Container(
            key: const ValueKey('psd-curves-preview'),
            height: 112,
            decoration: BoxDecoration(
              color: Pal.canvasEdge,
              borderRadius: BorderRadius.circular(Radii.s),
              border: Border.all(color: Pal.border),
            ),
            clipBehavior: Clip.antiAlias,
            child: CustomPaint(
              painter: _PsdCurvePainter(points: points, color: color),
              child: const SizedBox.expand(),
            ),
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.s, 0),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  '${points.length} point${points.length > 1 ? 's' : ''}',
                  style: const TextStyle(fontSize: 11, color: Pal.textFaint),
                ),
              ),
              TextButton.icon(
                key: const ValueKey('psd-curves-add'),
                onPressed: points.length >= 64
                    ? null
                    : () => _writePoints([...points, _nextCurvePoint(points)]),
                icon: const Icon(Icons.add, size: 16),
                label: const Text('Ajouter'),
              ),
            ],
          ),
        ),
        for (var index = 0; index < points.length; index++) ...[
          Padding(
            padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.s, 0),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    'Point ${index + 1} '
                    '(${points[index].dx.toStringAsFixed(2)}, '
                    '${points[index].dy.toStringAsFixed(2)})',
                    style: const TextStyle(
                      fontSize: 11.5,
                      fontWeight: FontWeight.w600,
                      color: Pal.textDim,
                    ),
                  ),
                ),
                IconAction(
                  key: ValueKey('psd-curves-delete-$index'),
                  icon: Icons.delete_outline,
                  tooltip: 'Supprimer le point ${index + 1}',
                  onPressed: points.length > 1
                      ? () {
                          final next = [...points]..removeAt(index);
                          _writePoints(next);
                        }
                      : null,
                ),
              ],
            ),
          ),
          _PsdSlider(
            key: ValueKey('psd-curves-point-$index-x'),
            label: 'X',
            value: points[index].dx,
            min: 0,
            max: 1,
            step: 0.01,
            display: points[index].dx.toStringAsFixed(2),
            onChanged: (value) {
              final next = [...points];
              next[index] = Offset(value, points[index].dy);
              _writePoints(next);
            },
          ),
          _PsdSlider(
            key: ValueKey('psd-curves-point-$index-y'),
            label: 'Y',
            value: points[index].dy,
            min: 0,
            max: 1,
            step: 0.01,
            display: points[index].dy.toStringAsFixed(2),
            onChanged: (value) {
              final next = [...points];
              next[index] = Offset(points[index].dx, value);
              _writePoints(next);
            },
          ),
        ],
      ],
    );
  }
}

class _PsdSlider extends StatelessWidget {
  const _PsdSlider({
    super.key,
    required this.label,
    required this.value,
    required this.min,
    required this.max,
    required this.step,
    required this.display,
    required this.onChanged,
  });

  final String label;
  final double value;
  final double min;
  final double max;
  final double step;
  final String display;
  final ValueChanged<double> onChanged;

  @override
  Widget build(BuildContext context) {
    return SliderRow(
      label: label,
      value: value.clamp(min, max).toDouble(),
      min: min,
      max: max,
      step: step,
      display: display,
      onChanged: onChanged,
    );
  }
}

List<Offset> _readCurvePoints(
  PixelitySession session,
  String ownerId,
  String channel,
) {
  final points = <Offset>[];
  for (var index = 0; index < 64; index++) {
    final x = _readNumber(session, ownerId, 'psd.curves.$channel.$index.x');
    final y = _readNumber(session, ownerId, 'psd.curves.$channel.$index.y');
    if (x == null || y == null) break;
    points.add(
      Offset(x.clamp(0.0, 1.0).toDouble(), y.clamp(0.0, 1.0).toDouble()),
    );
  }
  if (points.isEmpty) {
    return const [Offset(0, 0), Offset(1, 1)];
  }
  points.sort(_comparePoints);
  return points;
}

int _comparePoints(Offset a, Offset b) {
  final byX = a.dx.compareTo(b.dx);
  return byX != 0 ? byX : a.dy.compareTo(b.dy);
}

void _writeCurvePoints(
  PixelitySession session,
  String ownerId,
  String channel,
  List<Offset> points,
) {
  final sorted = [...points]..sort(_comparePoints);
  final numbers = <String, num>{};
  for (var index = 0; index < sorted.length; index++) {
    final point = sorted[index];
    numbers['psd.curves.$channel.$index.x'] = point.dx
        .clamp(0.0, 1.0)
        .toDouble();
    numbers['psd.curves.$channel.$index.y'] = point.dy
        .clamp(0.0, 1.0)
        .toDouble();
  }
  final remove = <String>[];
  for (var index = sorted.length; index < 64; index++) {
    remove
      ..add('psd.curves.$channel.$index.x')
      ..add('psd.curves.$channel.$index.y');
  }
  session.setControls(ownerId, numbers: numbers, remove: remove);
}

Offset _nextCurvePoint(List<Offset> points) {
  if (points.isEmpty) return const Offset(0.5, 0.5);
  if (points.length == 1) {
    final x = points.first.dx < 0.5 ? 1.0 : 0.0;
    return Offset(x, points.first.dy);
  }
  var bestGap = -1.0;
  var bestIndex = 0;
  for (var index = 0; index < points.length - 1; index++) {
    final gap = points[index + 1].dx - points[index].dx;
    if (gap > bestGap) {
      bestGap = gap;
      bestIndex = index;
    }
  }
  if (bestGap <= 1e-6) {
    return Offset(
      (points.first.dx + 0.5).clamp(0.0, 1.0),
      points.first.dy.clamp(0.0, 1.0),
    );
  }
  final a = points[bestIndex];
  final b = points[bestIndex + 1];
  return Offset((a.dx + b.dx) / 2, (a.dy + b.dy) / 2);
}

class _PsdCurvePainter extends CustomPainter {
  const _PsdCurvePainter({required this.points, required this.color});

  final List<Offset> points;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) return;
    final grid = Paint()
      ..color = Colors.white.withValues(alpha: 0.08)
      ..strokeWidth = 1;
    for (var i = 1; i < 4; i++) {
      final x = size.width * i / 4;
      final y = size.height * i / 4;
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), grid);
      canvas.drawLine(Offset(0, y), Offset(size.width, y), grid);
    }
    if (points.isEmpty) return;
    Offset map(Offset point) => Offset(
      point.dx.clamp(0.0, 1.0) * size.width,
      size.height - point.dy.clamp(0.0, 1.0) * size.height,
    );
    final path = Path();
    for (var index = 0; index < points.length; index++) {
      final mapped = map(points[index]);
      if (index == 0) {
        path.moveTo(mapped.dx, mapped.dy);
      } else {
        path.lineTo(mapped.dx, mapped.dy);
      }
    }
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2
        ..strokeJoin = StrokeJoin.round,
    );
    for (final point in points) {
      final center = map(point);
      canvas.drawCircle(center, 4.5, Paint()..color = color);
      canvas.drawCircle(
        center,
        4.5,
        Paint()
          ..color = Colors.white
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.3,
      );
    }
  }

  @override
  bool shouldRepaint(_PsdCurvePainter oldDelegate) {
    if (oldDelegate.color != color ||
        oldDelegate.points.length != points.length) {
      return true;
    }
    for (var index = 0; index < points.length; index++) {
      if (oldDelegate.points[index] != points[index]) return true;
    }
    return false;
  }
}

class _PsdLevelsEditor extends StatefulWidget {
  const _PsdLevelsEditor({required this.session, required this.ownerId});

  final PixelitySession session;
  final String ownerId;

  @override
  State<_PsdLevelsEditor> createState() => _PsdLevelsEditorState();
}

class _PsdLevelsEditorState extends State<_PsdLevelsEditor> {
  String _channel = 'rgb';

  @override
  Widget build(BuildContext context) {
    final prefix = 'psd.levels.$_channel';
    final sliders = <Widget>[];
    for (final (param, label, min, max, fallback) in _levelParams) {
      sliders.add(
        _PsdNumberSlider(
          key: ValueKey('psd-levels-$_channel-$param'),
          session: widget.session,
          ownerId: widget.ownerId,
          controlId: '$prefix.$param',
          label: label,
          min: min,
          max: max,
          step: 0.01,
          fallback: fallback,
          format: param == 'gamma' ? _decimal : _formatLevel,
        ),
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const _PsdGroupTitle('Niveaux par canal'),
        _PsdPills(
          prefix: 'psd-levels-channel',
          options: _curveChannels,
          value: _channel,
          onChanged: (value) => setState(() => _channel = value),
        ),
        ...sliders,
      ],
    );
  }
}

class _PsdHslEditor extends StatefulWidget {
  const _PsdHslEditor({required this.session, required this.ownerId});

  final PixelitySession session;
  final String ownerId;

  @override
  State<_PsdHslEditor> createState() => _PsdHslEditorState();
}

class _PsdHslEditorState extends State<_PsdHslEditor> {
  String _band = 'master';

  @override
  Widget build(BuildContext context) {
    final prefix = 'psd.hsl.$_band';
    final sliders = <Widget>[];
    for (final (component, label, min, max, step) in _hslComponents) {
      sliders.add(
        _PsdNumberSlider(
          key: ValueKey('psd-hsl-$_band-$component'),
          session: widget.session,
          ownerId: widget.ownerId,
          controlId: '$prefix.$component',
          label: label,
          min: min,
          max: max,
          step: step,
          fallback: 0,
          format: component == 'hue' ? _degrees : _percent,
        ),
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const _PsdGroupTitle('Teinte, saturation et luminance'),
        _PsdPills(
          prefix: 'psd-hsl-band',
          options: _hslBands,
          value: _band,
          onChanged: (value) => setState(() => _band = value),
        ),
        ...sliders,
      ],
    );
  }
}

class _PsdMixerEditor extends StatefulWidget {
  const _PsdMixerEditor({required this.session, required this.ownerId});

  final PixelitySession session;
  final String ownerId;

  @override
  State<_PsdMixerEditor> createState() => _PsdMixerEditorState();
}

class _PsdMixerEditorState extends State<_PsdMixerEditor> {
  static const Map<String, double> _grayDefaults = {
    'red': 0.3,
    'green': 0.59,
    'blue': 0.11,
  };

  @override
  Widget build(BuildContext context) {
    final groups = <Widget>[];
    for (final (output, outputLabel) in _rgbChannels) {
      groups.add(_PsdGroupTitle('Sortie $outputLabel'));
      for (final (input, inputLabel) in _rgbChannels) {
        groups.add(
          _PsdNumberSlider(
            key: ValueKey('psd-mixer-$output-$input'),
            session: widget.session,
            ownerId: widget.ownerId,
            controlId: 'psd.mixer.$output.$input',
            label: inputLabel,
            min: -4,
            max: 4,
            step: 0.01,
            fallback: output == input ? 1 : 0,
            format: _percent,
          ),
        );
      }
    }
    groups.add(const _PsdGroupTitle('Canal gris'));
    for (final (input, inputLabel) in _rgbChannels) {
      groups.add(
        _PsdNumberSlider(
          key: ValueKey('psd-mixer-gray-$input'),
          session: widget.session,
          ownerId: widget.ownerId,
          controlId: 'psd.mixer.gray.$input',
          label: inputLabel,
          min: -4,
          max: 4,
          step: 0.01,
          fallback: _grayDefaults[input]!,
          format: _percent,
        ),
      );
    }
    final monochrome =
        (_readNumber(widget.session, widget.ownerId, 'psd.mixer.monochrome') ??
            0) >=
        0.5;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const _PsdGroupTitle('Mélangeur de canaux'),
        ...groups,
        ToggleRow(
          key: const ValueKey('psd-mixer-monochrome'),
          label: 'Monochrome',
          value: monochrome,
          onChanged: (value) => widget.session.setNumber(
            widget.ownerId,
            'psd.mixer.monochrome',
            value ? 1 : 0,
          ),
        ),
      ],
    );
  }
}

class _PsdColorBalanceEditor extends StatelessWidget {
  const _PsdColorBalanceEditor({required this.session, required this.ownerId});

  final PixelitySession session;
  final String ownerId;

  @override
  Widget build(BuildContext context) {
    final children = <Widget>[const _PsdGroupTitle('Étalonnage des couleurs')];
    for (final (range, rangeLabel) in _colorBalanceRanges) {
      children.add(_PsdGroupTitle(rangeLabel));
      for (final (component, componentLabel) in _colorBalanceComponents) {
        children.add(
          _PsdNumberSlider(
            key: ValueKey('psd-colorBalance-$range-$component'),
            session: session,
            ownerId: ownerId,
            controlId: 'psd.colorBalance.$range.$component',
            label: componentLabel,
            min: -1,
            max: 1,
            step: 0.01,
            fallback: 0,
            format: _percent,
          ),
        );
      }
    }
    final preserve =
        (_readNumber(session, ownerId, 'psd.colorBalance.preserveLuminosity') ??
            1) >=
        0.5;
    children.add(
      ToggleRow(
        key: const ValueKey('psd-colorBalance-preserveLuminosity'),
        label: 'Préserver la luminosité',
        value: preserve,
        onChanged: (value) => session.setNumber(
          ownerId,
          'psd.colorBalance.preserveLuminosity',
          value ? 1 : 0,
        ),
      ),
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: children,
    );
  }
}

class _PsdBwEditor extends StatelessWidget {
  const _PsdBwEditor({required this.session, required this.ownerId});

  final PixelitySession session;
  final String ownerId;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const _PsdGroupTitle('Noir et blanc par plage'),
        for (final (range, label) in _bwRanges)
          _PsdNumberSlider(
            key: ValueKey('psd-bw-$range'),
            session: session,
            ownerId: ownerId,
            controlId: 'psd.bw.$range',
            label: label,
            min: -1,
            max: 1,
            step: 0.01,
            fallback: 0,
            format: _percent,
          ),
      ],
    );
  }
}
