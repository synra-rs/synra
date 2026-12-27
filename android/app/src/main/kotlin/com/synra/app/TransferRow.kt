package com.synra.app

import android.os.SystemClock
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.*
import kotlinx.coroutines.delay
import java.util.Locale

internal val Home.incoming get() = (requests + packages).sortedBy { it.token }
internal val IncomingTransfer.awaiting get() =
    status == TransferStatus.PENDING || status == TransferStatus.REVIEWING

internal fun transferSize(bytes: ULong) = when {
    bytes < 1024uL -> "$bytes B"
    bytes < 1048576uL -> String.format(Locale.ROOT, "%.1f KiB", bytes.toDouble() / 1024)
    else -> String.format(Locale.ROOT, "%.1f MiB", bytes.toDouble() / 1048576)
}

internal val IncomingTransfer.summary get() = when (status) {
    TransferStatus.PENDING -> if (packageOffer) "待审核插件包" else "待接收"
    TransferStatus.REVIEWING -> "待确认安装"
    TransferStatus.REQUEST_FAILED -> "未能获取文件，请检查对方选择的文件、插件和连接"
    TransferStatus.REQUESTING -> "等待设备响应"
    TransferStatus.RECEIVING -> when {
        review != null -> "正在安装"
        received >= total -> "正在校验"
        else -> "接收中 · ${transferSize(received)} / ${transferSize(total)}"
    }
    TransferStatus.CANCELLING -> "正在取消"
    TransferStatus.RECEIVED -> if (packageOffer) "已安装并启用" else "已交付插件"
    TransferStatus.DECLINED -> "已拒绝"
    TransferStatus.EXPIRED -> "请求已过期"
    TransferStatus.CANCELLED -> "已取消或对端已断开"
    TransferStatus.STORAGE_FULL -> "存储空间不足，请清理后重试"
    TransferStatus.WRITE_DENIED -> "无法写入，请检查存储权限"
    TransferStatus.STORAGE_FAILED -> "保存失败，请检查存储空间"
    TransferStatus.INVALID_PACKAGE -> "插件校验失败，请核对版本、签名和所需权限"
    TransferStatus.INSTALL_FAILED -> "安装或启用失败，请在插件页检查状态和权限"
    TransferStatus.FAILED -> "传输中断，请检查设备连接"
}

@Composable
internal fun ReceiveDetails(row: IncomingTransfer, deliveredAt: Long) {
    val palette = MaterialTheme.colorScheme
    Text(row.label, style = MaterialTheme.typography.titleMedium)
    Text("来自 ${row.peerName} · ${transferSize(row.total)}")
    row.recipient?.let { Text("接收插件 · $it") }
    Text("${row.address}\n${row.peerId}", style = MaterialTheme.typography.bodySmall, color = palette.onSurfaceVariant)
    if (row.packageOffer) {
        HorizontalDivider()
        val review = row.review
        if (review == null) {
            Text("先接收并校验插件包。核对发布者和权限后，再决定是否安装。")
        } else {
            Text("声明的发布者 · ${review.publisher}")
            Text(review.fingerprint?.let { "签名已校验 · $it" } ?: "未签名，无法验证发布者身份")
            Text("安装并启用后将授予以下权限", style = MaterialTheme.typography.labelLarge)
            Text(review.grants.joinToString("\n").ifEmpty { "无需授权" })
        }
    }
    if (row.packageOffer) {
        Text("插件包连接未加密，请先核对发送设备和来源。", color = palette.error)
    } else {
        Text("文件通过配对验证的加密连接接收。请核对文件和接收插件。")
    }
    val end = deliveredAt + row.remainingMs.toLong()
    val seconds by produceState(0L, end) {
        do {
            value = ((end - SystemClock.elapsedRealtime() + 999) / 1000).coerceAtLeast(0)
            delay(1000)
        } while (value > 0)
    }
    Text(if (seconds > 0) "剩余 ${seconds} 秒" else "正在检查请求状态", style = MaterialTheme.typography.bodySmall)
}

@Composable
internal fun ReceiveButton(row: IncomingTransfer, ready: Boolean, receive: (ReceiveAction) -> Unit) {
    val install = row.status == TransferStatus.REVIEWING
    val label = when {
        install -> "接收并启用"
        row.packageOffer -> "接收并审核"
        else -> "接收"
    }
    SynraButton(
        { receive(if (install) ReceiveAction.INSTALL else ReceiveAction.ACCEPT) },
        enabled = ready && (!install || row.review != null),
    ) { Text(label) }
}

@Composable
internal fun TransferProgress(row: IncomingTransfer, ready: Boolean, receive: (ReceiveAction) -> Unit) {
    if (row.status == TransferStatus.REQUESTING || (row.status == TransferStatus.RECEIVING && row.review == null)) {
        TextButton({ receive(ReceiveAction.CANCEL) }, enabled = ready) { Text("取消接收") }
    }
}

@Composable
internal fun TransferRow(
    row: IncomingTransfer,
    deliveredAt: Long,
    ready: Boolean,
    receive: (ReceiveAction) -> Unit,
) {
    SynraPanel {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (row.awaiting) {
                ReceiveDetails(row, deliveredAt)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    SynraOutline({ receive(ReceiveAction.DECLINE) }, enabled = ready) { Text("拒绝") }
                    ReceiveButton(row, ready, receive)
                }
            } else {
                Text(row.label, style = MaterialTheme.typography.titleMedium)
                Text("来自 ${row.peerName} · ${row.summary}")
                if (row.active) {
                    if (row.status == TransferStatus.REQUESTING) {
                        LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                    } else LinearProgressIndicator(
                        progress = { row.received.toFloat() / row.total.coerceAtLeast(1uL).toFloat() },
                        modifier = Modifier.fillMaxWidth(),
                    )
                    TransferProgress(row, ready, receive)
                }
            }
        }
    }
}
