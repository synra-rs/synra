package com.synra.app

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import com.synra.app.bindings.PhoneClipboard

/** Only plain text crosses the guest boundary. Never dereference URIs or intents. */
internal class PanelClipboard(context: Context) : PhoneClipboard {
    private val manager = context.getSystemService(ClipboardManager::class.java)

    override fun readText(): String? = runCatching {
        val clip = manager.primaryClip ?: return null
        if (clip.itemCount != 1) return null
        val text = clip.getItemAt(0).text ?: return null
        // One extra code unit flags oversize input. Rust rejects it before calling Wasm.
        text.take(1025).toString()
    }.getOrNull()

    override fun writeText(text: String): Boolean = runCatching {
        manager.setPrimaryClip(ClipData.newPlainText("Synra", text))
        true
    }.getOrDefault(false)
}
