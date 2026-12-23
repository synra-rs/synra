package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.Extension
import com.synra.app.bindings.Permission
import com.synra.app.bindings.Review

@Composable
private fun Identity(publisher: String, fingerprint: String?) {
    Text("发布者  $publisher")
    Text(
        if (fingerprint == null) "未签名，无法验证来源" else "签名指纹  $fingerprint",
        color = if (fingerprint == null) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary,
    )
}

@Composable
private fun Details(item: Permission) {
    Column {
        Text(item.description, style = MaterialTheme.typography.bodyMedium)
        val kind = when {
            !item.available -> "本机不可用"
            item.optional -> "可选"
            else -> "必需"
        }
        Text("$kind · ${item.name}", style = MaterialTheme.typography.labelLarge)
        item.reason?.let { note ->
            Text("插件说明 · $note", color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
internal fun ColumnScope.PackageReview(review: Review, ready: Boolean, decide: (Boolean) -> Unit) {
    Text("审核插件包", style = MaterialTheme.typography.titleLarge)
    Column(
        Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState()).padding(vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(review.title, style = MaterialTheme.typography.titleMedium)
        Text(review.id)
        Text(review.previous?.let { "版本  $it → ${review.version}" } ?: "版本  ${review.version}")
        Identity(review.publisher, review.fingerprint)
        review.warnings.forEach { Text(it, color = MaterialTheme.colorScheme.error) }
        HorizontalDivider()
        Text("请求的权限", style = MaterialTheme.typography.titleMedium)
        review.permissions.forEach { Details(it) }
        review.missingComponent?.let { Text("本机不支持组件 $it，无法打开插件界面。") }
        if (!review.current) Text("审核已失效，请取消后重新检查。", color = MaterialTheme.colorScheme.error)
        if (review.missingRequired) {
            Text("本机缺少必需能力，无法启用此插件。", color = MaterialTheme.colorScheme.error)
        } else {
            Text("确认后授予以上本机可用权限并启用插件。仅安装你信任的插件。")
        }
    }
    Row(Modifier.fillMaxWidth().padding(vertical = 12.dp), horizontalArrangement = Arrangement.End) {
        TextButton({ decide(false) }, enabled = ready) { Text("放弃") }
        SynraButton({ decide(true) }, enabled = ready && review.current && !review.missingRequired) { Text("安装并启用") }
    }
}

@Composable
internal fun PermissionDialog(plugin: Extension, blocked: Boolean, close: () -> Unit, approve: (List<String>) -> Unit) {
    var selected by remember(plugin.key) {
        mutableStateOf(plugin.permissions.filter { it.available && (!plugin.approved || it.granted || !it.optional) }.map { it.name }.toSet())
    }
    val unsupported = plugin.permissions.any { !it.optional && !it.available }
    AlertDialog(
        onDismissRequest = close,
        title = { Text("运行权限") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(plugin.key.id)
                Identity(plugin.publisher, plugin.fingerprint)
                Text(when {
                    blocked -> "签名密钥已吊销，请先核对发布者密钥。"
                    plugin.enabled -> "调整权限前请先停用插件。"
                    unsupported -> "本机缺少必需的能力。"
                    else -> "保存后按所选权限启用插件。"
                })
                plugin.permissions.forEach { permission ->
                    val name = permission.name
                    val checked = name in selected
                    val editable = !blocked && !plugin.enabled && permission.available && permission.optional
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(
                            value = checked,
                            enabled = editable,
                            role = Role.Checkbox,
                            onValueChange = { selected = if (it) selected + name else selected - name },
                        ),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Checkbox(checked, onCheckedChange = null, enabled = editable)
                        Details(permission)
                    }
                }
            }
        },
        confirmButton = {
            if (!blocked && !plugin.enabled && !unsupported) {
                SynraButton({ approve(selected.toList()) }) { Text("保存并启用") }
            }
        },
        dismissButton = { TextButton(close) { Text("关闭") } },
    )
}
