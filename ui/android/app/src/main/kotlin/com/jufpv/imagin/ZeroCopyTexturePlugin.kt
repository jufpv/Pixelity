package com.jufpv.imagin

import android.util.Log
import android.view.Surface
import io.flutter.embedding.engine.plugins.FlutterPlugin
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.view.TextureRegistry

/**
 * Chemin zéro-copie Android (M9) : surfaces `SurfaceProducer` Flutter
 * enregistrées auprès du pont natif Rust via JNI.
 *
 * Cycle de vie :
 * - `createSurface` crée un `TextureRegistry.SurfaceProducer`, fixe sa taille,
 *   obtient son `Surface` et l'enregistre via `nativeRegisterSurface`.
 * - `resize` met à jour `producer.setSize` puis notifie `nativeResizeSurface`.
 * - Les callbacks `SurfaceProducer.Callback` suivent les recréations de
 *   surface : `onSurfaceAvailable`/`onSurfaceCreated` enregistrent la nouvelle
 *   surface, `onSurfaceDestroyed`/`onSurfaceCleanup` la désenregistrent via
 *   `nativeUnregisterSurface` sans détruire le producteur (Flutter peut
 *   recréer la surface après un passage en arrière-plan).
 * - `releaseSurface` (alias `release`), le détachement du moteur et les erreurs
 *   d'enregistrement désenregistrent puis libèrent le producteur.
 *
 * Repli : si le producteur ne peut pas être créé ou si le pont natif n'est pas
 * lié (par exemple `UnsatisfiedLinkError` avant livraison des symboles JNI),
 * `createSurface` retourne `null` et le canevas conserve le transport
 * CPU/readback. Le canal `com.jufpv.imagin/zero_copy` est consommé par
 * `PlatformZeroCopySurface` côté Dart.
 */
