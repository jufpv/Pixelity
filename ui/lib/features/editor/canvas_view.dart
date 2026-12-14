import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';

/// Surface de canevas.
///
/// En M1, le contenu est une illustration procédurale (aucun asset) et les
/// réglages sont traduits en filtre de couleur pour donner un retour visuel.
/// En M2, `_ArtworkPainter` est remplacé par les tuiles fournies par
/// `imagin-render-cpu`/`-gpu`, sans changer cette mise en page.
class CanvasPane extends StatefulWidget {
  const CanvasPane({
    super.key,
    required this.session,
    this.bottomInset = 0,
    this.leftInset = 0,
    this.rightInset = 0,
  });

  final ImaginSession session;

  /// Espace réservé aux panneaux flottants : le canevas reste plein cadre,
  /// seules ses pastilles d'information s'écartent des panneaux.
  final double bottomInset;
  final double leftInset;
  final double rightInset;

  @override
  State<CanvasPane> createState() => _CanvasPaneState();
}

class _CanvasPaneState extends State<CanvasPane> {
  static const double _ruler = 22;
  static const double _fitZoom = 0.32;

  Offset _pan = Offset.zero;
  double _scale = 1;
  double _lastGestureScale = 1;

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final doc = session.document;
    if (doc == null) {
      return const Center(child: Text('Aucun document'));
    }

    final effectiveZoom = session.zoom * _scale;
    final preview = session.preview;

