import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// Descripteur d'une surface Android enregistrée pour le chemin zéro-copie
/// (M9). Miroir Dart de `imagin_app::ports::ExternalSurfaceDescriptor`.
class ZeroCopySurfaceDescriptor {
  const ZeroCopySurfaceDescriptor({
    required this.textureId,
    required this.width,
    required this.height,
    required this.kind,
    required this.vulkanExternalMemory,
  });

  /// Identifiant Flutter (`TextureRegistry`).
  final int textureId;

  /// Largeur en pixels.
  final int width;

  /// Hauteur en pixels.
  final int height;

  /// `surface_texture`, `image_reader` ou `hardware_buffer`.
  final String kind;

  /// Import Vulkan externe déclaré disponible.
  final bool vulkanExternalMemory;
}

/// Capacités déclarées par le plugin natif zéro-copie.
class ZeroCopySurfaceCapabilities {
  const ZeroCopySurfaceCapabilities({
    this.supported = false,
    this.textureRegistryAvailable = false,
    this.presentationEnabled = false,
    this.vulkanExternalMemory = false,
    this.protocol = 'zero_copy_protocol_v1',
  });

  /// Le chemin zéro-copie est actif et présentable.
  final bool supported;

  /// Le `TextureRegistry` Flutter est disponible côté plugin.
  final bool textureRegistryAvailable;

  /// L'activation a été demandée explicitement (essai encadré).
  final bool presentationEnabled;

  /// Import Vulkan externe déclaré disponible (reste faux tant que le hook
  /// NDK/Vulkan n'est pas validé sur appareil).
  final bool vulkanExternalMemory;

  /// Version du protocole du canal.
  final String protocol;

  bool get isEmpty =>
      !supported &&
      !textureRegistryAvailable &&
      !presentationEnabled &&
      !vulkanExternalMemory;
}

/// Port Dart du chemin zéro-copie (Android : `SurfaceTexture`/`ImageReader`
/// via `TextureRegistry`, import Vulkan externe wgpu).
///
/// L'implémentation complète côté Rust (`ZeroCopySurface` dans
/// `imagin_app::ports`) et JNI/NDK n'est pas branchée sur hôte : le canevas
/// continue d'utiliser les frames CPU/Flutter. Ce port isole le squelette et
/// permet un double de test ou un repli propre.
abstract class ZeroCopySurfaceHost {
  /// Vrai si la plateforme expose le canal natif zéro-copie.
  Future<bool> isSupported();

  /// Diagnostic du protocole natif ; capacités vides sans canal.
  Future<ZeroCopySurfaceCapabilities> capabilities() async =>
      const ZeroCopySurfaceCapabilities();

  /// Enregistre une surface à la taille demandée ; `null` si indisponible.
  Future<ZeroCopySurfaceDescriptor?> createSurface({
    required int width,
    required int height,
  });

  /// Redimensionne une surface existante (rotation, changement de taille).
  Future<void> resize(
    int textureId, {
    required int width,
    required int height,
  }) async {}

  /// Demande la trame Flutter suivante pour la texture.
  Future<void> present(int textureId);

  /// Libère la texture et sa surface.
  Future<void> release(int textureId);
}

/// Implémentation adossée au canal Android `com.jufpv.imagin/zero_copy`
/// ([ZeroCopyTexturePlugin]). Sans canal (hôte, tests, plateformes non
/// supportées), chaque méthode échoue proprement sans exception.
class PlatformZeroCopySurface implements ZeroCopySurfaceHost {
  PlatformZeroCopySurface();

  /// Instance remplaçable par un double dans les tests.
  static PlatformZeroCopySurface instance = PlatformZeroCopySurface();

  static const MethodChannel _channel = MethodChannel(
    'com.jufpv.imagin/zero_copy',
  );

  @override
  Future<bool> isSupported() async {
    try {
      final supported = await _channel.invokeMethod<bool>('isSupported');
      return supported ?? false;
    } on MissingPluginException catch (error) {
      debugPrint('ZeroCopySurface.isSupported indisponible : $error');
      return false;
    } on PlatformException catch (error) {
      debugPrint('ZeroCopySurface.isSupported échoué : ${error.message}');
      return false;
    }
  }

  @override
  Future<ZeroCopySurfaceCapabilities> capabilities() async {
    try {
      final raw = await _channel.invokeMethod<Object?>('capabilities');
      if (raw is! Map) return const ZeroCopySurfaceCapabilities();
      return ZeroCopySurfaceCapabilities(
        supported: raw['supported'] == true,
        textureRegistryAvailable: raw['textureRegistryAvailable'] == true,
        presentationEnabled: raw['presentationEnabled'] == true,
        vulkanExternalMemory: raw['vulkanExternalMemory'] == true,
        protocol:
            raw['protocol'] is String
                ? raw['protocol'] as String
                : 'zero_copy_protocol_v1',
      );
    } on MissingPluginException {
      return const ZeroCopySurfaceCapabilities();
    } on PlatformException catch (error) {
      debugPrint('ZeroCopySurface.capabilities échoué : ${error.message}');
      return const ZeroCopySurfaceCapabilities();
    }
  }

  @override
  Future<ZeroCopySurfaceDescriptor?> createSurface({
    required int width,
    required int height,
  }) async {
    try {
      final raw = await _channel.invokeMethod<Object?>('createSurface', {
        'width': width,
        'height': height,
      });
      if (raw is! Map) return null;
      final textureId = raw['textureId'];
      final kind = raw['kind'];
      if (textureId is! int || kind is! String) return null;
      final w = raw['width'] is int ? raw['width'] as int : width;
      final h = raw['height'] is int ? raw['height'] as int : height;
      return ZeroCopySurfaceDescriptor(
        textureId: textureId,
        width: w,
        height: h,
        kind: kind,
        vulkanExternalMemory: raw['vulkanExternalMemory'] == true,
      );
    } on MissingPluginException catch (error) {
      debugPrint('ZeroCopySurface.createSurface indisponible : $error');
      return null;
    } on PlatformException catch (error) {
      debugPrint('ZeroCopySurface.createSurface échoué : ${error.message}');
      return null;
    }
  }

  @override
  Future<void> resize(
    int textureId, {
    required int width,
    required int height,
  }) async {
    try {
      await _channel.invokeMethod<Object?>('resize', {
        'textureId': textureId,
        'width': width,
        'height': height,
      });
    } on MissingPluginException catch (error) {
      debugPrint('ZeroCopySurface.resize indisponible : $error');
    } on PlatformException catch (error) {
      debugPrint('ZeroCopySurface.resize échoué : ${error.message}');
    }
  }

  @override
  Future<void> present(int textureId) async {
    try {
      await _channel.invokeMethod<Object?>('present', {
        'textureId': textureId,
      });
    } on MissingPluginException catch (error) {
      debugPrint('ZeroCopySurface.present indisponible : $error');
    } on PlatformException catch (error) {
      debugPrint('ZeroCopySurface.present échoué : ${error.message}');
    }
  }

  @override
  Future<void> release(int textureId) async {
    try {
      await _channel.invokeMethod<Object?>('releaseSurface', {
        'textureId': textureId,
      });
    } on MissingPluginException catch (error) {
      debugPrint('ZeroCopySurface.release indisponible : $error');
    } on PlatformException catch (error) {
      debugPrint('ZeroCopySurface.release échoué : ${error.message}');
    }
  }
}
