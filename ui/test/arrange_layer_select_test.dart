import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/domain/models.dart';
import 'package:imagin/features/editor/canvas_view.dart';
import 'package:imagin/features/editor/canvas_zoom.dart';
import 'package:material_ui/material_ui.dart';

/// Session locale avec les gestes canevas du cœur activés.
class _InteractiveMockSession extends MockSession {
  @override
  bool get usesRustCore => true;
}

void main() {
  Future<_InteractiveMockSession> pump(WidgetTester tester) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(400, 400);
    addTearDown(tester.view.reset);
    final session = _InteractiveMockSession();
    addTearDown(session.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: CanvasPane(session: session, zoom: CanvasZoom()),
        ),
      ),
    );
    await tester.pump();
    return session;
  }

  testWidgets(
    'l\'outil Disposition sélectionne l\'Arrière-plan comme un calque normal',
    (tester) async {
      final session = await pump(tester);
      // Par défaut le premier calque (Titre) est sélectionné.
      expect(session.selectedLayer?.id, 'l-title');
      session.selectTool('arrange');
      await tester.pump();

      await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
      await tester.pump(const Duration(milliseconds: 400));

      expect(session.selectedLayer?.id, 'l-bg');
      final background = session.layers.firstWhere((l) => l.id == 'l-bg');
      expect(background.name, 'Arrière-plan');
      expect(background.width, 5472);
      expect(background.height, 2736);
    },
  );

  testWidgets(
    'l\'outil Disposition déplace l\'Arrière-plan sélectionné au glissement',
    (tester) async {
      final session = await pump(tester);
      session.selectTool('arrange');
      await tester.pump();
      final center = tester.getCenter(find.byType(CanvasPane));

      await tester.dragFrom(center, const Offset(40, 20));
      await tester.pumpAndSettle();

      expect(session.selectedLayer?.id, 'l-bg');
      final background = session.layers.firstWhere((l) => l.id == 'l-bg');
      expect(background.transform.e, greaterThan(0));
      expect(background.transform.f, greaterThan(0));
      expect(session.history.last.label, 'Déplacer — Arrière-plan');
    },
  );

  testWidgets(
    'un calque verrouillé n\'est pas déplacé par l\'outil Disposition',
    (tester) async {
      final session = await pump(tester);
      session.toggleLayerLock('l-bg');
      session.selectTool('arrange');
      await tester.pump();
      final before = session.selectedLayer?.id;

      await tester.tapAt(tester.getCenter(find.byType(CanvasPane)));
      await tester.pump(const Duration(milliseconds: 400));

      // Le calque verrouillé est ignoré ; le calque suivant sous le point
      // (Détourage) peut être sélectionné à la place.
      expect(session.selectedLayer?.id, isNot(before == 'l-bg' ? 'l-bg' : ''));
      expect(session.selectedLayer?.id, isNot('l-bg'));
      final background = session.layers.firstWhere((l) => l.id == 'l-bg');
      expect(background.transform, LayerTransform.identity);
    },
  );
}
