package fr.dynatech.pixelity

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
 * Mode strict : la présentation zéro-copie est toujours activée. En cas
 * d'échec de création/enregistrement, l'erreur est journalisée avec un
 * diagnostic précis (`Log.w`/`Log.e`) et `createSurface` retourne `null` ;
 * le démarrage Dart strict (GPU + zéro-copie) refuse alors de fonctionner
 * plutôt que de basculer silencieusement en readback CPU. Le canal
 * `fr.dynatech.pixelity/zero_copy` est consommé par `PlatformZeroCopySurface`
 * côté Dart.
 */
@Suppress("OVERRIDE_DEPRECATION")
class ZeroCopyTexturePlugin(
    requestedPresentationEnabled: Boolean = true,
) : FlutterPlugin, MethodChannel.MethodCallHandler {

    // Le mode strict n'autorise pas la désactivation du zéro-copie : toute
    // demande contraire est ignorée et journalisée.
    private val presentationEnabled: Boolean = true

    init {
        if (!requestedPresentationEnabled) {
            Log.w(
                TAG,
                "désactivation zéro-copie ignorée : le mode strict GPU/zéro-copie est obligatoire",
            )
        }
    }

    private data class SurfaceProducerSession(
        val id: Long,
        val producer: TextureRegistry.SurfaceProducer,
        var width: Int,
        var height: Int,
        var registered: Boolean = false,
        var registeredSurface: Surface? = null,
    ) {
        // Évite d'empiler un stack trace de log à chaque trame si
        // `scheduleFrame` échoue durablement ; réarmé après un succès.
        @Volatile
        var scheduleFailureLogged: Boolean = false
    }

    private val lock = Any()
    private var channel: MethodChannel? = null
    private var textureRegistry: TextureRegistry? = null
    private val sessions = mutableMapOf<Long, SurfaceProducerSession>()

    // Contrat JNI attendu côté Rust :
    // Java_fr_dynatech_pixelity_ZeroCopyTexturePlugin_nativeRegisterSurface
    // Java_fr_dynatech_pixelity_ZeroCopyTexturePlugin_nativeResizeSurface
    // Java_fr_dynatech_pixelity_ZeroCopyTexturePlugin_nativeUnregisterSurface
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
                result.success(
                    textureRegistry != null && presentationEnabled && nativeLibraryLoaded,
                )
            }

            "capabilities" -> {
                // Protocole de diagnostic : permet à Dart de distinguer le
                // plugin présent du chemin réellement activable. Les champs
                // ajoutés (`nativeLibraryLoaded`) restent optionnels côté Dart.
                result.success(
                    mapOf(
                        "supported" to
                            (textureRegistry != null && presentationEnabled && nativeLibraryLoaded),
                        "textureRegistryAvailable" to (textureRegistry != null),
                        "presentationEnabled" to presentationEnabled,
                        "nativeLibraryLoaded" to nativeLibraryLoaded,
                        "vulkanExternalMemory" to false,
                        "protocol" to PROTOCOL_VERSION,
                    ),
                )
            }

            "createSurface" -> {
                val registry = textureRegistry
                if (registry == null) {
                    Log.w(TAG, "createSurface refusé : TextureRegistry indisponible")
                    result.error("zero_copy_unavailable", "TextureRegistry indisponible", null)
                    return
                }
                if (!nativeLibraryLoaded) {
                    Log.w(TAG, "createSurface refusé : libpixelity_ffi non chargée")
                    result.error(
                        "zero_copy_native_unavailable",
                        "Pont natif zéro-copie indisponible (libpixelity_ffi)",
                        null,
                    )
                    return
                }
                val width = (call.argument<Number>("width")?.toInt() ?: 0).coerceAtLeast(1)
                val height = (call.argument<Number>("height")?.toInt() ?: 0).coerceAtLeast(1)
                val session = createSession(registry, width, height)
                if (session == null) {
                    // Producteur ou pont natif indisponible : le démarrage
                    // strict Dart signalera l'absence de présentation directe.
                    Log.w(
                        TAG,
                        "createSurface(${width}x$height) impossible : producteur ou pont JNI indisponible",
                    )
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
                var known = false
                val outcome = synchronized(lock) {
                    val session = sessions[textureId]
                    if (session == null) {
                        null
                    } else {
                        known = true
                        try {
                            val sizeChanged = session.width != width || session.height != height
                            if (sizeChanged) {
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
                            } else if (!session.registered && currentSurface(session) != null) {
                                // Même taille : inutile de rappeler setSize et
                                // nativeResizeSurface, mais on retente un
                                // enregistrement natif manqué (callback perdu ou
                                // échec transitoire).
                                registerNativeLocked(session)
                            }
                            Triple(session.id, width, height)
                        } catch (t: Throwable) {
                            Log.w(TAG, "resize surface $textureId échoué", t)
                            null
                        }
                    }
                }
                if (outcome == null) {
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
                // Une seule lecture d'argument et un seul accès à la map sous
                // verrou ; scheduleFrame (appel moteur) reste hors verrou.
                val textureId = call.argument<Number>("textureId")?.toLong()
                if (textureId == null) {
                    result.success(false)
                    return
                }
                val session = synchronized(lock) { sessions[textureId] }
                if (session == null) {
                    result.success(false)
                    return
                }
                try {
                    session.producer.scheduleFrame()
                    session.scheduleFailureLogged = false
                    result.success(true)
                } catch (t: Throwable) {
                    if (!session.scheduleFailureLogged) {
                        session.scheduleFailureLogged = true
                        Log.w(TAG, "scheduleFrame($textureId) échoué", t)
                    }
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
                Log.w(
                    TAG,
                    "surface $id non enregistrable auprès du pont natif " +
                        "(nativeLibraryLoaded=$nativeLibraryLoaded); démarrage strict requis",
                )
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
            // Si une ancienne surface était encore déclarée enregistrée,
            // oublie sa référence native au lieu de garder une fenêtre
            // potentiellement libérée attachée au renderer.
            if (session.registered) {
                unregisterNativeLocked(session)
            }
            Log.w(
                TAG,
                "enregistrement natif surface ${session.id} impossible : " +
                    if (surface == null) "Surface absente" else "Surface invalide",
            )
            return false
        }
        if (session.registered) {
            if (session.registeredSurface === surface) {
                // Même instance de Surface : éviter un aller-retour JNI de
                // ré-enregistrement (les callbacks de recréation passent ici).
                return true
            }
            unregisterNativeLocked(session)
        }
        if (!nativeLibraryLoaded) {
            Log.w(TAG, "nativeRegisterSurface(${session.id}) : libpixelity_ffi non chargée")
            return false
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
        } else {
            Log.w(
                TAG,
                "nativeRegisterSurface(${session.id}) a échoué " +
                    "(${session.width}x${session.height}, surface valide)",
            )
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
        const val CHANNEL = "fr.dynatech.pixelity/zero_copy"
        const val EXTRA_ZERO_COPY = "pixelity_zero_copy"
        const val PROTOCOL_VERSION = "zero_copy_protocol_v1"

        // État du chargement JNI, exposé dans `capabilities` pour un diagnostic
        // honnête en cas d'échec de liaison.
        @Volatile
        private var nativeLibraryLoaded: Boolean = false

        init {
            // Les méthodes JNI natives (nativeRegisterSurface/resize/unregister)
            // ne sont résolues par Android que si la bibliothèque est chargée
            // via le classloader (System.loadLibrary). Le dlopen effectué par
            // flutter_rust_bridge ne suffit pas : sans ce chargement, le premier
            // createSurface lève UnsatisfiedLinkError et tout le canevas retombe
            // silencieusement sur le readback CPU.
            try {
                System.loadLibrary("pixelity_ffi")
                nativeLibraryLoaded = true
            } catch (t: Throwable) {
                nativeLibraryLoaded = false
                Log.e(TAG, "chargement de libpixelity_ffi impossible", t)
            }
        }
    }
}
