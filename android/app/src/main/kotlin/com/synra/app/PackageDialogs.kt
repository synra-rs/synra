package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import com.synra.app.bindings.Device
import com.synra.app.bindings.SyncOffer
import kotlinx.coroutines.delay

private const val READ_ERROR = "暂时无法读取设备，请在设备页重试。"

private fun Device.canReceive() = nearby && group == DeviceGroup.PAIRED

internal fun destinationError(devices: List<Device>?, peer: String, name: String): String? {
    if (devices == null) return READ_ERROR
    val target = devices.find { it.id == peer && it.canReceive() }
        ?: return "目标设备已离线或配对已变化，请取消后重新检查。"
    return if (target.name != name) "目标设备名称已变化，请取消后重新核对。" else null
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
    OutgoingDialog(
        offer.token, "确认发送插件包？", "发送插件包",
        offer.peerName, offer.peerId, error, { decide(offer, it) },
    ) {
        Text(offer.pluginId)
        Text("版本  ${offer.version}")
        Text("对方同意接收后会自动安装并启用，按对方设备支持的能力授权。不会同步插件数据。")
    }
}
