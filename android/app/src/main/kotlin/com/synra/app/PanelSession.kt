package com.synra.app

import com.synra.app.bindings.ExtensionKey
import com.synra.app.bindings.Panel
import com.synra.app.bindings.PanelTree
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Main-thread lifecycle. Only one guest read or action may publish at a time. */
internal class PanelSession(
    private val scope: CoroutineScope,
    private val key: ExtensionKey,
    private val state: MutableStateFlow<PluginState>,
    private val close: (String?) -> Unit,
) {
    private val gate = Mutex()
    private var panel: Panel? = null
    private var watch: Job? = null
    private var disposed = false
    private var visible = true
    private var generation = 0L

    fun open(create: suspend () -> Panel) {
        state.value = PluginState(opened = key, busy = true)
        // Dismiss wakes changed() synchronously while Rust holds its channel lock.
        // Main.immediate would poll the same listener inside its own wake callback.
        watch = scope.launch(Dispatchers.Main) {
            try {
                val lease = create()
                if (disposed) {
                    lease.dismiss()
                    lease.close()
                    return@launch
                }
                panel = lease
                if (visible) publish(lease.tree()) else lease.hide()
                while (lease.changed()) {
                    val start = generation
                    if (visible) update(start) { lease.observe() }
                }
                if (!disposed) close("插件已停用或权限发生变化。")
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                if (!disposed) close("无法打开插件页面，请检查启用状态。")
            }
        }
    }

    private fun publish(tree: PanelTree) {
        state.value = PluginState(opened = key, tree = tree)
    }

    private suspend fun update(start: Long, request: suspend () -> PanelTree?) {
        fun current() = !disposed && visible && start == generation
        gate.withLock {
            if (!current()) return
            try {
                val tree = request()
                if (tree != null && current()) publish(tree)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                if (current()) close("页面操作已失效，请重新打开插件。")
            }
        }
    }

    fun submit(token: String, node: UInt, value: String?) {
        val lease = panel ?: return
        val screen = state.value
        if (!visible || screen.busy || screen.tree?.token != token) return
        val start = generation
        state.value = screen.copy(busy = true)
        scope.launch {
            update(start) {
                if (state.value.tree?.token == token) lease.dispatch(token, node, value) else null
            }
        }
    }

    fun hide() {
        visible = false
        generation++
        state.value = PluginState(opened = key, busy = true)
        panel?.hide()
    }

    fun resume() {
        visible = true
        val lease = panel ?: return
        val start = generation
        scope.launch { update(start) { lease.refresh() } }
    }

    fun dispose() {
        disposed = true
        watch?.cancel()
        panel?.dismiss()
        panel?.close()
        panel = null
    }
}
