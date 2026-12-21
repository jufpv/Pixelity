import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/features/editor/panels/layers_panel.dart';
import 'package:material_ui/material_ui.dart';

class _CountingSession extends MockSession {
  int thumbnailCalls = 0;
  final List<String> requested = <String>[];

  @override
  Future<Uint8List?> layerThumbnail(String layerId, {int size = 128}) {
    thumbnailCalls++;
    requested.add(layerId);
    return super.layerThumbnail(layerId, size: size);
  }
}

class _RevisionSession extends _CountingSession {
  int _revision = 0;

  @override
  int get contentRevision => _revision;

  void bumpContent() {
    _revision++;
    notifyListeners();
  }
}

void main() {
  testWidgets('les vignettes de calques affichent les aperçus générés', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(360, 700);
    addTearDown(tester.view.reset);

    final session = MockSession();
    addTearDown(session.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: SizedBox(
            width: 320,
            child: ListenableBuilder(
              listenable: session,
              builder: (_, _) => LayersPanel(session: session),
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    await tester.pumpAndSettle();

    for (final id in const ['l-title', 'l-bg', 'l-group', 'l-cutout']) {
      final image = find.byKey(ValueKey('layer-thumbnail-image-$id'));
      expect(image, findsOneWidget, reason: 'aperçu manquant pour $id');
      expect(tester.widget<Image>(image).fit, BoxFit.contain);
      // La vignette n'a pas de cadre intérieur : seule la pilule du calque
      // porte la bordure et le rayon.
      expect(
        tester.widget(find.byKey(ValueKey('layer-thumbnail-$id'))),
        isA<SizedBox>(),
      );
    }
    // Un calque de réglage sans pixels reste transparent (aucune image).
    expect(
      find.byKey(const ValueKey('layer-thumbnail-image-l-adjust')),
      findsNothing,
    );

    // Un calque vide n'affiche ni image ni carré coloré de remplacement.
    session.addLayer(name: 'Vide');
    await tester.pump();
    await tester.pumpAndSettle();
    final emptyId = session.layers.first.id;
    final emptyThumb = find.byKey(ValueKey('layer-thumbnail-$emptyId'));
    expect(emptyThumb, findsOneWidget);
    expect(
      find.descendant(of: emptyThumb, matching: find.byType(Image)),
      findsNothing,
    );
    expect(
      find.descendant(of: emptyThumb, matching: find.byType(Icon)),
      findsNothing,
    );
  });

  test('MockSession produit un PNG décodable', () async {
    final session = MockSession();
    addTearDown(session.dispose);
    final bytes = await session.layerThumbnail('l-bg', size: 48);
    expect(bytes, isNotNull);
    // Calque raster vide : aucune vignette.
    session.addLayer(name: 'Vide');
    expect(
      await session.layerThumbnail(session.layers.first.id, size: 48),
      isNull,
    );
    expect(bytes!.sublist(0, 8), [137, 80, 78, 71, 13, 10, 26, 10]);
    final codec = await ui.instantiateImageCodec(bytes);
    final frame = await codec.getNextFrame();
    expect(frame.image.width, 48);
    expect(frame.image.height, 48);
    frame.image.dispose();
    codec.dispose();
  });

  testWidgets('les aperçus sont regroupés par debounce et mis en cache', (
    tester,
  ) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(360, 700);
    addTearDown(tester.view.reset);

    final session = _CountingSession();
    addTearDown(session.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildTheme(),
        home: Scaffold(
          body: SizedBox(
            width: 320,
            child: ListenableBuilder(
              listenable: session,
              builder: (_, _) => LayersPanel(
                session: session,
                thumbnailDebounce: const Duration(milliseconds: 100),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    await tester.pumpAndSettle();
    expect(
      find.byKey(const ValueKey('layer-thumbnail-image-l-bg')),
      findsOneWidget,
    );
    session.thumbnailCalls = 0;
    session.requested.clear();

    // Plusieurs modifications rapprochées : aucun appel avant la stabilisation.
    for (var i = 0; i < 4; i++) {
      session.setLayerOpacity('l-bg', 0.9 - i * 0.1);
      await tester.pump(const Duration(milliseconds: 40));
    }
    expect(session.thumbnailCalls, 0);
    // L'ancienne vignette reste affichée pendant le debounce.
    expect(
      find.byKey(const ValueKey('layer-thumbnail-image-l-bg')),
      findsOneWidget,
    );

    await tester.pump(const Duration(milliseconds: 110));
    await tester.pump();
    expect(session.thumbnailCalls, 1);
    expect(session.requested, ['l-bg']);
    expect(
      find.byKey(const ValueKey('layer-thumbnail-image-l-bg')),
      findsOneWidget,
    );

    // Changer la sélection ne redemande aucune vignette.
    session.selectLayer('l-bg');
    await tester.pump(const Duration(milliseconds: 120));
    expect(session.thumbnailCalls, 1);
  });

  testWidgets(
    'une révision de contenu ne rafraîchit que les calques dépendant des pixels',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(360, 700);
      addTearDown(tester.view.reset);

      final session = _RevisionSession();
      addTearDown(session.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildTheme(),
          home: Scaffold(
            body: SizedBox(
              width: 320,
              child: ListenableBuilder(
                listenable: session,
                builder: (_, _) => LayersPanel(
                  session: session,
                  thumbnailDebounce: const Duration(milliseconds: 100),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pumpAndSettle();
      session.thumbnailCalls = 0;
      session.requested.clear();

      session.bumpContent();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 120));
      await tester.pump();

      expect(session.thumbnailCalls, greaterThan(0));
      expect(
        session.requested,
        containsAll(<String>['l-bg', 'l-group', 'l-cutout']),
        reason: 'raster, groupes et masques suivent la révision de contenu',
      );
      expect(
        session.requested,
        isNot(contains('l-title')),
        reason: 'un calque texte sans effet garde son modèle inchangé',
      );
      expect(
        session.requested,
        isNot(contains('l-adjust')),
        reason: 'un calque de réglage sans pixels n\'est pas redemandé',
      );
      expect(
        session.requested.toSet().length,
        session.requested.length,
        reason: 'chaque calque n\'est demandé qu\'une fois',
      );
    },
  );
}
