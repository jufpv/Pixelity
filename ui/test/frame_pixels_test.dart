import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/features/editor/frame_pixels.dart';

void main() {
  test('premultiplyRgba laisse les pixels opaques inchangés', () {
    final pixels = Uint8List.fromList([10, 20, 30, 255, 200, 150, 100, 255]);
    expect(premultiplyRgba(pixels), pixels);
  });

  test('premultiplyRgba annule les pixels totalement transparents', () {
    final pixels = Uint8List.fromList([200, 150, 100, 0]);
    expect(premultiplyRgba(pixels), [0, 0, 0, 0]);
  });

  test('premultiplyRgba pondère les canaux par l\'alpha', () {
    final pixels = Uint8List.fromList([200, 100, 50, 128]);
    final out = premultiplyRgba(pixels);
    expect(out, [100, 50, 25, 128]);
  });
}
