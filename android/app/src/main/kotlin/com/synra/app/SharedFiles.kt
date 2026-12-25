package com.synra.app

import android.content.Intent
import androidx.compose.foundation.layout.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.material3.*
import androidx.compose.runtime.*
import com.synra.app.bindings.ControlKind
import com.synra.app.bindings.Extension
import com.synra.app.bindings.PluginCatalog

// A handler declaration selects the UI. It never grants file access.
internal fun Extension.handlesFiles() = active && hasView && sharesFiles &&
    permissions.any { it.name == "file:transfer:send" && it.granted }

internal fun PluginCatalog.fileHandlers() = installed.filter { it.handlesFiles() }

/** Temporary grants live only in this task. No path or URI reaches a plugin. */
internal class SharedFiles {
    var batch by mutableStateOf(ExternalBatch())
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
            ExternalBatch(problem = "无法读取分享的文件，请从 Synra 插件中选择文件。")
        }
        return true
    }

    fun consume(item: ExternalPackage) {
        if (first === item) batch = ExternalBatch(batch.entries.drop(1))
    }

    fun dismiss() { batch = ExternalBatch() }
}

@Composable
internal fun SharedFileEntry(catalog: PluginCatalog, state: PluginState, model: PluginViewModel) {
    val batch = model.shared.batch
    val item = batch.entries.firstOrNull()
    if (item == null && batch.problem == null) return
    val candidates = catalog.fileHandlers()
    val plugin = candidates.singleOrNull() ?: candidates.find { it.key == state.opened }
    val ready = catalog.ready && !catalog.failed && catalog.review == null
    val panel = state.tree?.takeIf { ready && plugin != null && state.opened == plugin.key }
    val file = panel?.nodes?.singleOrNull { it.kind == ControlKind.File }
    LaunchedEffect(item, ready, plugin?.key) {
        if (ready && candidates.size == 1 && state.canManage && plugin != null && item != null) model.open(plugin)
    }
    val note = when {
        batch.problem != null -> batch.problem
        !ready -> "等待插件就绪…"
        candidates.isEmpty() -> "请启用声明支持文件分享的插件，并允许发送文件。"
        plugin == null || state.opened != plugin.key -> "请打开要用来发送文件的插件。"
        file == null -> "请先选择在线电脑，或等待当前传输完成。"
        else -> "系统分享 · 待发送 ${batch.entries.size} 个文件"
    }
    SynraPanel(Modifier.fillMaxWidth().padding(vertical = 8.dp), raised = true) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            SectionTitle(R.drawable.ic_folder, note)
            if (ready && item != null && plugin == null && candidates.size > 1 && state.canManage) {
                candidates.forEach { candidate ->
                    TextButton({ model.open(candidate) }) { Text("${candidate.title} · ${candidate.key.id}") }
                }
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (item != null && panel != null && file != null) {
                    SynraButton({ model.sendShared(panel.token, file.id, item) }, enabled = !state.busy) {
                        Text("发送分享的文件")
                    }
                }
                TextButton(model.shared::dismiss, enabled = !state.busy) { Text("取消分享") }
            }
        }
    }
}
