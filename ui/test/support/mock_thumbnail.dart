import 'dart:math' as math;
import 'dart:typed_data';

import 'package:pixelity/domain/models.dart';

/// Génère une vignette PNG déterministe pour le double de test [MockSession}.
///
/// Le double local n'a pas de tuiles réelles : on dessine un motif léger par
/// nature de calque (dégradé pour le raster, formes pour le vectoriel/texte,
/// composition pour les groupes). Retourne `null` pour les calques sans pixels
/// (réglages), comme le cœur Rust.
Uint8List? mockLayerThumbnailPng(PixelityLayer layer, {int size = 64}) {
  if (layer.kind == LayerKind.adjustment) return null;
  final side = size.clamp(8, 128);
  final raw = Uint8List(side * (1 + side * 4));
  final rowSize = 1 + side * 4;
  var hash = 0;
  for (final unit in layer.id.codeUnits) {
    hash = (hash * 31 + unit) & 0x7fffffff;
  }
  final hue = (hash % 360).toDouble() / 360.0;
  for (var y = 0; y < side; y++) {
    final row = y * rowSize;
    raw[row] = 0; // filtre None
    for (var x = 0; x < side; x++) {
      final u = (x + 0.5) / side;
      final v = (y + 0.5) / side;
      _Rgba pixel;
      switch (layer.kind) {
        case LayerKind.text:
          pixel = _textPixel(u, v);
        case LayerKind.vector:
        case LayerKind.fill:
          pixel = _vectorPixel(u, v);
        case LayerKind.group:
          pixel = _groupPixel(u, v, hue);
        case LayerKind.raster:
          pixel = _rasterPixel(u, v, hue, masked: layer.hasMask);
        case LayerKind.adjustment:
          pixel = const _Rgba(0, 0, 0, 0);
      }
      final offset = row + 1 + x * 4;
      raw[offset] = pixel.r;
      raw[offset + 1] = pixel.g;
      raw[offset + 2] = pixel.b;
      raw[offset + 3] = pixel.a;
    }
  }
  final png = BytesBuilder();
  png.add(const [137, 80, 78, 71, 13, 10, 26, 10]);
  final header = <int>[..._be32(side), ..._be32(side), 8, 6, 0, 0, 0];
  png.add(_chunk('IHDR', header));
  png.add(_chunk('IDAT', _zlibStored(raw)));
  png.add(_chunk('IEND', const []));
  return png.toBytes();
}

