import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/app.dart';
import 'package:pixelity/data/bootstrap.dart';
import '../test/support/mock_session.dart';
import 'package:pixelity/data/platform_io.dart';
import 'package:pixelity/features/documents/documents_screen.dart';
import 'package:pixelity/features/editor/canvas_view.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/export_sheet.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';

/// Test d'intégration Android M9 (démarrage, documents, E/S, rotation, WAL,
/// gestes). Exécutable sur émulateur/appareil via :
///
///   cd ui
///   flutter test integration_test/m9_android_test.dart -d SERIAL
///
/// Les parcours UI déterministes utilisent `MockSession` et un double de
/// `PlatformIo` pour ne dépendre ni du sélecteur SAF ni de la feuille de
/// partage système. Le premier test démarre en revanche la vraie session
/// (`createAppSession`) et vérifie le canal natif `getStorageDir`.
void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  late _RecordingPlatformIo fake;

  setUp(() {
    fake = _RecordingPlatformIo();
    PlatformIo.instance = fake;
  });

  tearDown(() {
    PlatformIo.instance = PlatformIo();
  });

  testWidgets('démarrage réel (cœur Rust ou repli) et stockage natif', (
    tester,
  ) async {
    // Le vrai canal Android n'est pas remplacé par le double de test.
    PlatformIo.instance = PlatformIo();

    if (Platform.isAndroid) {
      final dir = await PlatformIo.instance.getStorageDir();
      expect(dir, isNotNull);
      expect(dir, isNotEmpty);
    }

    final session = await createAppSession();
    addTearDown(session.dispose);

    await tester.pumpWidget(PixelityApp(session: session));
    await tester.pumpAndSettle();

    expect(tester.takeException(), isNull);
    expect(find.byType(DocumentsScreen), findsOneWidget);
    expect(find.text('Récents'), findsOneWidget);
    expect(find.text('Nouveau document'), findsOneWidget);
  });

  testWidgets(
    'création, ouverture, sauvegarde, partage et export de documents',
    (tester) async {
      _useSurface(tester, const Size(900, 700));
      final session = MockSession();
      addTearDown(session.dispose);

      // Import via le canal documentaire (double déterministe).
      fake.picked = PickedDocument(
        name: 'import-m9.png',
        bytes: Uint8List.fromList([1, 2, 3, 4]),
      );
      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();
      expect(find.byType(DocumentsScreen), findsOneWidget);

      await tester.tap(find.text('Importer'));
      await tester.pumpAndSettle();
      expect(find.byType(EditorScreen), findsOneWidget);
      expect(session.document?.name, 'import-m9');
      expect(find.textContaining('import-m9.png importé'), findsOneWidget);

      // Retour à l'accueil puis création d'un document.
      await tester.tap(find.byKey(const ValueKey('editor-back-button')));
      await tester.pumpAndSettle();
      expect(find.byType(DocumentsScreen), findsOneWidget);

      await tester.tap(find.text('Nouveau document'));
      await tester.pumpAndSettle();
      await tester.enterText(find.byType(TextField).first, 'Soak M9');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.text('Créer le document'));
      await tester.tap(find.text('Créer le document'));
      await tester.pumpAndSettle();

      expect(find.byType(EditorScreen), findsOneWidget);
      expect(session.document?.name, 'Soak M9');
      expect(session.layers, isNotEmpty);

      // Enregistrement natif .pixelity.
      await tester.tap(find.byKey(const ValueKey('editor-more-button')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Enregistrer (.pixelity)'));
      await tester.pumpAndSettle();
      expect(fake.saves, hasLength(1));
      expect(fake.saves.single.name, 'Soak M9.pixelity');
      expect(fake.saves.single.mimeType, 'application/x-pixelity');
      expect(fake.saves.single.bytes, isNotEmpty);
      expect(find.text('Document enregistré'), findsOneWidget);

      // Partage rapide PNG.
      await tester.tap(find.byKey(const ValueKey('editor-more-button')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Partager (PNG)'));
      await tester.pumpAndSettle();
      expect(fake.shares, hasLength(1));
      expect(fake.shares.single.name, 'Soak M9.png');
      expect(fake.shares.single.mimeType, 'image/png');
      expect(fake.shares.single.bytes, isNotEmpty);
      expect(find.textContaining('partagé'), findsOneWidget);

      // Export via la feuille dédiée (JPEG puis enregistrement).
      await tester.tap(find.byKey(const ValueKey('editor-more-button')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Exporter le document'));
      await tester.pumpAndSettle();
      expect(find.byType(ExportSheet), findsOneWidget);

      await tester.tap(find.text('JPEG'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('export-save-device')));
      await tester.pumpAndSettle();
      expect(fake.saves, hasLength(2));
      expect(fake.saves.last.name, 'Soak M9.jpg');
      expect(fake.saves.last.mimeType, 'image/jpeg');
      expect(fake.saves.last.bytes, isNotEmpty);
      expect(find.byType(ExportSheet), findsNothing);
    },
  );

  testWidgets('gestes clés, rotation portrait/paysage et historique', (
    tester,
  ) async {
    _useSurface(tester, const Size(430, 900));
    final session = _GestureSession();
    addTearDown(session.dispose);

    await tester.pumpWidget(PixelityApp(session: session));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Nouveau document'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField).first, 'Gestes M9');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.text('Créer le document'));
    await tester.tap(find.text('Créer le document'));
    await tester.pumpAndSettle();
    expect(find.byType(EditorScreen), findsOneWidget);

    final canvas = find.byType(CanvasPane);
    final center = tester.getCenter(canvas);

    // Main : glissement (pan) sans commande d'outil.
    await tester.tap(find.byKey(const ValueKey('rail-tool-hand')));
    await tester.pumpAndSettle();
    await tester.dragFrom(center, const Offset(50, 30));
    await tester.pump(const Duration(milliseconds: 300));
    expect(session.strokeCalls, isEmpty);

    // Pincement à deux doigts : le zoom affiché change.
    final zoomBefore = _zoomLabel(tester);
    final first = await tester.startGesture(
      center + const Offset(-18, 0),
      pointer: 1,
    );
    final second = await tester.startGesture(
      center + const Offset(18, 0),
      pointer: 2,
    );
    await first.moveBy(const Offset(-36, 0));
    await second.moveBy(const Offset(36, 0));
    await tester.pump();
    await first.up();
    await second.up();
    await tester.pumpAndSettle();
    final zoomAfter = _zoomLabel(tester);
    expect(zoomAfter, isNot(equals(zoomBefore)));

    // Pinceau : ouverture puis fermeture du volet, puis trait tactile.
    await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'brush');
    await tester.tap(find.byKey(const ValueKey('rail-tool-brush')));
    await tester.pumpAndSettle();
    expect(session.activeToolId, 'brush');

    await tester.dragFrom(center, const Offset(70, 35));
    await tester.pump(const Duration(milliseconds: 300));
    expect(session.strokeCalls.first, startsWith('begin:'));
    expect(session.strokeCalls.any((c) => c.startsWith('update:')), isTrue);
    expect(session.strokeCalls.last, 'end');

    // Outil Disposition : action de transformation puis annulation.
    await tester.tap(find.byKey(const ValueKey('rail-tool-arrange')));
    await tester.pumpAndSettle();
    final historyBefore = session.history.length;
    final flip = find.byKey(
      const ValueKey('control-action-tool:arrange-flipH'),
    );
    expect(flip, findsOneWidget);
    await tester.tap(flip);
    await tester.pumpAndSettle();
    expect(session.history.length, historyBefore + 1);
    expect(session.canUndo, isTrue);
    await tester.tap(find.byKey(const ValueKey('editor-undo-button')));
    await tester.pumpAndSettle();
    expect(session.canRedo, isTrue);
    expect(tester.takeException(), isNull);

    // Rotation simulée portrait → paysage → portrait.
    _useSurface(tester, const Size(900, 430));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.byType(EditorScreen), findsOneWidget);
    expect(find.byKey(const ValueKey('editor-undo-pill')), findsOneWidget);
    expect(find.byKey(const ValueKey('editor-left-rail')), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('editor-more-button')));
    await tester.pumpAndSettle();
    expect(find.text('Exporter le document'), findsOneWidget);
    expect(tester.takeException(), isNull);

    _useSurface(tester, const Size(430, 900));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.byType(EditorScreen), findsOneWidget);
  });

  testWidgets(
    'reprise WAL : stockage configuré et bannière de session récupérée',
    (tester) async {
      _useSurface(tester, const Size(430, 900));
      fake.storageDir = '/data/user/0/fr.dynatech.pixelity/files/autosave';
      final session = _TrackingSession()..recoverResult = true;
      addTearDown(session.dispose);

      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();

      expect(tester.takeException(), isNull);
      expect(session.configured, [fake.storageDir]);
      expect(session.recoverCalls, 1);
      expect(find.byKey(const ValueKey('recovered-banner')), findsOneWidget);
      expect(find.text('Session récupérée'), findsOneWidget);
      expect(
        find.textContaining('restauré depuis l\'autosave locale'),
        findsOneWidget,
      );

      // Le document demeure ouvrable après la reprise.
      session.openRecent(session.recents.first);
      await tester.pumpWidget(
        MaterialApp(
          debugShowCheckedModeBanner: false,
          home: EditorScreen(session: session),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.byType(EditorScreen), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );
}

void _useSurface(WidgetTester tester, Size size) {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = size;
  addTearDown(tester.view.reset);
}

String _zoomLabel(WidgetTester tester) {
  final chip = find.byKey(const ValueKey('editor-zoom-chip'));
  final text = find.descendant(of: chip, matching: find.textContaining('%'));
  expect(text, findsOneWidget);
  return tester.widget<Text>(text).data ?? '';
}

class _FileCall {
  const _FileCall(this.name, this.bytes, this.mimeType);

  final String name;
  final Uint8List bytes;
  final String mimeType;
}

class _RecordingPlatformIo extends PlatformIo {
  String? storageDir;
  PickedDocument? picked;
  final List<_FileCall> saves = [];
  final List<_FileCall> shares = [];

  @override
  Future<String?> getStorageDir() async => storageDir;

  @override
  Future<PickedDocument?> pickDocument() async => picked;

  @override
  Future<String?> saveDocument({
    required String name,
    required Uint8List bytes,
    required String mimeType,
  }) async {
    saves.add(_FileCall(name, bytes, mimeType));
    return name;
  }

  @override
  Future<bool> shareDocument({
    required String name,
    required Uint8List bytes,
    required String mimeType,
  }) async {
    shares.add(_FileCall(name, bytes, mimeType));
    return true;
  }
}

class _TrackingSession extends MockSession {
  final List<String> configured = [];
  bool recoverResult = false;
  int recoverCalls = 0;

  @override
  Future<void> configureStorage(String directory) async {
    configured.add(directory);
    await super.configureStorage(directory);
  }

  @override
  Future<bool> recoverAutosave() async {
    recoverCalls++;
    return recoverResult;
  }
}

/// Session qui active le chemin gestuel M4/M6 (trait, pan, pincement) et
/// enregistre les commandes de pinceau reçues par le canevas.
class _GestureSession extends MockSession {
  final List<String> strokeCalls = [];

  @override
  bool get usesRustCore => true;

  @override
  void beginStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) =>
      strokeCalls.add('begin:${x.toStringAsFixed(1)},${y.toStringAsFixed(1)}');

  @override
  void updateStroke({
    required double x,
    required double y,
    double pressure = 1,
    double tiltX = 0,
    double tiltY = 0,
  }) =>
      strokeCalls.add('update:${x.toStringAsFixed(1)},${y.toStringAsFixed(1)}');

  @override
  void endStroke() => strokeCalls.add('end');

  @override
  void cancelStroke() => strokeCalls.add('cancel');
}
