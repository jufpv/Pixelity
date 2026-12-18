import 'package:material_ui/material_ui.dart';

/// Icône « Gomme » issue du dépôt PhotoCraft (Lucide `eraser`, licence ISC),
/// utilisée pour l'outil **Gomme**.
///
/// Les tracés sont peints en vectoriel sur la grille 24 × 24 du SVG source
/// pour suivre la couleur active/inactive des boutons de pilule.
class EraserIcon extends StatelessWidget {
  const EraserIcon({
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
      child: CustomPaint(painter: _EraserIconPainter(color)),
    );
  }
}

class _EraserIconPainter extends CustomPainter {
  const _EraserIconPainter(this.color);

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.width / 24.0;
    canvas.save();
    canvas.scale(scale, scale);
    final path = Path()
      // Corps de la gomme (chemin 1 du SVG PhotoCraft).
      ..moveTo(21, 21)
      ..lineTo(8, 21)
      ..arcToPoint(
        const Offset(6.58, 20.413),
        radius: const Radius.circular(2),
        largeArc: false,
        clockwise: true,
      )
      ..lineTo(2.586, 16.414)
      ..arcToPoint(
        const Offset(2.586, 13.586),
        radius: const Radius.circular(2),
        largeArc: false,
        clockwise: true,
      )
      ..lineTo(12.586, 3.586)
      ..arcToPoint(
        const Offset(15.415, 3.586),
        radius: const Radius.circular(2),
        largeArc: false,
        clockwise: true,
      )
      ..lineTo(21.414, 9.586)
      ..arcToPoint(
        const Offset(21.414, 12.414),
        radius: const Radius.circular(2),
        largeArc: false,
        clockwise: true,
      )
      ..lineTo(12.834, 21)
      // Arête oblique de la gomme (chemin 2).
      ..moveTo(5.082, 11.09)
      ..lineTo(13.91, 19.918);
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(_EraserIconPainter oldDelegate) =>
      oldDelegate.color != color;
}
