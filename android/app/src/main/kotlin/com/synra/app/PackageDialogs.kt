package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.Device
import com.synra.app.bindings.SyncOffer
import kotlinx.coroutines.delay

private const val READ_ERROR = "暂时无法读取设备，请在设备页重试。"

private fun Device.canReceive() = nearby && paired && !blocked

internal fun destinationError(devices: List<Device>?, peer: String): String? = when {
    devices == null -> READ_ERROR
    devices.none { it.id == peer && it.canReceive() } -> "目标设备已离线或配对已变化，请检查设备连接。"
    else -> null
}

@Composable
internal fun ChoosePeer(devices: List<Device>?, dismiss: () -> Unit, choose: (Device) -> Unit) {
    val available = devices?.filter { it.canReceive() }
    AlertDialog(
        onDismissRequest = dismiss,
        title = { Text("同步到其他设备") },
        text = {
            if (available == null) {
                Text(READ_ERROR)
            } else if (available.isEmpty()) {
                Text("暂无在线的已配对设备。请先在设备页完成配对。")
            } else {
                LazyColumn(Modifier.fillMaxWidth()) {
                    items(available, key = { it.id }) { device ->
                        TextButton({ choose(device) }, modifier = Modifier.fillMaxWidth()) {
                            Column(Modifier.fillMaxWidth()) {
                                Text(device.name)
                                Text(device.id, style = MaterialTheme.typography.bodySmall)
                            }
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(dismiss) { Text("取消") } },
    )
}

@Composable
internal fun ConfirmSync(offer: SyncOffer, error: String?, decide: (SyncOffer, Boolean) -> Unit) {
    LaunchedEffect(offer.token) {
        delay(offer.remainingMs.toLong())
        decide(offer, false)
    }
    AlertDialog(
        onDismissRequest = { decide(offer, false) },
        title = { Text("确认发送插件包？") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(offer.pluginId)
                Text("版本  ${offer.version}")
                HorizontalDivider()
                Text("目标设备  ${offer.peerName}")
                Text(offer.peerId, style = MaterialTheme.typography.bodySmall)
                error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                Text("只发送插件包。对方需确认接收并独立审核，不会同步本机数据或授权。请在可信局域网内操作。")
            }
        },
        confirmButton = {
            Button({ decide(offer, true) }, enabled = error == null) { Text("发送插件包") }
        },
        dismissButton = { TextButton({ decide(offer, false) }) { Text("取消") } },
    )
}
