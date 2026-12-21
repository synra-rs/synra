package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.PluginCatalog

@Composable
internal fun RetentionDialog(
    epoch: String,
    catalog: PluginCatalog,
    edit: RetentionEdit,
    busy: Boolean,
    controller: AuditController,
) {
    val current = catalog.auditDays
    val changed = current != edit.baseline
    val available = epoch == edit.epoch && catalog.ready && !catalog.failed && catalog.review == null
    val days = edit.days
    fun dismiss() {
        controller.update(edit, if (edit.dirty) edit.copy(discarding = !edit.discarding) else null)
    }
    LaunchedEffect(epoch, current, available, edit.dirty, busy) {
        when {
            epoch != edit.epoch -> controller.update(edit, null)
            available && changed && !edit.dirty -> controller.update(edit, RetentionEdit(epoch, current))
        }
    }
    if (edit.discarding) {
        AlertDialog(
            onDismissRequest = ::dismiss,
            title = { Text("放弃保留期修改？") },
            dismissButton = { TextButton(::dismiss) { Text("继续编辑") } },
            confirmButton = { TextButton({ controller.update(edit, null) }) { Text("放弃修改") } },
        )
        return
    }
    AlertDialog(
        onDismissRequest = ::dismiss,
        title = { Text("审计保留天数") },
        text = {
            Column(
                Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text("适用于本资料的所有插件。")
                Text(current?.let { "当前保留 $it 天" } ?: "保留期无效，已暂停自动清理。")
                OutlinedTextField(
                    value = edit.input,
                    onValueChange = {
                        // Keep a fifth character so a long paste invalidates the previous draft.
                        controller.update(edit, edit.copy(input = it.take(edit.validation.maximum.toString().length + 1), failure = null))
                    },
                    enabled = !busy,
                    singleLine = true,
                    isError = days == null && edit.dirty,
                    label = { Text("天数") },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    supportingText = { Text("请输入 1 到 ${edit.validation.maximum} 之间的整数") },
                )
                when {
                    !available -> Text("请先核对插件目录。")
                    changed -> {
                        Text("保留期已变化，请重新核对。", color = MaterialTheme.colorScheme.error)
                        TextButton({ controller.update(edit, RetentionEdit(epoch, current)) }, enabled = !busy) {
                            Text("载入当前设置")
                        }
                    }
                    edit.validation.shortens ->
                        Text("保存将永久删除超过新保留期的审计记录。", color = MaterialTheme.colorScheme.error)
                }
                edit.failure?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        dismissButton = { TextButton(::dismiss, enabled = !busy) { Text("取消") } },
        confirmButton = {
            TextButton(
                { controller.save(edit) },
                enabled = available && !changed && !busy && edit.dirty && days != null,
            ) { Text(if (busy) "保存中…" else "保存") }
        },
    )
}