    return LayoutBuilder(builder: (context, constraints) {
      final rulerOffset = session.showRulers ? _ruler : 0.0;
      final viewport = Size(
        math.max(1, constraints.maxWidth - rulerOffset),
        math.max(1, constraints.maxHeight - rulerOffset - widget.bottomInset),
      );
      final fit = math.min((viewport.width - 56) / doc.width, (viewport.height - 56) / doc.height);
      final display = fit * (effectiveZoom / _fitZoom);
      final canvasSize = Size(doc.width * display, doc.height * display);
      final origin = Offset(
        (viewport.width - canvasSize.width) / 2 + _pan.dx,
        (viewport.height - canvasSize.height) / 2 + _pan.dy,
      );

      return Stack(
        children: [
          Positioned.fill(
            child: GestureDetector(
              onScaleStart: (_) => _lastGestureScale = 1,
              onScaleUpdate: (details) {
                setState(() {
                  _pan += details.focalPointDelta;
                  final ratio = details.scale / _lastGestureScale;
                  _lastGestureScale = details.scale;
                  _scale = (_scale * ratio).clamp(0.2, 8);
                });
              },
              onDoubleTap: () {
                setState(() {
                  _pan = Offset.zero;
                  _scale = 1;
                });
                session.fitScreen();
              },
              child: ClipRect(
                child: Stack(
                  children: [
                    const Positioned.fill(child: _CanvasBackdrop()),
                    Positioned(
                      left: origin.dx,
                      top: origin.dy,
                      width: canvasSize.width,
                      height: canvasSize.height,
                      child: _CanvasSurface(
                        doc: doc,
                        preview: preview,
                        showGrid: session.showGrid,
                        showGuides: session.showGuides,
                        selection: true,
                        handles: session.activeToolId == 'arrange',
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
          if (session.showRulers) ...[
            Positioned(
              top: 0,
              left: rulerOffset,
              right: 0,
              height: _ruler,
              child: CustomPaint(painter: _RulerPainter(horizontal: true, origin: origin, scale: display, docLength: doc.width)),
            ),
            Positioned(
              top: rulerOffset,
              left: 0,
              width: _ruler,
              height: viewport.height,
              child: CustomPaint(painter: _RulerPainter(horizontal: false, origin: origin, scale: display, docLength: doc.height)),
            ),
            Positioned(
              top: 0,
              left: 0,
              width: _ruler,
              height: _ruler,
              child: Container(color: Pal.surface, child: const Icon(Icons.straighten, size: 12, color: Pal.textFaint)),
            ),
          ],
          Positioned(
            left: rulerOffset + Gaps.m + widget.leftInset,
            bottom: Gaps.m + widget.bottomInset,
            child: _ZoomControls(
              zoom: effectiveZoom,
              onOut: session.zoomOut,
              onIn: session.zoomIn,
              onFit: () {
                session.fitScreen();
                setState(() {
                  _pan = Offset.zero;
                  _scale = 1;
                });
              },
            ),
          ),
          Positioned(
            right: Gaps.m + widget.rightInset,
            bottom: Gaps.m + widget.bottomInset,
            child: _DocumentBadge(doc: doc, tool: session.activeTool.name),
          ),
        ],
      );
    });
  }
}

class _CanvasBackdrop extends StatelessWidget {
  const _CanvasBackdrop();

  @override
  Widget build(BuildContext context) {
    return Container(
      decoration: const BoxDecoration(
        gradient: RadialGradient(
          center: Alignment(0, -0.2),
          radius: 1.1,
          colors: [Color(0xFF14161D), Pal.canvasEdge],
        ),
      ),
    );
  }
}

class _CanvasSurface extends StatelessWidget {
  const _CanvasSurface({
    required this.doc,
    required this.preview,
    required this.showGrid,
    required this.showGuides,
    required this.selection,
    required this.handles,
  });

  final ImaginDocument doc;
  final CanvasPreview preview;
  final bool showGrid;
  final bool showGuides;
  final bool selection;
  final bool handles;

  @override
  Widget build(BuildContext context) {
    final art = CustomPaint(
      painter: _ArtworkPainter(doc.seed),
      isComplex: true,
      willChange: false,
    );

    return DecoratedBox(
      decoration: BoxDecoration(
        boxShadow: [
          BoxShadow(color: Colors.black.withValues(alpha: 0.55), blurRadius: 38, spreadRadius: 2, offset: const Offset(0, 18)),
        ],
        border: Border.all(color: Colors.black.withValues(alpha: 0.6)),
      ),
      child: ClipRect(
        child: Stack(
          fit: StackFit.expand,
          children: [
            if (preview.isNeutral) art else ColorFiltered(colorFilter: _filter(preview), child: art),
            CustomPaint(
              painter: _OverlayPainter(
                showGrid: showGrid,
                showGuides: showGuides,
                selection: selection,
                handles: handles,
                accent: Pal.accent,
              ),
            ),
          ],
        ),
      ),
    );
  }

  ColorFilter _filter(CanvasPreview p) {
    final exposure = math.pow(2, p.exposure).toDouble();
    final contrast = 1 + p.contrast;
    final saturation = (1 + p.saturation).clamp(0.0, 3.0);
    final t = p.temperature.clamp(-1.0, 1.0);

    final sr = 0.213 * (1 - saturation) + saturation;
    final sg = 0.715 * (1 - saturation);
    final sb = 0.072 * (1 - saturation);

    double c(double v) => v * contrast * exposure;

    return ColorFilter.matrix([
      c(sr), c(sg), c(sb), 0, 128 * (1 - contrast) + t * 22,
      c(0.213 * (1 - saturation)), c(0.715 * (1 - saturation) + saturation), c(0.072 * (1 - saturation)), 0, 128 * (1 - contrast),
      c(0.213 * (1 - saturation)), c(0.715 * (1 - saturation)), c(0.072 * (1 - saturation) + saturation), 0, 128 * (1 - contrast) - t * 18,
      0, 0, 0, 1, 0,
    ]);
  }
}

class _ZoomControls extends StatelessWidget {
  const _ZoomControls({required this.zoom, required this.onOut, required this.onIn, required this.onFit});

  final double zoom;
  final VoidCallback onOut;
  final VoidCallback onIn;
  final VoidCallback onFit;

  @override
  Widget build(BuildContext context) {
    return Container(
      decoration: BoxDecoration(
        color: Pal.surface.withValues(alpha: 0.92),
        borderRadius: BorderRadius.circular(Radii.pill),
        border: Border.all(color: Pal.border),
      ),
      padding: const EdgeInsets.symmetric(horizontal: 3),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          IconButton(
            onPressed: onOut,
            icon: const Icon(Icons.remove, size: 15),
            tooltip: 'Zoom arrière',
            visualDensity: VisualDensity.compact,
            constraints: const BoxConstraints.tightFor(width: 32, height: 32),
            padding: EdgeInsets.zero,
          ),
          InkWell(
            onTap: onFit,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 6),
              child: Text(
                '${(zoom * 100).round().clamp(1, 1600)} %',
                style: const TextStyle(fontSize: 11.5, fontWeight: FontWeight.w600, fontFeatures: [FontFeature.tabularFigures()]),
              ),
            ),
          ),
          IconButton(
            onPressed: onIn,
            icon: const Icon(Icons.add, size: 15),
            tooltip: 'Zoom avant',
            visualDensity: VisualDensity.compact,
            constraints: const BoxConstraints.tightFor(width: 32, height: 32),
            padding: EdgeInsets.zero,
          ),
        ],
      ),
    );
  }
}

class _DocumentBadge extends StatelessWidget {
  const _DocumentBadge({required this.doc, required this.tool});

  final ImaginDocument doc;
  final String tool;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
      decoration: BoxDecoration(
        color: Pal.surface.withValues(alpha: 0.9),
        borderRadius: BorderRadius.circular(Radii.pill),
        border: Border.all(color: Pal.border),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(Icons.brush, size: 12, color: Pal.accent),
          const SizedBox(width: 6),
          Text(
            tool,
            style: const TextStyle(fontSize: 11, color: Pal.text),
          ),
          Container(width: 1, height: 12, margin: const EdgeInsets.symmetric(horizontal: 8), color: Pal.border),
          Text(
            '${doc.sizeLabel} · ${doc.colorSpace} · ${doc.bitDepth} bits',
            style: const TextStyle(fontSize: 10.5, color: Pal.textDim, fontFeatures: [FontFeature.tabularFigures()]),
          ),
        ],
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Illustration procédurale
// ---------------------------------------------------------------------------

class _ArtworkPainter extends CustomPainter {
  _ArtworkPainter(this.seed);
  final int seed;

  @override
  void paint(Canvas canvas, Size size) {
    final rnd = math.Random(seed * 7919 + 13);
    final w = size.width;
    final h = size.height;

    // Ciel
    canvas.drawRect(
      Rect.fromLTWH(0, 0, w, h),
      Paint()
        ..shader = const LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: [Color(0xFF1B2A4A), Color(0xFF4E6B93), Color(0xFFB08A78), Color(0xFFE0A96D)],
          stops: [0, 0.38, 0.62, 0.78],
        ).createShader(Rect.fromLTWH(0, 0, w, h * 0.8)),
    );

    // Soleil et halo
    final sun = Offset(w * 0.7, h * 0.36);
    canvas.drawCircle(
      sun,
      w * 0.09,
      Paint()
        ..shader = RadialGradient(
          colors: [const Color(0xFFFFE7B8).withValues(alpha: 0.85), const Color(0xFFFFC46B).withValues(alpha: 0)],
        ).createShader(Rect.fromCircle(center: sun, radius: w * 0.09)),
    );
    canvas.drawCircle(sun, w * 0.017, Paint()..color = const Color(0xFFFFF3D6));

    // Nuages
    for (var i = 0; i < 5; i++) {
      final cx = w * (0.08 + rnd.nextDouble() * 0.85);
      final cy = h * (0.08 + rnd.nextDouble() * 0.22);
      final cw = w * (0.06 + rnd.nextDouble() * 0.14);
      final cloud = Paint()..color = Colors.white.withValues(alpha: 0.045 + rnd.nextDouble() * 0.05);
      for (var j = 0; j < 4; j++) {
        canvas.drawOval(
          Rect.fromCenter(
            center: Offset(cx + j * cw * 0.32, cy - (j.isEven ? cw * 0.06 : 0)),
            width: cw,
            height: cw * 0.28,
          ),
          cloud,
        );
      }
    }

    // Reliefs lointains
    void ridge(double baseY, double amplitude, Color color, double phase) {
      final path = Path()..moveTo(0, h);
      path.lineTo(0, baseY);
      for (var x = 0.0; x <= w; x += w / 24) {
        final y = baseY +
            math.sin((x / w) * math.pi * 2.2 + phase) * amplitude +
            math.sin((x / w) * math.pi * 5.1 + phase * 2) * amplitude * 0.35;
        path.lineTo(x, y);
      }
      path
        ..lineTo(w, h)
        ..close();
      canvas.drawPath(path, Paint()..color = color);
    }

    ridge(h * 0.62, h * 0.035, const Color(0xFF3A4763), 0.6);
    ridge(h * 0.7, h * 0.05, const Color(0xFF5A5364), 1.7);
    ridge(h * 0.78, h * 0.04, const Color(0xFF8A6A55), 2.9);

    // Collines striées au premier plan
    for (var i = 0; i < 4; i++) {
      final baseY = h * (0.8 + i * 0.05);
      final path = Path()..moveTo(0, h);
      path.lineTo(0, baseY);
      for (var x = 0.0; x <= w; x += w / 16) {
        final y = baseY + math.sin((x / w) * math.pi * (1.6 + i * 0.5) + i * 1.3) * h * 0.035;
        path.lineTo(x, y);
      }
      path
        ..lineTo(w, h)
        ..close();
      final colors = [
        const Color(0xFFC08A57),
        const Color(0xFFA96F45),
        const Color(0xFF7E4E35),
        const Color(0xFF4A3226),
      ];
      canvas.drawPath(path, Paint()..color = colors[i]);
    }

    // Stries sédimentaires
    final stripe = Paint()
      ..color = Colors.black.withValues(alpha: 0.08)
      ..style = PaintingStyle.stroke
      ..strokeWidth = math.max(1, h * 0.004);
    for (var i = 0; i < 14; i++) {
      final y = h * (0.78 + i * 0.016);
      final path = Path()..moveTo(0, y);
      for (var x = 0.0; x <= w; x += w / 10) {
        path.lineTo(x, y + math.sin(x / w * math.pi * 3 + i) * h * 0.006);
      }
      canvas.drawPath(path, stripe);
    }

    // Végétation
    final grass = Paint()..strokeWidth = math.max(0.6, h * 0.0018);
    for (var i = 0; i < 420; i++) {
      final x = rnd.nextDouble() * w;
      final y = h * (0.9 + rnd.nextDouble() * 0.1);
      final len = h * (0.006 + rnd.nextDouble() * 0.02);
      grass.color = Color.lerp(const Color(0xFF3B2E20), const Color(0xFF8C7448), rnd.nextDouble())!;
      canvas.drawLine(Offset(x, y), Offset(x + rnd.nextDouble() * 3 - 1.5, y - len), grass);
    }

    // Vignettage doux
    canvas.drawRect(
      Rect.fromLTWH(0, 0, w, h),
      Paint()
        ..shader = RadialGradient(
          radius: 0.85,
          colors: [Colors.transparent, Colors.black.withValues(alpha: 0.32)],
          stops: const [0.55, 1],
        ).createShader(Rect.fromLTWH(0, 0, w, h)),
    );
  }

  @override
  bool shouldRepaint(_ArtworkPainter old) => old.seed != seed;
}

class _OverlayPainter extends CustomPainter {
  _OverlayPainter({
    required this.showGrid,
    required this.showGuides,
    required this.selection,
    required this.handles,
    required this.accent,
  });

  final bool showGrid;
  final bool showGuides;
  final bool selection;
  final bool handles;
  final Color accent;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;

    if (showGrid) {
      final grid = Paint()
        ..color = Colors.white.withValues(alpha: 0.07)
        ..strokeWidth = 0.7;
      const divisions = 12;
      for (var i = 1; i < divisions; i++) {
        canvas.drawLine(Offset(w * i / divisions, 0), Offset(w * i / divisions, h), grid);
        canvas.drawLine(Offset(0, h * i / divisions), Offset(w, h * i / divisions), grid);
      }
    }

    if (showGuides) {
      final guide = Paint()
        ..color = const Color(0xFF2DD4BF).withValues(alpha: 0.7)
        ..strokeWidth = 1;
      canvas.drawLine(Offset(w / 3, 0), Offset(w / 3, h), guide);
      canvas.drawLine(Offset(w * 2 / 3, 0), Offset(w * 2 / 3, h), guide);
      canvas.drawLine(Offset(0, h / 2), Offset(w, h / 2), guide);
    }

    if (selection) {
      final rect = Rect.fromLTRB(w * 0.18, h * 0.16, w * 0.72, h * 0.87);
      _drawDashed(canvas, rect, Colors.white, 4);
      canvas.drawRect(
        rect.deflate(1),
        Paint()..color = Colors.black.withValues(alpha: 0.12),
      );
    }

    if (handles) {
      final rect = Rect.fromLTRB(w * 0.3, h * 0.24, w * 0.64, h * 0.8);
      final border = Paint()
        ..color = accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.4;
      canvas.drawRect(rect, border);

      final handle = Paint()..color = Colors.white;
      final handleBorder = Paint()
        ..color = accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.2;
      for (final p in [rect.topLeft, rect.topRight, rect.bottomLeft, rect.bottomRight, rect.centerLeft, rect.centerRight]) {
        final r = Rect.fromCenter(center: p, width: 7, height: 7);
        canvas.drawRect(r, handle);
        canvas.drawRect(r, handleBorder);
      }

      final rot = Offset(rect.center.dx, rect.top - 18);
      canvas.drawLine(Offset(rect.center.dx, rect.top), rot, border);
      canvas.drawCircle(rot, 4.5, handle);
      canvas.drawCircle(rot, 4.5, handleBorder);
    }
  }

  void _drawDashed(Canvas canvas, Rect rect, Color color, double dash) {
    final paint = Paint()
      ..color = color.withValues(alpha: 0.9)
      ..strokeWidth = 1;

    void line(Offset a, Offset b) {
      final total = (b - a).distance;
      final dir = (b - a) / total;
      for (var d = 0.0; d < total; d += dash * 2) {
        canvas.drawLine(a + dir * d, a + dir * math.min(d + dash, total), paint);
      }
    }

    line(rect.topLeft, rect.topRight);
    line(rect.topRight, rect.bottomRight);
    line(rect.bottomRight, rect.bottomLeft);
    line(rect.bottomLeft, rect.topLeft);
  }

  @override
  bool shouldRepaint(_OverlayPainter old) =>
      old.showGrid != showGrid ||
      old.showGuides != showGuides ||
      old.selection != selection ||
      old.handles != handles;
}

class _RulerPainter extends CustomPainter {
  _RulerPainter({required this.horizontal, required this.origin, required this.scale, required this.docLength});

