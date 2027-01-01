package com.synra.app

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import com.synra.app.bindings.FileExport
import java.io.File
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext

class ViewerProvider : FileProvider()

/** Runs on the GPUI worker. External apps only get a read grant for a cache snapshot. */
internal class DocumentViewer(private val active: () -> MainActivity?) {
    fun open(reader: FileExport): Boolean? {
        val owner = active() ?: return null
        val context = owner.applicationContext
        val name = reader.label()
        return runCatching {
            val file = snapshot(context, name) { reader.nextChunk() }
            var launched = false
            try {
                val uri = uriFor(context, file, name)
                runBlocking {
                    withContext(Dispatchers.Main.immediate) {
                        if (active() !== owner || owner.isFinishing || !owner.hasWindowFocus()) {
                            return@withContext null
                        }
                        // Even the final empty read validates the live publication.
                        check(reader.nextChunk().isEmpty())
                        view(uri, name, owner::startActivity)
                        launched = true
                        true
                    }
                }
            } finally {
                if (!launched) file.delete()
            }
        }.getOrDefault(false)
    }

    companion object {
        private const val LIFETIME = 24 * 60 * 60 * 1000L

        internal fun snapshot(context: Context, name: String, next: () -> ByteArray): File {
            val folder = context.cacheDir.resolve("viewer")
            check(folder.mkdirs() || folder.isDirectory)
            val cutoff = System.currentTimeMillis() - LIFETIME
            folder.listFiles()?.filter { it.lastModified() < cutoff }?.forEach { it.delete() }
            val ext = name.substringAfterLast('.', "").takeIf {
                it.length in 1..16 && it.all(Char::isLetterOrDigit)
            }
            val file = File.createTempFile("view-", ext?.let { ".$it" } ?: ".bin", folder)
            try {
                file.outputStream().use { output ->
                    while (true) {
                        val bytes = next()
                        if (bytes.isEmpty()) break
                        output.write(bytes)
                    }
                }
                return file
            } catch (error: Throwable) {
                file.delete()
                throw error
            }
        }

        internal fun uriFor(context: Context, file: File, name: String): Uri =
            FileProvider.getUriForFile(context, "${context.packageName}.viewer", file, name)

        internal fun view(uri: Uri, name: String, launch: (Intent) -> Unit) {
            val ext = name.substringAfterLast('.', "").lowercase(Locale.ROOT)
            val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext)
            fun request(type: String) = Intent(Intent.ACTION_VIEW)
                .setDataAndType(uri, type)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)

            if (mime != null) {
                try {
                    launch(request(mime))
                    return
                } catch (_: ActivityNotFoundException) {
                    // No handler for this MIME type. Let the user choose a viewer.
                }
            }
            launch(Intent.createChooser(request("*/*"), null))
        }
    }
}
