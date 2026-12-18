package com.synra.app

import android.content.ContentResolver
import android.net.Uri
import android.provider.OpenableColumns
import com.synra.app.bindings.FileOffer
import com.synra.app.bindings.FilePicker
import com.synra.app.bindings.Panel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

/** Provider metadata is advisory. The confirmation size always comes from the sealed file. */
internal suspend fun Panel.readSelection(
    picker: FilePicker,
    resolver: ContentResolver,
    uri: Uri,
): FileOffer {
    require(uri.scheme == ContentResolver.SCHEME_CONTENT)
    val columns = arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
    var declared: Long? = null
    var label: String? = null
    var bytes = 0L
    readProvider({ signal ->
        label = resolver.query(uri, columns, null, null, null, signal)?.use { cursor ->
            check(cursor.moveToFirst())
            val size = cursor.getColumnIndex(OpenableColumns.SIZE)
            if (size >= 0 && !cursor.isNull(size)) {
                declared = cursor.getLong(size).takeIf { it >= 0 }
                require((declared ?: 0) <= picker.limit.toLong())
            }
            cursor.getString(cursor.getColumnIndexOrThrow(OpenableColumns.DISPLAY_NAME))
        }
        val name = label
        require(!name.isNullOrBlank() && name.toByteArray().size <= 180)
        signal.throwIfCanceled()
        resolver.openDocument(uri, signal)
    }) { input ->
        input.forEachChunk { chunk ->
            appendFile(picker.token, chunk)
            bytes += chunk.size
        }
    }
    currentCoroutineContext().ensureActive()
    check(declared == null || bytes == declared)
    return finishFile(picker.token, checkNotNull(label))
}
