import 'package:material_ui/material_ui.dart';

/// Icône de l'opération booléenne Exclusion (XOR) : deux disques pleins qui
/// se recouvrent, avec l'intersection centrale laissée vide.
class BooleanExclusionIcon extends StatelessWidget {
  const BooleanExclusionIcon({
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
      child: CustomPaint(
        painter: _BooleanCirclesPainter(color, PathOperation.xor),
      ),
    );
  }
}

/// Icône de l'opération booléenne Soustraction : même géométrie de deux
/// disques que l'Exclusion, avec le disque de droite retiré du disque de
/// gauche (A − B).
class BooleanSubtractIcon extends StatelessWidget {
  const BooleanSubtractIcon({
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
      child: CustomPaint(
        painter: _BooleanCirclesPainter(color, PathOperation.difference),
      ),
    );
  }
}

class _BooleanCirclesPainter extends CustomPainter {
  const _BooleanCirclesPainter(this.color, this.operation);

  final Color color;
  final PathOperation operation;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    final radius = w * 0.31;
    final centerY = h / 2;
    final left = Path()
      ..addOval(
        Rect.fromCircle(center: Offset(w * 0.37, centerY), radius: radius),
      );
    final right = Path()
      ..addOval(
        Rect.fromCircle(center: Offset(w * 0.63, centerY), radius: radius),
      );
    final path = Path.combine(operation, left, right);
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..isAntiAlias = true,
    );
  }

  @override
  bool shouldRepaint(_BooleanCirclesPainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.operation != operation;
}
