import 'package:material_ui/material_ui.dart';

/// Icône Sélection (SVG fourni par l'utilisateur), peinte en vectoriel pour
/// suivre la couleur active/inactive des boutons de pilule.
class SelectionFrameIcon extends StatelessWidget {
  const SelectionFrameIcon({
    super.key,
    required this.size,
    required this.color,
  });

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: size,
      height: size,
      child: CustomPaint(painter: _SelectionFramePainter(color)),
    );
  }
}

class _SelectionFramePainter extends CustomPainter {
  const _SelectionFramePainter(this.color);

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.width / 32;
    canvas.save();
    canvas.scale(scale, scale);
    canvas.translate(-518, -881);
    final path = Path()
      ..moveTo(546, 907)
      ..cubicTo(546, 908.104, 545.104, 909, 544, 909)
      ..lineTo(538, 909)
      ..lineTo(538, 913)
      ..lineTo(546, 913)
      ..cubicTo(548.209, 913, 550, 911.209, 550, 909)
      ..lineTo(550, 901)
      ..lineTo(546, 901)
      ..lineTo(546, 907)
      ..close()
      ..moveTo(546, 881)
      ..lineTo(538, 881)
      ..lineTo(538, 885)
      ..lineTo(544, 885)
      ..cubicTo(545.104, 885, 546, 885.896, 546, 887)
      ..lineTo(546, 893)
      ..lineTo(550, 893)
      ..lineTo(550, 885)
      ..cubicTo(550, 882.791, 548.209, 881, 546, 881)
      ..close()
      ..moveTo(518, 885)
      ..lineTo(518, 893)
      ..lineTo(522, 893)
      ..lineTo(522, 887)
      ..cubicTo(522, 885.896, 522.896, 885, 524, 885)
      ..lineTo(530, 885)
      ..lineTo(530, 881)
      ..lineTo(522, 881)
      ..cubicTo(519.791, 881, 518, 882.791, 518, 885)
      ..close()
      ..moveTo(522, 907)
      ..lineTo(522, 901)
      ..lineTo(518, 901)
      ..lineTo(518, 909)
      ..cubicTo(518, 911.209, 519.791, 913, 522, 913)
      ..lineTo(530, 913)
      ..lineTo(530, 909)
      ..lineTo(524, 909)
      ..cubicTo(522.896, 909, 522, 908.104, 522, 907)
      ..close();
    canvas.drawPath(path, Paint()..color = color);
    canvas.restore();
  }

  @override
  bool shouldRepaint(_SelectionFramePainter oldDelegate) =>
      oldDelegate.color != color;
}
