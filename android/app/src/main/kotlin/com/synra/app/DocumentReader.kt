package com.synra.app

import android.content.ContentResolver
import android.net.Uri
import android.os.CancellationSignal
import java.io.InputStream
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

/** The signal interrupts a provider request. Closing the stream interrupts reads after open. */
internal suspend fun readProvider(
    open: (CancellationSignal) -> InputStream,
    consume: suspend (InputStream) -> Unit,
) = coroutineScope {
    val signal = CancellationSignal()
    val current = AtomicReference<InputStream?>()
    val completed = AtomicBoolean(false)
    // Cancellation can originate on Main. Keep provider callbacks and close off that thread.
    val watcher = launch(Dispatchers.IO, start = CoroutineStart.UNDISPATCHED) {
        try {
            awaitCancellation()
        } finally {
            if (!completed.get()) {
                try {
                    signal.cancel()
                } finally {
                    runCatching { current.getAndSet(null)?.close() }
                }
            }
        }
    }
    try {
        ensureActive()
        val stream = open(signal)
        current.set(stream)
        ensureActive()
        consume(stream)
        ensureActive()
    } catch (error: Exception) {
        // A cancelled provider may report IOException or OperationCanceledException.
        ensureActive()
        throw error
    } finally {
        completed.set(true)
        watcher.cancel()
        current.getAndSet(null)?.close()
    }
}

internal fun ContentResolver.openDocument(uri: Uri, signal: CancellationSignal): InputStream {
    val descriptor = checkNotNull(openAssetFileDescriptor(uri, "r", signal))
    return try {
        // Preserve the byte range of providers returning a slice of a larger file.
        descriptor.createInputStream()
    } catch (error: Throwable) {
        descriptor.close()
        throw error
    }
}

internal suspend inline fun InputStream.forEachChunk(write: (ByteArray) -> Unit) {
    val buffer = ByteArray(64 * 1024)
    while (true) {
        currentCoroutineContext().ensureActive()
        val size = read(buffer)
        currentCoroutineContext().ensureActive()
        if (size < 0) return
        check(size > 0)
        write(if (size == buffer.size) buffer else buffer.copyOf(size))
    }
}
