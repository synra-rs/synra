package com.synra.app

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.*

@Composable
internal fun ColumnScope.PluginScreen(catalog: PluginCatalog, state: PluginState, model: PluginViewModel) {
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) model.importPackage(uri)
    }
    if (state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
    state.progress?.let { Text(it, Modifier.padding(vertical = 8.dp)) }
    state.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
    if (state.opened != null) {
        val plugin = catalog.installed.find { it.key == state.opened && it.active }
        if (plugin != null) {
            Text(plugin.title, style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(plugin.key.id, color = MaterialTheme.colorScheme.onSurfaceVariant)
            state.tree?.let { PluginPanel(it, !state.busy, model::submit) }
        } else {
            LaunchedEffect(state.opened) { model.closePanel("插件状态已变化。") }
        }
        return
    }
    val review = catalog.review
    when {
        catalog.failed -> Text("无法读取插件目录。")
        !catalog.ready -> LinearProgressIndicator(Modifier.fillMaxWidth())
        review != null -> PackageReview(review, !state.busy) { model.decide(review, it) }
        else -> LazyColumn(
            verticalArrangement = Arrangement.spacedBy(12.dp),
            contentPadding = PaddingValues(bottom = 24.dp),
        ) {
            item {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("插件", style = MaterialTheme.typography.titleLarge, modifier = Modifier.weight(1f))
                    Button({ picker.launch(arrayOf("*/*")) }, enabled = !state.busy) { Text("导入插件包") }
                }
            }
            if (catalog.installed.isEmpty()) {
                item {
                    Text("选择 .synra 文件，核对来源和权限后安装。安装后需单独授权和启用。")
                }
            }
            items(catalog.installed, key = { it.key.id }) { plugin ->
                key(plugin.key) { PluginCard(plugin, !state.busy, model) }
            }
        }
    }
}

@Composable
private fun PluginCard(plugin: Extension, ready: Boolean, model: PluginViewModel) {
    var permissions by remember { mutableStateOf(false) }
    var confirm by remember { mutableStateOf<ExtensionAction?>(null) }
    val status = when {
        plugin.failed -> "加载失败"
        plugin.active -> "运行中"
        plugin.enabled -> "已启用"
        plugin.approved -> "已授权"
        else -> "待授权"
    }
    Card {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(plugin.title, style = MaterialTheme.typography.titleLarge)
            Text(plugin.key.id, style = MaterialTheme.typography.bodySmall)
            Text("${plugin.version}  ·  $status", color = MaterialTheme.colorScheme.primary)
            if (plugin.hasView && plugin.active) {
                Button({ model.open(plugin) }, modifier = Modifier.fillMaxWidth(), enabled = ready) {
                    Text("打开插件")
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                OutlinedButton({ permissions = true }, enabled = ready) { Text("权限") }
                if (plugin.enabled) {
                    OutlinedButton({ model.change(plugin, ExtensionAction.Disable) }, enabled = ready) { Text("停用") }
                } else if (plugin.approved) {
                    Button({ model.change(plugin, ExtensionAction.Enable) }, enabled = ready) { Text("启用") }
                }
            }
            Row {
                if (plugin.approved) {
                    TextButton({ confirm = ExtensionAction.Revoke }, enabled = ready) { Text("撤销授权") }
                }
                if (!plugin.enabled) {
                    TextButton({ confirm = ExtensionAction.Remove }, enabled = ready) { Text("卸载") }
                }
            }
        }
    }
    if (permissions) {
        PermissionDialog(plugin, { permissions = false }) {
            permissions = false
            model.change(plugin, ExtensionAction.Consent(it))
        }
    }
    confirm?.let { action ->
        val verb = if (action == ExtensionAction.Revoke) "停用并撤销授权" else "卸载"
        AlertDialog(
            onDismissRequest = { confirm = null },
            title = { Text("确认$verb？") },
            text = { Text(plugin.key.id) },
            confirmButton = {
                TextButton({
                    confirm = null
                    model.change(plugin, action)
                }, enabled = ready) { Text(verb) }
            },
            dismissButton = { TextButton({ confirm = null }) { Text("取消") } },
        )
    }
}
