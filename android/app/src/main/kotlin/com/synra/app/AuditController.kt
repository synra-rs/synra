package com.synra.app

import com.synra.app.bindings.AuditPage
import com.synra.app.bindings.ExtensionKey
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class AuditView(val key: ExtensionKey, val report: AuditPage? = null, val confirming: Boolean = false)

data class RetentionEdit(
    val epoch: String,
    val baseline: UInt?,
    val input: String = baseline?.toString().orEmpty(),
    val discarding: Boolean = false,
    val failure: String? = null,
) {
    val dirty get() = input != baseline?.toString().orEmpty()
    val days get() = input.takeIf { it.length in 1..4 && it.all { c -> c in '0'..'9' } }
        ?.toUIntOrNull()?.takeIf { it in 1u..3650u }
}

/** Only the native manager can read the trail. The guest never receives these records. */
internal class AuditController(
    private val owner: SynraApplication,
    private val scope: CoroutineScope,
    private val state: MutableStateFlow<PluginState>,
    private val foreground: () -> Boolean,
) {
    private var request: Job? = null

    fun open(key: ExtensionKey) {
        if (!foreground() || !state.value.canManage) return
        state.value = PluginState(audit = AuditView(key))
        read(key, 0u)
    }

    fun read(key: ExtensionKey, page: UInt) {
        if (state.value.audit?.confirming == false) load(key, page)
    }

    fun ask(view: AuditView) {
        if (!foreground() || state.value.busy || state.value.audit !== view ||
            view.report?.items.isNullOrEmpty()) return
        state.value = state.value.copy(audit = view.copy(confirming = true))
    }

    fun cancelConfirmation() {
        val view = state.value.audit ?: return
        if (view.confirming) state.value = state.value.copy(audit = view.copy(confirming = false))
    }

    fun clear(view: AuditView) {
        if (view.confirming && state.value.audit === view) load(view.key, null)
    }

    private fun load(key: ExtensionKey, page: UInt?) {
        if (!foreground() || state.value.busy || state.value.audit?.key != key) return
        val loading = AuditView(key)
        state.value = PluginState(busy = true, audit = loading)
        request = scope.launch {
            try {
                val report = withContext(Dispatchers.IO) {
                    val host = owner.host()
                    if (page == null) host.clearPluginAudit(key) else host.pluginAudit(key, page)
                }
                if (state.value.audit === loading) {
                    state.value = PluginState(audit = AuditView(key, report))
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                if (state.value.audit === loading) {
                    state.value = PluginState(audit = loading, error = "无法更新审计记录，请刷新后核对。")
                }
            }
        }
    }

    fun back() {
        if (state.value.audit?.confirming == true) cancelConfirmation() else close()
    }

    fun close(message: String? = null, expected: ExtensionKey? = null) {
        val current = state.value.audit ?: return
        if (expected != null && current.key != expected) return
        request?.cancel()
        request = null
        state.value = PluginState(error = message)
    }

    fun edit(epoch: String, days: UInt?) {
        if (!foreground() || !state.value.canManage) return
        state.value = PluginState(retention = RetentionEdit(epoch, days))
    }

    fun update(edit: RetentionEdit, next: RetentionEdit?) {
        if (state.value.retention !== edit || state.value.busy) return
        state.value = PluginState(retention = next)
    }

    fun save(edit: RetentionEdit) {
        if (!foreground() || state.value.retention !== edit || state.value.busy ||
            !edit.dirty || edit.discarding) return
        val days = edit.days ?: return
        state.value = PluginState(busy = true, retention = edit)
        scope.launch {
            try {
                withContext(Dispatchers.IO) {
                    owner.host().setAuditRetention(edit.epoch, edit.baseline, days)
                }
                state.value = PluginState(notice = "审计保留期已保存")
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                state.value = PluginState(retention = edit.copy(failure = "保存失败，请核对当前设置。"))
            }
        }
    }
}
