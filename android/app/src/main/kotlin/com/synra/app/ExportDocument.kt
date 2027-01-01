package com.synra.app

import android.content.ContentResolver
import android.net.Uri
import androidx.activity.result.contract.ActivityResultContracts
import com.synra.app.bindings.FileExport
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import androidx.lifecycle.lifecycleScope
import androidx.activity.result.ActivityResultLauncher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

/** Bound to one live publication. Neither the system URI nor the path enters Wasm. */
private class ExportRequest(val reader: FileExport) {
    val result = CompletableFuture<Boolean?>()
    internal suspend fun write(resolver: ContentResolver, uri: Uri) {
        require(uri.scheme == ContentResolver.SCHEME_CONTENT)
        // Revalidate the grant and the file before opening the destination for writing.
        var chunk = reader.nextChunk()
        checkNotNull(resolver.openOutputStream(uri, "wt")).use { output ->
            while (chunk.isNotEmpty()) {
                currentCoroutineContext().ensureActive()
                check(!result.isDone)
                output.write(chunk)
                chunk = reader.nextChunk()
            }
        }
    }
}

/** The GPUI worker waits for the native picker. No URI enters the guest session. */
internal class DocumentExports {
    private val current = AtomicReference<ExportRequest?>()
    // Remains reserved until the old result arrives, even if its worker timed out.
    private var pendingPicker: ExportRequest? = null
    private var launch: ActivityResultLauncher<String>? = null
    private val main = android.os.Handler(android.os.Looper.getMainLooper())

    fun register(activity: MainActivity) {
        val picker = activity.registerForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri ->
            val request = pendingPicker ?: return@registerForActivityResult
            pendingPicker = null
            if (current.get() !== request || request.result.isDone) return@registerForActivityResult
            if (uri == null) {
                request.result.complete(null)
                return@registerForActivityResult
            }
            activity.lifecycleScope.launch(Dispatchers.IO) {
                val result = runCatching { request.write(activity.contentResolver, uri) }.isSuccess
                request.result.complete(result)
            }
        }
        launch = picker
        activity.lifecycle.addObserver(object : androidx.lifecycle.DefaultLifecycleObserver {
            override fun onDestroy(owner: androidx.lifecycle.LifecycleOwner) {
                if (launch === picker) launch = null
                if (activity.isFinishing) {
                    pendingPicker = null
                    current.get()?.result?.complete(null)
                }
            }
        })
    }

    fun save(reader: FileExport): Boolean? = reader.use {
        val request = ExportRequest(reader)
        if (!current.compareAndSet(null, request)) return false
        try {
            main.post {
                if (current.get() === request) runCatching {
                    check(pendingPicker == null)
                    pendingPicker = request
                    checkNotNull(launch).launch(reader.label())
                }.onFailure {
                    if (pendingPicker === request) pendingPicker = null
                    request.result.complete(false)
                }
            }
            runCatching { request.result.get(3, TimeUnit.MINUTES) }.getOrElse { false }
        } finally {
            request.result.complete(false)
            current.compareAndSet(request, null)
        }
    }
}
