package com.synra.app

import android.content.ContentResolver
import android.net.Uri
import com.synra.app.bindings.ControlKind
import com.synra.app.bindings.FileOffer
import com.synra.app.bindings.FilePicker
import com.synra.app.bindings.ExtensionKey
import com.synra.app.bindings.Panel
import com.synra.app.bindings.PanelTree
import com.synra.app.bindings.SendProblem
import com.synra.app.bindings.SyncOffer
import com.synra.app.bindings.TouchOffer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Main-thread lifecycle. Only one guest read or action may publish at a time. */
internal class PanelSession(
    private val scope: CoroutineScope,
    private val key: ExtensionKey,
    private val state: MutableStateFlow<PluginState>,
    private val clipboard: com.synra.app.bindings.PhoneClipboard? = null,
    private val close: (String?) -> Unit,
) {
    private val gate = Mutex()
    private val files = AttachmentSession(scope, key, state, ::finishSelection)
    private var panel: Panel? = null
    private var watch: Job? = null
    private var exporting: ExportRequest? = null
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
                clipboard?.let { lease.attachClipboard(it) }
                if (visible) publish(lease.tree()) else lease.hide()
                while (lease.changed()) {
                    val start = generation
                    if (visible && !files.active && exporting == null) {
                        panelMark("changed")
                        update(start) { lease.observe()?.also { panelMark("observed") } }
                    }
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
        val request = panel?.takeExport(tree.token)?.let { ExportRequest(tree.token, it) }
        exporting = request
        state.value = PluginState(
            opened = key, tree = tree, offer = tree.syncOffer, busy = request != null, export = request,
        )
    }

    private suspend fun update(start: Long, request: suspend () -> PanelTree?) {
        fun current() = !disposed && visible && start == generation
        gate.withLock {
            if (!current() || exporting != null) return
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

    fun touchOffer(token: String, node: UInt): TouchOffer? {
        val screen = state.value
        if (disposed || !visible || screen.busy || screen.tree?.token != token) return null
        return runCatching { panel?.touchOffer(token, node) }.getOrNull()
    }

    fun submit(token: String, node: UInt, value: String?) {
        val lease = panel ?: return
        val screen = state.value
        if (!visible || screen.busy || screen.offer != null || screen.tree?.token != token) return
        if (screen.tree.nodes.any { it.id == node && it.kind == ControlKind.File }) {
            beginSelection(lease, token, node)
            return
        }
        panelMark("submit")
        val start = generation
        state.value = screen.copy(busy = true)
        scope.launch {
            update(start) {
                if (state.value.tree?.token != token) return@update null
                lease.dispatch(token, node, value).also { panelMark("dispatched") }
            }
        }
    }

    fun problem(token: String): SendProblem? {
        val lease = panel ?: return SendProblem.EXPIRED
        return lease.sendProblem(token)
    }

    fun resolve(offer: SyncOffer, send: Boolean) {
        val lease = panel ?: return
        if (!visible || state.value.offer?.token != offer.token) return
        val start = generation
        state.value = state.value.copy(offer = null, busy = true, progress = if (send) sendingPackage else null)
        scope.launch {
            gate.withLock {
                if (disposed || start != generation || state.value.tree?.syncOffer?.token != offer.token) {
                    return@withLock
                }
                val result = withContext(Dispatchers.IO) {
                    packageResult(send) { lease.decideSync(offer.token, send) }
                }
                if (!disposed && start == generation) {
                    state.value = result.copy(opened = key, tree = state.value.tree?.copy(syncOffer = null))
                }
            }
        }
    }

    fun share(token: String, node: UInt, item: ExternalPackage, context: android.content.Context, consume: () -> Unit) {
        val lease = panel ?: return
        val screen = state.value
        if (!visible || screen.busy || screen.offer != null || screen.tree?.token != token) return
        if (screen.tree.sharedFileNode != node) return
        beginSelection(lease, token, node) { picker ->
            consume()
            files.select(picker, visible, true) {
                item.checkAccess(context)
                lease.readSelection(picker, context.contentResolver, item.uri)
            }
        }
    }

    private fun beginSelection(lease: Panel, token: String, node: UInt, shared: ((FilePicker) -> Unit)? = null) {
        val start = generation
        state.value = state.value.copy(busy = true)
        scope.launch {
            update(start) {
                if (state.value.tree?.token != token) return@update null
                val picker = try {
                    withContext(Dispatchers.IO) { lease.beginFile(token, node) }
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    val tree = lease.refresh()
                    if (start == generation && !disposed) {
                        state.value = PluginState(opened = key, tree = tree, error = "无法选择文件，请核对设备和权限。")
                    }
                    return@update null
                }
                if (start == generation && !disposed) {
                    files.start(picker)
                    shared?.invoke(picker)
                }
                null
            }
        }
    }

    fun selected(picker: FilePicker, uri: Uri?, resolver: ContentResolver) {
        val lease = panel ?: return
        files.select(picker, visible, uri != null) {
            lease.readSelection(picker, resolver, checkNotNull(uri))
        }
    }

    fun decideFile(offer: FileOffer, send: Boolean) {
        if (visible && state.value.attachment?.token == offer.token) files.finish(send)
    }

    private fun finishSelection(token: String, send: Boolean, error: String?) {
        val lease = panel ?: return
        val start = generation
        state.value = PluginState(opened = key, busy = true)
        if (!visible) {
            lease.hide()
            return
        }
        scope.launch {
            update(start) {
                val tree = lease.decideFile(token, send)
                if (start == generation && !disposed) {
                    state.value = PluginState(opened = key, tree = tree, error = error)
                }
                null
            }
        }
    }

    fun exported(request: ExportRequest, uri: Uri?, resolver: ContentResolver) {
        if (disposed || exporting !== request || state.value.export !== request) return
        state.value = state.value.copy(export = null)
        scope.launch {
            val notice = try {
                if (uri != null) {
                    withContext(Dispatchers.IO) { request.write(resolver, uri) }
                    "已另存到所选位置。"
                } else null
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                "另存失败，请检查权限、文件状态和剩余空间。"
            } finally {
                request.reader.close()
            }
            if (!disposed && exporting === request) {
                exporting = null
                state.value = state.value.copy(busy = false, notice = notice)
                if (!visible) panel?.hide()
            }
        }
    }

    fun hide() {
        visible = false
        generation++
        // Only a system picker handoff survives onStop, with every guest control frozen.
        if (files.awaitingResult || exporting != null) return
        files.clear()
        state.value = PluginState(opened = key, busy = true)
        panel?.hide()
    }

    fun resume() {
        visible = true
        if (files.resumePicker() || exporting != null) return
        val lease = panel ?: return
        val start = generation
        scope.launch { update(start) { lease.refresh() } }
    }

    fun dispose() {
        disposed = true
        exporting?.reader?.close()
        exporting = null
        files.clear()
        watch?.cancel()
        panel?.dismiss()
        panel?.close()
        panel = null
    }
}
