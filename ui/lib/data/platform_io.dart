import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// Document choisi par l'utilisateur via le sélecteur natif.
class PickedDocument {
  const PickedDocument({
    required this.name,
    required this.bytes,
    this.location,
  });

  final String name;
  final Uint8List bytes;

  /// URI SAF (ou chemin) du fichier sélectionné dans le système.
  final String? location;
}

/// Pont vers les entrées/sorties natives Android (M6).
///
/// Le canal `fr.dynatech.pixelity/io` est implémenté côté Kotlin. Sur les
/// plateformes et dans les tests sans canal, chaque méthode échoue proprement
/// (valeur nulle / `false`) pour que l'interface ne plante jamais.
class PlatformIo {
  PlatformIo();

  /// Instance remplaçable par un double dans les tests.
  static PlatformIo instance = PlatformIo();

  static const MethodChannel _channel = MethodChannel(
    'fr.dynatech.pixelity/io',
  );

  /// Répertoire local d'autosave (`filesDir/autosave`), nul si indisponible.
  Future<String?> getStorageDir() async {
    try {
      final dir = await _channel.invokeMethod<String>('getStorageDir');
      if (dir == null || dir.isEmpty) return null;
      return dir;
    } on MissingPluginException catch (error) {
      debugPrint('PlatformIo.getStorageDir indisponible : $error');
      return null;
    } on PlatformException catch (error) {
      debugPrint('PlatformIo.getStorageDir échoué : ${error.message}');
      return null;
    }
  }

  /// Ouvre le sélecteur natif ; nul si l'utilisateur annule ou sans canal.
  Future<PickedDocument?> pickDocument() async {
    try {
      final raw = await _channel.invokeMethod<Object?>('pickDocument');
      if (raw is! Map) return null;
      final name = raw['name'];
      final rawBytes = raw['bytes'];
      if (name is! String || name.isEmpty || rawBytes == null) return null;
      final Uint8List bytes;
      if (rawBytes is Uint8List) {
        bytes = rawBytes;
      } else if (rawBytes is List) {
        bytes = Uint8List.fromList(rawBytes.cast<int>());
      } else {
        return null;
      }
      final location = raw['location'];
      return PickedDocument(
        name: name,
        bytes: bytes,
        location: location is String && location.isNotEmpty ? location : null,
      );
    } on MissingPluginException catch (error) {
      debugPrint('PlatformIo.pickDocument indisponible : $error');
      return null;
    } on PlatformException catch (error) {
      debugPrint('PlatformIo.pickDocument échoué : ${error.message}');
      return null;
    }
  }

  /// Enregistre un fichier sur l'appareil via le sélecteur système ; renvoie
  /// son URI/emplacement ou nul si l'utilisateur annule ou si le stockage
  /// est indisponible.
  Future<String?> saveDocument({
    required String name,
    required Uint8List bytes,
    required String mimeType,
    String? initialLocation,
  }) async {
    try {
      return await _channel.invokeMethod<String>('saveDocument', {
        'name': name,
        'bytes': bytes,
        'mimeType': mimeType,
        'initialLocation': ?initialLocation,
      });
    } on MissingPluginException catch (error) {
      debugPrint('PlatformIo.saveDocument indisponible : $error');
      return null;
    } on PlatformException catch (error) {
      debugPrint('PlatformIo.saveDocument échoué : ${error.message}');
      return null;
    }
  }

  /// Réécrit directement un fichier déjà associé à un emplacement système.
  Future<bool> writeLocation({
    required String location,
    required Uint8List bytes,
  }) async {
    try {
      final written = await _channel.invokeMethod<bool>('writeDocument', {
        'location': location,
        'bytes': bytes,
      });
      return written ?? false;
    } on MissingPluginException catch (error) {
      debugPrint('PlatformIo.writeLocation indisponible : $error');
      return false;
    } on PlatformException catch (error) {
      debugPrint('PlatformIo.writeLocation échoué : ${error.message}');
      return false;
    }
  }

  /// Renomme un fichier système et retourne son nouvel emplacement, ou nul
  /// en cas d'échec / fournisseur non compatible.
  Future<String?> renameLocation({
    required String location,
    required String newName,
  }) async {
    try {
      return await _channel.invokeMethod<String>('renameDocumentLocation', {
        'location': location,
        'name': newName,
      });
    } on MissingPluginException catch (error) {
      debugPrint('PlatformIo.renameLocation indisponible : $error');
      return null;
    } on PlatformException catch (error) {
      debugPrint('PlatformIo.renameLocation échoué : ${error.message}');
      return null;
    }
  }

  /// Retourne le nom de fichier affiché pour un emplacement système.
  Future<String?> fileNameForLocation(String location) async {
    try {
      return await _channel.invokeMethod<String>('fileNameForLocation', {
        'location': location,
      });
    } on MissingPluginException catch (error) {
      debugPrint('PlatformIo.fileNameForLocation indisponible : $error');
      return null;
    } on PlatformException catch (error) {
      debugPrint('PlatformIo.fileNameForLocation échoué : ${error.message}');
      return null;
    }
  }

  /// Relit un fichier depuis son emplacement système (URI SAF ou chemin).
  Future<Uint8List?> readLocation(String location) async {
    try {
      final raw = await _channel.invokeMethod<Object?>('readDocument', {
        'location': location,
      });
      if (raw is Uint8List) return raw;
      if (raw is List) return Uint8List.fromList(raw.cast<int>());
      return null;
    } on MissingPluginException catch (error) {
      debugPrint('PlatformIo.readLocation indisponible : $error');
      return null;
    } on PlatformException catch (error) {
      debugPrint('PlatformIo.readLocation échoué : ${error.message}');
      return null;
    }
  }

  /// Partage un fichier via la feuille de partage système.
  Future<bool> shareDocument({
    required String name,
    required Uint8List bytes,
    required String mimeType,
  }) async {
    try {
      final shared = await _channel.invokeMethod<bool>('shareDocument', {
        'name': name,
        'bytes': bytes,
        'mimeType': mimeType,
      });
      return shared ?? false;
    } on MissingPluginException catch (error) {
      debugPrint('PlatformIo.shareDocument indisponible : $error');
      return false;
    } on PlatformException catch (error) {
      debugPrint('PlatformIo.shareDocument échoué : ${error.message}');
      return false;
    }
  }
}
