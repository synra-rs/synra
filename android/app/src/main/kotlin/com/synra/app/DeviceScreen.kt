package com.synra.app

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.Device
import com.synra.app.bindings.DeviceAction
import com.synra.app.bindings.Home
import com.synra.app.bindings.TransferStatus

internal enum class DeviceGroup(val label: String) {
    ALL("全部"), NEARBY("附近"), PAIRED("已配对"), BLOCKED("已屏蔽"), HISTORY("曾见"),
}

internal val Device.group get() = when {
    blocked -> DeviceGroup.BLOCKED
    paired -> DeviceGroup.PAIRED
    nearby -> DeviceGroup.NEARBY
    else -> DeviceGroup.HISTORY
}

internal fun filterDevices(devices: List<Device>, group: DeviceGroup, query: String): List<Device> {
    val term = query.trim()
    if (term.isEmpty() && group == DeviceGroup.ALL) return devices
    // A full canonical ID from a link must never match another device's name.
    val exact = isDeviceId(term)
    return devices.filter { device ->
        (group == DeviceGroup.ALL || device.group == group) &&
            when {
                exact -> device.id == term
                term.isEmpty() -> true
                else -> device.name.contains(term, ignoreCase = true) ||
                    device.id.contains(term, ignoreCase = true) || device.platform.contains(term, ignoreCase = true)
            }
    }
}

@Composable
internal fun Devices(
    home: Home,
    state: ScreenState,
    model: HomeViewModel,
    openSynra: (() -> Unit)?,
    openFiles: () -> Unit,
) {
    val palette = MaterialTheme.colorScheme
    var group by rememberSaveable(home.epoch) { mutableStateOf(DeviceGroup.ALL) }
    var query by rememberSaveable(home.epoch) { mutableStateOf("") }
    val devices = remember(home.devices, group, query) { filterDevices(home.devices, group, query) }
    val send = { action: DeviceAction, id: String -> model.send(home.epoch, action, id) }
    val pairing = home.pairing
    val ready = !state.sending && pairing == null && state.nameEdit == null
    val list = rememberLazyListState()
    if (ready) {
        DeviceLinkBar(home, model) { id ->
            group = DeviceGroup.ALL
            query = id
            // The search box follows the local card, inbox and scan header.
            list.requestScrollToItem(3)
        }
    }
    LazyColumn(
        state = list,
        contentPadding = PaddingValues(bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item(key = "local") {
            LocalDevice(home) { model.editName(home) }
            if (openSynra != null) {
                Spacer(Modifier.height(12.dp))
                Button(openSynra, enabled = ready, modifier = Modifier.fillMaxWidth()) {
                    Text("传文字和文件")
                }
            }
        }
        item(key = "files") {
            val pending = home.files.count { it.status == TransferStatus.PENDING }
            val receiving = home.files.count { it.status == TransferStatus.RECEIVING }
            OutlinedButton(openFiles, modifier = Modifier.fillMaxWidth()) {
                Text(when {
                    pending > 0 -> "收件箱 · $pending 个文件待接收"
                    receiving > 0 -> "收件箱 · 正在接收 $receiving 个文件"
                    else -> "文件收件箱"
                })
            }
        }
        item(key = "heading") {
            if (home.devicesUnavailable) {
                OutlinedButton({ model.retryDevices(home.epoch) }, enabled = ready) { Text("重试读取设备") }
            } else {
                ScanHeader(home.scanRequest, ready) { model.scan(home.epoch, it) }
            }
        }
        if (home.devices.isNotEmpty() || query.isNotEmpty() || group != DeviceGroup.ALL) {
            item(key = "search") {
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it },
                    singleLine = true,
                    label = { Text("搜索名称、平台或设备 ID") },
                    modifier = Modifier.fillMaxWidth(),
                    trailingIcon = {
                        if (query.isNotEmpty()) TextButton({ query = "" }) { Text("清除") }
                    },
                )
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    DeviceGroup.entries.forEach { option ->
                        FilterChip(
                            selected = group == option,
                            onClick = { group = option },
                            label = { Text(option.label) },
                        )
                    }
                }
            }
        }
        val message = state.error ?: home.notice
        if (!message.isNullOrBlank()) {
            item(key = "notice") {
                Text(message, color = if (state.error == null) palette.onSurfaceVariant else palette.error)
            }
        }
        if (home.devicesUnavailable) return@LazyColumn
        if (devices.isEmpty() && (query.isNotBlank() || group != DeviceGroup.ALL)) {
            item(key = "no-result") {
                Text("未找到匹配的设备")
                TextButton({
                    query = ""
                    group = DeviceGroup.ALL
                }) { Text("显示全部设备") }
            }
        } else if (devices.isEmpty()) {
            item(key = "empty") {
                Surface(shape = RoundedCornerShape(18.dp)) {
                    Column(Modifier.fillMaxWidth().padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("正在查找附近的设备", style = MaterialTheme.typography.titleMedium)
                        Text(
                            "请在另一台设备上打开 Synra，并确保两台设备连接到同一局域网。",
                            style = MaterialTheme.typography.bodyMedium,
                            color = palette.onSurfaceVariant,
                        )
                    }
                }
            }
        }
        items(devices, key = { it.id }) { device ->
            key(home.epoch) {
                DeviceRow(
                    device,
                    ready,
                    pair = { send(DeviceAction.PAIR, device.id) },
                    remove = { model.removeDevice(home.epoch, it) },
                )
            }
        }
    }
    if (pairing != null) {
        key(pairing.request) { PairDialog(pairing, !state.sending, send) }
    } else {
        state.nameEdit?.let { DeviceNameDialog(home, it, model) }
    }
}

@Composable
internal fun ScanHeader(request: String?, ready: Boolean, submit: (String?) -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text("设备", style = MaterialTheme.typography.titleLarge, modifier = Modifier.weight(1f))
        OutlinedButton({ submit(request) }, enabled = ready) {
            Text(if (request == null) "扫描设备" else "取消扫描")
        }
    }
    if (request != null) LinearProgressIndicator(Modifier.fillMaxWidth())
}

@Composable
private fun LocalDevice(home: Home, edit: () -> Unit) {
    val palette = MaterialTheme.colorScheme
    val brush = Brush.linearGradient(listOf(Color(0xFF392573), Color(0xFF211B36)))
    Column(
        Modifier.fillMaxWidth().background(brush, RoundedCornerShape(22.dp)).padding(22.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                "本机  ·  Android",
                style = MaterialTheme.typography.labelLarge,
                color = palette.primary,
                modifier = Modifier.weight(1f),
            )
            TextButton(edit) { Text("本机设置") }
        }
        Text(
            home.localName,
            style = MaterialTheme.typography.headlineSmall,
            fontWeight = FontWeight.SemiBold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        val pairings = if (home.devicesUnavailable) {
            "暂时无法读取配对信息"
        } else {
            "已配对 ${home.devices.count { it.paired && !it.blocked }} 台"
        }
        Text("$pairings   ·   已安装 ${home.installedPlugins} 个插件", color = palette.onSurfaceVariant)
    }
}
