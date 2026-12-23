package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.LiveRegionMode
import com.synra.app.bindings.IncomingTransfer
import com.synra.app.bindings.ReceiveAction
import com.synra.app.bindings.TransferStatus

@Composable
internal fun TransferRow(row: IncomingTransfer, ready: Boolean, packageOffer: Boolean, receive: (ReceiveAction) -> Unit) {
    SynraPanel {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(row.label, style = MaterialTheme.typography.titleMedium)
            Text("来自  ${row.peerName}")
            Text(row.peerId, style = MaterialTheme.typography.bodySmall)
            Text("${row.total} 字节")
            when (row.status) {
                TransferStatus.PENDING -> {
                    Text(if (packageOffer) "接收后自动安装，授予本机可用权限并启用。仅接收你信任的插件。" else "接收后保存到 Synra 收件箱。")
                    Text(
                        "当前连接未加密，请先核对发送设备和文件来源。",
                        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                        color = MaterialTheme.colorScheme.error,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        SynraOutline({ receive(ReceiveAction.DECLINE) }, enabled = ready) { Text("拒收") }
                        SynraButton({ receive(ReceiveAction.ACCEPT) }, enabled = ready) { Text(if (packageOffer) "接收并启用" else "接收") }
                    }
                }
                TransferStatus.RECEIVING -> {
                    val received = row.received
                    val total = row.total
                    if (total > 0uL && received < total) {
                        LinearProgressIndicator(
                            progress = { (received.toDouble() / total.toDouble()).toFloat() },
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Text("已接收 $received / $total 字节")
                    } else {
                        LinearProgressIndicator(Modifier.fillMaxWidth())
                        Text("正在校验文件…")
                    }
                    TextButton({ receive(ReceiveAction.CANCEL) }, enabled = ready) { Text("取消接收") }
                }
                TransferStatus.RECEIVED -> {
                    Text(if (packageOffer) "已同步并启用" else "已接收")
                }
                TransferStatus.DECLINED -> Text("已拒收")
                TransferStatus.EXPIRED -> Text("已过期")
                TransferStatus.CANCELLING -> Text("正在取消…")
                TransferStatus.CANCELLED -> Text("已取消")
                TransferStatus.STORAGE_FULL -> Text("本机空间不足，未保存文件。请释放空间后让对方重发。")
                TransferStatus.WRITE_DENIED -> Text("本机无法写入文件。请检查存储权限后让对方重发。")
                TransferStatus.STORAGE_FAILED -> Text("本机保存失败。请检查收件箱是否可用后让对方重发。")
                TransferStatus.FAILED -> Text("接收失败")
            }
        }
    }
}
