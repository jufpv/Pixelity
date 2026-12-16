package com.jufpv.imagin

import io.flutter.embedding.engine.plugins.FlutterPlugin
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.view.TextureRegistry

/**
 * Squelette M9 du chemin zéro-copie Android.
 *
 * Le plugin enregistre des surfaces auprès du `TextureRegistry` Flutter via
 * `SurfaceProducer` (`SurfaceTexture`/`ImageReader` selon la version du moteur)
 * et expose le canal `com.jufpv.imagin/zero_copy` consommé par
 * `PlatformZeroCopySurface` côté Dart.
 *
 * Reste à brancher hors hôte : transmission du `Surface` (JNI
 * `ANativeWindow_fromSurface`) au moteur wgpu Vulkan externe
 * (`VK_ANDROID_external_memory_android_hardware_buffer`) et présentation
 * zéro-copie. Tant que ce hook n'est pas validé sur appareil, le canevas
 * conserve le chemin de frames CPU/Flutter (vérité export/document).
 */
class ZeroCopyTexturePlugin(
    private val presentationEnabled: Boolean = ENABLE_ZERO_COPY_PRESENTATION,
) : FlutterPlugin, MethodChannel.MethodCallHandler {

    private var channel: MethodChannel? = null
    private var textureRegistry: TextureRegistry? = null
    private val producers = mutableMapOf<Long, TextureRegistry.SurfaceProducer>()

    override fun onAttachedToEngine(binding: FlutterPlugin.FlutterPluginBinding) {
        textureRegistry = binding.textureRegistry
        channel = MethodChannel(binding.binaryMessenger, CHANNEL).also {
            it.setMethodCallHandler(this)
        }
    }

    override fun onDetachedFromEngine(binding: FlutterPlugin.FlutterPluginBinding) {
        channel?.setMethodCallHandler(null)
        channel = null
        producers.values.forEach { producer -> runCatching { producer.release() } }
        producers.clear()
        textureRegistry = null
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "isSupported" -> {
                // Import Vulkan externe non implémenté dans ce squelette : le
                // canal existe mais le chemin zéro-copie reste désactivé tant
                // que le hook natif n'est pas livré/validé.
                result.success(textureRegistry != null && presentationEnabled)
            }

            "capabilities" -> {
                // Protocole de diagnostic : permet à Dart de distinguer le
                // plugin présent du chemin réellement activable.
                result.success(
                    mapOf(
                        "supported" to (textureRegistry != null && presentationEnabled),
                        "textureRegistryAvailable" to (textureRegistry != null),
                        "presentationEnabled" to presentationEnabled,
                        "vulkanExternalMemory" to false,
                        "protocol" to PROTOCOL_VERSION,
                    ),
                )
            }

            "createSurface" -> {
                if (!presentationEnabled) {
                    result.success(null)
                    return
                }
                val registry = textureRegistry
                if (registry == null) {
                    result.error("zero_copy_unavailable", "TextureRegistry indisponible", null)
                    return
                }
                val width = (call.argument<Int>("width") ?: 0).coerceAtLeast(1)
                val height = (call.argument<Int>("height") ?: 0).coerceAtLeast(1)
                try {
                    val producer = registry.createSurfaceProducer()
                    producer.setSize(width, height)
                    val textureId = producer.id()
                    producers[textureId] = producer
                    result.success(
                        mapOf(
                            "textureId" to textureId,
                            "width" to width,
                            "height" to height,
                            "kind" to "surface_texture",
                            // À passer à true quand l'import Vulkan externe
                            // sera effectivement câblé et testé appareil.
                            "vulkanExternalMemory" to false,
                        ),
                    )
                } catch (e: Exception) {
                    result.error("zero_copy_error", e.message ?: "Création de surface impossible", null)
                }
            }

            "resize" -> {
                val textureId = call.argument<Number>("textureId")?.toLong()
                val producer = textureId?.let { producers[it] }
                if (producer == null) {
                    result.error("zero_copy_unknown_texture", "Texture inconnue", null)
                    return
                }
                val width = (call.argument<Number>("width")?.toInt() ?: 0).coerceAtLeast(1)
                val height = (call.argument<Number>("height")?.toInt() ?: 0).coerceAtLeast(1)
                try {
                    producer.setSize(width, height)
                    result.success(
                        mapOf(
                            "textureId" to textureId,
                            "width" to width,
                            "height" to height,
                        ),
                    )
                } catch (e: Exception) {
                    result.error("zero_copy_error", e.message ?: "Redimensionnement impossible", null)
                }
            }

            "present" -> {
                val textureId = call.argument<Number>("textureId")?.toLong()
                val producer = textureId?.let { producers[it] }
                if (producer == null) {
                    result.error("zero_copy_unknown_texture", "Texture inconnue", null)
                    return
                }
                producer.scheduleFrame()
                result.success(true)
            }

            "releaseSurface" -> {
                val textureId = call.argument<Number>("textureId")?.toLong()
                val producer = textureId?.let { producers.remove(it) }
                if (producer != null) {
                    runCatching { producer.release() }
                }
                result.success(true)
            }

            else -> result.notImplemented()
        }
    }

    companion object {
        const val CHANNEL = "com.jufpv.imagin/zero_copy"
        const val EXTRA_ZERO_COPY = "imagin_zero_copy"
        const val PROTOCOL_VERSION = "zero_copy_protocol_v1"

        // Garde-fou : passage à true uniquement avec le hook NDK/Vulkan externe
        // validé sur appareil (voir docs/M9-GPU.md). Le drapeau d'intention
        // `imagin_zero_copy` permet les essais de protocole sans changer ce
        // défaut de production.
        private const val ENABLE_ZERO_COPY_PRESENTATION = false
    }
}
