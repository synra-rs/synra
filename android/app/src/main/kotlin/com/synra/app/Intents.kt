package com.synra.app

import android.content.Context
import android.content.Intent
import com.synra.app.bindings.Documents
import com.synra.app.bindings.incomingDocuments
import com.synra.app.bindings.incomingLink
import com.synra.app.bindings.incomingText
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
                incomingLink(links.rawLink.orEmpty())
                return
            }
            if (intent.action == Intent.ACTION_SEND && intent.type == "text/plain" &&
                !intent.hasExtra(Intent.EXTRA_STREAM) && intent.hasExtra(Intent.EXTRA_TEXT)
            ) {
                require(intent.data == null && intent.selector == null)
                val text = requireNotNull(intent.getCharSequenceExtra(Intent.EXTRA_TEXT)).toString()
                intent.clipData?.let { data ->
                    require(data.itemCount == 1)
                    val item = data.getItemAt(0)
                    require(item.uri == null && item.intent == null && item.text?.toString() == text)
                }
                require(text.length <= 4096)
                incomingText(text)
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
