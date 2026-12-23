package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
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
                ScanHeader(home.scanRequest, ready) { model.scan(home.epoch, it) }
            }
        }
        if (!home.devicesUnavailable) {
            item(key = "search") {
                SearchBox(query, "搜索名称、平台或设备 ID") { query = it }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    DeviceGroup.entries.forEach { option ->
                        Choice(option.label, group == option) { group = option }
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
internal fun ScanHeader(request: String?, ready: Boolean, submit: (String?) -> Unit) {
    PageHeader(Page.Devices) {
        SynraButton({ submit(request) }, enabled = ready) {
            Text(if (request == null) "扫描设备" else "取消扫描")
        }
    }
    if (request != null) LinearProgressIndicator(Modifier.fillMaxWidth())
}
