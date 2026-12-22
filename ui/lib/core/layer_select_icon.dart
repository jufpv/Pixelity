import 'package:material_ui/material_ui.dart';

import 'pointer_cursor_icon.dart';

/// Icône de l'outil Sélection de calque : tracé de calques agrandi en haut à
/// gauche, flèche actuelle agrandie calée en bas à droite, les deux se
/// superposant davantage.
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

    // Calques : losange supérieur et deux chevrons empilés, agrandis en haut
    // à gauche pour occuper davantage l'icône.
    final layers = Path()
      ..moveTo(8.6, 1.2)
      ..lineTo(16.0, 5.0)
      ..lineTo(8.6, 8.8)
      ..lineTo(1.2, 5.0)
      ..close()
      ..moveTo(1.6, 8.5)
      ..lineTo(8.6, 12.1)
      ..lineTo(15.6, 8.5)
      ..moveTo(1.6, 11.6)
      ..lineTo(8.6, 15.2)
      ..lineTo(15.6, 11.6);
    canvas.drawPath(
      layers,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.65
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );

    // Flèche actuelle intacte, agrandie et superposée davantage en bas à
    // droite.
    final arrowScale = 12.8 / 329.458;
    canvas.save();
    canvas.translate(10.2, 9.8);
    canvas.scale(arrowScale, arrowScale);
    canvas.drawPath(pointerCursorPath(), Paint()..color = color);
    canvas.restore();

    canvas.restore();
  }

  @override
  bool shouldRepaint(_LayerSelectPainter oldDelegate) =>
      oldDelegate.color != color;
}
