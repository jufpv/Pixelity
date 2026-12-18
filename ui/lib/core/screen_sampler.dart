import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:material_ui/material_ui.dart';

/// Clé du `RepaintBoundary` racine de l'application, utilisé par la pipette
/// pour capturer l'écran visible (sans le popup couleur) et prélever une
/// couleur au pixel près.
final GlobalKey colorPickerScreenBoundaryKey = GlobalKey(
  debugLabel: 'color-picker-screen-boundary',
);

/// Capture écran immuable : image pour la loupe et pixels RGBA pour
/// l'échantillonnage synchrone pendant le glissement du doigt.
class ColorPickerScreenSnapshot {
  ColorPickerScreenSnapshot({
    required this.image,
    required this.width,
    required this.height,
    required this.pixels,
    required this.pixelRatio,
  });

  final ui.Image? image;
  final int width;
  final int height;
  final Uint8List pixels;
  final double pixelRatio;

  /// Couleur ARGB au point écran [globalPosition] (coordonnées logiques).
  int? colorAt(Offset globalPosition) {
    final px = (globalPosition.dx * pixelRatio).floor();
    final py = (globalPosition.dy * pixelRatio).floor();
    if (px < 0 || py < 0 || px >= width || py >= height) return null;
    final offset = (py * width + px) * 4;
    if (offset + 3 >= pixels.length) return null;
    final r = pixels[offset];
    final g = pixels[offset + 1];
    final b = pixels[offset + 2];
    final a = pixels[offset + 3];
    return (a << 24) | (r << 16) | (g << 8) | b;
  }

  void dispose() {
    image?.dispose();
  }
}

/// Capture l'écran de l'application via le `RepaintBoundary` racine.
Future<ColorPickerScreenSnapshot?> captureColorPickerScreen(
  BuildContext context,
) async {
  final boundary = colorPickerScreenBoundaryKey.currentContext
      ?.findRenderObject();
  if (boundary is! RenderRepaintBoundary || !boundary.hasSize) return null;
  final ratio = MediaQuery.maybeDevicePixelRatioOf(context) ?? 1.0;
  final image = await boundary.toImage(pixelRatio: ratio);
  try {
    final byteData = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
    if (byteData == null) {
      image.dispose();
      return null;
    }
    final pixels = byteData.buffer.asUint8List(
      byteData.offsetInBytes,
      byteData.lengthInBytes,
    );
    return ColorPickerScreenSnapshot(
      image: image,
      width: image.width,
      height: image.height,
      pixels: pixels,
      pixelRatio: ratio,
    );
  } catch (_) {
    image.dispose();
    rethrow;
  }
}
