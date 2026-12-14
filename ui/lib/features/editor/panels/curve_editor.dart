import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';

/// Aperçu graphique de la courbe tonale (graphe de contrôle Flutter).
///
/// Le rendu réel de l'image reste fait par le cœur Rust ; ce widget dessine
/// uniquement la réponse de la courbe en S et les points noir/blanc.
class CurveEditor extends StatelessWidget {
  const CurveEditor({
    super.key,
    required this.strength,
    required this.blackPoint,
    required this.whitePoint,
    this.channel = 'RVB',
    this.height = 148,
  });

  final double strength;
  final double blackPoint;
  final double whitePoint;
  final String channel;
  final double height;

  @override
  Widget build(BuildContext context) {
    final dark = blackPoint.clamp(0.0, 0.45);
    final light = whitePoint.clamp(0.55, 1.0);
    final curveColor = switch (channel) {
      'Rouge' => const Color(0xFFFF5A6E),
      'Vert' => const Color(0xFF2DD4BF),
      'Bleu' => const Color(0xFF5B9CFF),
      _ => Pal.accent,
    };

    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.m),
      child: Semantics(
        container: true,
        label:
            'Courbe tonale $channel — courbe en S ${(strength * 100).round()} %, '
            'point noir ${(dark * 100).round()} %, point blanc ${(light * 100).round()} %',
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Container(
              height: height,
              decoration: BoxDecoration(
                color: Pal.canvasEdge,
                borderRadius: BorderRadius.circular(Radii.s),
                border: Border.all(color: Pal.border),
              ),
              clipBehavior: Clip.antiAlias,
              child: CustomPaint(
                key: const ValueKey('curve-editor-canvas'),
                painter: _CurvePainter(
                  strength: strength.clamp(-1.0, 1.0),
                  blackPoint: dark,
                  whitePoint: light,
                  color: curveColor,
                ),
                child: const SizedBox.expand(),
              ),
            ),
            const SizedBox(height: 6),
            Row(
              children: [
                const Icon(Icons.circle, size: 8, color: Pal.canvasEdge),
                const SizedBox(width: 4),
                Text(
                  'Noir ${(dark * 100).round()} %',
                  style: const TextStyle(fontSize: 10.5, color: Pal.textFaint),
                ),
                const Spacer(),
                Text(
                  'Courbe en S ${(strength * 100).round()} %',
                  style: const TextStyle(fontSize: 10.5, color: Pal.textDim),
                ),
                const Spacer(),
                Text(
                  'Blanc ${(light * 100).round()} %',
                  style: const TextStyle(fontSize: 10.5, color: Pal.textFaint),
                ),
                const SizedBox(width: 4),
                const Icon(Icons.circle, size: 8, color: Colors.white),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _CurvePainter extends CustomPainter {
  _CurvePainter({
    required this.strength,
    required this.blackPoint,
    required this.whitePoint,
    required this.color,
  });

  final double strength;
  final double blackPoint;
  final double whitePoint;
  final Color color;

  double _map(double x) {
    final span = math.max(1e-3, whitePoint - blackPoint);
    final t = ((x - blackPoint) / span).clamp(0.0, 1.0);
    final s = t - strength * 0.14 * math.sin(2 * math.pi * t);
    return s.clamp(0.0, 1.0);
  }

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) return;
    canvas.drawRect(Offset.zero & size, Paint()..color = const Color(0xFF07090D));

    final grid = Paint()
      ..color = Colors.white.withValues(alpha: 0.07)
      ..strokeWidth = 1;
    for (var i = 1; i < 4; i++) {
      final x = size.width * i / 4;
      final y = size.height * i / 4;
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), grid);
      canvas.drawLine(Offset(0, y), Offset(size.width, y), grid);
    }

    // Référence linéaire en pointillés.
    final guide = Paint()
      ..color = Colors.white.withValues(alpha: 0.18)
      ..strokeWidth = 1;
    for (var x = 0.0; x < size.width; x += 7) {
      final end = math.min(x + 3.5, size.width);
      final y0 = size.height - (x / size.width) * size.height;
      final y1 = size.height - (end / size.width) * size.height;
      canvas.drawLine(Offset(x, y0), Offset(end, y1), guide);
    }

    final path = Path();
    const samples = 96;
    for (var i = 0; i <= samples; i++) {
      final x = i / samples;
      final y = _map(x);
      final point = Offset(x * size.width, size.height - y * size.height);
      if (i == 0) {
        path.moveTo(point.dx, point.dy);
      } else {
        path.lineTo(point.dx, point.dy);
      }
    }
    canvas.drawPath(
      path,
      Paint()
        ..color = color.withValues(alpha: 0.18)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 6
        ..strokeJoin = StrokeJoin.round,
    );
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.8
        ..strokeJoin = StrokeJoin.round,
    );

    // Poignées des points noir et blanc, alignées sur le bas du graphe.
    final baseY = size.height - 6;
    final darkX = blackPoint.clamp(0.0, 1.0) * size.width;
    final lightX = whitePoint.clamp(0.0, 1.0) * size.width;
    void handle(Offset center, Color fill) {
      canvas.drawCircle(center, 5.5, Paint()..color = fill);
      canvas.drawCircle(
        center,
        5.5,
        Paint()
          ..color = color
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.4,
      );
    }

    handle(Offset(darkX, baseY), const Color(0xFF0D0F14));
    handle(Offset(lightX, baseY), Colors.white);
  }

  @override
  bool shouldRepaint(_CurvePainter old) =>
      old.strength != strength ||
      old.blackPoint != blackPoint ||
      old.whitePoint != whitePoint ||
      old.color != color;
}
