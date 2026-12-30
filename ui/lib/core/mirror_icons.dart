import 'package:material_ui/material_ui.dart';

/// Icône « Miroir horizontal » peinte depuis `assets/icons/mirror-horizontal.svg`.
///
/// Les tracés SVG sont peints en vectoriel sur la grille 24 × 24 pour suivre
/// la couleur active/inactive des boutons de pilule.
class MirrorHorizontalIcon extends StatelessWidget {
  const MirrorHorizontalIcon({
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
      child: CustomPaint(painter: _MirrorHorizontalIconPainter(color)),
    );
  }
}

class _MirrorHorizontalIconPainter extends CustomPainter {
  const _MirrorHorizontalIconPainter(this.color);

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.width / 24.0;
    canvas.save();
    canvas.scale(scale, scale);
    final path = Path()
      ..moveTo(12, 3)
      ..lineTo(12, 21)
      ..moveTo(9.5, 7.5)
      ..lineTo(4, 12)
      ..lineTo(9.5, 16.5)
      ..close()
      ..moveTo(14.5, 7.5)
      ..lineTo(20, 12)
      ..lineTo(14.5, 16.5)
      ..close();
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
  bool shouldRepaint(_MirrorHorizontalIconPainter oldDelegate) =>
      oldDelegate.color != color;
}

/// Icône « Miroir vertical » peinte depuis `assets/icons/mirror-vertical.svg`.
class MirrorVerticalIcon extends StatelessWidget {
  const MirrorVerticalIcon({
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
      child: CustomPaint(painter: _MirrorVerticalIconPainter(color)),
    );
  }
}

class _MirrorVerticalIconPainter extends CustomPainter {
  const _MirrorVerticalIconPainter(this.color);

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.width / 24.0;
    canvas.save();
    canvas.scale(scale, scale);
    final path = Path()
      ..moveTo(3, 12)
      ..lineTo(21, 12)
      ..moveTo(7.5, 9.5)
      ..lineTo(12, 4)
      ..lineTo(16.5, 9.5)
      ..close()
      ..moveTo(7.5, 14.5)
      ..lineTo(12, 20)
      ..lineTo(16.5, 14.5)
      ..close();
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
  bool shouldRepaint(_MirrorVerticalIconPainter oldDelegate) =>
      oldDelegate.color != color;
}
