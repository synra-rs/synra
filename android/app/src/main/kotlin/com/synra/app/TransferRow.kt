package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.IncomingTransfer
import com.synra.app.bindings.ReceiveAction
import com.synra.app.bindings.TransferStatus

@Composable
internal fun TransferRow(row: IncomingTransfer, ready: Boolean, packageOffer: Boolean, receive: (ReceiveAction) -> Unit) {
    Card {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(row.label, style = MaterialTheme.typography.titleMedium)
            Text("来自  ${row.peerName}")
            Text(row.peerId, style = MaterialTheme.typography.bodySmall)
            Text("${row.total} 字节")
            when (row.status) {
                TransferStatus.PENDING -> {
                    Text(if (packageOffer) "接收后还需审核安装。请先核对发送设备。" else "接收后保存到 Synra 收件箱。请先核对发送设备。")
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton({ receive(ReceiveAction.DECLINE) }, enabled = ready) { Text("拒收") }
                        Button({ receive(ReceiveAction.ACCEPT) }, enabled = ready) { Text("接收") }
                    }
                }
                TransferStatus.RECEIVING -> {
                    Text("已接收 ${row.received} 字节")
                    TextButton({ receive(ReceiveAction.CANCEL) }, enabled = ready) { Text("取消接收") }
                }
                TransferStatus.RECEIVED -> {
                    Text("已接收")
                    if (packageOffer) Button({ receive(ReceiveAction.REVIEW) }, enabled = ready) { Text("审核安装") }
                }
                TransferStatus.DECLINED -> Text("已拒收")
                TransferStatus.EXPIRED -> Text("已过期")
                TransferStatus.CANCELLING -> Text("正在取消…")
                TransferStatus.CANCELLED -> Text("已取消")
                TransferStatus.FAILED -> Text("接收失败")
            }
        }
    }
}
