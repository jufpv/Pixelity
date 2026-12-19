import 'package:material_ui/material_ui.dart';

/// Icône « Smudge Tool » issue de PhotoCraft (ArtCraft).
///
/// PhotoCraft mappe son outil Smudge sur l'icône `pointer` du catalogue
/// Lucide (`crates/ui-contract/icons/lucide/pointer.svg`, licence ISC). Les
/// tracés sont peints en vectoriel sur la grille 24 × 24 du SVG source pour
/// suivre la couleur active/inactive des boutons de pilule.
class SmudgeIcon extends StatelessWidget {
  const SmudgeIcon({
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
      child: CustomPaint(painter: _SmudgeIconPainter(color)),
    );
  }
}

class _SmudgeIconPainter extends CustomPainter {
  const _SmudgeIconPainter(this.color);

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.width / 24.0;
    canvas.save();
    canvas.scale(scale, scale);
    const r2 = Radius.circular(2);
    const r8 = Radius.circular(8);
    final path = Path()
      // Paume / bas de la main.
      ..moveTo(22, 14)
      ..arcToPoint(
        const Offset(14, 22),
        radius: r8,
        largeArc: false,
        clockwise: true,
      )
      // Index replié.
      ..moveTo(18, 11)
      ..lineTo(18, 10)
      ..arcToPoint(
        const Offset(16, 8),
        radius: r2,
        largeArc: false,
        clockwise: false,
      )
      ..arcToPoint(
        const Offset(14, 10),
        radius: r2,
        largeArc: false,
        clockwise: false,
      )
      // Deuxième doigt.
      ..moveTo(14, 10)
      ..lineTo(14, 9)
      ..arcToPoint(
        const Offset(12, 7),
        radius: r2,
        largeArc: false,
        clockwise: false,
      )
      ..arcToPoint(
        const Offset(10, 9),
        radius: r2,
        largeArc: false,
        clockwise: false,
      )
      ..lineTo(10, 10)
      // Troisième doigt.
      ..moveTo(10, 9.5)
      ..lineTo(10, 4)
      ..arcToPoint(
        const Offset(8, 2),
        radius: r2,
        largeArc: false,
        clockwise: false,
      )
      ..arcToPoint(
        const Offset(6, 4),
        radius: r2,
        largeArc: false,
        clockwise: false,
      )
      ..lineTo(6, 14)
      // Contour extérieur de la main et du poignet.
      ..moveTo(18, 11)
      ..arcToPoint(
        const Offset(22, 11),
        radius: r2,
        largeArc: true,
        clockwise: true,
      )
      ..lineTo(22, 14)
      ..arcToPoint(
        const Offset(14, 22),
        radius: r8,
        largeArc: false,
        clockwise: true,
      )
      ..lineTo(12, 22)
      ..cubicTo(9.2, 22, 7.5, 21.14, 6.01, 19.66)
      ..lineTo(2.41, 16.06)
      ..arcToPoint(
        const Offset(5.24, 13.24),
        radius: r2,
        largeArc: false,
        clockwise: true,
      )
      ..lineTo(7, 15);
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
  bool shouldRepaint(_SmudgeIconPainter oldDelegate) =>
      oldDelegate.color != color;
}
