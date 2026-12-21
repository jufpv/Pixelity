import 'dart:async';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:material_ui/material_ui.dart';

CanvasFrame _solidFrame() {
  final pixels = Uint8List(2 * 2 * 4);
  for (var i = 0; i < 4; i++) {
    pixels[i * 4] = 0x33;
    pixels[i * 4 + 1] = 0x99;
    pixels[i * 4 + 2] = 0xE6;
    pixels[i * 4 + 3] = 255;
  }
  return CanvasFrame(width: 2, height: 2, pixels: pixels, revision: 1);
}

class _SlowRecentSession extends MockSession {
  final Completer<void> gate = Completer<void>();
  CanvasFrame? frame;

  @override
  bool get usesRustCore => true;

  @override
  CanvasFrame? get canvasFrame => frame;

  @override
  Future<void> openRecentAsync(RecentDocument recent) async {
    await gate.future;
    super.openRecent(recent);
  }

  @override
  Future<void> requestViewport(CanvasViewportRequest request) async {}
}

void main() {
  testWidgets(
    'le canevas est masqué avec une roue pendant le chargement du récent',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(900, 1200);
      addTearDown(tester.view.reset);

      final session = _SlowRecentSession();
      addTearDown(session.dispose);
      session.createDocument(
        const NewDocumentSpec(name: 'Projet test', width: 64, height: 64),
      );
      final recent = session.recents.first;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: EditorScreen(session: session, initialRecent: recent),
        ),
      );
      await tester.pump();

      // Pendant l'ouverture : roue visible, aucune image de test ni damier.
      expect(
        find.byKey(const ValueKey('canvas-loading-indicator')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('canvas-frame-image')), findsNothing);
      expect(find.byKey(const ValueKey('canvas-checkerboard')), findsNothing);
      expect(find.byKey(const ValueKey('canvas-native-texture')), findsNothing);

      // Le document est chargé mais aucune frame n'est encore disponible :
      // la roue reste affichée au lieu de construire l'illustration par défaut.
      session.gate.complete();
      await tester.pump();
      await tester.pump();
      expect(session.document?.name, recent.name);
      expect(
        find.byKey(const ValueKey('canvas-loading-indicator')),
        findsOneWidget,
      );
      expect(find.byKey(const ValueKey('canvas-frame-image')), findsNothing);
      expect(find.byKey(const ValueKey('canvas-checkerboard')), findsNothing);

      // La première frame réelle arrive : le canevas remplace la roue.
      session.frame = _solidFrame();
      session.notifyListeners();
      await tester.runAsync(() async {
        await Future<void>.delayed(const Duration(milliseconds: 100));
      });
      await tester.pump();
      await tester.pump();

      expect(
        find.byKey(const ValueKey('canvas-loading-indicator')),
        findsNothing,
      );
      expect(find.byKey(const ValueKey('canvas-frame-image')), findsOneWidget);
    },
  );
}
