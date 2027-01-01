package dev.gpui.mobile

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.os.Looper
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.lifecycle.lifecycleScope
import java.util.concurrent.CompletableFuture
import java.util.concurrent.atomic.AtomicReference
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout

/** The GPUI Android backend calls openFiles on a worker, once for each user gesture. */
class GpuiPathPicker : ComponentActivity() {
    companion object {
        private val pending = AtomicReference<CompletableFuture<Array<String>?>?>()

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

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (reply == null) finish()
        else if (savedInstanceState == null) picker.launch(arrayOf("*/*"))
    }

    override fun onDestroy() {
        if (isFinishing) reply?.complete(null)
        super.onDestroy()
    }

}
