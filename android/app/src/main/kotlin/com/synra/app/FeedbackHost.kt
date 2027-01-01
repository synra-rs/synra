package com.synra.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.synra.app.bindings.Home
import kotlinx.coroutines.delay

// Keep the page viewport and its scroll position independent of asynchronous messages.
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun FeedbackHost(
    page: Page,
    home: Home,
    state: ScreenState,
    plugin: PluginState,
    requests: RequestsViewModel,
) {
    val palette = MaterialTheme.colorScheme
    val active = home.incoming.filter { it.active && !it.awaiting }
    val results = home.packages.filterNot { it.active }
    val tokens = results.map { it.token }
    var seen by rememberSaveable(home.epoch) { mutableStateOf(ArrayList(tokens)) }
    var completion by remember(home.epoch) { mutableStateOf<String?>(null) }
    LaunchedEffect(home.epoch, tokens) {
        results.firstOrNull { it.token !in seen }?.let { completion = "${it.label} · ${it.summary}" }
        seen = ArrayList(tokens)
    }
    val library = page == Page.Plugins || page == Page.Home
    val screen by requests.screen.collectAsStateWithLifecycle()
    val requestFailed = home.incoming.any {
        it.token == screen.failedRequest && it.deferred && it.awaiting
    }
    val error = when {
        requestFailed -> "操作未完成，请核对请求后重试。"
        library && plugin.error != null -> plugin.error
        else -> state.error
    }
    val progress = plugin.progress.takeIf { page == Page.Plugins }
    val notice = plugin.notice.takeIf { library } ?: home.notice.takeIf { page == Page.Devices || page == Page.Home }
    var recent by remember(home.epoch) { mutableStateOf<String?>(null) }
    LaunchedEffect(home.epoch, notice) { recent = notice }
    val transient = completion ?: recent
    val busy = (library && plugin.busy) || (page == Page.Devices && home.scanRequest != null)
    val message = error ?: progress ?: transient ?: active.firstOrNull()?.summary
    val history = (active + results.take(5)).distinctBy { it.token }
    val available = message != null || history.isNotEmpty()
    var expanded by remember(page, home.epoch) { mutableStateOf(false) }
    LaunchedEffect(available) { if (!available) expanded = false }
    LaunchedEffect(transient, expanded, error, progress) {
        if (!expanded && transient != null && error == null && progress == null) {
            delay(5000)
            if (completion != null) completion = null else recent = null
        }
    }
    val title = when {
        active.isNotEmpty() -> "任务 · ${active.size}"
        history.isNotEmpty() -> "任务记录"
        message != null -> "详情"
        else -> null
    }
    FeedbackLine(title, message, error != null, busy) { expanded = true }
    if (expanded && available) {
        ModalBottomSheet(onDismissRequest = { expanded = false }) {
            Column(
                Modifier.verticalScroll(rememberScrollState()).padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Text("消息与任务", style = MaterialTheme.typography.titleLarge)
                error?.let { Text(it, color = palette.error) }
                progress?.let { Text(it) }
                recent?.let { Text(it) }
                if (completion != null && history.isEmpty()) Text(completion.orEmpty())
                for (row in history) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(row.label, style = MaterialTheme.typography.titleMedium)
                            Text(row.summary, color = palette.onSurfaceVariant)
                        }
                        if (row.active) TransferProgress(row, !screen.deciding) {
                            requests.decide(home.epoch, row, it)
                        }
                    }
                }
            }
        }
    }
}

@Composable
internal fun FeedbackLine(
    title: String?,
    message: String?,
    failed: Boolean,
    busy: Boolean,
    open: () -> Unit,
) {
    val palette = MaterialTheme.colorScheme
    Box(Modifier.fillMaxWidth().height(48.dp)) {
        if (busy) LinearProgressIndicator(Modifier.fillMaxWidth().height(2.dp))
        if (title != null) {
            Row(
                Modifier.fillMaxSize().clickable(onClickLabel = "查看详情") { open() },
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    message.orEmpty(),
                    Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite },
                    color = if (failed) palette.error else palette.onSurfaceVariant,
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                Text("$title  ›", color = palette.primary, style = MaterialTheme.typography.labelLarge)
            }
        }
    }
}
