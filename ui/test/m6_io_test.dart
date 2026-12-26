import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/app.dart';
import 'package:pixelity/core/theme.dart';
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
  bool writeResult = true;
  bool shareResult = true;
  final List<_FileCall> saves = [];
  final List<_FileCall> shares = [];
  final List<_FileWriteCall> writes = [];
  final Map<String, Uint8List> files = {};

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
  }) async {
    saves.add(_FileCall(name, bytes, mimeType));
    if (saveResult != null) files[saveResult!] = bytes;
    return saveResult;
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

Future<void> _openExportSheet(WidgetTester tester) async {
  await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
  await tester.pumpAndSettle();
  await tester.tap(find.text('Exporter le document'));
  await tester.pumpAndSettle();
  expect(find.byType(ExportSheet), findsOneWidget);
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
      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Ouvrir'));
      await tester.pumpAndSettle();
      expect(find.byType(EditorScreen), findsOneWidget);
      session.addLayer(kind: LayerKind.vector, name: 'Vecteur');
      await tester.pumpAndSettle();

      // Retour à l'accueil : le projet apparaît dans Récents.
      await tester.tap(find.byKey(const ValueKey('editor-back-button')));
      await tester.pumpAndSettle();
      expect(find.byType(DocumentsScreen), findsOneWidget);
      expect(find.text('MonProjet'), findsWidgets);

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
        find.byKey(const ValueKey('documents-recent-MonProjet')),
      );
      await tester.pumpAndSettle();
      expect(find.byType(EditorScreen), findsOneWidget);
      expect(session.document?.name, 'MonProjet');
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
      'importer un PSD demande confirmation et affiche le rapport d\'import',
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
                message:
                    '« Titre » : calque texte PSD conservé en raster si des pixels existent ; édition texte perdue.',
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
          findsOneWidget,
        );
        expect(find.textContaining('calque texte PSD'), findsOneWidget);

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
    testWidgets('le menu Plus enregistre le document .pixelity via PlatformIo', (
      tester,
    ) async {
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
      expect(find.text('Document enregistré'), findsOneWidget);
    });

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

    testWidgets('le panneau Plus expose Enregistrer et Partager', (
      tester,
    ) async {
      final session = _TrackingSession();
      await _pumpEditor(tester, session);

      await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
      await tester.pumpAndSettle();
      expect(find.text('Enregistrer'), findsOneWidget);
      expect(find.text('Enregistrer sous'), findsOneWidget);
      expect(find.text('Partager (PNG)'), findsOneWidget);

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
              .widget<OutlinedButton>(
                find.byKey(const ValueKey('more-save-as')),
              )
              .onPressed,
          isNull,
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
              .widget<OutlinedButton>(
                find.byKey(const ValueKey('more-save-as')),
              )
              .onPressed,
          isNotNull,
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
        expect(fake.writes, hasLength(1));
        expect(session.document?.fileLocation, 'content://saved-as');
      },
    );

    testWidgets(
      'retour d\'un projet temporaire propose Enregistrer ou Supprimer',
      (tester) async {
        final session = _TrackingSession();
        session.createDocument(
          const NewDocumentSpec(
            name: 'Brouillon',
            width: 64,
            height: 64,
          ),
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
      'supprimer un projet temporaire au retour le retire des récents',
      (tester) async {
        final session = _TrackingSession();
        session.createDocument(
          const NewDocumentSpec(
            name: 'À supprimer',
            width: 64,
            height: 64,
          ),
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

    testWidgets('le raccourci Partager exporte en PNG puis partage', (
      tester,
    ) async {
      final session = _ExportSession();
      await _pumpEditor(tester, session);

      await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Partager (PNG)'));
      await tester.pumpAndSettle();

      expect(session.exports, hasLength(1));
      expect(session.exports.single.format, 'png');
      expect(fake.shares, hasLength(1));
      final call = fake.shares.single;
      expect(call.name, 'Painted Hills.png');
      expect(call.mimeType, 'image/png');
      expect(call.bytes, isNotEmpty);
      expect(find.textContaining('partagé'), findsOneWidget);
    });
  });

  group('Feuille d\'export réelle', () {
    testWidgets(
      'Enregistrer sur l\'appareil en PNG appelle PlatformIo.saveDocument',
      (tester) async {
        final session = _ExportSession();
        await _pumpEditor(tester, session);
        await _openExportSheet(tester);

        await tester.tap(find.byKey(const ValueKey('export-save-device')));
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

      await tester.tap(find.text('JPEG'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('export-share')));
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
      'un format expérimental (PDF) affiche une erreur et n\'appelle pas PlatformIo',
      (tester) async {
        final session = _ExportSession();
        await _pumpEditor(tester, session);
        await _openExportSheet(tester);

        await tester.tap(find.text('PDF'));
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey('export-experimental-warning')),
          findsOneWidget,
        );

        await tester.tap(find.byKey(const ValueKey('export-save-device')));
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
            message: 'Export — Doc.psd (8 px de large, PSD, 1 avertissement(s))',
            width: 8,
            height: 8,
            warnings: const [
              '« Titre » : calque texte aplati en proxy raster (texte).',
            ],
          );
        await _pumpEditor(tester, session);
        await _openExportSheet(tester);

        await tester.tap(find.text('PSD'));
        await tester.pumpAndSettle();
        expect(
          find.byKey(const ValueKey('export-psd-compatibility-warning')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey('export-experimental-warning')),
          findsNothing,
        );

        await tester.tap(find.byKey(const ValueKey('export-save-device')));
        await tester.pumpAndSettle();

        expect(session.exports, hasLength(1));
        expect(session.exports.single.format, 'psd');
        expect(fake.saves, hasLength(1));
        expect(fake.saves.single.name, 'Doc.psd');
        expect(
          find.byKey(const ValueKey('export-warnings')),
          findsOneWidget,
        );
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
    testWidgets('configure le stockage et affiche la bannière de reprise', (
      tester,
    ) async {
      fake.storageDir = '/data/autosave';
      final session = _TrackingSession()..recoverResult = true;

      await tester.pumpWidget(PixelityApp(session: session));
      await tester.pumpAndSettle();

      expect(fake.storageDirCalls, 1);
      expect(session.configured, ['/data/autosave']);
      expect(session.recoverCalls, 1);
      expect(find.text('Session récupérée'), findsOneWidget);
      final banner = find.byKey(const ValueKey('recovered-banner'));
      expect(banner, findsOneWidget);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('documents-recents-panel')),
          matching: banner,
        ),
        findsOneWidget,
      );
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
