package com.synra.app

import android.content.ContentResolver
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import com.synra.app.bindings.FileExport
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

/** Bound to one live publication. Neither the system URI nor the path enters Wasm. */
class ExportRequest internal constructor(val token: String, internal val reader: FileExport) {
    internal suspend fun write(resolver: ContentResolver, uri: Uri) {
        require(uri.scheme == ContentResolver.SCHEME_CONTENT)
        // Revalidate the grant and the file before opening the destination for writing.
        var chunk = reader.nextChunk()
        checkNotNull(resolver.openOutputStream(uri, "wt")).use { output ->
            while (chunk.isNotEmpty()) {
                currentCoroutineContext().ensureActive()
                output.write(chunk)
                chunk = reader.nextChunk()
            }
        }
    }
}

@Composable
internal fun ExportDocument(request: ExportRequest, result: (ExportRequest, Uri?) -> Unit) {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) {
        result(request, it)
    }
    var launched by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(request.token) {
        if (!launched) {
            launched = true
            try {
                launcher.launch(request.reader.label())
            } catch (_: android.content.ActivityNotFoundException) {
                result(request, null)
            }
        }
    }
}