/// Génère une vignette PNG carrée de projet pour le double local (MockSession).
///
/// Compose approximativement les calques visibles (dégradé raster, formes
/// vectorielles, blocs texte) en respectant les proportions du document.
Uint8List mockProjectThumbnailPng(
  PixelityDocument document,
  List<PixelityLayer> layers, {
  int size = 96,
}) {
  final side = size.clamp(16, 256);
  final docW = document.width > 0 ? document.width : 1;
  final docH = document.height > 0 ? document.height : 1;
  final scale = math.min(side / docW, side / docH);
  final drawW = docW * scale;
  final drawH = docH * scale;
  final offX = (side - drawW) * 0.5;
  final offY = (side - drawH) * 0.5;
  final canvas = List<int>.filled(side * side * 4, 0);

  void blend(int index, int r, int g, int b, int a) {
    if (a <= 0) return;
    final base = index * 4;
    final dstA = canvas[base + 3];
    if (dstA == 0) {
      canvas[base] = r;
      canvas[base + 1] = g;
      canvas[base + 2] = b;
      canvas[base + 3] = a;
      return;
    }
    final srcA = a / 255.0;
    final dstAf = dstA / 255.0;
    final outA = srcA + dstAf * (1 - srcA);
    int mix(int src, int dst) =>
        ((src * srcA + dst * dstAf * (1 - srcA)) / outA)
            .round()
            .clamp(0, 255)
            .toInt();
    canvas[base] = mix(r, canvas[base]);
    canvas[base + 1] = mix(g, canvas[base + 1]);
    canvas[base + 2] = mix(b, canvas[base + 2]);
    canvas[base + 3] = (outA * 255).round().clamp(0, 255);
  }

  bool insideEllipse(ShapeGeometryData shape, double x, double y) {
    final cx = shape.x + shape.width / 2;
    final cy = shape.y + shape.height / 2;
    final rx = math.max(0.01, shape.width / 2);
    final ry = math.max(0.01, shape.height / 2);
    final dx = (x - cx) / rx;
    final dy = (y - cy) / ry;
    return dx * dx + dy * dy <= 1;
  }

  bool insidePolygon(SubpathData subpath, double x, double y) {
    final points = subpath.nodes.map((n) => n.point).toList();
    if (points.length < 3) return false;
    var inside = false;
    for (var i = 0, j = points.length - 1; i < points.length; j = i++) {
      final xi = points[i].x;
      final yi = points[i].y;
      final xj = points[j].x;
      final yj = points[j].y;
      final crosses =
          ((yi > y) != (yj > y)) &&
          (x < (xj - xi) * (y - yi) / ((yj - yi) == 0 ? 1e-9 : (yj - yi)) + xi);
      if (crosses) inside = !inside;
    }
    return inside;
  }

  int layerHash(PixelityLayer layer) {
    var hash = 0;
    for (final unit in layer.id.codeUnits) {
      hash = (hash * 31 + unit) & 0x7fffffff;
    }
    return hash;
  }

  for (final layer in layers.reversed) {
    if (!layer.visible || layer.opacity <= 0) continue;
    final opacity = (layer.opacity.clamp(0.0, 1.0) * 255).round();
    switch (layer.kind) {
      case LayerKind.vector:
        final data = layer.vector;
        if (data == null) continue;
        final fill = data.fill;
        final color = fill == null
            ? (data.stroke?.colorArgb ?? 0)
            : fill.kind == 'solid'
            ? fill.colorArgb
            : (fill.stops.isEmpty ? 0 : fill.stops.first.colorArgb);
        if ((color >> 24) == 0) continue;
        final r = (color >> 16) & 0xFF;
        final g = (color >> 8) & 0xFF;
        final b = color & 0xFF;
        final shape = data.shape;
        final bounds = vectorDataBounds(data);
        for (var py = 0; py < side; py++) {
          for (var px = 0; px < side; px++) {
            final x = (px + 0.5 - offX) / scale;
            final y = (py + 0.5 - offY) / scale;
            bool inside;
            if (shape != null) {
              inside = shape.kind == 'ellipse'
                  ? insideEllipse(shape, x, y)
                  : x >= bounds.left &&
                        x <= bounds.right &&
                        y >= bounds.top &&
                        y <= bounds.bottom;
            } else if (data.path.subpaths.isNotEmpty) {
              inside = data.path.subpaths.any((s) => insidePolygon(s, x, y));
            } else {
              inside = false;
            }
            if (inside) {
              blend(py * side + px, r, g, b, (opacity * (color >>> 24)) ~/ 255);
            }
          }
        }
      case LayerKind.text:
        final text = layer.text;
        if (text == null) continue;
        final w = text.boxWidth.isFinite && text.boxWidth > 0
            ? text.boxWidth
            : TextData.defaultBoxWidth;
        final h = text.boxHeight.isFinite && text.boxHeight > 0
            ? text.boxHeight
            : TextData.defaultBoxHeight;
        final color = text.colorArgb;
        final r = (color >> 16) & 0xFF;
        final g = (color >> 8) & 0xFF;
        final b = color & 0xFF;
        for (var py = 0; py < side; py++) {
          for (var px = 0; px < side; px++) {
            final x = (px + 0.5 - offX) / scale;
            final y = (py + 0.5 - offY) / scale;
            if (x >= text.x &&
                x <= text.x + w &&
                y >= text.y &&
                y <= text.y + h) {
              blend(py * side + px, r, g, b, (opacity * (color >>> 24)) ~/ 255);
            }
          }
        }
      case LayerKind.raster:
        final hash = layerHash(layer);
        final hue = ((hash % 360) / 360.0 + 0.7) % 1.0;
        for (var py = 0; py < side; py++) {
          for (var px = 0; px < side; px++) {
            final pixel = _rasterPixel(
              (px + 0.5 - offX) / drawW,
              (py + 0.5 - offY) / drawH,
              hue,
              masked: layer.hasMask,
            );
            if (pixel.a == 0) continue;
            blend(
              py * side + px,
              pixel.r,
              pixel.g,
              pixel.b,
              (opacity * pixel.a) ~/ 255,
            );
          }
        }
      case LayerKind.fill:
        final fill = layer.fill;
        if (fill == null) continue;
        final color = fill.kind == 'solid'
            ? fill.colorArgb
            : (fill.stops.isEmpty ? 0 : fill.stops.first.colorArgb);
        if ((color >> 24) == 0) continue;
        final r = (color >> 16) & 0xFF;
        final g = (color >> 8) & 0xFF;
        final b = color & 0xFF;
        for (var py = 0; py < side; py++) {
          for (var px = 0; px < side; px++) {
            blend(py * side + px, r, g, b, (opacity * (color >>> 24)) ~/ 255);
          }
        }
      case LayerKind.group:
      case LayerKind.adjustment:
        continue;
    }
  }

  final raw = Uint8List(side * (1 + side * 4));
  final rowSize = 1 + side * 4;
  for (var y = 0; y < side; y++) {
    final row = y * rowSize;
    raw[row] = 0;
    for (var x = 0; x < side; x++) {
      final src = (y * side + x) * 4;
      final dst = row + 1 + x * 4;
      raw[dst] = canvas[src];
      raw[dst + 1] = canvas[src + 1];
      raw[dst + 2] = canvas[src + 2];
      raw[dst + 3] = canvas[src + 3];
    }
  }
  final png = BytesBuilder();
  png.add(const [137, 80, 78, 71, 13, 10, 26, 10]);
  final header = <int>[..._be32(side), ..._be32(side), 8, 6, 0, 0, 0];
  png.add(_chunk('IHDR', header));
  png.add(_chunk('IDAT', _zlibStored(raw)));
  png.add(_chunk('IEND', const []));
  return png.toBytes();
}

