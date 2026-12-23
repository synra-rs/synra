package com.synra.app

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Build
import android.widget.Toast
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.synra.app.bindings.Home

@Composable
internal fun CopyDeviceLink(id: String) {
    val context = LocalContext.current
    TextButton(
        onClick = {
            val message = try {
                val clip = ClipData.newPlainText("Synra 设备链接", deviceLink(id))
                context.getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
                if (Build.VERSION.SDK_INT < 33) "已复制设备链接" else null
            } catch (_: RuntimeException) {
                "无法复制设备链接"
            }
            if (message != null) Toast.makeText(context, message, Toast.LENGTH_SHORT).show()
        },
        enabled = isDeviceId(id),
    ) { Text("复制设备链接") }
}

@Composable
internal fun DeviceLinkBar(home: Home, model: HomeViewModel, locate: (String) -> Unit) {
    val links = model.links
    val request by links.screen.collectAsStateWithLifecycle()
    val link = request ?: return
    val id = link.id
    var expanded by remember(link, home.epoch) { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(
            if (id == null) "无法识别设备链接" else "设备链接 · ${id.takeLast(8)}",
            modifier = Modifier.weight(1f),
            style = MaterialTheme.typography.bodyMedium,
        )
        if (id != null) TextButton({ expanded = true }) { Text("查看链接") }
        TextButton({ links.dismiss(link) }) { Text("忽略") }
    }
    if (!expanded || id == null) return
    val own = id == home.localId
    val peer = remember(home.devices, home.devicesUnavailable, id) {
        if (home.devicesUnavailable) null else home.devices.firstOrNull { it.id == id }
    }
    AlertDialog(
        onDismissRequest = { expanded = false },
        title = { Text("设备链接") },
        text = {
            Column(
                Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(id, style = MaterialTheme.typography.bodySmall)
                Text(when {
                    own -> "这是本机的设备链接。"
                    home.devicesUnavailable -> "暂时无法读取设备，请返回设备页重试。"
                    peer != null -> "${peer.name} · ${peer.group.label}"
                    home.scanRequest != null -> "正在扫描附近的设备…"
                    else -> "未找到这台设备。请确认双方已打开 Synra 并连接同一局域网。"
                })
                if (!own) Text(
                    "链接只能定位设备，无法验证身份。配对前请当面核对设备与配对码。",
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        },
        dismissButton = { TextButton({ links.dismiss(link) }) { Text("忽略") } },
        confirmButton = {
            when {
                own || home.devicesUnavailable ->
                    TextButton({ expanded = false }) { Text("返回") }
                peer != null -> SynraButton({
                    if (links.dismiss(link)) locate(id)
                }) { Text("查看设备") }
                else -> SynraButton(
                    onClick = {
                        if (links.screen.value === link) {
                            expanded = false
                            model.scan(home.epoch, null)
                        }
                    },
                    enabled = home.scanRequest == null,
                ) { Text("扫描查找") }
            }
        },
    )
}
