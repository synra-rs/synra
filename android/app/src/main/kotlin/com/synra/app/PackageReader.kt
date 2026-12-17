package com.synra.app

import android.content.ContentResolver
import android.net.Uri
import com.synra.app.bindings.MobileHost
import java.io.InputStream
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

internal suspend fun MobileHost.reviewDocument(resolver: ContentResolver, uri: Uri) {
    require(uri.scheme == ContentResolver.SCHEME_CONTENT)
    val token = beginPackage()
    try {
        checkNotNull(resolver.openInputStream(uri)).use { readPackage(token, it) }
        currentCoroutineContext().ensureActive()
        reviewPackage(token)
    } finally {
        cancelPackage(token)
    }
}

internal suspend fun MobileHost.readPackage(token: String, source: InputStream) {
    source.forEachChunk { appendPackage(token, it) }
}

internal suspend inline fun InputStream.forEachChunk(write: (ByteArray) -> Unit) {
    val buffer = ByteArray(64 * 1024)
    while (true) {
        currentCoroutineContext().ensureActive()
        val size = read(buffer)
        if (size < 0) return
        check(size > 0)
        write(if (size == buffer.size) buffer else buffer.copyOf(size))
    }
}