@Suppress("OVERRIDE_DEPRECATION")
class ZeroCopyTexturePlugin(
    private val presentationEnabled: Boolean = ENABLE_ZERO_COPY_PRESENTATION,
) : FlutterPlugin, MethodChannel.MethodCallHandler {

    private data class SurfaceProducerSession(
        val id: Long,
        val producer: TextureRegistry.SurfaceProducer,
        var width: Int,
        var height: Int,
        var registered: Boolean = false,
        var registeredSurface: Surface? = null,
    )

    private val lock = Any()
    private var channel: MethodChannel? = null
    private var textureRegistry: TextureRegistry? = null
    private val sessions = mutableMapOf<Long, SurfaceProducerSession>()

    // Contrat JNI attendu côté Rust :
    // Java_com_jufpv_imagin_ZeroCopyTexturePlugin_nativeRegisterSurface
    // Java_com_jufpv_imagin_ZeroCopyTexturePlugin_nativeResizeSurface
    // Java_com_jufpv_imagin_ZeroCopyTexturePlugin_nativeUnregisterSurface
    private external fun nativeRegisterSurface(
        surfaceId: Long,
        surface: Surface,
        width: Int,
        height: Int,
    ): Boolean

    private external fun nativeResizeSurface(surfaceId: Long, width: Int, height: Int)

    private external fun nativeUnregisterSurface(surfaceId: Long)

    override fun onAttachedToEngine(binding: FlutterPlugin.FlutterPluginBinding) {
        textureRegistry = binding.textureRegistry
        channel = MethodChannel(binding.binaryMessenger, CHANNEL).also {
            it.setMethodCallHandler(this)
        }
    }

    override fun onDetachedFromEngine(binding: FlutterPlugin.FlutterPluginBinding) {
        channel?.setMethodCallHandler(null)
        channel = null
        val toRelease = synchronized(lock) {
            val active = sessions.values.toList()
            sessions.clear()
            active
        }
        toRelease.forEach { session -> destroySession(session, removeCallback = true) }
        textureRegistry = null
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "isSupported" -> {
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
                val width = (call.argument<Number>("width")?.toInt() ?: 0).coerceAtLeast(1)
                val height = (call.argument<Number>("height")?.toInt() ?: 0).coerceAtLeast(1)
                val session = createSession(registry, width, height)
                if (session == null) {
                    // Producteur ou pont natif indisponible : repli readback.
                    result.success(null)
                    return
                }
                result.success(
                    mapOf(
                        "textureId" to session.id,
                        "width" to session.width,
                        "height" to session.height,
                        "kind" to "surface_texture",
                        // À passer à true quand l'import Vulkan externe
                        // sera effectivement câblé et testé appareil.
                        "vulkanExternalMemory" to false,
                    ),
                )
            }

            "resize" -> {
                val textureId = call.argument<Number>("textureId")?.toLong()
                val width = (call.argument<Number>("width")?.toInt() ?: 0).coerceAtLeast(1)
                val height = (call.argument<Number>("height")?.toInt() ?: 0).coerceAtLeast(1)
                if (textureId == null) {
                    result.error("zero_copy_unknown_texture", "Texture inconnue", null)
                    return
                }
                val outcome = synchronized(lock) {
                    val session = sessions[textureId]
                    if (session == null) {
                        null
                    } else {
                        try {
                            session.producer.setSize(width, height)
                            session.width = width
                            session.height = height
                            // Si la surface a changé pendant le resize ou si
                            // l'enregistrement avait échoué, on resynchronise
                            // le pont natif avant de notifier la nouvelle taille.
                            if (session.registered || currentSurface(session) != null) {
                                registerNativeLocked(session)
                            }
                            try {
                                nativeResizeSurface(session.id, width, height)
                            } catch (t: Throwable) {
                                Log.w(TAG, "nativeResizeSurface(${session.id}) indisponible", t)
                            }
                            Triple(session.id, width, height)
                        } catch (t: Throwable) {
                            Log.w(TAG, "resize surface $textureId échoué", t)
                            null
                        }
                    }
                }
                if (outcome == null) {
                    val known = synchronized(lock) { sessions.containsKey(textureId) }
                    if (!known) {
                        result.error("zero_copy_unknown_texture", "Texture inconnue", null)
                    } else {
                        result.error("zero_copy_error", "Redimensionnement impossible", null)
                    }
                } else {
                    result.success(
                        mapOf(
                            "textureId" to outcome.first,
                            "width" to outcome.second,
                            "height" to outcome.third,
                        ),
                    )
                }
            }

            "present" -> {
                // `present` reste sans effet de bord si la surface n'est plus
                // là : le producteur planifie simplement une trame Flutter.
                val textureId = call.argument<Number>("textureId")?.toLong()
                val session = synchronized(lock) { textureId?.let { sessions[it] } }
                if (session == null) {
                    result.success(false)
                    return
                }
                try {
                    session.producer.scheduleFrame()
                    result.success(true)
                } catch (t: Throwable) {
                    Log.w(TAG, "scheduleFrame($textureId) échoué", t)
                    result.success(false)
                }
            }

            "releaseSurface", "release" -> {
                val textureId = call.argument<Number>("textureId")?.toLong()
                val session = synchronized(lock) {
                    textureId?.let { sessions.remove(it) }
                }
                if (session != null) {
                    destroySession(session, removeCallback = true)
                }
                result.success(true)
            }

            else -> result.notImplemented()
        }
    }

    private fun createSession(
        registry: TextureRegistry,
        width: Int,
        height: Int,
    ): SurfaceProducerSession? {
        val producer = try {
            registry.createSurfaceProducer()
        } catch (t: Throwable) {
            Log.w(TAG, "createSurfaceProducer indisponible", t)
            return null
        }
        val id = producer.id()
        val session = SurfaceProducerSession(id, producer, width, height)
        try {
            producer.setSize(width, height)
            // onSurfaceCreated/onSurfaceDestroyed sont dépréciés dans les
            // moteurs Flutter récents mais conservés pour la compatibilité ;
            // onSurfaceAvailable/onSurfaceCleanup restent les hooks courants.
            @Suppress("DEPRECATION")
            val callback = object : TextureRegistry.SurfaceProducer.Callback {
                override fun onSurfaceCreated() = handleSurfaceAvailable(id, session)

                override fun onSurfaceAvailable() = handleSurfaceAvailable(id, session)

                override fun onSurfaceDestroyed() = handleSurfaceDestroyed(id, session)

                override fun onSurfaceCleanup() = handleSurfaceDestroyed(id, session)
            }
            synchronized(lock) {
                sessions[id] = session
            }
            producer.setCallback(callback)
            val registered = synchronized(lock) {
                if (sessions[id] !== session) {
                    false
                } else if (session.registered) {
                    true
                } else {
                    registerNativeLocked(session)
                }
            }
            if (!registered) {
                Log.w(TAG, "surface $id non enregistrable auprès du pont natif; repli readback")
                destroySession(session, removeCallback = true)
                return null
            }
            return session
        } catch (t: Throwable) {
            Log.w(TAG, "création de la surface $id impossible", t)
            destroySession(session, removeCallback = true)
            return null
        }
    }

    private fun currentSurface(session: SurfaceProducerSession): Surface? {
        return try {
            session.producer.getSurface()
        } catch (t: Throwable) {
            Log.w(TAG, "getSurface(${session.id}) indisponible", t)
            null
        }
    }

    private fun registerNativeLocked(session: SurfaceProducerSession): Boolean {
        val surface = currentSurface(session)
        if (surface == null || !surface.isValid) {
            return false
        }
        if (session.registered) {
            if (session.registeredSurface === surface) {
                return true
            }
            unregisterNativeLocked(session)
        }
        val registered = try {
            nativeRegisterSurface(session.id, surface, session.width, session.height)
        } catch (t: Throwable) {
            Log.w(TAG, "nativeRegisterSurface(${session.id}) indisponible", t)
            false
        }
        if (registered) {
            session.registered = true
            session.registeredSurface = surface
        }
        return registered
    }

    private fun unregisterNativeLocked(session: SurfaceProducerSession) {
        val wasRegistered = session.registered
        session.registered = false
        session.registeredSurface = null
        if (!wasRegistered) {
            return
        }
        try {
            nativeUnregisterSurface(session.id)
        } catch (t: Throwable) {
            Log.w(TAG, "nativeUnregisterSurface(${session.id}) indisponible", t)
        }
    }

    private fun handleSurfaceAvailable(id: Long, session: SurfaceProducerSession) {
        synchronized(lock) {
            if (sessions[id] !== session) {
                return
            }
            if (!registerNativeLocked(session)) {
                Log.w(TAG, "surface $id indisponible pour l'enregistrement natif")
            }
        }
    }

    private fun handleSurfaceDestroyed(id: Long, session: SurfaceProducerSession) {
        synchronized(lock) {
            if (sessions[id] !== session) {
                return
            }
            unregisterNativeLocked(session)
        }
    }

    private fun destroySession(session: SurfaceProducerSession, removeCallback: Boolean) {
        synchronized(lock) {
            if (sessions[session.id] === session) {
                sessions.remove(session.id)
            }
            unregisterNativeLocked(session)
        }
        if (removeCallback) {
            runCatching { session.producer.setCallback(null) }
                .onFailure { Log.w(TAG, "setCallback(null) ${session.id} échoué", it) }
        }
        runCatching { session.producer.release() }
            .onFailure { Log.w(TAG, "release surface ${session.id} échoué", it) }
    }

    companion object {
        private const val TAG = "ZeroCopyTexturePlugin"
        const val CHANNEL = "com.jufpv.imagin/zero_copy"
        const val EXTRA_ZERO_COPY = "imagin_zero_copy"
        const val PROTOCOL_VERSION = "zero_copy_protocol_v1"

        // Activé par défaut : le plugin tente l'enregistrement JNI de la
        // surface et retombe proprement sur le readback (createSurface -> null)
        // si le producteur ou le pont natif est indisponible. Le drapeau
        // `imagin_zero_copy` permet de forcer la désactivation pour un essai.
        private const val ENABLE_ZERO_COPY_PRESENTATION = true
    }
}
