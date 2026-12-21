import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/data/zero_copy_surface.dart';
import 'package:pixelity/domain/session.dart';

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
      expect(fallback.summary, 'CPU · repli GPU (gpu_feature_disabled)');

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
      expect((await host.capabilities()).isEmpty, isTrue);
      expect(await host.createSurface(width: 64, height: 64), isNull);
      // resize/present/release ne lèvent jamais sans canal.
      await host.resize(42, width: 32, height: 32);
      await host.present(42);
      await host.release(42);
    });

    test('le canal zéro-copie expose capacités et redimensionnement', () async {
      const channel = MethodChannel('fr.dynatech.pixelity/zero_copy');
      final calls = <String>[];
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (call) async {
            calls.add(call.method);
            switch (call.method) {
              case 'capabilities':
                return {
                  'supported': true,
                  'textureRegistryAvailable': true,
                  'presentationEnabled': true,
                  'vulkanExternalMemory': false,
                  'protocol': 'zero_copy_protocol_v1',
                };
              case 'createSurface':
                return {
                  'textureId': 9,
                  'width': call.arguments['width'],
                  'height': call.arguments['height'],
                  'kind': 'surface_texture',
                  'vulkanExternalMemory': false,
                };
              case 'resize':
                return {
                  'textureId': call.arguments['textureId'],
                  'width': call.arguments['width'],
                  'height': call.arguments['height'],
                };
              default:
                return true;
            }
          });
      addTearDown(
        () => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, null),
      );
      final host = PlatformZeroCopySurface();
      final capabilities = await host.capabilities();
      expect(capabilities.supported, isTrue);
      expect(capabilities.textureRegistryAvailable, isTrue);
      expect(capabilities.presentationEnabled, isTrue);
      expect(capabilities.vulkanExternalMemory, isFalse);
      expect(capabilities.protocol, 'zero_copy_protocol_v1');
      final descriptor = await host.createSurface(width: 128, height: 64);
      expect(descriptor?.textureId, 9);
      expect(descriptor?.width, 128);
      expect(descriptor?.height, 64);
      await host.resize(9, width: 64, height: 32);
      await host.present(9);
      await host.release(9);
      expect(calls, [
        'capabilities',
        'createSurface',
        'resize',
        'present',
        'releaseSurface',
      ]);
    });

    test(
      'la poignée canevas expose textureId, resize et release idempotent',
      () async {
        const channel = MethodChannel('fr.dynatech.pixelity/zero_copy');
        final calls = <String>[];
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, (call) async {
              calls.add(call.method);
              switch (call.method) {
                case 'createSurface':
                  return {
                    'textureId': 12,
                    'width': call.arguments['width'],
                    'height': call.arguments['height'],
                    'kind': 'surface_texture',
                    'vulkanExternalMemory': false,
                  };
                case 'resize':
                  return {
                    'textureId': call.arguments['textureId'],
                    'width': call.arguments['width'],
                    'height': call.arguments['height'],
                  };
                default:
                  return true;
              }
            });
        addTearDown(
          () => TestDefaultBinaryMessengerBinding
              .instance
              .defaultBinaryMessenger
              .setMockMethodCallHandler(channel, null),
        );
        final host = PlatformZeroCopySurface();
        final surface = await host.createCanvasSurface(width: 100, height: 50);
        expect(surface, isNotNull);
        expect(surface!.textureId, 12);
        expect(surface.width, 100);
        expect(surface.height, 50);
        expect(await surface.resize(width: 80, height: 40), isTrue);
        expect(surface.width, 80);
        expect(surface.height, 40);
        await surface.present();
        await surface.release();
        await surface.release();
        expect(surface.isReleased, isTrue);
        expect(await surface.resize(width: 20, height: 20), isFalse);
        expect(calls, ['createSurface', 'resize', 'present', 'releaseSurface']);
      },
    );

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
