import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:pixelity/app.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/data/zero_copy_surface.dart';
import 'package:pixelity/domain/session.dart';
import 'package:pixelity/features/documents/documents_screen.dart';
import 'package:pixelity/features/startup/startup_error_screen.dart';
import 'package:pixelity/features/startup/startup_failure_session.dart';
import 'package:pixelity/features/startup/strict_gpu_gate.dart';

const _readyDiagnostics = RendererDiagnostics(
  activeBackend: 'gpu',
  preference: 'auto',
  gpuFeatureEnabled: true,
  gpuPlatformSupported: true,
  gpuAvailable: true,
  gpuAttempted: true,
  fallbackActive: false,
  deviceBackend: 'vulkan',
  adapterName: 'Mock Vulkan',
  supportsExternalSurface: true,
  zeroCopyAvailable: true,
);

const _readyZeroCopy = ZeroCopySurfaceCapabilities(
  supported: true,
  textureRegistryAvailable: true,
  presentationEnabled: true,
  vulkanExternalMemory: false,
  protocol: 'zero_copy_protocol_v1',
);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('mode strict GPU/zéro-copie — contrôle de capacités', () {
    test('hôte non Android : toujours prêt (MockSession/tests préservés)', () {
      final readiness = evaluateStrictGpuReadiness(
        diagnostics: const RendererDiagnostics(),
        zeroCopy: const ZeroCopySurfaceCapabilities(),
        isAndroid: false,
      );
      expect(readiness.ready, isTrue);
      expect(readiness.reasons, isEmpty);
      expect(
        isStrictGpuReady(
          diagnostics: const RendererDiagnostics(),
          zeroCopy: const ZeroCopySurfaceCapabilities(),
          isAndroid: false,
        ),
        isTrue,
      );
    });

    test('Android avec GPU actif et zéro-copie prête : prêt', () {
      final readiness = evaluateStrictGpuReadiness(
        diagnostics: _readyDiagnostics,
        zeroCopy: _readyZeroCopy,
        isAndroid: true,
        zeroCopyHostSupported: true,
      );
      expect(readiness.ready, isTrue);
      expect(readiness.reason, 'ok');
    });

    test('Android avec repli CPU : refusé avec raison explicite', () {
      const diagnostics = RendererDiagnostics(
        activeBackend: 'cpu',
        preference: 'auto',
        gpuFeatureEnabled: true,
        gpuPlatformSupported: true,
        gpuAttempted: true,
        fallbackActive: true,
        fallbackReason: 'gpu_init_failed: NoAdapter',
      );
      final readiness = evaluateStrictGpuReadiness(
        diagnostics: diagnostics,
        zeroCopy: _readyZeroCopy,
        isAndroid: true,
        zeroCopyHostSupported: true,
      );
      expect(readiness.ready, isFalse);
      expect(readiness.reasons, contains('backend=cpu (gpu requis)'));
      expect(
        readiness.reasons,
        contains('repli_cpu_actif (gpu_init_failed: NoAdapter)'),
      );
      expect(readiness.reasons, contains('gpu_indisponible'));
      expect(readiness.reasons, contains('surface_externe_non_supportee'));
    });

    test('Android sans feature GPU : refusé', () {
      const diagnostics = RendererDiagnostics(
        activeBackend: 'gpu',
        gpuFeatureEnabled: false,
        gpuAvailable: true,
        supportsExternalSurface: true,
        zeroCopyAvailable: true,
      );
      final readiness = evaluateStrictGpuReadiness(
        diagnostics: diagnostics,
        zeroCopy: _readyZeroCopy,
        isAndroid: true,
        zeroCopyHostSupported: true,
      );
      expect(readiness.ready, isFalse);
      expect(readiness.reasons, contains('feature_gpu_desactivee'));
    });

    test('Android sans surface externe : refusé', () {
      const diagnostics = RendererDiagnostics(
        activeBackend: 'gpu',
        gpuFeatureEnabled: true,
        gpuAvailable: true,
        supportsExternalSurface: false,
        zeroCopyAvailable: false,
      );
      final readiness = evaluateStrictGpuReadiness(
        diagnostics: diagnostics,
        zeroCopy: _readyZeroCopy,
        isAndroid: true,
        zeroCopyHostSupported: true,
      );
      expect(readiness.ready, isFalse);
      expect(readiness.reasons, contains('surface_externe_non_supportee'));
      expect(
        readiness.reasons,
        contains('zero_copy_non_disponible_cote_rendu'),
      );
    });

    test('Android plugin zéro-copie indisponible ou désactivé : refusé', () {
      final noPlugin = evaluateStrictGpuReadiness(
        diagnostics: _readyDiagnostics,
        zeroCopy: const ZeroCopySurfaceCapabilities(),
        isAndroid: true,
        zeroCopyHostSupported: false,
      );
      expect(noPlugin.ready, isFalse);
      expect(noPlugin.reasons, contains('plugin_zero_copy_non_supporte'));
      expect(noPlugin.reasons, contains('texture_registry_indisponible'));
      expect(noPlugin.reasons, contains('presentation_zero_copy_desactivee'));
      expect(noPlugin.reasons, contains('canal_zero_copy_indisponible'));

      const disabled = ZeroCopySurfaceCapabilities(
        supported: true,
        textureRegistryAvailable: true,
        presentationEnabled: false,
      );
      final disabledReadiness = evaluateStrictGpuReadiness(
        diagnostics: _readyDiagnostics,
        zeroCopy: disabled,
        isAndroid: true,
        zeroCopyHostSupported: true,
      );
      expect(disabledReadiness.ready, isFalse);
      expect(
        disabledReadiness.reasons,
        contains('presentation_zero_copy_desactivee'),
      );
    });
  });

  group('mode strict — écran bloquant', () {
    test('MockSession reste en mode non strict', () {
      final session = MockSession();
      addTearDown(session.dispose);
      expect(session.requiresDirectViewport, isFalse);
      expect(session.startupFailure, isNull);
    });

    testWidgets(
      'PixelityApp affiche l’erreur bloquante puis permet de réessayer',
      (tester) async {
        final failureSession = StartupFailureSession(
          const StartupFailure(
            title: 'Démarrage impossible',
            message:
                'Pixelity nécessite un GPU Vulkan et la présentation zéro-copie '
                'sur cet appareil.',
            reason: 'repli_cpu_actif (gpu_init_failed)',
            detail: 'backend=cpu · fallback=true',
          ),
        );
        late MockSession retried;
        await tester.pumpWidget(
          PixelityApp(
            session: failureSession,
            onRetry: () async {
              retried = MockSession();
              return retried;
            },
          ),
        );
        await tester.pumpAndSettle();

        expect(find.byType(StartupErrorScreen), findsOneWidget);
        expect(find.byType(DocumentsScreen), findsNothing);
        expect(find.text('Démarrage impossible'), findsOneWidget);
        expect(
          find.textContaining('Pixelity nécessite un GPU Vulkan'),
          findsOneWidget,
        );
        expect(find.textContaining('repli_cpu_actif'), findsOneWidget);
        expect(find.textContaining('backend=cpu'), findsOneWidget);

        await tester.tap(find.byKey(const ValueKey('startup-error-retry')));
        await tester.pumpAndSettle();
        addTearDown(retried.dispose);

        expect(find.byType(StartupErrorScreen), findsNothing);
        expect(find.byType(DocumentsScreen), findsOneWidget);
        expect(find.text('Récents'), findsOneWidget);
      },
    );
  });
}
