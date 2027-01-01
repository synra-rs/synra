package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.Device
import com.synra.app.bindings.DeviceAction
import com.synra.app.bindings.Home
import com.synra.app.bindings.DeviceIndex
import com.synra.app.bindings.indexDevices

internal typealias DeviceGroup = com.synra.app.bindings.DeviceGroup

internal val DeviceGroup.label get() = when (this) {
    DeviceGroup.ALL -> "全部"
    DeviceGroup.NEARBY -> "附近"
    DeviceGroup.PAIRED -> "已配对"
    DeviceGroup.BLOCKED -> "已屏蔽"
    DeviceGroup.HISTORY -> "曾见"
}

internal fun filterDevices(
    devices: List<Device>,
    group: DeviceGroup,
    query: String,
    index: Lazy<DeviceIndex> = lazy { indexDevices(devices) },
): List<Device> {
    if (query.isBlank() && group == DeviceGroup.ALL) return devices
    return index.value.matching(group, query).map { devices[it.toInt()] }
}

@Composable
internal fun Devices(
    home: Home,
    state: ScreenState,
    model: HomeViewModel,
) {
    val palette = MaterialTheme.colorScheme
    var group by rememberSaveable(home.epoch) { mutableStateOf(DeviceGroup.ALL) }
    var query by rememberSaveable(home.epoch) { mutableStateOf("") }
    val index = remember(home.devices) { lazy { indexDevices(home.devices) } }
    DisposableEffect(index) {
        onDispose { if (index.isInitialized()) index.value.close() }
    }
    val devices = remember(index, group, query) { filterDevices(home.devices, group, query, index) }
    val send = { action: DeviceAction, id: String -> model.send(home.epoch, action, id) }
    val pairing = home.pairing
    val ready = !state.sending && pairing == null && state.nameEdit == null
    val list = rememberLazyListState()
    if (ready) {
        DeviceLinkBar(home, model) { id ->
            group = DeviceGroup.ALL
            query = id
            list.requestScrollToItem(1)
        }
    }
    LazyColumn(
        state = list,
        contentPadding = PaddingValues(bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item(key = "heading") {
            if (home.devicesUnavailable) {
                PageHeader(Page.Devices) {
                    SynraButton({ model.retryDevices(home.epoch) }, enabled = ready) { Text("重试读取设备") }
                }
            } else {
                ScanHeader(
                    home, ready,
                    clearHistory = { model.clearHistory(home.epoch, it) },
                    submit = { model.scan(home.epoch, it) },
                )
            }
        }
        if (!home.devicesUnavailable) {
            item(key = "search") {
                SearchBox(query, "搜索名称、平台或设备 ID") { query = it }
                ChoiceBar {
                    DeviceGroup.entries.forEach { option ->
                        Choice(option.label, group == option) { group = option }
                    }
                }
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
                SynraPanel {
                    Column(Modifier.fillMaxWidth().padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        SectionTitle(R.drawable.ic_devices, "正在查找附近的设备")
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
}

@Composable
internal fun ScanHeader(
    home: Home,
    ready: Boolean,
    clearHistory: (List<Device>) -> Unit,
    submit: (String?) -> Unit,
) {
    val request = home.scanRequest
    // Review the entire history, independent of the active search and filter.
    val history = remember(home.devices) { home.devices.filter { it.group == DeviceGroup.HISTORY } }
    var expanded by remember(home.epoch, ready) { mutableStateOf(false) }
    var confirming by remember(home.epoch, ready, history) { mutableStateOf(false) }
    PageHeader(Page.Devices) {
        SynraButton({ submit(request) }, enabled = ready) {
            Text(if (request == null) "扫描设备" else "取消扫描")
        }
        Box {
            IconButton({ expanded = true }, enabled = ready) {
                Icon(painterResource(R.drawable.ic_more), "更多设备操作")
            }
            DropdownMenu(expanded, { expanded = false }, modifier = Modifier.widthIn(min = 188.dp)) {
                DropdownMenuItem(
                    text = { Text("清空失效") },
                    enabled = history.isNotEmpty(),
                    colors = MenuDefaults.itemColors(textColor = MaterialTheme.colorScheme.error),
                    onClick = {
                        expanded = false
                        confirming = true
                    },
                )
            }
        }
    }
    if (confirming) {
        AlertDialog(
            onDismissRequest = { confirming = false },
            title = { Text("清空所有曾见记录？") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("共 ${history.size} 条曾见记录", style = MaterialTheme.typography.titleMedium)
                    Text("将清空本机的所有曾见记录，包括未显示在当前列表中的记录。已配对、附近和已屏蔽的设备不受影响。")
                }
            },
            dismissButton = { TextButton({ confirming = false }) { Text("取消") } },
            confirmButton = {
                TextButton({
                    confirming = false
                    clearHistory(history)
                }) { Text("确认清空", color = MaterialTheme.colorScheme.error) }
            },
        )
    }
}
