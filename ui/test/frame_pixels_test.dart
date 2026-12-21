import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/frame_transport.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/editor/frame_pixels.dart';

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

  test('le marqueur de frame prémultipliée est propre à chaque frame', () {
    final straight = CanvasFrame(
      width: 1,
      height: 1,
      pixels: Uint8List.fromList([200, 100, 50, 128]),
      revision: 1,
    );
    final premul = CanvasFrame(
      width: 1,
      height: 1,
      pixels: Uint8List.fromList([100, 50, 25, 128]),
      revision: 2,
    );
    expect(isFramePremultiplied(straight), isFalse);
    expect(isFramePremultiplied(premul), isFalse);
    markFramePremultiplied(premul, true);
    expect(isFramePremultiplied(straight), isFalse);
    expect(isFramePremultiplied(premul), isTrue);
    markFramePremultiplied(premul, false);
    expect(isFramePremultiplied(premul), isFalse);
  });
}