class _Rgba {
  const _Rgba(this.r, this.g, this.b, this.a);
  final int r;
  final int g;
  final int b;
  final int a;
}

_Rgba _rasterPixel(double u, double v, double hue, {required bool masked}) {
  final h = (hue + (u - 0.5) * 0.06 + (v - 0.5) * 0.03) % 1.0;
  final l = 0.28 + 0.34 * (1.0 - (u * 0.55 + v * 0.45));
  final rgb = _hsl((h + 1.0) % 1.0, 0.42, l);
  var alpha = 255;
  if (masked && u > 0.68 && v > 0.68 && ((u - 0.68) + (v - 0.68)) > 0.24) {
    alpha = 0;
  }
  return _Rgba(rgb[0], rgb[1], rgb[2], alpha);
}

_Rgba _vectorPixel(double u, double v) {
  final dx = u - 0.5;
  final dy = v - 0.48;
  final dist = math.sqrt(dx * dx + dy * dy);
  if (dist <= 0.27) {
    final shade = (0.55 + 0.25 * (1.0 - v)).clamp(0.0, 1.0);
    return _Rgba(
      (124 * shade).round(),
      (92 * shade).round(),
      (255 * shade).round(),
      255,
    );
  }
  if (u > 0.22 && u < 0.78 && v > 0.64 && v < 0.72) {
    return const _Rgba(234, 196, 110, 255);
  }
  return const _Rgba(0, 0, 0, 0);
}

