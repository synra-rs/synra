package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/** The host owns the decision. Guest content cannot replace the recipient or the warning. */
@Composable
internal fun OutgoingDialog(
    token: String,
    title: String,
    action: String,
    peerName: String,
    peerId: String,
    error: String?,
    decide: (Boolean) -> Unit,
    encrypted: Boolean = false,
    details: @Composable ColumnScope.() -> Unit,
) {
    AlertDialog(
        onDismissRequest = { decide(false) },
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                key(token) {
                    Column(
                        Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text("目标设备  $peerName")
                        Text(peerId, style = MaterialTheme.typography.bodySmall)
                        HorizontalDivider()
                        details()
                    }
                }
                if (error != null) {
                    Text(error, color = MaterialTheme.colorScheme.error)
                } else if (encrypted) {
                    Text("文件将通过配对验证的加密连接发送。请核对设备和接收插件。")
                } else {
                    Text("连接未加密。请核对接收设备，仅在可信网络发送非敏感内容。")
                }
            }
        },
        confirmButton = {
            SynraButton({ decide(true) }, enabled = error == null) { Text(action) }
        },
        dismissButton = { TextButton({ decide(false) }) { Text("取消") } },
    )
}
