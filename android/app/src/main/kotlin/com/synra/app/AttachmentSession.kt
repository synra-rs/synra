package com.synra.app

import com.synra.app.bindings.ExtensionKey
import com.synra.app.bindings.FileOffer
import com.synra.app.bindings.FilePicker
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow

/** Main-thread state. One system result can return during onStart, before resume(). */
internal class AttachmentSession(
    private val scope: CoroutineScope,
    private val key: ExtensionKey,
    private val state: MutableStateFlow<PluginState>,
    private val complete: (String, Boolean, String?) -> Unit,
) {
    private var selection: FilePicker? = null
    private var timeout: Job? = null
    private var copy: Job? = null
    private var deferred: (() -> Unit)? = null
    val active get() = selection != null
    val awaitingResult get() = state.value.picker != null

    fun start(picker: FilePicker) {
        selection = picker
        state.value = PluginState(opened = key, busy = true, picker = picker, progress = "正在选择文件…")
        timeout = scope.launch {
            delay(picker.remainingMs.toLong().coerceAtLeast(1))
            if (selection == picker) finish(false, "文件选择已过期，请重新选择。")
        }
    }

    fun select(picker: FilePicker, visible: Boolean, selected: Boolean, read: suspend () -> FileOffer) {
        if (state.value.picker != picker || selection != picker || deferred != null) return
        val act = {
            if (selected) readDocument(picker, read) else finish(false)
        }
        if (visible) act() else deferred = act
    }

    fun resumePicker(): Boolean {
        if (!awaitingResult) return false
        val result = deferred
        deferred = null
        result?.invoke()
        return true
    }

    private fun readDocument(picker: FilePicker, read: suspend () -> FileOffer) {
        state.value = PluginState(opened = key, busy = true, progress = "正在读取文件…")
        copy = scope.launch {
            try {
                val offer = withContext(Dispatchers.IO) { read() }
                if (selection == picker && picker.token == offer.token) {
                    state.value = PluginState(opened = key, busy = true, attachment = offer)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                if (selection == picker) finish(false, "无法读取文件，请检查文件名、可用空间和设备状态。单次上限 256 MiB。")
            }
        }
    }

    fun finish(send: Boolean, error: String? = null) {
        val token = selection?.token ?: return
        if (send && state.value.attachment?.token != token) return
        clear()
        complete(token, send, error)
    }

    fun clear() {
        selection = null
        timeout?.cancel()
        timeout = null
        copy?.cancel()
        copy = null
        deferred = null
    }
}
