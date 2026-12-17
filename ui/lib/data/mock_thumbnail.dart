import 'dart:math' as math;
import 'dart:typed_data';

import '../domain/models.dart';

/// Génère une vignette PNG déterministe pour le double de test [MockSession}.
///
/// Le double local n'a pas de tuiles réelles : on dessine un motif léger par
/// nature de calque (dégradé pour le raster, formes pour le vectoriel/texte,
/// composition pour les groupes). Retourne `null` pour les calques sans pixels
/// (réglages), comme le cœur Rust.
Uint8List? mockLayerThumbnailPng(ImaginLayer layer, {int size = 64}) {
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
