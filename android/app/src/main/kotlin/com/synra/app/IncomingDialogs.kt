package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.synra.app.bindings.*

@Composable
internal fun IncomingDialogs(
    home: Home,
    state: ScreenState,
    plugin: PluginState,
    requests: RequestsViewModel,
    model: HomeViewModel,
) {
    val request = home.prompt
    val screen by requests.screen.collectAsStateWithLifecycle()
    // A Compose dialog owns window focus while visible. Latch only the
    // current request so a confirmation already on screen is never displaced.
    val focus = LocalWindowInfo.current.isWindowFocused
    var presented by remember(home.epoch, request) { mutableStateOf(false) }
    val editing = state.nameEdit
    val available = plugin.export == null && plugin.offer == null && plugin.attachment == null && plugin.picker == null &&
        plugin.retention == null && editing?.discarding != true && editing?.saving != true
    LaunchedEffect(request, focus, available, editing != null) {
        if (request != null && available && (focus || editing != null)) presented = true
    }
    val pair = home.pairing
    val row = home.incoming.firstOrNull { it.token == request && it.awaiting }
    when {
        presented && pair != null && pair.request == request -> key(request) {
            val replacing = pair.incoming && home.devices.any { it.id == pair.peerId && it.group == DeviceGroup.PAIRED }
            PairDialog(pair, !state.sending, replacing) { action, id -> model.send(home.epoch, action, id) }
        }
        presented && row != null -> key(request, row.status) {
            val error = if (screen.failedRequest == row.token) "操作未完成，请核对请求后重试。" else null
            ReceiveDialog(row, !screen.deciding, error, state.deliveredAt) {
                requests.decide(home.epoch, row, it)
            }
        }
        editing != null -> DeviceNameDialog(home, editing, model)
    }
}

@Composable
internal fun ReceiveDialog(
    row: IncomingTransfer,
    ready: Boolean,
    error: String?,
    deliveredAt: Long = remember { android.os.SystemClock.elapsedRealtime() },
    receive: (ReceiveAction) -> Unit,
) {
    fun later() { if (ready) receive(ReceiveAction.LATER) }
    AlertDialog(
        onDismissRequest = ::later,
        title = {
            Text(when {
                row.review != null -> "确认安装插件"
                row.packageOffer -> "接收插件包"
                else -> "接收文件"
            })
        },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                ReceiveDetails(row, deliveredAt)
                error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        dismissButton = {
            Row {
                TextButton(::later, enabled = ready) { Text("稍后处理") }
                TextButton({ receive(ReceiveAction.DECLINE) }, enabled = ready) { Text("拒绝") }
            }
        },
        confirmButton = { ReceiveButton(row, ready, receive) },
    )
}

@Composable
internal fun PendingRequests(home: Home, deliveredAt: Long, requests: RequestsViewModel, packagesOnly: Boolean = false) {
    val pending = home.incoming.filter { it.deferred && it.awaiting && (!packagesOnly || it.packageOffer) }
    val screen by requests.screen.collectAsStateWithLifecycle()
    if (pending.isNotEmpty()) SectionTitle(R.drawable.ic_application, "待处理请求")
    for (row in pending) {
        key(home.epoch, row.token) {
            TransferRow(row, deliveredAt, !screen.deciding) { requests.decide(home.epoch, row, it) }
        }
    }
}
