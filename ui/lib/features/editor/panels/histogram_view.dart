import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../domain/session.dart';

/// Histogramme RVB + luminance de l'image composée.
///
/// Le calcul est délégué à la session (`computeHistogram`) : ce widget ne fait
/// que dessiner les quatre courbes (graphe de contrôle, pas un calcul d'image).
/// Un anti-rebond de 200 ms évite de recalculer à chaque notification pendant un
/// glissement de curseur.
class HistogramView extends StatefulWidget {
  const HistogramView({super.key, required this.session, this.height = 76});

  final PixelitySession session;
  final double height;

  @override
  State<HistogramView> createState() => _HistogramViewState();
}

class _HistogramViewState extends State<HistogramView> {
  static const Duration _debounceDelay = Duration(milliseconds: 200);

  HistogramData? _data;
  bool _loaded = false;
  Timer? _debounce;
  int _serial = 0;
  late String _signature;

  @override
  void initState() {
    super.initState();
    _signature = _signatureOf();
    widget.session.addListener(_onSessionChanged);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _fetch();
    });
  }

  @override
  void didUpdateWidget(HistogramView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
      _signature = _signatureOf();
      _debounce?.cancel();
      _debounce = null;
      _fetch();
    }
  }

  @override
  void dispose() {
    widget.session.removeListener(_onSessionChanged);
    _debounce?.cancel();
    _debounce = null;
    _serial++;
    super.dispose();
  }

  String _signatureOf() {
    final session = widget.session;
    final applied = session.appliedAdjustments
        .map((a) => '${a.instanceId}:${a.spec.id}:${a.enabled ? 1 : 0}')
        .join(',');
    return '$applied|${session.contentRevision}|${session.document?.colorSpace ?? ''}';
  }

  void _onSessionChanged() {
    final signature = _signatureOf();
    if (signature == _signature) return;
    _signature = signature;
    _debounce?.cancel();
    _debounce = Timer(_debounceDelay, _fetch);
  }

  Future<void> _fetch() async {
    final serial = ++_serial;
    try {
      final data = await widget.session.computeHistogram();
      if (!mounted || serial != _serial) return;
      setState(() {
        _data = data;
        _loaded = true;
      });
    } catch (_) {
      if (!mounted || serial != _serial) return;
      setState(() {
        _data = null;
        _loaded = true;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final data = _data;
    final valid = _loaded && data != null && data.isValid;

    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, 0, Gaps.m, Gaps.s),
      child: Tooltip(
        message: 'Histogramme de l\'image — rouge, vert, bleu et luminance',
        child: Semantics(
          container: true,
          label: 'Histogramme RVB et luminance',
          child: Container(
            height: widget.height,
            decoration: BoxDecoration(
              color: Pal.canvasEdge,
              borderRadius: BorderRadius.circular(Radii.s),
              border: Border.all(color: Pal.border),
            ),
            clipBehavior: Clip.antiAlias,
            child: valid
                ? CustomPaint(
                    key: const ValueKey('histogram-chart'),
                    painter: _HistogramPainter(data),
                    child: const SizedBox.expand(),
                  )
                : Center(
                    key: ValueKey(_loaded ? 'histogram-empty' : 'histogram-loading'),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(
                          _loaded ? Icons.bar_chart : Icons.hourglass_empty,
                          size: 15,
                          color: Pal.textFaint,
                        ),
                        const SizedBox(width: Gaps.s),
                        Flexible(
                          child: Text(
                            _loaded ? 'Histogramme indisponible' : 'Calcul de l\'histogramme…',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(fontSize: 11, color: Pal.textFaint),
                          ),
                        ),
                      ],
                    ),
                  ),
          ),
        ),
      ),
    );
  }
}

class _HistogramPainter extends CustomPainter {
  _HistogramPainter(this.data);

  final HistogramData data;

  static const _red = Color(0xFFFF5A6E);
  static const _green = Color(0xFF2DD4BF);
  static const _blue = Color(0xFF5B9CFF);
  static const _luma = Color(0xFFE8EAF2);

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) return;

    var peak = 0;
    for (final bins in [data.red, data.green, data.blue, data.luma]) {
      for (final value in bins) {
        if (value > peak) peak = value;
      }
    }
    if (peak <= 0) return;

    canvas.drawRect(Offset.zero & size, Paint()..color = const Color(0xFF07090D));

    final grid = Paint()
      ..color = Colors.white.withValues(alpha: 0.055)
      ..strokeWidth = 1;
    for (var i = 1; i < 4; i++) {
      final x = size.width * i / 4;
      final y = size.height * i / 4;
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), grid);
      canvas.drawLine(Offset(0, y), Offset(size.width, y), grid);
    }

    void drawBins(List<int> bins, Color color, {required double fill, required double stroke, double width = 1.1}) {
      if (bins.length != 256) return;
      final path = Path()..moveTo(0, size.height);
      for (var i = 0; i < 256; i++) {
        final x = size.width * i / 255;
        final normalized = (bins[i] / peak).clamp(0.0, 1.0);
        final y = size.height - normalized * size.height;
        path.lineTo(x, y);
      }
      path.lineTo(size.width, size.height);

      final area = Path.from(path)..close();
      canvas.drawPath(area, Paint()..color = color.withValues(alpha: fill));

      final line = Path()..moveTo(0, size.height - (bins[0] / peak).clamp(0.0, 1.0) * size.height);
      for (var i = 1; i < 256; i++) {
        final x = size.width * i / 255;
        final y = size.height - (bins[i] / peak).clamp(0.0, 1.0) * size.height;
        line.lineTo(x, y);
      }
      canvas.drawPath(
        line,
        Paint()
          ..color = color.withValues(alpha: stroke)
          ..style = PaintingStyle.stroke
          ..strokeWidth = width
          ..strokeJoin = StrokeJoin.round,
      );
    }

    drawBins(data.red, _red, fill: 0.14, stroke: 0.82);
    drawBins(data.green, _green, fill: 0.12, stroke: 0.76);
    drawBins(data.blue, _blue, fill: 0.14, stroke: 0.82);
    drawBins(data.luma, _luma, fill: 0.05, stroke: 0.9, width: 1.35);
  }

  @override
  bool shouldRepaint(_HistogramPainter oldDelegate) => !identical(oldDelegate.data, data);
}