_Rgba _textPixel(double u, double v) {
  final top = v > 0.22 && v < 0.34 && u > 0.2 && u < 0.8;
  final stem = u > 0.42 && u < 0.6 && v >= 0.34 && v < 0.8;
  if (top || stem) return const _Rgba(242, 230, 216, 255);
  return const _Rgba(0, 0, 0, 0);
}

_Rgba _groupPixel(double u, double v, double hue) {
  final dx1 = u - 0.4;
  final dy1 = v - 0.46;
  if (dx1 * dx1 + dy1 * dy1 <= 0.2 * 0.2) {
    final rgb = _hsl(hue, 0.55, 0.55);
    return _Rgba(rgb[0], rgb[1], rgb[2], 230);
  }
  final inRect = u > 0.44 && u < 0.78 && v > 0.42 && v < 0.78;
  if (inRect) return const _Rgba(243, 167, 18, 220);
  return const _Rgba(0, 0, 0, 0);
}

List<int> _hsl(double h, double s, double l) {
  final c = (1 - (2 * l - 1).abs()) * s;
  final hp = h * 6.0;
  final x = c * (1 - (hp % 2 - 1).abs());
  double r = 0, g = 0, b = 0;
  if (hp < 1) {
    r = c;
    g = x;
  } else if (hp < 2) {
    r = x;
    g = c;
  } else if (hp < 3) {
    g = c;
    b = x;
  } else if (hp < 4) {
    g = x;
    b = c;
  } else if (hp < 5) {
    r = x;
    b = c;
  } else {
    r = c;
    b = x;
  }
  final m = l - c / 2;
  return [
    ((r + m) * 255).round().clamp(0, 255),
    ((g + m) * 255).round().clamp(0, 255),
    ((b + m) * 255).round().clamp(0, 255),
  ];
}

List<int> _be32(int value) => [
  (value >> 24) & 0xFF,
  (value >> 16) & 0xFF,
  (value >> 8) & 0xFF,
  value & 0xFF,
];

Uint8List _chunk(String type, List<int> data) {
  final out = BytesBuilder();
  out.add(_be32(data.length));
  final typeBytes = type.codeUnits;
  out.add(typeBytes);
  out.add(data);
  out.add(_be32(_crc32([...typeBytes, ...data])));
  return out.toBytes();
}

Uint8List _zlibStored(Uint8List raw) {
  final out = BytesBuilder();
  out.add(const [0x78, 0x01]);
  var offset = 0;
  while (offset < raw.length) {
    final length = math.min(65535, raw.length - offset);
    final finalBlock = offset + length >= raw.length;
    out.addByte(finalBlock ? 1 : 0);
    out.addByte(length & 0xFF);
    out.addByte((length >> 8) & 0xFF);
    final inverted = (~length) & 0xFFFF;
    out.addByte(inverted & 0xFF);
    out.addByte((inverted >> 8) & 0xFF);
    out.add(Uint8List.sublistView(raw, offset, offset + length));
    offset += length;
  }
  out.add(_be32(_adler32(raw)));
  return out.toBytes();
}

int _adler32(Uint8List data) {
  var a = 1;
  var b = 0;
  for (final byte in data) {
    a = (a + byte) % 65521;
    b = (b + a) % 65521;
  }
  return ((b << 16) | a) & 0xFFFFFFFF;
}

int _crc32(List<int> data) {
  var crc = 0xFFFFFFFF;
  for (final byte in data) {
    crc ^= byte;
    for (var i = 0; i < 8; i++) {
      crc = (crc & 1) != 0 ? (0xEDB88320 ^ (crc >> 1)) : (crc >> 1);
      crc &= 0xFFFFFFFF;
    }
  }
  return (crc ^ 0xFFFFFFFF) & 0xFFFFFFFF;
}
