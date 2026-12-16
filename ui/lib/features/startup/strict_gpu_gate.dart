import 'package:flutter/foundation.dart';

import '../../data/zero_copy_surface.dart';
import '../../domain/session.dart';

/// Résultat du contrôle strict GPU + présentation zéro-copie.
@immutable
class StrictGpuReadiness {
  const StrictGpuReadiness({required this.ready, required this.reasons});

  /// Vrai si tous les prérequis sont satisfaits.
  final bool ready;

  /// Raisons stables expliquant un refus (vide si prêt).
  final List<String> reasons;

  /// Résumé lisible des raisons (ou `ok`).
  String get reason => reasons.isEmpty ? 'ok' : reasons.join(', ');
}

/// Évalue si l'application peut démarrer en mode GPU zéro-copie strict.
///
/// Sur Android (`isAndroid == true`), chaque prérequis est obligatoire :
/// backend GPU actif, feature GPU compilée, aucun repli CPU, surface externe
/// supportée, et plugin natif zéro-copie prêt à présenter. Sur les autres
/// plateformes (hôte de test, macOS), le contrôle est neutre et renvoie prêt.
///
/// `zeroCopyHostSupported` permet d'injecter le résultat de
/// `ZeroCopySurfaceHost.isSupported()` ; s'il est nul, seules les capacités
/// déclarées sont contrôlées.
StrictGpuReadiness evaluateStrictGpuReadiness({
  required RendererDiagnostics diagnostics,
  required ZeroCopySurfaceCapabilities zeroCopy,
  required bool isAndroid,
  bool? zeroCopyHostSupported,
}) {
  if (!isAndroid) {
    return const StrictGpuReadiness(ready: true, reasons: <String>[]);
  }

  final reasons = <String>[];
  if (diagnostics.activeBackend != 'gpu') {
    reasons.add('backend=${diagnostics.activeBackend} (gpu requis)');
  }
  if (!diagnostics.gpuFeatureEnabled) {
    reasons.add('feature_gpu_desactivee');
  }
  if (!diagnostics.gpuAvailable) {
    reasons.add('gpu_indisponible');
  }
  if (diagnostics.fallbackActive) {
    final cause = diagnostics.fallbackReason;
    reasons.add(
      cause == null ? 'repli_cpu_actif' : 'repli_cpu_actif ($cause)',
    );
  }
  if (!diagnostics.supportsExternalSurface) {
    reasons.add('surface_externe_non_supportee');
  }
  if (!diagnostics.zeroCopyAvailable) {
    reasons.add('zero_copy_non_disponible_cote_rendu');
  }
  if (!zeroCopy.supported) {
    reasons.add('plugin_zero_copy_non_supporte');
  }
  if (!zeroCopy.textureRegistryAvailable) {
    reasons.add('texture_registry_indisponible');
  }
  if (!zeroCopy.presentationEnabled) {
    reasons.add('presentation_zero_copy_desactivee');
  }
  if (zeroCopyHostSupported == false) {
    reasons.add('canal_zero_copy_indisponible');
  }
  return StrictGpuReadiness(ready: reasons.isEmpty, reasons: reasons);
}

/// Raccourci booléen de [evaluateStrictGpuReadiness].
bool isStrictGpuReady({
  required RendererDiagnostics diagnostics,
  required ZeroCopySurfaceCapabilities zeroCopy,
  required bool isAndroid,
  bool? zeroCopyHostSupported,
}) => evaluateStrictGpuReadiness(
  diagnostics: diagnostics,
  zeroCopy: zeroCopy,
  isAndroid: isAndroid,
  zeroCopyHostSupported: zeroCopyHostSupported,
).ready;

/// Construit un détail de diagnostic lisible pour l'écran de démarrage.
String describeStrictGpuDiagnostics(
  RendererDiagnostics diagnostics, {
  ZeroCopySurfaceCapabilities? zeroCopy,
}) {
  final parts = <String>[
    'backend=${diagnostics.activeBackend}',
    'gpu_feature=${diagnostics.gpuFeatureEnabled}',
    'gpu_available=${diagnostics.gpuAvailable}',
    'fallback=${diagnostics.fallbackActive}',
    if (diagnostics.fallbackReason != null)
      'fallback_reason=${diagnostics.fallbackReason}',
    'surface_externe=${diagnostics.supportsExternalSurface}',
    'zero_copy=${diagnostics.zeroCopyAvailable}',
    if (diagnostics.deviceBackend != null)
      'device=${diagnostics.deviceBackend}',
    if (diagnostics.adapterName != null) 'adapter=${diagnostics.adapterName}',
  ];
  if (zeroCopy != null) {
    parts.addAll(<String>[
      'plugin_supported=${zeroCopy.supported}',
      'texture_registry=${zeroCopy.textureRegistryAvailable}',
      'presentation=${zeroCopy.presentationEnabled}',
      'protocol=${zeroCopy.protocol}',
    ]);
  }
  return parts.join(' · ');
}
