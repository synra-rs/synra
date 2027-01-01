package com.synra.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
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
fun DeviceRow(device: Device, enabled: Boolean, pair: () -> Unit, remove: (Device) -> Unit) {
    val group = device.group
    val label = when (group) {
        DeviceGroup.BLOCKED -> "解除屏蔽"
        DeviceGroup.PAIRED -> "解除配对"
        DeviceGroup.NEARBY -> "配对"
        DeviceGroup.HISTORY -> "移除记录"
        else -> null
    }
    val status = when {
        group == DeviceGroup.BLOCKED -> "已屏蔽"
        group == DeviceGroup.PAIRED && device.nearby -> "已配对 · 附近"
        group == DeviceGroup.PAIRED -> "已配对 · 离线"
        else -> device.group.label
    }
    var details by remember(device.id, device.name, group, enabled) { mutableStateOf(false) }
    var confirm by remember(device.id, device.name, group, enabled) { mutableStateOf(false) }
    SynraPanel {
        Row(
            Modifier.fillMaxWidth().clickable(enabled = enabled, onClickLabel = "查看设备详情") { details = true }
                .padding(start = 16.dp, end = 6.dp, top = 12.dp, bottom = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val mobile = device.platform.lowercase() in listOf("android", "ios", "ipados", "mobile")
            IconTile(if (mobile) R.drawable.ic_mobile else R.drawable.ic_laptop)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(device.name, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(
                    "$status · ${device.platform} · ${device.id.takeLast(8)}",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (group == DeviceGroup.NEARBY) {
                TextButton(pair, enabled = enabled) { Text("配对") }
            } else {
                Text("›", Modifier.padding(horizontal = 12.dp), style = MaterialTheme.typography.headlineSmall)
            }
        }
    }
    if (details) {
        AlertDialog(
            onDismissRequest = { details = false },
            title = { Text(device.name, maxLines = 2, overflow = TextOverflow.Ellipsis) },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("$status · ${device.platform}")
                    Text(device.id, style = MaterialTheme.typography.bodySmall)
                }
            },
            dismissButton = { TextButton({ details = false }) { Text("关闭") } },
            confirmButton = {
                if (label != null) TextButton({
                    details = false
                    if (group == DeviceGroup.NEARBY) pair() else confirm = true
                }, enabled = enabled) { Text(label) }
            },
        )
    }
    if (confirm && label != null) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text("确认$label？") },
            text = {
                val effect = when (group) {
                    DeviceGroup.PAIRED -> "这会中断相关传输，并通知对方解除配对。若对方离线，将在重新发现后重试。"
                    DeviceGroup.HISTORY -> "仅移除本机上的这条发现记录。再次发现该设备时，它会重新出现在附近。"
                    else -> "解除屏蔽后可再次收到配对请求。"
                }
                Text("${device.name}\n${device.id}\n\n$effect")
            },
            dismissButton = { TextButton({ confirm = false }) { Text("取消") } },
            confirmButton = {
                SynraButton({
                    confirm = false
                    remove(device)
                }) { Text(label) }
            },
        )
    }
}

@Composable
private fun PairDetails(prompt: PairPrompt, content: @Composable () -> Unit) {
    key(prompt.request) {
        Column(
            modifier = Modifier.verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(prompt.peerName, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(prompt.peerId, style = MaterialTheme.typography.bodySmall)
            content()
        }
    }
}

@Composable
fun PairDialog(
    prompt: PairPrompt,
    enabled: Boolean,
    replacing: Boolean = false,
    send: (DeviceAction, String) -> Unit,
) {
    var blocking by remember(prompt.request) { mutableStateOf(false) }
    if (blocking) {
        AlertDialog(
            onDismissRequest = { blocking = false },
            title = { Text("拒绝并屏蔽这台设备？") },
            text = {
                PairDetails(prompt) {
                    Text("解除屏蔽前将拒绝此设备的配对请求。")
                }
            },
            dismissButton = { TextButton({ blocking = false }) { Text("返回核对") } },
            confirmButton = {
                TextButton({ send(DeviceAction.BLOCK, prompt.request) }, enabled = enabled) { Text("确认屏蔽") }
            },
        )
        return
    }
    val refuse = if (prompt.incoming) DeviceAction.DECLINE else DeviceAction.CANCEL
    fun decline() { if (enabled) send(refuse, prompt.request) }
    AlertDialog(
        onDismissRequest = ::decline,
        title = { Text(if (replacing) "对方请求重新配对" else if (prompt.incoming) "核对配对码" else "等待对方确认") },
        text = {
            PairDetails(prompt) {
                Text(prompt.code, fontFamily = FontFamily.Monospace, fontSize = 32.sp, letterSpacing = 4.sp)
                Text("请当面核对两台设备上的六位码。认识对方且数字一致时再确认。")
                Text(
                    "请使用可信网络。文字和插件同步仍为明文。",
                    style = MaterialTheme.typography.bodySmall,
                )
                Text("配对不会自动授予插件权限。", style = MaterialTheme.typography.bodySmall)
            }
        },
        dismissButton = {
            if (prompt.incoming) {
                TextButton(
                    { blocking = true },
                    enabled = enabled,
                    contentPadding = PaddingValues(horizontal = 8.dp),
                ) { Text("拒绝并屏蔽") }
                TextButton(::decline, enabled = enabled) { Text("拒绝") }
            }
        },
        confirmButton = {
            if (prompt.incoming) {
                SynraButton({ send(DeviceAction.ACCEPT, prompt.request) }, enabled = enabled) {
                    Text(if (replacing) "数字一致，替换原配对" else "确认配对")
                }
            } else {
                TextButton(::decline, enabled = enabled) { Text("撤回请求") }
            }
        },
    )
}
