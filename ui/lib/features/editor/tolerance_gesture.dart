import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';

/// Nombre de pixels écran parcourus depuis le centroïde (point d'appui) pour
/// faire varier la tolérance de 1 % lors d'un glissement de tolérance.
const double fillToleranceDragPixelsPerPercent = 2.0;

/// Rayon écran correspondant à la tolérance maximale (100 %).
const double fillToleranceMaxDragRadius =
    fillToleranceDragPixelsPerPercent * 100.0;

/// État d'un geste interactif de réglage de tolérance (remplissage ou
/// sélection par couleur).
class ToleranceGesture {
  Offset? seedDoc;
  Offset? dragStartLocal;
  Offset? dragCurrentLocal;
  double startTolerance = 12;
  double tolerance = 0;
  bool dragStarted = false;
  bool previewActive = false;

  void reset() {
    seedDoc = null;
    dragStartLocal = null;
    dragCurrentLocal = null;
    tolerance = 0;
    dragStarted = false;
    previewActive = false;
  }

  double toleranceFor(double distance) => (distance /
          fillToleranceDragPixelsPerPercent)
      .round()
      .clamp(0, 100)
      .toDouble();
}

/// Indicateur visuel (anneau + HUD) du réglage radial de tolérance.
///
/// Le centre marque le centroïde (point d'appui) et l'anneau grandit avec la
/// distance parcourue, donc avec la tolérance appliquée en direct.
class ToleranceIndicatorOverlay extends StatelessWidget {
  const ToleranceIndicatorOverlay({
    super.key,
    required this.gesture,
    required this.keyPrefix,
    required this.rulerOffset,
  });

  final ToleranceGesture gesture;
  final String keyPrefix;
  final double rulerOffset;

  @override
  Widget build(BuildContext context) {
    final centroid = gesture.dragStartLocal ?? Offset.zero;
    final pointer = gesture.dragCurrentLocal ?? centroid;
    return Positioned.fill(
      child: IgnorePointer(
        child: Stack(
          children: [
            Positioned.fill(
              child: RepaintBoundary(
                child: CustomPaint(
                  key: ValueKey('$keyPrefix-indicator'),
                  painter: ToleranceIndicatorPainter(
                    centroid: centroid,
                    pointer: pointer,
                    tolerance: gesture.tolerance,
                    accent: Pal.accent,
                  ),
                ),
              ),
            ),
            Positioned(
              top: rulerOffset + Gaps.m,
              left: 0,
              right: 0,
              child: Center(
                child: Container(
                  key: ValueKey('$keyPrefix-hud'),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 6,
                  ),
                  decoration: BoxDecoration(
                    color: Pal.surfaceHigh.withValues(alpha: 0.92),
                    borderRadius: BorderRadius.circular(Radii.pill),
                    border: Border.all(
                      color: Pal.accent.withValues(alpha: 0.7),
                    ),
                  ),
                  child: Text(
                    'Tolérance ${gesture.tolerance.round()} %',
                    style: const TextStyle(
                      fontSize: 11.5,
                      fontWeight: FontWeight.w800,
                      color: Pal.text,
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Peint l'anneau de tolérance, la ligne centroïde → pointeur et les repères.
class ToleranceIndicatorPainter extends CustomPainter {
  const ToleranceIndicatorPainter({
    required this.centroid,
    required this.pointer,
    required this.tolerance,
    required this.accent,
  });

  final Offset centroid;
  final Offset pointer;
  final double tolerance;
  final Color accent;

  @override
  void paint(Canvas canvas, Size size) {
    final radius =
        tolerance.clamp(0.0, 100.0) * fillToleranceDragPixelsPerPercent;
    final maxRing = Paint()
      ..color = accent.withValues(alpha: 0.16)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1;
    canvas.drawCircle(centroid, fillToleranceMaxDragRadius, maxRing);
    if (radius > 0.5) {
      canvas.drawLine(
        centroid,
        pointer,
        Paint()
          ..color = accent.withValues(alpha: 0.55)
          ..strokeWidth = 1.5,
      );
      canvas.drawCircle(
        centroid,
        radius,
        Paint()..color = accent.withValues(alpha: 0.12),
      );
      canvas.drawCircle(
        centroid,
        radius,
        Paint()
          ..color = Colors.black.withValues(alpha: 0.45)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 4,
      );
      canvas.drawCircle(
        centroid,
        radius,
        Paint()
          ..color = accent
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2,
      );
    }
    canvas.drawCircle(
      centroid,
      5,
      Paint()..color = Colors.black.withValues(alpha: 0.5),
    );
    canvas.drawCircle(centroid, 4, Paint()..color = accent);
    canvas.drawCircle(pointer, 3, Paint()..color = Colors.white);
  }

  @override
  bool shouldRepaint(ToleranceIndicatorPainter old) =>
      old.centroid != centroid ||
      old.pointer != pointer ||
      old.tolerance != tolerance ||
      old.accent != accent;
}
