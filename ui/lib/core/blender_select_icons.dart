import 'package:material_ui/material_ui.dart';

/// Icônes de sélection issues de Blender (`release/datafiles/icons_svg`).
///
/// Les SVG sources sont conservés dans `assets/icons/blender/` et peints ici
/// sur une grille 24 × 24 pour suivre la couleur active/inactive des boutons
/// de pilule.
enum BlenderSelectIconKind {
  selectSet,
  selectExtend,
  selectSubtract,
  selectDifference,
  selectIntersect,
}

class BlenderSelectIcon extends StatelessWidget {
  const BlenderSelectIcon({
    super.key,
    required this.kind,
    required this.size,
    required this.color,
  });

  final BlenderSelectIconKind kind;
  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: size,
      height: size,
      child: CustomPaint(painter: _BlenderSelectIconPainter(kind, color)),
    );
  }
}

class _BlenderSelectIconPainter extends CustomPainter {
  const _BlenderSelectIconPainter(this.kind, this.color);

  final BlenderSelectIconKind kind;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.width / 24.0;
    canvas.save();
    canvas.scale(scale, scale);
    final path = switch (kind) {
      BlenderSelectIconKind.selectSet =>
        Path()
          ..moveTo(0, 0)
          ..lineTo(0, 3.429)
          ..lineTo(1.714, 3.429)
          ..lineTo(1.714, 1.714)
          ..lineTo(3.429, 1.714)
          ..lineTo(3.429, 0)
          ..close()
          ..moveTo(6.857, 0)
          ..lineTo(6.857, 1.714)
          ..lineTo(10.286, 1.714)
          ..lineTo(10.286, 0)
          ..close()
          ..moveTo(13.714, 0)
          ..lineTo(13.714, 1.714)
          ..lineTo(17.143, 1.714)
          ..lineTo(17.143, 0)
          ..close()
          ..moveTo(20.571, 0)
          ..lineTo(20.571, 1.714)
          ..lineTo(22.286, 1.714)
          ..lineTo(22.286, 3.429)
          ..lineTo(24, 3.429)
          ..lineTo(24, 0)
          ..close()
          ..moveTo(0, 6.857)
          ..lineTo(0, 10.286)
          ..lineTo(1.714, 10.286)
          ..lineTo(1.714, 6.857)
          ..close()
          ..moveTo(22.286, 6.857)
          ..lineTo(22.286, 10.286)
          ..lineTo(24, 10.286)
          ..lineTo(24, 6.857)
          ..close()
          ..moveTo(0, 13.714)
          ..lineTo(0, 17.143)
          ..lineTo(1.714, 17.143)
          ..lineTo(1.714, 13.714)
          ..close()
          ..moveTo(22.286, 13.714)
          ..lineTo(22.286, 17.143)
          ..lineTo(24, 17.143)
          ..lineTo(24, 13.714)
          ..close()
          ..moveTo(0, 20.571)
          ..lineTo(0, 24)
          ..lineTo(3.429, 24)
          ..lineTo(3.429, 22.286)
          ..lineTo(1.714, 22.286)
          ..lineTo(1.714, 20.571)
          ..close()
          ..moveTo(22.286, 20.571)
          ..lineTo(22.286, 22.286)
          ..lineTo(20.571, 22.286)
          ..lineTo(20.571, 24)
          ..lineTo(24, 24)
          ..lineTo(24, 20.571)
          ..close()
          ..moveTo(6.857, 22.286)
          ..lineTo(6.857, 24)
          ..lineTo(10.286, 24)
          ..lineTo(10.286, 22.286)
          ..close()
          ..moveTo(13.714, 22.286)
          ..lineTo(13.714, 24)
          ..lineTo(17.143, 24)
          ..lineTo(17.143, 22.286)
          ..close(),
      BlenderSelectIconKind.selectExtend =>
        Path()
          ..moveTo(7.701, -0.008)
          ..cubicTo(7.226, -0.008, 6.842, 0.377, 6.843, 0.852)
          ..lineTo(6.854, 6.862)
          ..lineTo(0.857, 6.866)
          ..cubicTo(0.384, 6.866, 0, 7.249, 0, 7.723)
          ..lineTo(0, 23.151)
          ..cubicTo(0, 23.625, 0.384, 24.008, 0.857, 24.008)
          ..lineTo(16.286, 24.008)
          ..cubicTo(16.759, 24.008, 17.143, 23.625, 17.143, 23.151)
          ..lineTo(17.143, 17.151)
          ..lineTo(23.143, 17.151)
          ..cubicTo(23.616, 17.151, 24, 16.767, 24, 16.294)
          ..lineTo(24, 0.866)
          ..cubicTo(24, 0.392, 23.616, 0.008, 23.143, 0.008)
          ..close(),
      BlenderSelectIconKind.selectSubtract =>
        Path()
          ..moveTo(0, 6.867)
          ..lineTo(0, 10.296)
          ..lineTo(1.714, 10.296)
          ..lineTo(1.714, 8.581)
          ..lineTo(3.428, 8.581)
          ..lineTo(3.428, 6.867)
          ..close()
          ..moveTo(0, 13.724)
          ..lineTo(0, 17.153)
          ..lineTo(1.714, 17.153)
          ..lineTo(1.714, 13.724)
          ..close()
          ..moveTo(0, 20.581)
          ..lineTo(0, 24.01)
          ..lineTo(3.428, 24.01)
          ..lineTo(3.428, 22.296)
          ..lineTo(1.714, 22.296)
          ..lineTo(1.714, 20.581)
          ..close()
          ..moveTo(15.428, 20.581)
          ..lineTo(15.428, 22.296)
          ..lineTo(13.714, 22.296)
          ..lineTo(13.714, 24.01)
          ..lineTo(17.143, 24.01)
          ..lineTo(17.143, 20.581)
          ..close()
          ..moveTo(6.857, 22.296)
          ..lineTo(6.857, 24.01)
          ..lineTo(10.286, 24.01)
          ..lineTo(10.286, 22.296)
          ..close()
          ..moveTo(7.701, -0.01)
          ..cubicTo(7.226, -0.01, 6.842, 0.376, 6.844, 0.85)
          ..lineTo(6.857, 7.718)
          ..cubicTo(6.857, 8.191, 7.241, 8.575, 7.714, 8.575)
          ..lineTo(15.429, 8.575)
          ..lineTo(15.429, 16.292)
          ..cubicTo(15.429, 16.766, 15.813, 17.149, 16.286, 17.15)
          ..lineTo(23.143, 17.15)
          ..cubicTo(23.616, 17.149, 24, 16.766, 24, 16.292)
          ..lineTo(24, 0.864)
          ..cubicTo(24, 0.39, 23.616, 0.007, 23.143, 0.007)
          ..close(),
      BlenderSelectIconKind.selectDifference =>
        Path()
          ..moveTo(7.707, -0.012)
          ..cubicTo(7.233, -0.012, 6.848, 0.374, 6.85, 0.849)
          ..lineTo(6.864, 6.005)
          ..cubicTo(6.866, 6.477, 7.249, 6.859, 7.721, 6.859)
          ..lineTo(17.15, 6.859)
          ..lineTo(17.15, 16.291)
          ..cubicTo(17.15, 16.764, 17.533, 17.148, 18.007, 17.148)
          ..lineTo(23.15, 17.148)
          ..cubicTo(23.623, 17.148, 24.007, 16.764, 24.007, 16.291)
          ..lineTo(24.007, 0.862)
          ..cubicTo(24.007, 0.389, 23.623, 0.005, 23.15, 0.005)
          ..close()
          ..moveTo(0.85, 6.852)
          ..cubicTo(0.377, 6.852, -0.007, 7.236, -0.007, 7.709)
          ..lineTo(-0.007, 23.138)
          ..cubicTo(-0.007, 23.611, 0.377, 23.995, 0.85, 23.995)
          ..lineTo(16.292, 24.012)
          ..cubicTo(16.767, 24.012, 17.151, 23.626, 17.149, 23.151)
          ..lineTo(17.136, 17.999)
          ..cubicTo(17.136, 17.525, 16.752, 17.141, 16.279, 17.141)
          ..lineTo(6.85, 17.141)
          ..lineTo(6.85, 7.709)
          ..cubicTo(6.85, 7.236, 6.466, 6.852, 5.993, 6.852)
          ..close(),
      BlenderSelectIconKind.selectIntersect =>
        Path()
          ..moveTo(7.704, 6.839)
          ..cubicTo(7.228, 6.837, 6.842, 7.223, 6.844, 7.699)
          ..lineTo(6.857, 16.281)
          ..cubicTo(6.858, 16.754, 7.241, 17.138, 7.715, 17.138)
          ..lineTo(16.286, 17.138)
          ..cubicTo(16.759, 17.138, 17.143, 16.754, 17.143, 16.281)
          ..lineTo(17.143, 7.713)
          ..cubicTo(17.143, 7.239, 16.759, 6.855, 16.286, 6.855)
          ..close()
          ..moveTo(6.857, -0.002)
          ..lineTo(6.857, 0.005)
          ..lineTo(6.85, 0.005)
          ..lineTo(6.85, 3.434)
          ..lineTo(8.565, 3.434)
          ..lineTo(8.565, 1.713)
          ..lineTo(10.286, 1.713)
          ..lineTo(10.286, -0.002)
          ..close()
          ..moveTo(13.714, -0.002)
          ..lineTo(13.714, 1.713)
          ..lineTo(17.143, 1.713)
          ..lineTo(17.143, -0.002)
          ..close()
          ..moveTo(20.565, 0.005)
          ..lineTo(20.565, 1.719)
          ..lineTo(22.279, 1.719)
          ..lineTo(22.279, 3.434)
          ..lineTo(24, 3.434)
          ..lineTo(24, -0.002)
          ..close()
          ..moveTo(22.286, 6.855)
          ..lineTo(22.286, 10.284)
          ..lineTo(24, 10.284)
          ..lineTo(24, 6.855)
          ..close()
          ..moveTo(0, 6.859)
          ..lineTo(0, 10.287)
          ..lineTo(1.714, 10.287)
          ..lineTo(1.714, 8.573)
          ..lineTo(3.429, 8.573)
          ..lineTo(3.429, 6.859)
          ..close()
          ..moveTo(22.286, 13.713)
          ..lineTo(22.286, 15.427)
          ..lineTo(20.571, 15.427)
          ..lineTo(20.571, 17.141)
          ..lineTo(24, 17.141)
          ..lineTo(24, 13.713)
          ..close()
          ..moveTo(0, 13.716)
          ..lineTo(0, 17.145)
          ..lineTo(1.714, 17.145)
          ..lineTo(1.714, 13.716)
          ..close()
          ..moveTo(0, 20.573)
          ..lineTo(0, 24.002)
          ..lineTo(3.429, 24.002)
          ..lineTo(3.429, 22.287)
          ..lineTo(1.714, 22.287)
          ..lineTo(1.714, 20.573)
          ..close()
          ..moveTo(15.429, 20.573)
          ..lineTo(15.429, 22.287)
          ..lineTo(13.714, 22.287)
          ..lineTo(13.714, 24.002)
          ..lineTo(17.143, 24.002)
          ..lineTo(17.143, 20.573)
          ..close()
          ..moveTo(6.857, 22.287)
          ..lineTo(6.857, 24.002)
          ..lineTo(10.286, 24.002)
          ..lineTo(10.286, 22.287)
          ..close(),
    };
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..style = PaintingStyle.fill
        ..isAntiAlias = true,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(_BlenderSelectIconPainter oldDelegate) =>
      oldDelegate.kind != kind || oldDelegate.color != color;
}
