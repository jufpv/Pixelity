import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// Document choisi par l'utilisateur via le sélecteur natif.
class PickedDocument {
  const PickedDocument({required this.name, required this.bytes});

  final String name;
  final Uint8List bytes;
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

  static const MethodChannel _channel = MethodChannel('fr.dynatech.pixelity/io');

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
      return PickedDocument(name: name, bytes: bytes);
    } on MissingPluginException catch (error) {
      debugPrint('PlatformIo.pickDocument indisponible : $error');
      return null;
    } on PlatformException catch (error) {
      debugPrint('PlatformIo.pickDocument échoué : ${error.message}');
      return null;
    }
  }

  /// Enregistre un fichier sur l'appareil ; renvoie son nom/URI ou nul si
  /// l'utilisateur annule ou si le stockage est indisponible.
  Future<String?> saveDocument({
    required String name,
    required Uint8List bytes,
    required String mimeType,
  }) async {
    try {
      return await _channel.invokeMethod<String>('saveDocument', {
        'name': name,
        'bytes': bytes,
        'mimeType': mimeType,
      });
    } on MissingPluginException catch (error) {
      debugPrint('PlatformIo.saveDocument indisponible : $error');
      return null;
    } on PlatformException catch (error) {
      debugPrint('PlatformIo.saveDocument échoué : ${error.message}');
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
