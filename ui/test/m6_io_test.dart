import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/app.dart';
import 'package:imagin/core/theme.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/data/platform_io.dart';
import 'package:imagin/domain/session.dart';
import 'package:imagin/features/documents/documents_screen.dart';
import 'package:imagin/features/editor/editor_screen.dart';
import 'package:imagin/features/editor/export_sheet.dart';
import 'package:material_ui/material_ui.dart';

class _FileCall {
  const _FileCall(this.name, this.bytes, this.mimeType);
  final String name;
  final Uint8List bytes;
  final String mimeType;
}

class _FakePlatformIo extends PlatformIo {
  String? storageDir;
  int storageDirCalls = 0;
  PickedDocument? picked;
  int pickCalls = 0;
  String? saveResult = 'saved';
  bool shareResult = true;
  final List<_FileCall> saves = [];
  final List<_FileCall> shares = [];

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
    return saveResult;
  }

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

  @override
  Future<bool> openDocumentBytes(
    Uint8List bytes, {
    String name = 'document',
  }) async {
    openCalls++;
    openedName = name;
    if (!openResult) return false;
    return super.openDocumentBytes(bytes, name: name);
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

Future<void> _pumpEditor(WidgetTester tester, ImaginSession session) async {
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
      await tester.pumpWidget(ImaginApp(session: session));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Importer'));
      await tester.pumpAndSettle();

      expect(fake.pickCalls, 1);
      expect(session.openCalls, 1);
      expect(session.openedName, 'photo.png');
      expect(session.document?.name, 'photo');
      expect(find.byType(EditorScreen), findsOneWidget);
      expect(find.textContaining('photo.png importé'), findsOneWidget);
    });

    testWidgets('annuler l\'import ne modifie rien', (tester) async {
      final session = _TrackingSession();
      fake.picked = null;
      await tester.pumpWidget(ImaginApp(session: session));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Importer'));
      await tester.pumpAndSettle();

      expect(fake.pickCalls, 1);
      expect(session.openCalls, 0);
      expect(session.document?.name, 'Painted Hills');
      expect(find.byType(DocumentsScreen), findsOneWidget);
      expect(find.byType(EditorScreen), findsNothing);
    });

    testWidgets('un import refusé affiche une erreur', (tester) async {
      final session = _TrackingSession()..openResult = false;
      fake.picked = PickedDocument(
        name: 'corrompu.imgn',
        bytes: Uint8List.fromList([0]),
      );
      await tester.pumpWidget(ImaginApp(session: session));
      await tester.pumpAndSettle();

      await tester.tap(find.text('Importer'));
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
    testWidgets('le menu Plus enregistre le document .imgn via PlatformIo', (
      tester,
    ) async {
      final session = _TrackingSession();
      await _pumpEditor(tester, session);

      await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Enregistrer (.imgn)'));
      await tester.pumpAndSettle();

      expect(session.saveNativeCalls, 1);
      expect(fake.saves, hasLength(1));
      final call = fake.saves.single;
      expect(call.name, 'Painted Hills.imgn');
      expect(call.mimeType, 'application/octet-stream');
      expect(call.bytes, isNotEmpty);
      expect(find.text('Document enregistré'), findsOneWidget);
    });

    testWidgets('annuler l\'enregistrement affiche un toast', (tester) async {
      final session = _TrackingSession();
      fake.saveResult = null;
      await _pumpEditor(tester, session);

      await tester.tap(find.byKey(const ValueKey('editor-document-pill')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Enregistrer (.imgn)'));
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
      expect(find.text('Enregistrer (.imgn)'), findsOneWidget);
      expect(find.text('Partager (PNG)'), findsOneWidget);

      await tester.tap(find.text('Enregistrer (.imgn)'));
      await tester.pumpAndSettle();
      expect(fake.saves, hasLength(1));
      expect(fake.saves.single.name, 'Painted Hills.imgn');
    });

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
      'le bouton principal exporte réellement et renvoie le message',
      (tester) async {
        final session = _ExportSession();
        await _pumpEditor(tester, session);
        await _openExportSheet(tester);

        await tester.tap(find.byKey(const ValueKey('export-submit')));
        await tester.pumpAndSettle();

        expect(session.exports, hasLength(1));
        expect(find.byType(ExportSheet), findsNothing);
        expect(
          find.textContaining('Export — Painted Hills.png'),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'un format expérimental (PSD) affiche une erreur et n\'appelle pas PlatformIo',
      (tester) async {
        final session = _ExportSession();
        await _pumpEditor(tester, session);
        await _openExportSheet(tester);

        await tester.tap(find.text('PSD'));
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

  group('Démarrage et autosave', () {
    testWidgets('configure le stockage et affiche la bannière de reprise', (
      tester,
    ) async {
      fake.storageDir = '/data/autosave';
      final session = _TrackingSession()..recoverResult = true;

      await tester.pumpWidget(ImaginApp(session: session));
      await tester.pumpAndSettle();

      expect(fake.storageDirCalls, 1);
      expect(session.configured, ['/data/autosave']);
      expect(session.recoverCalls, 1);
      expect(find.text('Session récupérée'), findsOneWidget);
      expect(find.byKey(const ValueKey('recovered-banner')), findsOneWidget);
    });

    testWidgets(
      'sans répertoire de stockage, ne configure pas et n\'affiche rien',
      (tester) async {
        fake.storageDir = null;
        final session = _TrackingSession()..recoverResult = true;

        await tester.pumpWidget(ImaginApp(session: session));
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

      await tester.pumpWidget(ImaginApp(session: session));
      await tester.pumpAndSettle();

      expect(session.configured, ['/data/autosave']);
      expect(session.recoverCalls, 1);
      expect(find.text('Session récupérée'), findsNothing);
    });
  });
}
