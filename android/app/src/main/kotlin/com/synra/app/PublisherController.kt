package com.synra.app

import com.synra.app.bindings.PublisherKey
import com.synra.app.bindings.PublisherTrust
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class PublisherPrompt(
    val request: String,
    val signer: PublisherKey,
    val next: PublisherTrust,
    val affected: List<String>,
)

data class PublisherView(val prompt: PublisherPrompt? = null)

internal class PublisherController(
    private val app: SynraApplication,
    private val scope: CoroutineScope,
    private val state: MutableStateFlow<PluginState>,
    private val foreground: () -> Boolean,
) {
    fun open() {
        if (foreground() && state.value.canManage) state.value = PluginState(keys = PublisherView())
    }

    fun ask(prompt: PublisherPrompt) {
        val view = state.value.keys ?: return
        if (!foreground() || state.value.busy || view.prompt != null) return
        state.value = PluginState(keys = PublisherView(prompt))
    }

    fun cancel() {
        if (state.value.keys?.prompt != null) state.value = PluginState(keys = PublisherView())
    }

    fun back() {
        val view = state.value.keys ?: return
        if (view.prompt != null) cancel() else state.value = state.value.copy(keys = null)
    }

    fun confirm(prompt: PublisherPrompt) {
        if (!foreground() || state.value.busy || state.value.keys?.prompt !== prompt) return
        state.value = PluginState(keys = PublisherView(), busy = true, progress = "正在更新密钥记录…")
        scope.launch {
            try {
                withContext(Dispatchers.IO) {
                    app.host().decidePublisher(prompt.request, prompt.signer, prompt.next)
                }
                state.value = PluginState(keys = state.value.keys, notice = "已更新密钥记录")
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                state.value = PluginState(keys = state.value.keys, error = "无法更新密钥，请重新核对指纹和当前记录。")
            }
        }
    }
}
