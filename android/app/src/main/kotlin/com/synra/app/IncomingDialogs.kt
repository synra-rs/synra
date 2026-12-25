package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.synra.app.bindings.*
import kotlinx.coroutines.delay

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
            PairDialog(pair, !state.sending) { action, id -> model.send(home.epoch, action, id) }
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
internal fun TransferBanner(home: Home, requests: RequestsViewModel, panel: String?) {
    val screen by requests.screen.collectAsStateWithLifecycle()
    fun shownInPanel(row: IncomingTransfer) = panel != null && row.requestedBy == panel
    val active = home.incoming.filter { it.active && !it.awaiting && !shownInPanel(it) }
    val results = home.packages.filterNot { it.active }
    val tokens = results.map { it.token }
    var seen by rememberSaveable(home.epoch) { mutableStateOf(ArrayList(tokens)) }
    var notice by remember { mutableStateOf<List<IncomingTransfer>>(emptyList()) }
    LaunchedEffect(tokens) {
        val added = results.filterNot { it.token in seen || shownInPanel(it) }
        seen = ArrayList(tokens)
        if (added.isNotEmpty()) {
            notice = added
            delay(5000)
        }
        notice = emptyList()
    }
    val visible = (active + notice.filterNot(::shownInPanel)).take(3)
    if (visible.isEmpty()) return
    SynraPanel(Modifier.fillMaxWidth().padding(bottom = 8.dp), raised = true) {
        for (row in visible) {
            Row(Modifier.padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(row.label, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(row.summary, style = MaterialTheme.typography.bodySmall)
                }
                TransferProgress(row, !screen.deciding) { requests.decide(home.epoch, row, it) }
            }
        }
    }
}

@Composable
internal fun PendingRequests(home: Home, deliveredAt: Long, requests: RequestsViewModel, packagesOnly: Boolean = false) {
    val pending = home.incoming.filter { it.deferred && it.awaiting && (!packagesOnly || it.packageOffer) }
    val screen by requests.screen.collectAsStateWithLifecycle()
    if (pending.isNotEmpty()) SectionTitle(R.drawable.ic_application, "待处理请求")
    for (row in pending) {
        key(home.epoch, row.token) {
            TransferRow(row, deliveredAt, !screen.deciding) { requests.decide(home.epoch, row, it) }
            if (screen.failedRequest == row.token) {
                Text("操作未完成，请核对请求后重试。", color = MaterialTheme.colorScheme.error)
            }
        }
    }
    if (packagesOnly) {
        home.packages.firstOrNull { !it.active }?.let { row ->
            Text("${row.label} · ${row.summary}", style = MaterialTheme.typography.bodyMedium)
        }
    }
}
