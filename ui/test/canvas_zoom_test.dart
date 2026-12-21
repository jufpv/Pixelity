import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:pixelity/features/editor/canvas_zoom.dart';

void main() {
  Offset origin(Offset pan, Offset center, Size doc, double scale) =>
      center - Offset(doc.width * scale / 2, doc.height * scale / 2) + pan;

  test('le point sous les doigts reste sous les doigts', () {
    const center = Offset(200, 300);
    const pan = Offset(10, -20);
    const scale = 0.5;
    const doc = Size(1000, 800);
    const focalOld = Offset(140, 210);
    const delta = Offset(4, -6);
    const focalNew = Offset(144, 204);
    const ratio = 1.7;

    final before = origin(pan, center, doc, scale);
    final docPoint = (focalOld - before) / scale;

    final after = panAfterZoom(
      pan: pan,
      focal: focalNew,
      center: center,
      ratio: ratio,
      delta: delta,
    );
    final screen =
        origin(after, center, doc, scale * ratio) + docPoint * (scale * ratio);

    expect(screen.dx, moreOrLessEquals(focalNew.dx, epsilon: 0.001));
    expect(screen.dy, moreOrLessEquals(focalNew.dy, epsilon: 0.001));
  });

  test('sans changement d\'échelle, le pan suit exactement les doigts', () {
    const pan = Offset(10, -20);
    const result = Offset(14, -26);
    final moved = panAfterZoom(
      pan: pan,
      focal: const Offset(100, 100),
      center: const Offset(200, 300),
      ratio: 1,
      delta: const Offset(4, -6),
    );
    expect(moved, result);
  });

  test('un zoom au centre du viewport ne décale pas le canevas', () {
    const pan = Offset(30, 40);
    final moved = panAfterZoom(
      pan: pan,
      focal: const Offset(200, 300),
      center: const Offset(200, 300),
      ratio: 2,
    );
    expect(moved, const Offset(60, 80));
  });
}
