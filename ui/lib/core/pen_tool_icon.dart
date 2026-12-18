import 'package:material_ui/material_ui.dart';

/// Icône « Pen tool » issue du dépôt PhotoCraft (Lucide `pen-tool`,
/// licence ISC), utilisée pour l'outil **Plume**.
///
/// Les tracés sont peints en vectoriel sur la grille 24 × 24 du SVG source
/// pour suivre la couleur active/inactive des boutons de pilule.
class PenToolIcon extends StatelessWidget {
  const PenToolIcon({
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
      child: CustomPaint(painter: _PenToolIconPainter(color)),
    );
  }
}

class _PenToolIconPainter extends CustomPainter {
  const _PenToolIconPainter(this.color);

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.width / 24.0;
    canvas.save();
    canvas.scale(scale, scale);
    final path = Path()
      // Capuchon / talon du stylo (chemin 1 du SVG PhotoCraft).
      ..moveTo(15.707, 21.293)
      ..arcToPoint(
        const Offset(14.293, 21.293),
        radius: const Radius.circular(1),
        largeArc: false,
        clockwise: true,
      )
      ..lineTo(12.707, 19.707)
      ..arcToPoint(
        const Offset(12.707, 18.293),
        radius: const Radius.circular(1),
        largeArc: false,
        clockwise: true,
      )
      ..lineTo(18.293, 12.707)
      ..arcToPoint(
        const Offset(19.707, 12.707),
        radius: const Radius.circular(1),
        largeArc: false,
        clockwise: true,
      )
      ..lineTo(21.293, 14.293)
      ..arcToPoint(
        const Offset(21.293, 15.707),
        radius: const Radius.circular(1),
        largeArc: false,
        clockwise: true,
      )
      ..close()
      // Corps et pointe du stylo (chemin 2).
      ..moveTo(18, 13)
      ..lineTo(16.625, 6.126)
      ..arcToPoint(
        const Offset(15.879, 5.35),
        radius: const Radius.circular(1),
        largeArc: false,
        clockwise: false,
      )
      ..lineTo(3.235, 2.028)
      ..arcToPoint(
        const Offset(2.028, 3.235),
        radius: const Radius.circular(1),
        largeArc: false,
        clockwise: false,
      )
      ..lineTo(5.35, 15.879)
      ..arcToPoint(
        const Offset(6.126, 16.625),
        radius: const Radius.circular(1),
        largeArc: false,
        clockwise: false,
      )
      ..lineTo(13, 18)
      // Fente de la pointe (chemin 3).
      ..moveTo(2.3, 2.3)
      ..lineTo(9.586, 9.586)
      // Œillet central (cercle du SVG).
      ..addOval(Rect.fromCircle(center: const Offset(11, 11), radius: 2));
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
  bool shouldRepaint(_PenToolIconPainter oldDelegate) =>
      oldDelegate.color != color;
}
