package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.IncomingPackage
import com.synra.app.bindings.PackageAction
import com.synra.app.bindings.PackageStatus

@Composable
internal fun PackageRow(row: IncomingPackage, ready: Boolean, receive: (PackageAction) -> Unit) {
    Card {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(row.label, style = MaterialTheme.typography.titleMedium)
            Text("来自  ${row.peerName}")
            Text(row.peerId, style = MaterialTheme.typography.bodySmall)
            Text("${row.total} 字节")
            when (row.status) {
                PackageStatus.PENDING -> {
                    Text("接收后还需审核安装。请先核对发送设备。")
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton({ receive(PackageAction.DECLINE) }, enabled = ready) { Text("拒收") }
                        Button({ receive(PackageAction.ACCEPT) }, enabled = ready) { Text("接收") }
                    }
                }
                PackageStatus.RECEIVING -> {
                    Text("已接收 ${row.received} 字节")
                    TextButton({ receive(PackageAction.CANCEL) }, enabled = ready) { Text("取消接收") }
                }
                PackageStatus.RECEIVED -> {
                    Text("已接收")
                    Button({ receive(PackageAction.REVIEW) }, enabled = ready) { Text("审核安装") }
                }
                PackageStatus.DECLINED -> Text("已拒收")
                PackageStatus.EXPIRED -> Text("已过期")
                PackageStatus.CANCELLING -> Text("正在取消…")
                PackageStatus.CANCELLED -> Text("已取消")
                PackageStatus.FAILED -> Text("接收失败")
            }
        }
    }
}
