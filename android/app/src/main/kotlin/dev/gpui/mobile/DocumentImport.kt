package dev.gpui.mobile

import android.content.Context
import android.content.ContentResolver
import android.net.Uri
import android.provider.OpenableColumns
import com.synra.app.forEachChunk
import com.synra.app.openDocument
import com.synra.app.readProvider
import java.io.File
import java.nio.file.Files

private const val MAX_BYTES = 256L * 1024 * 1024
private var cleaned = false
@Synchronized
private fun importRoot(context: Context): File {
    val root = context.cacheDir.resolve("gpui-picker")
    if (!cleaned) {
        // Only abandoned copies from a previous process can exist at first import.
        root.listFiles()?.filter { it.name.startsWith("selection-") }?.forEach {
            it.listFiles()?.forEach { file -> file.delete() }
            it.delete()
        }
        cleaned = true
    }
    check(root.isDirectory || root.mkdir())
    return root
}

internal suspend fun Context.copyDocument(uri: Uri): String {
    require(uri.scheme == ContentResolver.SCHEME_CONTENT)
    val columns = arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
    var size: Long? = null
    val name = checkNotNull(contentResolver.query(uri, columns, null, null, null)?.use {
        check(it.moveToFirst())
        val index = it.getColumnIndex(OpenableColumns.SIZE)
        if (index >= 0 && !it.isNull(index)) size = it.getLong(index).takeIf { n -> n >= 0 }
        it.getString(it.getColumnIndexOrThrow(OpenableColumns.DISPLAY_NAME))
    })
    require(name.isNotBlank() && name != "." && name != ".." && name.toByteArray().size <= 180)
    require(name.none { it == '/' || it == '\\' || it.isISOControl() })
    require((size ?: 0L) <= MAX_BYTES)
    val folder = Files.createTempDirectory(importRoot(this).toPath(), "selection-").toFile()
    val file = folder.resolve(name)
    try {
        var total = 0L
        readProvider({ signal -> contentResolver.openDocument(uri, signal) }) { input ->
            file.outputStream().use { output ->
                input.forEachChunk { bytes ->
                    total += bytes.size
                    require(total <= MAX_BYTES)
                    output.write(bytes)
                }
            }
        }
        check(size == null || total == size)
        return file.absolutePath
    } catch (error: Throwable) {
        file.delete()
        folder.delete()
        throw error
    }
}
