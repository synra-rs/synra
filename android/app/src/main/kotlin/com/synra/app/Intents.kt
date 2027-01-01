package com.synra.app

import android.content.Context
import android.content.Intent
import com.synra.app.bindings.Documents
import com.synra.app.bindings.incomingDocuments
import com.synra.app.bindings.incomingLink
import dev.gpui.mobile.copyDocument
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout

/** Queuing an OS request does not resolve its provider or start a transfer. */
internal object Intents {
    @JvmStatic fun receive(context: Context, intent: Intent) {
        if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        if (intent.action !in setOf(Intent.ACTION_VIEW, Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE)) return
        val app = context.applicationContext
        runCatching {
            val links = DeviceLinks()
            if (links.receive(intent)) {
                incomingLink(links.screen.value?.id?.let(::deviceLink).orEmpty())
                return
            }
            val files = SharedFiles()
            val share = files.receive(intent)
            val batch = if (share) files.batch else ExternalPackages().also { it.receive(intent) }.screen.value
            require(batch.problem == null && batch.entries.isNotEmpty())
            val documents = batch.entries
            incomingDocuments(object : Documents {
                override fun copyDocument(index: UByte): String? = runCatching {
                    val file = documents[index.toInt()]
                    runBlocking(Dispatchers.IO) {
                        withTimeout(120_000) {
                            file.checkAccess(app)
                            app.copyDocument(file.uri)
                        }
                    }
                }.getOrNull()
            }, documents.size.toUByte(), !share)
        }.onFailure { incomingLink("") }
    }
}
