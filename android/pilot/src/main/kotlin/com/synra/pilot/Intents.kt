package com.synra.pilot

import android.content.Context
import android.content.Intent
import com.synra.app.DeviceLinks
import com.synra.app.ExternalPackage
import com.synra.app.PACKAGE_MIME
import com.synra.app.bindings.Documents
import com.synra.app.bindings.incomingDocuments
import com.synra.app.bindings.incomingLink
import com.synra.app.deviceLink
import com.synra.app.sharedUris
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
            val install = intent.type == PACKAGE_MIME || intent.action == Intent.ACTION_VIEW
            require(intent.action != Intent.ACTION_VIEW || intent.type == null || intent.type == PACKAGE_MIME)
            val documents = sharedUris(intent).map { ExternalPackage(it, install && intent.type == null) }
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
            }, documents.size.toUByte(), install)
        }.onFailure { incomingLink("") }
    }
}