  final bool horizontal;
  final Offset origin;
  final double scale;
  final int docLength;

  @override
  void paint(Canvas canvas, Size size) {
    final bg = Paint()..color = Pal.surface;
    canvas.drawRect(Offset.zero & size, bg);

    final axisLen = horizontal ? size.width : size.height;
    final step = _niceStep(64 / scale);
    final start = horizontal ? origin.dx : origin.dy;

    final tick = Paint()
      ..color = Pal.textFaint
      ..strokeWidth = 1;
    final major = Paint()
      ..color = Pal.textDim
      ..strokeWidth = 1;

    for (var v = 0.0; v <= docLength; v += step) {
      final pos = start + v * scale;
      if (pos < -20 || pos > axisLen + 20) continue;
      final isMajor = (v / step).round() % 4 == 0;
      if (horizontal) {
        canvas.drawLine(Offset(pos, size.height - (isMajor ? 8 : 4)), Offset(pos, size.height), isMajor ? major : tick);
        if (isMajor) {
          _label(canvas, _fmt(v), Offset(pos + 2, 1), size);
        }
      } else {
        canvas.drawLine(Offset(size.width - (isMajor ? 8 : 4), pos), Offset(size.width, pos), isMajor ? major : tick);
        if (isMajor) {
          _label(canvas, _fmt(v), Offset(1, pos + 2), size, vertical: true);
        }
      }
    }

    canvas.drawLine(
      horizontal ? Offset(0, size.height - 0.5) : Offset(size.width - 0.5, 0),
      horizontal ? Offset(size.width, size.height - 0.5) : Offset(size.width - 0.5, size.height),
      Paint()..color = Pal.border,
    );
  }

  void _label(Canvas canvas, String text, Offset at, Size size, {bool vertical = false}) {
    final span = TextSpan(text: text, style: const TextStyle(fontSize: 8.5, color: Pal.textFaint, fontFeatures: [FontFeature.tabularFigures()]));
    final painter = TextPainter(text: span, textDirection: TextDirection.ltr)..layout();
    if (vertical) {
      canvas.save();
      canvas.translate(at.dx + painter.height, at.dy + painter.width);
      canvas.rotate(-math.pi / 2);
      painter.paint(canvas, Offset.zero);
      canvas.restore();
    } else {
      painter.paint(canvas, at);
    }
  }

  String _fmt(double v) => v >= 1000 ? '${(v / 1000).toStringAsFixed(1)}k' : v.round().toString();

  double _niceStep(double raw) {
    final exp = (math.log(raw) / math.ln10).floor();
    final mag = math.pow(10, exp).toDouble();
    for (final b in [1.0, 2.0, 5.0, 10.0]) {
      if (b * mag >= raw) return b * mag;
    }
    return 10 * mag;
  }

  @override
  bool shouldRepaint(_RulerPainter old) =>
      old.origin != origin || old.scale != scale || old.horizontal != horizontal;
}
