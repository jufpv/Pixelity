import 'package:flutter_test/flutter_test.dart';
import 'package:imagin/data/mock_session.dart';
import 'package:imagin/data/zero_copy_surface.dart';
import 'package:imagin/domain/session.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('M9 — diagnostic renderer et repli CPU', () {
    test('MockSession expose un diagnostic CPU explicite', () {
      final session = MockSession();
      addTearDown(session.dispose);
      final diagnostics = session.rendererDiagnostics;
      expect(diagnostics.activeBackend, 'cpu');
      expect(diagnostics.isGpu, isFalse);
      expect(session.usesGpuRenderer, isFalse);
      expect(diagnostics.preference, 'cpu');
      expect(diagnostics.fallbackReason, 'mock_session');
      expect(diagnostics.summary, 'CPU (forcé) · CPU (export)');
    });

    test('résumés GPU, repli et CPU auto', () {
      const gpu = RendererDiagnostics(
        activeBackend: 'gpu',
        preference: 'auto',
        gpuFeatureEnabled: true,
        gpuPlatformSupported: true,
        gpuAvailable: true,
        gpuAttempted: true,
        deviceBackend: 'vulkan',
        adapterName: 'Mock GPU',
        supportsCompute: true,
        supportsExternalSurface: true,
      );
      expect(gpu.isGpu, isTrue);
      expect(gpu.summary, 'GPU vulkan (viewport) · CPU (export)');

      const fallback = RendererDiagnostics(
        activeBackend: 'cpu',
        preference: 'auto',
        gpuFeatureEnabled: false,
        gpuPlatformSupported: true,
        gpuAttempted: false,
        fallbackActive: true,
        fallbackReason: 'gpu_feature_disabled',
      );
      expect(fallback.isGpu, isFalse);
      expect(
        fallback.summary,
        'CPU · repli GPU (gpu_feature_disabled)',
      );

      const autoCpu = RendererDiagnostics(
        activeBackend: 'cpu',
        preference: 'auto',
        gpuPlatformSupported: true,
      );
      expect(autoCpu.summary, 'CPU · CPU (export)');
    });

    test('le port zéro-copie échoue proprement sans canal natif', () async {
      final host = PlatformZeroCopySurface();
      expect(await host.isSupported(), isFalse);
      expect(await host.createSurface(width: 64, height: 64), isNull);
      // present/release ne lèvent jamais sans canal.
      await host.present(42);
      await host.release(42);
    });

    test('un double du port zéro-copie décrit SurfaceTexture/Vulkan', () async {
      final descriptor = ZeroCopySurfaceDescriptor(
        textureId: 7,
        width: 128,
        height: 64,
        kind: 'surface_texture',
        vulkanExternalMemory: true,
      );
      expect(descriptor.textureId, 7);
      expect(descriptor.kind, 'surface_texture');
      expect(descriptor.vulkanExternalMemory, isTrue);
    });
  });
}
