package dev.gpui.mobile

import android.app.Activity
import android.content.ContentResolver
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Looper
import android.provider.OpenableColumns
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.lifecycle.lifecycleScope
import com.synra.app.forEachChunk
import com.synra.app.openDocument
import com.synra.app.readProvider
import java.io.File
import java.nio.file.Files
import java.util.concurrent.CompletableFuture
import java.util.concurrent.atomic.AtomicReference
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout

/** The GPUI Android backend calls openFiles on a worker, once for each user gesture. */
class GpuiPathPicker : ComponentActivity() {
    companion object {
        private const val MAX_BYTES = 256L * 1024 * 1024
        private val pending = AtomicReference<CompletableFuture<Array<String>?>?>()
        private var cleaned = false

        @JvmStatic
        fun openFiles(activity: Activity, multiple: Boolean): Array<String>? {
            check(!multiple && Looper.myLooper() != Looper.getMainLooper())
            val result = CompletableFuture<Array<String>?>()
            check(pending.compareAndSet(null, result))
            try {
                activity.runOnUiThread {
                    runCatching {
                        activity.startActivity(Intent(activity, GpuiPathPicker::class.java))
                    }.onFailure { result.completeExceptionally(it) }
                }
                return result.get()
            } finally {
                pending.compareAndSet(result, null)
            }
        }

        @Synchronized
        private fun importRoot(context: Activity): File {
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
    }

    private val reply = pending.get()
    private val picker = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        lifecycleScope.launch {
            try {
                reply?.complete(uri?.let {
                    withContext(Dispatchers.IO) { withTimeout(120_000) { arrayOf(copyDocument(it)) } }
                })
            } catch (error: Exception) {
                reply?.completeExceptionally(error)
            } finally {
                finish()
            }
        }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        if (reply == null) finish()
        else if (state == null) picker.launch(arrayOf("*/*"))
    }

    override fun onDestroy() {
        if (isFinishing) reply?.complete(null)
        super.onDestroy()
    }

    private suspend fun copyDocument(uri: Uri): String {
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
}
