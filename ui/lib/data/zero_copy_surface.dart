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

  /// Enregistre une surface à la taille demandée ; `null` si indisponible.
  Future<ZeroCopySurfaceDescriptor?> createSurface({
    required int width,
    required int height,
  });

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
