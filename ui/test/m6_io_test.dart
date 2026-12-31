import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/app.dart';
import 'package:pixelity/core/floating_card.dart';
import 'package:pixelity/core/theme.dart';
import 'package:pixelity/core/widgets.dart';

import 'support/mock_session.dart';

import 'package:pixelity/data/platform_io.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/documents/documents_screen.dart';
import 'package:pixelity/features/editor/editor_screen.dart';
import 'package:pixelity/features/editor/export_sheet.dart';
import 'package:material_ui/material_ui.dart';

class _FileCall {
  const _FileCall(this.name, this.bytes, this.mimeType);
  final String name;
  final Uint8List bytes;
  final String mimeType;
}

class _FileWriteCall {
  const _FileWriteCall(this.location, this.bytes);
  final String location;
  final Uint8List bytes;
}

class _FakePlatformIo extends PlatformIo {
  String? storageDir;
  int storageDirCalls = 0;
  PickedDocument? picked;
  int pickCalls = 0;
  String? saveResult = 'content://saved';
  String? savedDisplayName;
  bool writeResult = true;
  bool shareResult = true;
  final List<_FileCall> saves = [];
  final List<String?> saveInitialLocations = [];
  final List<_FileCall> shares = [];
  final List<_FileWriteCall> writes = [];
  final Map<String, Uint8List> files = {};
  final Map<String, String> fileNames = {};
  final List<({String location, String name})> renames = [];
  String? renameResult = 'content://renamed';

  @override
  Future<String?> getStorageDir() async {
    storageDirCalls++;
    return storageDir;
  }

  @override
  Future<PickedDocument?> pickDocument() async {
    pickCalls++;
    return picked;
  }

  @override
  Future<String?> saveDocument({
    required String name,
    required Uint8List bytes,
    required String mimeType,
    String? initialLocation,
  }) async {
    saves.add(_FileCall(name, bytes, mimeType));
    saveInitialLocations.add(initialLocation);
    if (saveResult != null) {
      files[saveResult!] = bytes;
      fileNames[saveResult!] = savedDisplayName ?? name;
    }
    return saveResult;
  }

  @override
  Future<String?> fileNameForLocation(String location) async =>
      fileNames[location];

  @override
  Future<String?> renameLocation({
    required String location,
    required String newName,
  }) async {
    renames.add((location: location, name: newName));
    final bytes = files[location];
    if (bytes == null || renameResult == null) return null;
    final dest = renameResult!;
    files[dest] = bytes;
    fileNames[dest] = newName;
    if (dest != location) {
      files.remove(location);
      fileNames.remove(location);
    }
    return dest;
  }

  @override
  Future<bool> writeLocation({
    required String location,
    required Uint8List bytes,
  }) async {
    writes.add(_FileWriteCall(location, bytes));
    if (!writeResult) return false;
    files[location] = bytes;
    return true;
  }

  @override
  Future<Uint8List?> readLocation(String location) async => files[location];

  @override
  Future<bool> shareDocument({
    required String name,
    required Uint8List bytes,
    required String mimeType,
  }) async {
    shares.add(_FileCall(name, bytes, mimeType));
    return shareResult;
  }
}

class _TrackingSession extends MockSession {
  final List<String> configured = [];
  bool recoverResult = false;
  int recoverCalls = 0;
  int saveNativeCalls = 0;
  int openCalls = 0;
  String? openedName;
  bool openResult = true;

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

  @override
  Future<Uint8List?> saveNativeDocument() async {
    saveNativeCalls++;
    return super.saveNativeDocument();
  }

  bool? lastAllowPsdDestructive;

  @override
  Future<bool> openDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
    bool allowPsdDestructive = true,
  }) async {
    openCalls++;
    openedName = name;
    lastAllowPsdDestructive = allowPsdDestructive;
    if (!openResult) return false;
    return super.openDocumentBytes(
      bytes,
      name: name,
      allowPsdDestructive: allowPsdDestructive,
    );
  }
}

class _ExportSession extends _TrackingSession {
  final List<ExportSettings> exports = [];
  Future<ExportArtifact?> Function(ExportSettings settings)? handler;

  @override
  Future<ExportArtifact?> exportDocumentFile(ExportSettings settings) async {
    exports.add(settings);
    final h = handler;
    if (h != null) return h(settings);
    return super.exportDocumentFile(settings);
  }
}

Future<void> _pumpEditor(WidgetTester tester, PixelitySession session) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(900, 1300);
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: buildTheme(),
      home: EditorScreen(session: session),
    ),
  );
  await tester.pumpAndSettle();
}

