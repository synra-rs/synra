package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.Home
import com.synra.app.bindings.nameDraft
import com.synra.app.bindings.NameProblem

data class DeviceNameEdit(
    val epoch: String,
    val baseline: String,
    val limit: Int,
    val input: TextFieldValue = TextFieldValue(baseline, TextRange(0, baseline.length)),
    val discarding: Boolean = false,
    val saving: Boolean = false,
    val failed: Boolean = false,
) {
    constructor(home: Home) : this(home.epoch, home.localName, home.nameMaxBytes.toInt())

    val dirty get() = input.text != baseline
    private val draft = nameDraft(input.text, baseline)
    val bytes = draft.bytes
    val issue = when (draft.issue) {
        NameProblem.EMPTY -> "请输入设备名称"
        NameProblem.SINGLE_LINE -> "请输入单行名称"
        NameProblem.TOO_LONG -> "名称超过 $limit 字节"
        null -> null
    }
    val canSave get() = !saving && !discarding && draft.changed && input.composition == null

    fun onSnapshot(next: Home): DeviceNameEdit? = when {
        next.epoch != epoch -> null
        next.localName != baseline && !dirty && !saving && input.composition == null -> DeviceNameEdit(next)
        else -> this
    }
}

@Composable
internal fun DeviceNameDialog(home: Home, edit: DeviceNameEdit, model: HomeViewModel) {
    val changed = home.localName != edit.baseline
    fun dismiss() {
        model.updateName(edit, if (edit.dirty) edit.copy(discarding = !edit.discarding) else null)
    }
    if (edit.discarding) {
        AlertDialog(
            onDismissRequest = ::dismiss,
            title = { Text("放弃名称修改？") },
            dismissButton = { TextButton(::dismiss) { Text("继续编辑") } },
            confirmButton = { TextButton({ model.updateName(edit, null) }) { Text("放弃修改") } },
        )
        return
    }
    AlertDialog(
        onDismissRequest = ::dismiss,
        title = { Text("本机设置") },
        text = {
            Column(
                Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text("设备 ID", style = MaterialTheme.typography.labelMedium)
                Text(home.localId, style = MaterialTheme.typography.bodySmall)
                CopyDeviceLink(home.localId)
                OutlinedTextField(
                    value = edit.input,
                    onValueChange = { model.updateName(edit, edit.copy(input = it, failed = false)) },
                    enabled = !edit.saving,
                    singleLine = true,
                    isError = edit.issue != null,
                    label = { Text("设备名称") },
                    supportingText = { Text(edit.issue ?: "${edit.bytes} / ${edit.limit} 字节") },
                )
                when {
                    changed && !edit.saving -> {
                        Text("本机名称已变化，请重新核对。", color = MaterialTheme.colorScheme.error)
                        Text("当前名称  ${home.localName}")
                        TextButton({ model.updateName(edit, DeviceNameEdit(home)) }) { Text("载入当前名称") }
                    }
                    edit.failed -> Text("保存失败，请核对名称后重试。", color = MaterialTheme.colorScheme.error)
                    else -> Text("附近设备在下次发现或配对时可看到新名称。保存时会去掉首尾空白。")
                }
            }
        },
        dismissButton = { TextButton(::dismiss, enabled = !edit.saving) { Text("取消") } },
        confirmButton = {
            TextButton({ model.saveName(edit) }, enabled = !changed && edit.canSave) {
                Text(if (edit.saving) "保存中…" else "保存")
            }
        },
    )
}
