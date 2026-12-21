import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/frame_compare.dart';
import 'package:pixelity/data/frame_transport.dart';
import 'package:pixelity/domain/session.dart';

CanvasFrame _frame({
  required int revision,
  required Uint8List pixels,
  int width = 2,
  int height = 2,
  bool premultiplied = false,
}) {
  final frame = CanvasFrame(
    width: width,
    height: height,
    pixels: pixels,
    revision: revision,
  );
  if (premultiplied) markFramePremultiplied(frame, true);
  return frame;
}

void main() {
  test('sameCanvasFrame compare les métadonnées sans lire les pixels', () {
    final pixels = Uint8List.fromList(List.filled(16, 7));
    final first = _frame(revision: 3, pixels: pixels);
    final same = _frame(
      revision: 3,
      pixels: Uint8List.fromList(List.filled(16, 7)),
    );
    expect(identical(first, same), isFalse);
    expect(sameCanvasFrame(first, first), isTrue);
    expect(sameCanvasFrame(first, same), isTrue);

    expect(
      sameCanvasFrame(first, _frame(revision: 4, pixels: pixels)),
      isFalse,
    );
    expect(
      sameCanvasFrame(
        first,
        _frame(revision: 3, pixels: pixels, width: 4, height: 1),
      ),
      isFalse,
    );
    expect(
      sameCanvasFrame(
        first,
        _frame(revision: 3, pixels: pixels, premultiplied: true),
      ),
      isFalse,
    );
  });

  test('sameCanvasPixels reste disponible pour les vérifications profondes', () {
    final a = Uint8List.fromList([1, 2, 3, 4]);
    expect(sameCanvasPixels(a, a), isTrue);
    expect(sameCanvasPixels(a, Uint8List.fromList([1, 2, 3, 4])), isTrue);
    expect(sameCanvasPixels(a, Uint8List.fromList([1, 2, 3, 5])), isFalse);
    expect(sameCanvasPixels(a, Uint8List.fromList([1, 2, 3])), isFalse);
  });
}
