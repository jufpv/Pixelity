import 'dart:io' show Platform;

import 'package:material_ui/material_ui.dart';

import '../domain/session.dart';
import '../features/startup/startup_failure_session.dart';
import '../features/startup/strict_gpu_gate.dart';
import '../src/rust/api.dart' as rust;
import '../src/rust/frb_generated.dart';
import 'ffi_session.dart';
import 'zero_copy_surface.dart';

/// Message principal de l'écran bloquant lorsque le strict GPU/zéro-copie
/// n'est pas disponible sur Android.
const String kStrictGpuStartupMessage =
    'Pixelity nécessite un GPU Vulkan et la présentation zéro-copie sur cet '
    'appareil.';

/// Ouvre la session de l'application.
///
/// Sur Android, le démarrage est **strict** : la session Rust doit exposer un
/// renderer GPU actif sans repli CPU et le plugin natif zéro-copie doit être
/// prêt à présenter. Toute défaillance renvoie une session inerte portant un
/// [StartupFailure] affiché comme écran bloquant — jamais de repli sur
/// `MockSession` ni de viewport CPU/readback.
///
/// Sur les autres plateformes (hôte de test, macOS), un échec du pont Rust
/// produit également une session d'échec explicite : il n'existe plus de
/// session locale de repli dans le code de production.
Future<PixelitySession> createAppSession() async {
  final strictGpu = Platform.isAndroid;
  try {
    await RustLib.init();
    final version = rust.apiVersion();
    if (version != '0.7.0') {
      throw StateError('Contrat FFI incompatible : $version');
    }
    debugPrint('Cœur Rust actif — contrat $version');
    final session = await FfiSession.create();
    final renderer = session.rendererDiagnostics;
    debugPrint(
      'PIXELITY_RENDERER=${renderer.preference} '
      'backend=${renderer.activeBackend} '
      'gpu_feature=${renderer.gpuFeatureEnabled} '
      'gpu_attempted=${renderer.gpuAttempted} '
      'fallback=${renderer.fallbackActive} '
      'reason=${renderer.fallbackReason ?? '-'} '
      'adapter=${renderer.adapterName ?? '-'} '
      'device=${renderer.deviceBackend ?? '-'} '
      'zero_copy=${renderer.zeroCopyAvailable} '
      '(${renderer.summary})',
    );
    if (strictGpu) {
      final host = PlatformZeroCopySurface.instance;
      final capabilities = await host.capabilities();
      final hostSupported = await host.isSupported();
      final readiness = evaluateStrictGpuReadiness(
        diagnostics: renderer,
        zeroCopy: capabilities,
        isAndroid: true,
        zeroCopyHostSupported: hostSupported,
      );
      if (!readiness.ready) {
        final detail = <String>[
          'Échec du contrôle strict : ${readiness.reason}',
          describeStrictGpuDiagnostics(renderer, zeroCopy: capabilities),
          'zero_copy_host_supported=$hostSupported',
        ].join('\n');
        debugPrint('PIXELITY_STRICT_GPU_REFUSED $detail');
        session.dispose();
        return _strictStartupFailure(reason: readiness.reason, detail: detail);
      }
      debugPrint(
        'PIXELITY_STRICT_GPU_OK '
        'backend=${renderer.activeBackend} '
        'device=${renderer.deviceBackend ?? '-'} '
        'adapter=${renderer.adapterName ?? '-'} '
        'zero_copy_protocol=${capabilities.protocol}',
      );
    }
    return session;
  } catch (error, stackTrace) {
    if (strictGpu) {
      debugPrint('Démarrage strict GPU/zéro-copie impossible : $error');
      debugPrintStack(stackTrace: stackTrace);
      return _strictStartupFailure(
        reason: 'initialisation_impossible',
        detail: '$error',
      );
    }
    debugPrint('Pont Rust indisponible : $error');
    debugPrintStack(stackTrace: stackTrace);
    return StartupFailureSession(
      StartupFailure(
        title: 'Démarrage impossible',
        message:
            'Le moteur Pixelity (cœur Rust) n\'a pas pu être chargé. '
            'Vérifiez l\'installation de l\'application puis réessayez.',
        reason: 'moteur_indisponible',
        detail: '$error',
      ),
    );
  }
}

PixelitySession _strictStartupFailure({
  required String reason,
  required String detail,
}) => StartupFailureSession(
  StartupFailure(
    title: 'Démarrage impossible',
    message: kStrictGpuStartupMessage,
    reason: reason,
    detail: detail,
  ),
);
