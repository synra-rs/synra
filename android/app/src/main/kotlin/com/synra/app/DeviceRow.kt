package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.synra.app.bindings.Device
import com.synra.app.bindings.DeviceAction
import com.synra.app.bindings.PairPrompt

@Composable
fun DeviceRow(device: Device, enabled: Boolean, send: (DeviceAction, String) -> Unit) {
    val action = when {
        device.blocked -> DeviceAction.UNBLOCK
        device.paired -> DeviceAction.FORGET
        else -> DeviceAction.PAIR
    }
    val label = when (action) {
        DeviceAction.UNBLOCK -> "解除屏蔽"
        DeviceAction.FORGET -> "解除配对"
        else -> "配对"
    }
    val status = when {
        device.blocked -> "已屏蔽"
        device.paired && device.nearby -> "已配对 · 附近"
        device.paired -> "已配对 · 离线"
        else -> "附近"
    }
    var confirm by remember(device.id, action, enabled) { mutableStateOf(false) }
    Surface(shape = RoundedCornerShape(16.dp)) {
        Row(
            Modifier.fillMaxWidth().padding(start = 16.dp, end = 6.dp, top = 12.dp, bottom = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(device.name, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(
                    "$status · ${device.platform} · ${device.id.takeLast(8)}",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            TextButton(
                enabled = enabled,
                onClick = {
                    if (action == DeviceAction.PAIR) send(action, device.id) else confirm = true
                },
            ) { Text(label) }
        }
    }
    if (confirm) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text("确认$label？") },
            text = { Text("${device.name} · ${device.id.takeLast(8)}") },
            dismissButton = { TextButton({ confirm = false }) { Text("取消") } },
            confirmButton = {
                Button({
                    confirm = false
                    send(action, device.id)
                }) { Text(label) }
            },
        )
    }
}

@Composable
fun PairDialog(prompt: PairPrompt, enabled: Boolean, send: (DeviceAction, String) -> Unit) {
    val refuse = if (prompt.incoming) DeviceAction.DECLINE else DeviceAction.CANCEL
    fun decline() { if (enabled) send(refuse, prompt.request) }
    AlertDialog(
        onDismissRequest = ::decline,
        title = { Text(if (prompt.incoming) "核对配对码" else "等待对方确认") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text("${prompt.peerName} · ${prompt.peerId.takeLast(8)}", maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(prompt.code, fontFamily = FontFamily.Monospace, fontSize = 32.sp, letterSpacing = 4.sp)
                Text("请核对两台设备上的配对码，只有完全相同才能确认。")
            }
        },
        dismissButton = {
            if (prompt.incoming) {
                TextButton(::decline, enabled = enabled) { Text("拒绝") }
            }
        },
        confirmButton = {
            if (prompt.incoming) {
                Button({ send(DeviceAction.ACCEPT, prompt.request) }, enabled = enabled) { Text("确认配对") }
            } else {
                TextButton(::decline, enabled = enabled) { Text("撤回请求") }
            }
        },
    )
}
