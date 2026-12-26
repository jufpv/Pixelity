package fr.dynatech.pixelity

import android.app.Activity
import android.content.ClipData
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.system.Os
import android.util.Log
import androidx.core.content.FileProvider
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.util.concurrent.Executors

class MainActivity : FlutterActivity() {

    private companion object {
        const val CHANNEL = "fr.dynatech.pixelity/io"
        const val EXTRA_RENDERER = "pixelity_renderer"
        const val REQUEST_PICK = 4101
        const val REQUEST_SAVE = 4102
    }

    private val ioExecutor = Executors.newSingleThreadExecutor()

    private data class PendingPick(val result: MethodChannel.Result)
    private data class PendingSave(
        val result: MethodChannel.Result,
        val name: String,
        val bytes: ByteArray,
        val mimeType: String,
    )

    private var pendingPick: PendingPick? = null
    private var pendingSave: PendingSave? = null

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        when (requestCode) {
            REQUEST_PICK -> handlePickResult(resultCode, data)
            REQUEST_SAVE -> handleSaveResult(resultCode, data)
        }
    }

    private fun handlePickResult(resultCode: Int, data: Intent?) {
        val pending = pendingPick ?: return
        pendingPick = null
        if (resultCode != Activity.RESULT_OK) {
            pending.result.success(null)
            return
        }
        val uri = data?.data
        if (uri == null) {
            pending.result.success(null)
            return
        }
        persistUriPermission(uri, read = true, write = false)
        ioExecutor.execute {
            try {
                val bytes = contentResolver.openInputStream(uri)?.use { it.readBytes() }
                    ?: throw IllegalStateException("Impossible d'ouvrir le fichier sélectionné")
                val name = queryDisplayName(uri) ?: uri.lastPathSegment ?: "document"
                runOnUiThread {
                    pending.result.success(
                        mapOf(
                            "name" to name,
                            "bytes" to bytes,
                            "location" to uri.toString(),
                        ),
                    )
                }
            } catch (e: Exception) {
                runOnUiThread {
                    pending.result.error("io_error", e.message ?: "Erreur de lecture", null)
                }
            }
        }
    }

    private fun handleSaveResult(resultCode: Int, data: Intent?) {
        val pending = pendingSave ?: return
        pendingSave = null
        if (resultCode != Activity.RESULT_OK) {
            pending.result.success(null)
            return
        }
        val uri = data?.data
        if (uri == null) {
            pending.result.success(null)
            return
        }
        persistUriPermission(uri, read = true, write = true)
        ioExecutor.execute {
            try {
                contentResolver.openOutputStream(uri, "wt")?.use { it.write(pending.bytes) }
                    ?: throw IllegalStateException("Impossible d'écrire le fichier cible")
                runOnUiThread {
                    pending.result.success(uri.toString())
                }
            } catch (e: Exception) {
                runOnUiThread {
                    pending.result.error("io_error", e.message ?: "Erreur d'écriture", null)
                }
            }
        }
    }

    /// Conserve l'accès SAF au fichier au-delà de l'activité courante.
    private fun persistUriPermission(uri: Uri, read: Boolean, write: Boolean) {
        var flags = 0
        if (read) flags = flags or Intent.FLAG_GRANT_READ_URI_PERMISSION
        if (write) flags = flags or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        if (flags == 0) return
        try {
            contentResolver.takePersistableUriPermission(uri, flags)
        } catch (_: SecurityException) {
            if (write) {
                try {
                    contentResolver.takePersistableUriPermission(
                        uri,
                        Intent.FLAG_GRANT_READ_URI_PERMISSION,
                    )
                } catch (_: SecurityException) {
                }
            }
        }
    }

    private fun handleWriteDocument(
        location: String,
        bytes: ByteArray,
        result: MethodChannel.Result,
    ) {
        ioExecutor.execute {
            try {
                val uri = Uri.parse(location)
                if (uri.scheme == "content") {
                    contentResolver.openOutputStream(uri, "wt")?.use { it.write(bytes) }
                        ?: throw IllegalStateException("Impossible d'écrire le fichier cible")
                } else {
                    val path = uri.path ?: location
                    File(path).writeBytes(bytes)
                }
                runOnUiThread { result.success(true) }
            } catch (e: Exception) {
                runOnUiThread {
                    result.error("io_error", e.message ?: "Erreur d'écriture", null)
                }
            }
        }
    }

    private fun handleReadDocument(location: String, result: MethodChannel.Result) {
        ioExecutor.execute {
            try {
                val uri = Uri.parse(location)
                val bytes = if (uri.scheme == "content") {
                    contentResolver.openInputStream(uri)?.use { it.readBytes() }
                        ?: throw IllegalStateException("Impossible d'ouvrir le fichier")
                } else {
                    val path = uri.path ?: location
                    File(path).readBytes()
                }
                runOnUiThread { result.success(bytes) }
            } catch (e: Exception) {
                runOnUiThread {
                    result.error("io_error", e.message ?: "Erreur de lecture", null)
                }
            }
        }
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        // Permet de forcer le moteur de rendu depuis adb sans reconstruire :
        //   adb shell am start -n fr.dynatech.pixelity/.MainActivity \
        //       --es pixelity_renderer cpu
        // `Os.setenv` est une API publique Android ; le cœur Rust lit
        // `PIXELITY_RENDERER` à la création de session (auto/cpu/gpu).
        // Le zéro-copie est obligatoire en production : l'extra
        // `pixelity_zero_copy=false` est ignoré (journalisé) et le plugin est
        // toujours construit en mode strict.
        runCatching {
            val renderer = intent?.getStringExtra(EXTRA_RENDERER)?.trim()
            if (!renderer.isNullOrEmpty()) {
                Os.setenv("PIXELITY_RENDERER", renderer, true)
            }
            if (intent?.hasExtra(ZeroCopyTexturePlugin.EXTRA_ZERO_COPY) == true) {
                Log.w(
                    "MainActivity",
                    "extra ${ZeroCopyTexturePlugin.EXTRA_ZERO_COPY} ignoré : " +
                        "la présentation zéro-copie GPU est obligatoire",
                )
            }
        }

        super.configureFlutterEngine(flutterEngine)

        // Chemin zéro-copie strict : surfaces SurfaceProducer enregistrées
        // auprès du pont JNI Rust, sans repli readback silencieux.
        flutterEngine.plugins.add(ZeroCopyTexturePlugin())

        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, CHANNEL)
            .setMethodCallHandler { call, result ->
                when (call.method) {
                    "getStorageDir" -> {
                        try {
                            val dir = File(filesDir, "autosave").apply { mkdirs() }
                            result.success(dir.absolutePath)
                        } catch (e: Exception) {
                            result.error("io_error", e.message ?: "Erreur de stockage", null)
                        }
                    }

                    "pickDocument" -> {
                        if (pendingPick != null) {
                            result.error("busy", "Un sélecteur de fichier est déjà ouvert", null)
                            return@setMethodCallHandler
                        }
                        try {
                            val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                                addCategory(Intent.CATEGORY_OPENABLE)
                                setType("*/*")
                                putExtra(
                                    Intent.EXTRA_MIME_TYPES,
                                    arrayOf(
                                        "image/*",
                                        "image/svg+xml",
                                        "application/octet-stream",
                                        "application/zip",
                                        "application/x-pixelity",
                                        "application/x-imgn",
                                        "application/imgn",
                                        "image/vnd.adobe.photoshop",
                                        "image/x-psd",
                                        "application/photoshop",
                                        "application/psd",
                                    ),
                                )
                            }
                            pendingPick = PendingPick(result)
                            @Suppress("DEPRECATION")
                            startActivityForResult(intent, REQUEST_PICK)
                        } catch (e: Exception) {
                            pendingPick = null
                            result.error("io_error", e.message ?: "Erreur d'ouverture du sélecteur", null)
                        }
                    }

                    "saveDocument" -> {
                        if (pendingSave != null) {
                            result.error("busy", "Une sauvegarde est déjà en cours", null)
                            return@setMethodCallHandler
                        }
                        val name = call.argument<String>("name") ?: "document"
                        val bytes = call.argument<ByteArray>("bytes")
                        val mimeType = call.argument<String>("mimeType") ?: "application/octet-stream"
                        val initialLocation = call.argument<String>("initialLocation")
                        if (bytes == null) {
                            result.error("io_error", "Champ 'bytes' manquant", null)
                            return@setMethodCallHandler
                        }
                        try {
                            val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
                                addCategory(Intent.CATEGORY_OPENABLE)
                                setType(mimeType)
                                putExtra(Intent.EXTRA_TITLE, name)
                                // DocumentsUI ne propose le remplacement d'un fichier
                                // existant que s'il est sélectionnable malgré un MIME
                                // fournisseur générique (ex. .pixelity en octet-stream).
                                putExtra(
                                    Intent.EXTRA_MIME_TYPES,
                                    arrayOf(mimeType, "*/*"),
                                )
                                if (!initialLocation.isNullOrEmpty()) {
                                    try {
                                        putExtra(
                                            DocumentsContract.EXTRA_INITIAL_URI,
                                            Uri.parse(initialLocation),
                                        )
                                    } catch (_: Exception) {
                                    }
                                }
                            }
                            pendingSave = PendingSave(result, name, bytes, mimeType)
                            @Suppress("DEPRECATION")
                            startActivityForResult(intent, REQUEST_SAVE)
                        } catch (e: Exception) {
                            pendingSave = null
                            result.error("io_error", e.message ?: "Erreur d'ouverture du sélecteur", null)
                        }
                    }

                    "writeDocument" -> {
                        val location = call.argument<String>("location")
                        val bytes = call.argument<ByteArray>("bytes")
                        if (location.isNullOrEmpty() || bytes == null) {
                            result.error("io_error", "Champs 'location'/'bytes' manquants", null)
                            return@setMethodCallHandler
                        }
                        handleWriteDocument(location, bytes, result)
                    }

                    "readDocument" -> {
                        val location = call.argument<String>("location")
                        if (location.isNullOrEmpty()) {
                            result.error("io_error", "Champ 'location' manquant", null)
                            return@setMethodCallHandler
                        }
                        handleReadDocument(location, result)
                    }

                    "fileNameForLocation" -> {
                        val location = call.argument<String>("location")
                        if (location.isNullOrEmpty()) {
                            result.success(null)
                            return@setMethodCallHandler
                        }
                        ioExecutor.execute {
                            val uri = Uri.parse(location)
                            val name = queryDisplayName(uri)
                                ?: uri.lastPathSegment
                                ?: File(uri.path ?: location).name
                            runOnUiThread { result.success(name) }
                        }
                    }

                    "renameDocumentLocation" -> {
                        val location = call.argument<String>("location")
                        val name = call.argument<String>("name")
                        if (location.isNullOrEmpty() || name.isNullOrEmpty()) {
                            result.success(null)
                            return@setMethodCallHandler
                        }
                        ioExecutor.execute {
                            try {
                                val uri = Uri.parse(location)
                                if (uri.scheme == "content") {
                                    val renamed = DocumentsContract.renameDocument(
                                        contentResolver,
                                        uri,
                                        name,
                                    )
                                    if (renamed != null) {
                                        persistUriPermission(renamed, read = true, write = true)
                                    }
                                    runOnUiThread { result.success(renamed?.toString()) }
                                } else {
                                    val source = File(uri.path ?: location)
                                    val parent = source.parentFile
                                    val dest = if (parent != null) File(parent, name) else null
                                    if (dest != null && source.exists() && source.renameTo(dest)) {
                                        runOnUiThread { result.success(dest.absolutePath) }
                                    } else {
                                        runOnUiThread { result.success(null) }
                                    }
                                }
                            } catch (e: Exception) {
                                runOnUiThread {
                                    result.error("io_error", e.message ?: "Erreur de renommage", null)
                                }
                            }
                        }
                    }

                    "shareDocument" -> {
                        val name = call.argument<String>("name") ?: "document"
                        val bytes = call.argument<ByteArray>("bytes")
                        val mimeType = call.argument<String>("mimeType") ?: "application/octet-stream"
                        if (bytes == null) {
                            result.error("io_error", "Champ 'bytes' manquant", null)
                            return@setMethodCallHandler
                        }
                        val safeName = sanitizeName(name)
                        ioExecutor.execute {
                            try {
                                val sharedDir = File(cacheDir, "shared").apply { mkdirs() }
                                val file = File(sharedDir, safeName)
                                file.writeBytes(bytes)
                                val uri = FileProvider.getUriForFile(
                                    this,
                                    "${packageName}.fileprovider",
                                    file,
                                )
                                runOnUiThread {
                                    try {
                                        val sendIntent = Intent(Intent.ACTION_SEND).apply {
                                            type = mimeType
                                            putExtra(Intent.EXTRA_STREAM, uri)
                                            clipData = ClipData.newRawUri(name, uri)
                                            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                                        }
                                        startActivity(Intent.createChooser(sendIntent, "Partager"))
                                        result.success(true)
                                    } catch (e: Exception) {
                                        result.error("io_error", e.message ?: "Erreur de partage", null)
                                    }
                                }
                            } catch (e: Exception) {
                                runOnUiThread {
                                    result.error("io_error", e.message ?: "Erreur de partage", null)
                                }
                            }
                        }
                    }

                    else -> result.notImplemented()
                }
            }
    }

    private fun queryDisplayName(uri: Uri): String? {
        return try {
            contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { cursor ->
                    if (cursor.moveToFirst()) {
                        val index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                        if (index >= 0) cursor.getString(index) else null
                    } else {
                        null
                    }
                }
        } catch (_: Exception) {
            null
        }
    }

    private fun sanitizeName(raw: String): String {
        val base = raw.substringAfterLast('/').substringAfterLast('\\')
        val cleaned = base
            .replace("..", "")
            .replace(Regex("[\\x00-\\x1f]"), "")
            .trim()
        return if (cleaned.isEmpty() || cleaned == ".") "document" else cleaned
    }

    override fun onDestroy() {
        ioExecutor.shutdown()
        super.onDestroy()
    }
}
