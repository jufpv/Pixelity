import 'package:material_ui/material_ui.dart';

/// Icône pointeur de souris (SVG noir fourni par l'utilisateur), peinte en
/// vectoriel pour suivre la couleur active/inactive des boutons de pilule.
class PointerCursorIcon extends StatelessWidget {
  const PointerCursorIcon({super.key, required this.size, required this.color});

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: size,
      height: size,
      child: CustomPaint(painter: _PointerCursorPainter(color)),
    );
  }
}

/// Tracé vectoriel du pointeur de souris, dans son repère source 329.458.
///
/// Partagé tel quel par [PointerCursorIcon] et l'icône composite de Sélection
/// de calque afin que la flèche ne soit jamais modifiée.
Path pointerCursorPath() {
  return Path()
    ..moveTo(150.493, 312.365)
    ..relativeLineTo(18.232, -93.682)
    ..relativeCubicTo(4.284, -22.037, 25.621, -43.35, 47.666, -47.601)
    ..relativeLineTo(79.790, -15.420)
    ..relativeCubicTo(22.037, -4.251, 23.548, -15.680, 3.373, -25.516)
    ..lineTo(40.594, 3.975)
    ..relativeCubicTo(-20.183, -9.836, -30.092, -0.788, -22.142, 20.200)
    ..relativeLineTo(109.882, 290.076)
    ..cubicTo(136.284, 335.239, 146.201, 334.401, 150.493, 312.365)
    ..close();
}

class _PointerCursorPainter extends CustomPainter {
  const _PointerCursorPainter(this.color);

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.width / 329.458;
    canvas.save();
    canvas.scale(scale, scale);
    canvas.drawPath(pointerCursorPath(), Paint()..color = color);
    canvas.restore();
  }

  @override
  bool shouldRepaint(_PointerCursorPainter oldDelegate) =>
      oldDelegate.color != color;
}
