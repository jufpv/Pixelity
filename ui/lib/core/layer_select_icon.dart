import 'package:material_ui/material_ui.dart';

import 'pointer_cursor_icon.dart';

/// Icône de l'outil Sélection de calque : tracé de calques en haut à gauche,
/// flèche actuelle légèrement plus petite calée en bas à droite, en
/// superposition des calques.
class LayerSelectIcon extends StatelessWidget {
  const LayerSelectIcon({super.key, required this.size, required this.color});

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: size,
      height: size,
      child: CustomPaint(painter: _LayerSelectPainter(color)),
    );
  }
}

class _LayerSelectPainter extends CustomPainter {
  const _LayerSelectPainter(this.color);

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.width / 24.0;
    canvas.save();
    canvas.scale(scale, scale);

    // Calques : losange supérieur et deux chevrons empilés, en haut à gauche.
    final layers = Path()
      ..moveTo(8.2, 2.2)
      ..lineTo(14.8, 5.5)
      ..lineTo(8.2, 8.8)
      ..lineTo(1.6, 5.5)
      ..close()
      ..moveTo(2.0, 8.4)
      ..lineTo(8.2, 11.5)
      ..lineTo(14.4, 8.4)
      ..moveTo(2.0, 11.2)
      ..lineTo(8.2, 14.3)
      ..lineTo(14.4, 11.2);
    canvas.drawPath(
      layers,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.55
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );

    // Flèche actuelle intacte, réduite et superposée en bas à droite.
    final arrowScale = 11.8 / 329.458;
    canvas.save();
    canvas.translate(11.54, 11.06);
    canvas.scale(arrowScale, arrowScale);
    canvas.drawPath(pointerCursorPath(), Paint()..color = color);
    canvas.restore();

    canvas.restore();
  }

  @override
  bool shouldRepaint(_LayerSelectPainter oldDelegate) =>
      oldDelegate.color != color;
}
