package com.synra.app

import android.content.Intent
import com.synra.app.bindings.Extension

// A handler declaration selects the UI. It never grants file access.
internal fun Extension.handlesFiles() = active && hasView && sharesFiles &&
    permissions.any { it.name == "file:transfer:send" && it.granted }


/** Temporary grants live only in this task. No path or URI reaches a plugin. */
internal class SharedFiles {
    var batch = ExternalBatch()
        private set
    val first get() = batch.entries.firstOrNull()

    fun receive(intent: Intent): Boolean {
        if (intent.action !in setOf(Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE) || intent.type == PACKAGE_MIME) {
            return false
        }
        if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return true
        batch = try {
            ExternalBatch(sharedUris(intent).map { ExternalPackage(it, false) })
        } catch (_: RuntimeException) {
            ExternalBatch(problem = "无法读取分享的文件，请从插件中选择文件。")
        }
        return true
    }

    fun consume(item: ExternalPackage) {
        if (first === item) batch = ExternalBatch(batch.entries.drop(1))
    }

    fun dismiss() { batch = ExternalBatch() }
}
