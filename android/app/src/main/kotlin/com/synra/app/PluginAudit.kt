package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.*
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

@Composable
internal fun ColumnScope.PluginAudit(
    plugin: Extension,
    view: AuditView,
    days: UInt?,
    busy: Boolean,
    controller: AuditController,
) {
    val clock = remember {
        SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.ROOT).apply {
            timeZone = TimeZone.getTimeZone("UTC")
        }
    }
    Text("额度与审计", style = MaterialTheme.typography.headlineSmall)
    val report = view.report
    if (report == null) {
        if (!busy) SynraOutline({ controller.read(view.key, 0u) }) { Text("刷新") }
        return
    }
    key(view.key, report.page) {
        LazyColumn(
            modifier = Modifier.weight(1f).fillMaxWidth(),
            contentPadding = PaddingValues(vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            item {
                Text(plugin.title, style = MaterialTheme.typography.titleMedium)
                Text(
                    plugin.key.id,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            item { RuntimeCard(report.limits) }
            item {
                Text("受权限检查的调用 · UTC", fontWeight = FontWeight.SemiBold)
                Text(
                    days?.let { "保留 $it 天" } ?: "保留期无效，已暂停自动清理",
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            if (report.incomplete) {
                item { Text("本次运行的审计记录可能不完整。", color = MaterialTheme.colorScheme.error) }
            }
            if (report.items.isEmpty()) item { Text("暂无审计记录") }
            items(report.items) { entry ->
                AuditLine(entry, clock.format(Date(entry.atMs)))
            }
        }
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        TextButton({ controller.read(view.key, 0u) }) { Text("刷新") }
        if (report.items.isNotEmpty()) {
            TextButton({ controller.ask(view) }) { Text("清空记录", color = MaterialTheme.colorScheme.error) }
        }
    }
    if (report.page > 0u || report.more) {
        Row(Modifier.fillMaxWidth().padding(bottom = 8.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            SynraOutline({ controller.read(view.key, report.page - 1u) }, enabled = report.page > 0u) {
                Text("上一页")
            }
            Text("第 ${report.page + 1u} 页", modifier = Modifier.align(androidx.compose.ui.Alignment.CenterVertically))
            SynraOutline({ controller.read(view.key, report.page + 1u) }, enabled = report.more) {
                Text("下一页")
            }
        }
    }
    if (view.confirming) {
        AlertDialog(
            onDismissRequest = controller::cancelConfirmation,
            title = { Text("清空此插件的审计记录？") },
            text = { Text("${plugin.key.id}\n将永久删除全部调用记录。正在运行的插件仍可能产生新记录。") },
            dismissButton = { TextButton(controller::cancelConfirmation) { Text("取消") } },
            confirmButton = {
                TextButton({ controller.clear(view) }) { Text("确认清空", color = MaterialTheme.colorScheme.error) }
            },
        )
    }
}

@Composable
private fun RuntimeCard(limits: RuntimeLimits?) {
    SynraPanel(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (limits == null) {
                Text("插件未运行，暂无本次额度统计。")
            } else {
                Text("运行额度", color = MaterialTheme.colorScheme.primary, fontWeight = FontWeight.SemiBold)
                Text("内存上限 ${limits.memoryBytes / 1048576uL} MiB · 单次调用 ${limits.timeoutMs} ms")
                Text("宿主调用上限 ${limits.hostCallsPerSecond} 次/秒")
                Text("额度放行 ${limits.admitted} · 拒绝 ${limits.refused}")
            }
        }
    }
}

@Composable
private fun AuditLine(entry: AuditItem, stamp: String) {
    val label = when (entry.decision) {
        AuditDecision.ALLOWED -> "允许"
        AuditDecision.DENIED -> "拒绝"
        AuditDecision.QUOTA_EXCEEDED -> "超出额度"
        AuditDecision.RATE_LIMITED -> "限流"
        AuditDecision.FAILED -> "失败"
        AuditDecision.UNKNOWN -> "未知"
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Column(Modifier.weight(1f)) {
            Text(entry.capability, style = MaterialTheme.typography.titleSmall)
            Text(
                stamp + (entry.elapsedMs?.let { " · $it ms" } ?: ""),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        val colors = MaterialTheme.colorScheme
        Text(label, color = if (entry.decision == AuditDecision.ALLOWED) colors.primary else colors.error)
    }
}