Future<void> _pumpEditorOnRoute(
  WidgetTester tester,
  PixelitySession session,
) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(900, 1300);
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: buildTheme(),
      home: Builder(
        builder: (context) => Scaffold(
          body: Center(
            child: TextButton(
              key: const ValueKey('open-test-editor'),
              onPressed: () => Navigator.of(context).push(
                MaterialPageRoute<void>(
                  builder: (_) => EditorScreen(session: session),
                ),
              ),
              child: const Text('Ouvrir éditeur'),
            ),
          ),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const ValueKey('open-test-editor')));
  await tester.pumpAndSettle();
}

Future<void> _openExportSheet(WidgetTester tester) async {
  await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
  await tester.pumpAndSettle();
  await tester.tap(find.text('Exporter le document'));
  await tester.pumpAndSettle();
  expect(find.byType(ExportSheet), findsOneWidget);
  expect(find.byType(FloatingCard), findsOneWidget);
  expect(find.byKey(const ValueKey('export-window')), findsOneWidget);
  expect(find.byType(BottomSheet), findsNothing);
}

Future<void> _selectExportFormat(WidgetTester tester, String id) async {
  await tester.tap(find.byKey(const ValueKey('export-format-select')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(ValueKey('export-format-$id')).last);
  await tester.pumpAndSettle();
}

void main() {
  late _FakePlatformIo fake;

  setUp(() {
    fake = _FakePlatformIo();
    PlatformIo.instance = fake;
  });

  tearDown(() {
    PlatformIo.instance = PlatformIo();
  });

  group('DocumentsScreen — import', () {
    testWidgets('Importer ouvre le document choisi dans l\'éditeur', (
      tester,
    ) async {
      final session = _TrackingSession();
      fake.picked = PickedDocument(
        name: 'photo.png',
        bytes: Uint8List.fromList([1, 2, 3, 4]),
      );
      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Ouvrir'));
      await tester.pumpAndSettle();

      expect(fake.pickCalls, 1);
      expect(session.openCalls, 1);
      expect(session.openedName, 'photo.png');
      expect(session.document?.name, 'photo');
      expect(find.byType(EditorScreen), findsOneWidget);
      expect(find.textContaining('photo.png importé'), findsOneWidget);
    });

    testWidgets('un projet ouvert se rouvre depuis Récents avec son contenu', (
      tester,
    ) async {
      final session = _TrackingSession();
      fake.picked = PickedDocument(
        name: 'MonProjet.pixelity',
        bytes: Uint8List.fromList([0x50, 0x4B, 0x03, 0x04]),
        location: 'content://documents/MonProjet.pixelity',
      );
      fake.fileNames['content://documents/MonProjet.pixelity'] =
          'Mon Projet.pixelity';
      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Ouvrir'));
      await tester.pumpAndSettle();
      expect(find.byType(EditorScreen), findsOneWidget);
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      await tester.pumpAndSettle();

      // Retour à l'accueil : le projet enregistré propose d'enregistrer les
      // dernières modifications puis affiche la confirmation sur l'accueil.
      await tester.tap(find.byKey(const ValueKey('editor-back-button')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('unsaved-document-dialog')),
        findsOneWidget,
      );
      expect(find.text('Supprimer le projet'), findsNothing);
      expect(find.text('Quitter sans enregistrer'), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('unsaved-save')));
      await tester.pumpAndSettle();
      expect(session.saveNativeCalls, 1);
      expect(fake.writes, hasLength(1));
      expect(find.byType(DocumentsScreen), findsOneWidget);
      expect(find.text('Document enregistré'), findsOneWidget);
      expect(find.text('Mon Projet'), findsWidgets);

      // Créer un autre projet réel puis revenir au vrai projet.
      session.createDocument(
        const NewDocumentSpec(name: 'Autre Projet', width: 640, height: 480),
      );
      await tester.pumpAndSettle();
      expect(find.byType(DocumentsScreen), findsOneWidget);

      await tester.tap(
        find.byKey(const ValueKey('documents-recent-Autre Projet')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(EditorScreen), findsOneWidget);
      expect(session.document?.name, 'Autre Projet');
      await tester.tap(find.byKey(const ValueKey('editor-back-button')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('unsaved-document-dialog')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const ValueKey('unsaved-discard')));
      await tester.pumpAndSettle();
      expect(find.byType(DocumentsScreen), findsOneWidget);

      await tester.tap(
        find.byKey(const ValueKey('documents-recent-Mon Projet')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(EditorScreen), findsOneWidget);
      expect(session.document?.name, 'Mon Projet');
      expect(
        session.layers.any((layer) => layer.kind == LayerKind.vector),
        isTrue,
        reason: 'le calque ajouté au vrai projet doit être restauré',
      );
    });

    testWidgets('annuler l\'import ne modifie rien', (tester) async {
      final session = _TrackingSession();
      fake.picked = null;
      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Ouvrir'));
      await tester.pumpAndSettle();

      expect(fake.pickCalls, 1);
      expect(session.openCalls, 0);
      expect(session.document?.name, 'Painted Hills');
      expect(find.byType(DocumentsScreen), findsOneWidget);
      expect(find.byType(EditorScreen), findsNothing);
    });

    testWidgets(
      'importer un PSD demande confirmation sans réafficher le même rapport',
      (tester) async {
        final session = _TrackingSession()
          ..mockPsdImportReport = const PsdImportReport(
            fileName: 'affiche.psd',
            version: 1,
            width: 64,
            height: 48,
            bitDepth: 8,
            colorMode: 3,
            layersRead: 2,
            groupsRead: 1,
            compositeUsed: false,
            issues: [
              PsdImportIssue(
                feature: 'texte',
                layerName: 'Titre',
                action: 'converted_destructive',
                message: '« Titre » : calque texte PSD conservé en raster si des pixels existent ; édition texte perdue.',
                severity: 'warning',
              ),
            ],
            policy: 'visual',
            destructiveAllowed: false,
            sourceIntact: true,
          );
        fake.picked = PickedDocument(
          name: 'affiche.psd',
          bytes: Uint8List.fromList([0x38, 0x42, 0x50, 0x53]),
        );
        await tester.pumpWidget(PixelityApp(session: session));
        await tester.pumpAndSettle();

        await tester.tap(find.text('Ouvrir'));
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey('psd-import-confirm-dialog')),
          findsOneWidget,
        );
        expect(session.openCalls, 0);

        await tester.tap(find.byKey(const ValueKey('psd-import-cancel')));
        await tester.pumpAndSettle();
        expect(session.openCalls, 0);
        expect(find.byType(DocumentsScreen), findsOneWidget);

        await tester.tap(find.text('Ouvrir'));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const ValueKey('psd-import-confirm')));
        await tester.pumpAndSettle();
        expect(session.openCalls, 1);
        expect(session.lastAllowPsdDestructive, isTrue);
        expect(
          find.byKey(const ValueKey('psd-import-report-dialog')),
          findsNothing,
          reason: 'les avertissements déjà confirmés ne sont pas réaffichés',
        );
        expect(find.byType(EditorScreen), findsOneWidget);
      },
    );

    testWidgets(
      'importer un PSD sans confirmation affiche le rapport une seule fois',
      (tester) async {
        final session = _TrackingSession()
          ..mockPsdImportReport = const PsdImportReport(
            fileName: 'affiche.psd',
            version: 1,
            width: 64,
            height: 48,
            bitDepth: 8,
            colorMode: 3,
            layersRead: 2,
            groupsRead: 1,
            compositeUsed: false,
            issues: [
              PsdImportIssue(
                feature: 'calque',
                layerName: 'Fond',
                action: 'preserved',
                message: 'Calque « Fond » importé en pixel.',
                severity: 'info',
              ),
            ],
            policy: 'visual',
            destructiveAllowed: false,
            sourceIntact: true,
          );
        fake.picked = PickedDocument(
          name: 'affiche.psd',
          bytes: Uint8List.fromList([0x38, 0x42, 0x50, 0x53]),
        );
        await tester.pumpWidget(PixelityApp(session: session));
        await tester.pumpAndSettle();

        await tester.tap(find.text('Ouvrir'));
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey('psd-import-confirm-dialog')),
          findsNothing,
        );
        expect(
          find.byKey(const ValueKey('psd-import-report-dialog')),
          findsOneWidget,
        );
        await tester.tap(find.byKey(const ValueKey('psd-import-report-close')));
        await tester.pumpAndSettle();
        expect(find.byType(EditorScreen), findsOneWidget);
      },
    );

    testWidgets('un import refusé affiche une erreur', (tester) async {
      final session = _TrackingSession()..openResult = false;
      fake.picked = PickedDocument(
        name: 'corrompu.imgn',
        bytes: Uint8List.fromList([0]),
      );
      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Ouvrir'));
      await tester.pumpAndSettle();

      expect(session.openCalls, 1);
      expect(find.byType(EditorScreen), findsNothing);
      expect(
        find.textContaining('Impossible d\'ouvrir corrompu.imgn'),
        findsOneWidget,
      );
    });
  });

  group('Éditeur — enregistrement natif', () {
    testWidgets(
      'le menu Plus enregistre le document .pixelity via PlatformIo',
      (tester) async {
        final session = _TrackingSession();
        await _pumpEditor(tester, session);

        await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Enregistrer'));
        await tester.pumpAndSettle();

        expect(session.saveNativeCalls, 1);
        expect(fake.saves, hasLength(1));
        final call = fake.saves.single;
        expect(call.name, 'Painted Hills.pixelity');
        expect(call.mimeType, 'application/x-pixelity');
        expect(call.bytes, isNotEmpty);
        expect(fake.saveInitialLocations.single, isNull);
        expect(find.text('Document enregistré'), findsOneWidget);
      },
    );

    testWidgets('annuler l\'enregistrement affiche un toast', (tester) async {
      final session = _TrackingSession();
      fake.saveResult = null;
      await _pumpEditor(tester, session);

      await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Enregistrer'));
      await tester.pumpAndSettle();

      expect(fake.saves, hasLength(1));
      expect(find.text('Enregistrement annulé'), findsOneWidget);
    });

    testWidgets('le panneau Plus expose Enregistrer sans action Partager', (
      tester,
    ) async {
      final session = _TrackingSession();
      await _pumpEditor(tester, session);

      await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
      await tester.pumpAndSettle();
      expect(find.text('Enregistrer'), findsOneWidget);
      expect(find.text('Enregistrer sous'), findsOneWidget);
      expect(find.text('Exporter le document'), findsOneWidget);
      expect(find.text('Partager (PNG)'), findsNothing);

      await tester.tap(find.text('Enregistrer'));
      await tester.pumpAndSettle();
      expect(fake.saves, hasLength(1));
      expect(fake.saves.single.name, 'Painted Hills.pixelity');
    });

    testWidgets(
      'Enregistrer sous est désactivé pour un temporaire puis Enregistrer réécrit sans sélecteur',
      (tester) async {
        final session = _TrackingSession();
        await _pumpEditor(tester, session);

        await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
        await tester.pumpAndSettle();
        expect(
          tester
              .widget<ActionRow>(find.byKey(const ValueKey('more-save-as')))
              .enabled,
          isFalse,
        );
        await tester.tap(find.byKey(const ValueKey('more-save')));
        await tester.pumpAndSettle();
        expect(fake.saves, hasLength(1));
        expect(session.document?.fileLocation, 'content://saved');
        expect(session.document?.temporary, isFalse);

        await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
        await tester.pumpAndSettle();
        expect(
          tester
              .widget<ActionRow>(find.byKey(const ValueKey('more-save-as')))
              .enabled,
          isTrue,
        );
        await tester.tap(find.byKey(const ValueKey('more-save')));
        await tester.pumpAndSettle();
        expect(fake.saves, hasLength(1));
        expect(fake.writes, hasLength(1));
        expect(fake.writes.single.location, 'content://saved');

        fake.saveResult = 'content://saved-as';
        await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const ValueKey('more-save-as')));
        await tester.pumpAndSettle();
        expect(fake.saves, hasLength(2));
        expect(fake.saves.last.name, 'Painted Hills.pixelity');
        expect(fake.saveInitialLocations.last, 'content://saved');
        expect(fake.writes, hasLength(1));
        expect(session.document?.fileLocation, 'content://saved-as');
      },
    );

    testWidgets('le nom du projet suit exactement le nom du fichier', (
      tester,
    ) async {
      final session = _TrackingSession();
      session.createDocument(
        const NewDocumentSpec(name: 'Mon Projet', width: 64, height: 64),
      );
      await _pumpEditor(tester, session);
      fake.saveResult = 'content://documents/mon_projet_final';
      fake.savedDisplayName = 'mon_projet_final.pixelity';

      await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('more-save')));
      await tester.pumpAndSettle();

      expect(fake.saves.single.name, 'Mon Projet.pixelity');
      expect(session.document?.name, 'mon_projet_final');
      expect(session.recents.first.name, 'mon_projet_final');
      expect(
        session.document?.fileLocation,
        'content://documents/mon_projet_final',
      );
      expect(fake.writes, hasLength(1));
      expect(
        String.fromCharCodes(fake.writes.single.bytes),
        contains('mon_projet_final'),
      );
    });

    testWidgets(
      'Renommer met à jour le nom du projet et celui du fichier enregistré',
      (tester) async {
        final session = _TrackingSession();
        await _pumpEditor(tester, session);
        await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const ValueKey('more-save')));
        await tester.pumpAndSettle();
        expect(session.document?.fileLocation, 'content://saved');

        await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const ValueKey('more-rename')));
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey('rename-document-dialog')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('rename-document-window')),
          findsOneWidget,
        );
        expect(find.byType(FloatingCard), findsOneWidget);
        expect(find.byType(AlertDialog), findsNothing);
        await tester.enterText(
          find.byKey(const ValueKey('rename-document-field')),
          'Nouveau_Nom',
        );
        await tester.tap(find.byKey(const ValueKey('rename-document-apply')));
        await tester.pumpAndSettle();

        expect(fake.renames, hasLength(1));
        expect(fake.renames.single.location, 'content://saved');
        expect(fake.renames.single.name, 'Nouveau_Nom.pixelity');
        expect(session.document?.name, 'Nouveau_Nom');
        expect(session.document?.fileLocation, 'content://renamed');
        expect(session.recents.first.name, 'Nouveau_Nom');
        expect(session.recents.first.location, 'content://renamed');
        expect(
          String.fromCharCodes(fake.files['content://renamed']!),
          contains('Nouveau_Nom'),
        );
      },
    );

    testWidgets(
      'retour d\'un projet temporaire propose Enregistrer ou Supprimer',
      (tester) async {
        final session = _TrackingSession();
        session.createDocument(
          const NewDocumentSpec(name: 'Brouillon', width: 64, height: 64),
        );
        await _pumpEditor(tester, session);

        await tester.tap(find.byKey(const ValueKey('editor-back-button')));
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey('unsaved-document-dialog')),
          findsOneWidget,
        );
        await tester.tap(find.byKey(const ValueKey('unsaved-cancel')));
        await tester.pumpAndSettle();
        expect(session.document?.name, 'Brouillon');

        await tester.tap(find.byKey(const ValueKey('editor-back-button')));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const ValueKey('unsaved-save')));
        await tester.pumpAndSettle();
        expect(fake.saves, hasLength(1));
        expect(session.document?.fileLocation, 'content://saved');
        expect(session.document?.temporary, isFalse);
      },
    );

    testWidgets(
      'retour d\'un projet enregistré : Annuler, Quitter sans enregistrer, Enregistrer',
      (tester) async {
        final session = _TrackingSession();
        session.createDocument(
          const NewDocumentSpec(
            name: 'Projet enregistré',
            width: 64,
            height: 64,
          ),
        );
        await session.setDocumentLocation('content://saved');
        session.selectLayer('l-bg');
        session.setLayerOpacity('l-bg', 0.5);
        await _pumpEditor(tester, session);

        await tester.tap(find.byKey(const ValueKey('editor-back-button')));
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey('unsaved-document-dialog')),
          findsOneWidget,
        );
        expect(find.text('Quitter le projet'), findsOneWidget);
        expect(find.text('Quitter sans enregistrer'), findsOneWidget);
        expect(find.text('Enregistrer'), findsOneWidget);
        expect(find.text('Supprimer le projet'), findsNothing);

        await tester.tap(find.byKey(const ValueKey('unsaved-cancel')));
        await tester.pumpAndSettle();
        expect(session.document?.name, 'Projet enregistré');
        expect(find.byType(EditorScreen), findsOneWidget);

        await tester.tap(find.byKey(const ValueKey('editor-back-button')));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const ValueKey('unsaved-discard')));
        await tester.pumpAndSettle();
        expect(session.document, isNull);
        expect(
          session.recents.any((recent) => recent.name == 'Projet enregistré'),
          isTrue,
          reason: 'le fichier enregistré et son récent ne sont pas supprimés',
        );
      },
    );

    testWidgets(
      'retour d\'un projet enregistré : Enregistrer écrit les dernières modifications',
      (tester) async {
        final session = _TrackingSession();
        session.createDocument(
          const NewDocumentSpec(
            name: 'Projet enregistré',
            width: 64,
            height: 64,
          ),
        );
        await session.setDocumentLocation('content://saved');
        session.selectLayer('l-bg');
        session.setLayerOpacity('l-bg', 0.5);
        fake.files['content://saved'] = Uint8List.fromList([1, 2, 3]);
        await _pumpEditorOnRoute(tester, session);

        await tester.tap(find.byKey(const ValueKey('editor-back-button')));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const ValueKey('unsaved-save')));
        await tester.pumpAndSettle();

        expect(session.saveNativeCalls, 1);
        expect(fake.saves, isEmpty, reason: 'réécriture sans sélecteur');
        expect(fake.writes, hasLength(1));
        expect(fake.writes.single.location, 'content://saved');
        expect(session.document?.dirty, isFalse);
        expect(find.byKey(const ValueKey('open-test-editor')), findsOneWidget);
        expect(find.text('Document enregistré'), findsOneWidget);
      },
    );

    testWidgets(
      'supprimer un projet temporaire au retour le retire des récents',
      (tester) async {
        final session = _TrackingSession();
        session.createDocument(
          const NewDocumentSpec(name: 'À supprimer', width: 64, height: 64),
        );
        await _pumpEditor(tester, session);
        await tester.tap(find.byKey(const ValueKey('editor-back-button')));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const ValueKey('unsaved-discard')));
        await tester.pumpAndSettle();
        expect(session.document, isNull);
        expect(
          session.recents.any((recent) => recent.name == 'À supprimer'),
          isFalse,
        );
      },
    );
  });

  group('Feuille d\'export réelle', () {
    testWidgets('la fenêtre flottante d\'export se ferme avec sa croix', (
      tester,
    ) async {
      final session = _ExportSession();
      await _pumpEditor(tester, session);
      await _openExportSheet(tester);

      await tester.tap(find.byKey(const ValueKey('export-window-close')));
      await tester.pumpAndSettle();

      expect(find.byType(ExportSheet), findsNothing);
      expect(find.byKey(const ValueKey('export-window')), findsNothing);
    });

    testWidgets(
      'Enregistrer sur l\'appareil en PNG appelle PlatformIo.saveDocument',
      (tester) async {
        final session = _ExportSession();
        await _pumpEditor(tester, session);
        await _openExportSheet(tester);

        await tester.tap(find.byKey(const ValueKey('export-submit')));
        await tester.pumpAndSettle();

        expect(session.exports, hasLength(1));
        expect(session.exports.single.format, 'png');
        expect(fake.saves, hasLength(1));
        final call = fake.saves.single;
        expect(call.name, 'Painted Hills.png');
        expect(call.mimeType, 'image/png');
        expect(call.bytes, isNotEmpty);
        expect(find.text('Document enregistré'), findsOneWidget);
      },
    );

    testWidgets('choisir JPEG puis Partager transmet le bon nom et mime', (
      tester,
    ) async {
      final session = _ExportSession();
      await _pumpEditor(tester, session);
      await _openExportSheet(tester);

      await _selectExportFormat(tester, 'jpeg');
      await tester.tap(find.byKey(const ValueKey('export-destination-share')));
      await tester.pumpAndSettle();
      expect(session.exports, isEmpty);
      await tester.tap(find.byKey(const ValueKey('export-submit')));
      await tester.pumpAndSettle();

      expect(session.exports, hasLength(1));
      expect(session.exports.single.format, 'jpeg');
      expect(fake.shares, hasLength(1));
      final call = fake.shares.single;
      expect(call.name, 'Painted Hills.jpg');
      expect(call.mimeType, 'image/jpeg');
      expect(call.bytes, isNotEmpty);
      expect(find.textContaining('partagé'), findsOneWidget);
    });

    testWidgets(
      'le bouton principal Exporter ouvre le sélecteur d\'emplacement système',
      (tester) async {
        final session = _ExportSession();
        await _pumpEditor(tester, session);
        await _openExportSheet(tester);

        await tester.tap(find.byKey(const ValueKey('export-submit')));
        await tester.pumpAndSettle();

        expect(session.exports, hasLength(1));
        expect(fake.saves, hasLength(1));
        final call = fake.saves.single;
        expect(call.name, 'Painted Hills.png');
        expect(call.mimeType, 'image/png');
        expect(call.bytes, isNotEmpty);
        expect(find.byType(ExportSheet), findsNothing);
        expect(find.text('Document enregistré'), findsOneWidget);
      },
    );

    testWidgets(
      'le sélecteur Appareil / Partage / Presse-papier pilote le bouton Exporter',
      (tester) async {
        final session = _ExportSession();
        await _pumpEditor(tester, session);
        await _openExportSheet(tester);

        expect(
          find.byKey(const ValueKey('export-destination-switch')),
          findsOneWidget,
        );
        expect(find.text('Appareil'), findsOneWidget);
        expect(find.text('Partage'), findsOneWidget);
        expect(find.text('Presse-papier'), findsOneWidget);
        expect(find.byKey(const ValueKey('export-save-device')), findsNothing);
        expect(find.byKey(const ValueKey('export-share')), findsNothing);
        expect(find.byKey(const ValueKey('export-copy')), findsNothing);
        expect(find.text('Destination'), findsNothing);

        await tester.tap(
          find.byKey(const ValueKey('export-destination-clipboard')),
        );
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const ValueKey('export-submit')));
        await tester.pumpAndSettle();

        expect(session.exports, isEmpty);
        expect(fake.saves, isEmpty);
        expect(fake.shares, isEmpty);
        expect(
          find.text(
            'La copie d\'image dans le presse-papiers n\'est pas prise en charge dans cette version.',
          ),
          findsOneWidget,
        );
        expect(find.byType(ExportSheet), findsOneWidget);
      },
    );

    testWidgets(
      'Format et profil sont des menus, dimensions en champs liés proportionnels',
      (tester) async {
        final session = _ExportSession();
        await _pumpEditor(tester, session);
        await _openExportSheet(tester);

        expect(
          find.descendant(
            of: find.byType(ExportSheet),
            matching: find.byType(ChoiceChip),
          ),
          findsNothing,
        );
        expect(
          find.byKey(const ValueKey('export-format-select')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('export-profile-select')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('export-preset-select')),
          findsNothing,
        );
        expect(find.text('Préréglage de taille'), findsNothing);
        expect(find.text('Échelle'), findsNothing);

        final widthField = find.byKey(const ValueKey('export-width-field'));
        final heightField = find.byKey(const ValueKey('export-height-field'));
        expect(widthField, findsOneWidget);
        expect(heightField, findsOneWidget);
        expect(tester.widget<TextField>(widthField).controller?.text, '5472');
        expect(tester.widget<TextField>(heightField).controller?.text, '2736');

        await tester.enterText(widthField, '1920');
        await tester.pump();
        expect(tester.widget<TextField>(heightField).controller?.text, '960');

        await tester.enterText(heightField, '540');
        await tester.pump();
        expect(tester.widget<TextField>(widthField).controller?.text, '1080');

        await tester.tap(find.byKey(const ValueKey('export-profile-select')));
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(const ValueKey('export-profile-Display P3')).last,
        );
        await tester.pumpAndSettle();

        await tester.tap(find.byKey(const ValueKey('export-submit')));
        await tester.pumpAndSettle();
        expect(session.exports, hasLength(1));
        expect(session.exports.single.profile, 'Display P3');
        expect(session.exports.single.scale, closeTo(1080 / 5472, 1e-9));
      },
    );

    testWidgets(
      'un format expérimental (PDF) affiche une erreur et n\'appelle pas PlatformIo',
      (tester) async {
        final session = _ExportSession();
        await _pumpEditor(tester, session);
        await _openExportSheet(tester);

        await _selectExportFormat(tester, 'pdf');
        expect(
          find.byKey(const ValueKey('export-experimental-warning')),
          findsOneWidget,
        );

        await tester.tap(find.byKey(const ValueKey('export-submit')));
        await tester.pumpAndSettle();

        expect(session.exports, isEmpty);
        expect(fake.saves, isEmpty);
        expect(find.byType(ExportSheet), findsOneWidget);
        final error = find.byKey(const ValueKey('export-error'));
        expect(error, findsOneWidget);
        expect(
          find.descendant(
            of: error,
            matching: find.textContaining('non pris en charge'),
          ),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'PSD affiche la mention de compatibilité et les avertissements d\'export',
      (tester) async {
        final session = _ExportSession()
          ..handler = (_) async => ExportArtifact(
            bytes: Uint8List.fromList([0x38, 0x42, 0x50, 0x53]),
            fileName: 'Doc.psd',
            mimeType: 'image/vnd.adobe.photoshop',
            message:
                'Export — Doc.psd (8 px de large, PSD, 1 avertissement(s))',
            width: 8,
            height: 8,
            warnings: const [
              '« Titre » : calque texte aplati en proxy raster (texte).',
            ],
          );
        await _pumpEditor(tester, session);
        await _openExportSheet(tester);

        await _selectExportFormat(tester, 'psd');
        expect(
          find.byKey(const ValueKey('export-psd-compatibility-warning')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('export-experimental-warning')),
          findsNothing,
        );

        await tester.tap(find.byKey(const ValueKey('export-submit')));
        await tester.pumpAndSettle();

        expect(session.exports, hasLength(1));
        expect(session.exports.single.format, 'psd');
        expect(fake.saves, hasLength(1));
        expect(fake.saves.single.name, 'Doc.psd');
        expect(find.byKey(const ValueKey('export-warnings')), findsOneWidget);
        expect(
          find.text('« Titre » : calque texte aplati en proxy raster (texte).'),
          findsOneWidget,
        );
        expect(find.byType(ExportSheet), findsOneWidget);
      },
    );

    testWidgets('un artefact nul affiche une erreur sans fermer la feuille', (
      tester,
    ) async {
      final session = _ExportSession()..handler = (_) async => null;
      await _pumpEditor(tester, session);
      await _openExportSheet(tester);

      await tester.tap(find.byKey(const ValueKey('export-submit')));
      await tester.pumpAndSettle();

      expect(session.exports, hasLength(1));
      expect(find.byType(ExportSheet), findsOneWidget);
      expect(find.byKey(const ValueKey('export-error')), findsOneWidget);
      expect(fake.saves, isEmpty);
      expect(fake.shares, isEmpty);
    });
  });

  group('Éditeur — import de fichier dans le document', () {
    Future<void> openAddLayerMenu(WidgetTester tester) async {
      if (find.byKey(const ValueKey('layers-bottom-body')).evaluate().isEmpty) {
        await tester.tap(
          find.byKey(const ValueKey('layers-bottom-tab-layers')),
        );
        await tester.pumpAndSettle();
      }
      await tester.tap(find.byKey(const ValueKey('layers-bottom-add')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const ValueKey('add-layer-type-dialog')),
        findsOneWidget,
      );
      expect(
        find.byKey(const ValueKey('add-layer-type-divider')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const ValueKey('add-layer-type-import')));
      await tester.pumpAndSettle();
    }

    testWidgets(
      'importe une image en calque pixel et un SVG en calque vecteur',
      (tester) async {
        final session = MockSession();
        addTearDown(session.dispose);
        session.selectTool('layerSelect');
        await _pumpEditor(tester, session);
        final initialCount = session.layers.length;

        fake.picked = PickedDocument(
          name: 'photo.png',
          bytes: Uint8List.fromList([
            0x89,
            0x50,
            0x4E,
            0x47,
            0x0D,
            0x0A,
            0x1A,
            0x0A,
          ]),
        );
        await openAddLayerMenu(tester);
        expect(fake.pickCalls, 1);
        expect(session.layers.length, initialCount + 1);
        expect(session.layers.first.kind, LayerKind.raster);
        expect(session.layers.first.name, 'photo');
        expect(find.textContaining('photo.png importé'), findsOneWidget);
        // Laisse le toast d'import se retirer avant le second appui sur « + ».
        await tester.pump(const Duration(seconds: 4));
        await tester.pumpAndSettle();

        fake.picked = PickedDocument(
          name: 'logo.svg',
          bytes: Uint8List.fromList(
            '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32">'
                    '<rect width="32" height="32" fill="#ff0000"/></svg>'
                .codeUnits,
          ),
        );
        await openAddLayerMenu(tester);
        expect(fake.pickCalls, 2);
        expect(session.layers.length, initialCount + 2);
        expect(session.layers.first.kind, LayerKind.vector);
        expect(session.layers.first.name, 'logo');
        expect(session.layers.first.vector, isNotNull);
        expect(find.textContaining('logo.svg importé'), findsOneWidget);
      },
    );

    testWidgets(
      'un format non pris en charge affiche un message sans ajouter de calque',
      (tester) async {
        final session = MockSession();
        addTearDown(session.dispose);
        session.selectTool('layerSelect');
        await _pumpEditor(tester, session);
        final initialCount = session.layers.length;
        fake.picked = PickedDocument(
          name: 'notes.txt',
          bytes: Uint8List.fromList('bonjour'.codeUnits),
        );

        await openAddLayerMenu(tester);

        expect(fake.pickCalls, 1);
        expect(session.layers.length, initialCount);
        expect(
          find.textContaining('Impossible d\'importer notes.txt'),
          findsOneWidget,
        );
      },
    );

    testWidgets('annuler le sélecteur ne modifie pas les calques', (
      tester,
    ) async {
      final session = MockSession();
      addTearDown(session.dispose);
      session.selectTool('layerSelect');
      await _pumpEditor(tester, session);
      final initialCount = session.layers.length;
      fake.picked = null;

      await openAddLayerMenu(tester);

      expect(fake.pickCalls, 1);
      expect(session.layers.length, initialCount);
    });
  });

  group('Démarrage et autosave', () {
    testWidgets('configure le stockage et reprend sans bannière', (
      tester,
    ) async {
      fake.storageDir = '/data/autosave';
      final session = _TrackingSession()..recoverResult = true;

      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();

      expect(fake.storageDirCalls, 1);
      expect(session.configured, ['/data/autosave']);
      expect(session.recoverCalls, 1);
      expect(find.text('Session récupérée'), findsNothing);
      expect(find.byKey(const ValueKey('recovered-banner')), findsNothing);
    });

    testWidgets(
      'sans répertoire de stockage, ne configure pas et n\'affiche rien',
      (tester) async {
        fake.storageDir = null;
        final session = _TrackingSession()..recoverResult = true;

        await tester.pumpWidget(PixelityApp(session: session));
        await tester.pumpAndSettle();

        expect(fake.storageDirCalls, 1);
        expect(session.configured, isEmpty);
        expect(session.recoverCalls, 0);
        expect(find.text('Session récupérée'), findsNothing);
      },
    );

    testWidgets('sans reprise, aucun changement visible', (tester) async {
      fake.storageDir = '/data/autosave';
      final session = _TrackingSession()..recoverResult = false;

      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();

      expect(session.configured, ['/data/autosave']);
      expect(session.recoverCalls, 1);
      expect(find.text('Session récupérée'), findsNothing);
    });
  });
}
