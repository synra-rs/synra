package com.synra.app

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.*

@Composable
internal fun ColumnScope.PluginScreen(
    home: Home,
    catalog: PluginCatalog,
    state: PluginState,
    external: ExternalBatch,
    model: PluginViewModel,
    openInbox: () -> Unit = {},
) {
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) model.importPackage(uri)
    }
    state.picker?.let { picker -> key(picker.token) { SelectAttachment(picker, model::selected) } }
    // A failed read has no authoritative list, even when the last list was empty.
    val devices = home.devices.takeUnless { home.devicesUnavailable }
    val pending = state.attachment?.token ?: state.offer?.token
    val error = remember(pending, home.epoch, home.revision) {
        pending?.let { destinationError(model.sendProblem(it)) }
    }
    state.attachment?.let { ConfirmAttachment(it, error, model::decideFile) }
    state.offer?.let { ConfirmSync(it, error, model::resolve) }
    SharedFileEntry(catalog, state, model)
    state.notice?.let { Text(it, color = MaterialTheme.colorScheme.primary) }
    if (state.busy && state.importPhase == null) LinearProgressIndicator(Modifier.fillMaxWidth())
    state.importPhase?.let { phase ->
        Text(phase.description, Modifier.padding(vertical = 8.dp))
        if (phase == PackagePhase.READING) {
            TextButton(model.reader::cancel) { Text("取消读取") }
        }
        return
    }
    state.progress?.let { Text(it, Modifier.padding(vertical = 8.dp)) }
    state.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
    val revoked = remember(catalog.publisherRequest) {
        catalog.publishers.asSequence()
            .filter { it.trust == PublisherTrust.REVOKED }
            .map { it.fingerprint }.toSet()
    }
    state.keys?.let { view ->
        PublisherScreen(catalog, view, revoked, state.busy, model.publishers)
        return
    }
    state.audit?.let { view ->
        val plugin = catalog.installed.find { it.key == view.key }
        if (plugin == null || catalog.failed || !catalog.ready || catalog.review != null) {
            LaunchedEffect(view.key) {
                model.audit.close("插件状态已变化，请重新选择。", view.key)
            }
        } else {
            PluginAudit(plugin, view, catalog.auditDays, state.busy, model.audit)
        }
        return
    }
    state.retention?.let { edit ->
        RetentionDialog(home.epoch, catalog, edit, state.busy, model.audit)
    }
    if (state.opened != null) {
        val plugin = catalog.installed.find { it.key == state.opened && it.active }
        if (plugin != null) {
            Text(plugin.title, style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val action = plugin.inboxAction
            if (action != null && state.tree != null && plugin.hasView && catalog.ready && !catalog.failed) {
                val count = home.inbox.pendingFiles
                TextButton(openInbox, enabled = !state.busy && state.offer == null) {
                    ShortcutIconView(action.icon)
                    Text(if (count == 0u) action.title else "${action.title} · $count 个待接收")
                }
            } else {
                Text(plugin.key.id, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            state.tree?.let { PluginPanel(it, !state.busy && state.offer == null, model::submit, model::touchOffer) }
        } else {
            LaunchedEffect(state.opened) { model.closePanel("插件状态已变化。") }
        }
        return
    }
    var recent by remember { mutableStateOf(false) }
    var query by rememberSaveable { mutableStateOf("") }
    var status by rememberSaveable { mutableStateOf<ExtensionStatus?>(null) }
    val matches = remember(catalog.installed, status, query) {
        val term = query.trim()
        catalog.installed.filter {
            (status == null || it.status == status) &&
                (it.title.contains(term, ignoreCase = true) || it.key.id.contains(term, ignoreCase = true))
        }
    }
    val review = catalog.review
    val inbox = home.packages.groupBy { it.active }
    val ready = state.canManage
    when {
        catalog.failed -> Text("无法读取插件目录。")
        !catalog.ready -> LinearProgressIndicator(Modifier.fillMaxWidth())
        review != null -> PackageReview(review, ready) { model.decide(review, it) }
        else -> LazyColumn(
            verticalArrangement = Arrangement.spacedBy(12.dp),
            contentPadding = PaddingValues(bottom = 24.dp),
        ) {
            item {
                PageHeader(Page.Plugins) {
                    SynraButton({ picker.launch(arrayOf("*/*")) }, enabled = ready) { Text("导入插件包") }
                }
            }
            if (external.entries.isNotEmpty() || external.problem != null) {
                item(key = "external-packages") { ExternalPackageCard(external, model, ready) }
            }
            items(inbox[true].orEmpty(), key = { it.token }) { row ->
                TransferRow(row, ready, packageOffer = true) { model.receive(home.epoch, row, it) }
            }
            val history = inbox[false].orEmpty()
            if (history.isNotEmpty()) {
                item {
                    TextButton({ recent = !recent }) {
                        val received = home.inbox.receivedPackages
                        Text(if (recent) "收起接收记录" else "接收记录 · 已接收 $received 个插件包")
                    }
                }
                if (recent) {
                    items(history, key = { it.token }) { row ->
                        TransferRow(row, ready, packageOffer = true) { model.receive(home.epoch, row, it) }
                    }
                }
            }
            if (catalog.installed.size > 1 || query.isNotEmpty() || status != null) {
                item(key = "plugin-search") {
                    SearchBox(query, "搜索已安装插件") { query = it }
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Choice("全部", status == null) { status = null }
                        Choice("待授权", status == ExtensionStatus.PENDING) { status = ExtensionStatus.PENDING }
                        Choice("运行中", status == ExtensionStatus.RUNNING) { status = ExtensionStatus.RUNNING }
                    }
                }
            }
            item(key = "plugin-settings") {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    TextButton(model.publishers::open, enabled = ready) { Text("发布者密钥") }
                    TextButton({ model.audit.edit(home.epoch, catalog.auditDays) }, enabled = ready) {
                        Text(catalog.auditDays?.let { "审计保留期 · $it 天" } ?: "审计保留期 · 需要修复")
                    }
                }
            }
            if (catalog.installed.isEmpty()) {
                item {
                    SynraPanel {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            SectionTitle(R.drawable.ic_application, "还没有安装插件")
                            Text(
                                "选择 .synra 文件，核对来源和权限后即可安装并启用。",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            } else if (matches.isEmpty()) {
                item {
                    Text("未找到匹配的插件")
                    TextButton({
                        query = ""
                        status = null
                    }) { Text("显示全部插件") }
                }
            }
            items(matches, key = { it.key.id }) { plugin ->
                key(plugin.key) { PluginCard(plugin, devices, ready, plugin.controls.revoked, model) }
            }
        }
    }
}

@Composable
private fun PluginCard(
    plugin: Extension,
    devices: List<Device>?,
    ready: Boolean,
    blocked: Boolean,
    model: PluginViewModel,
) {
    var picking by remember { mutableStateOf(false) }
    var permissions by remember { mutableStateOf(false) }
    var confirm by remember { mutableStateOf<ExtensionAction?>(null) }
    val status = when (plugin.status) {
        ExtensionStatus.FAILED -> "加载失败"
        ExtensionStatus.RUNNING -> "运行中"
        ExtensionStatus.PAUSED -> "本次暂停"
        ExtensionStatus.DISABLED -> "已停用"
        ExtensionStatus.PENDING -> "待授权"
    }
    SynraPanel {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(plugin.title, style = MaterialTheme.typography.titleLarge)
            Text(plugin.key.id, style = MaterialTheme.typography.bodySmall)
            Text("${plugin.version}  ·  $status", color = MaterialTheme.colorScheme.primary)
            if (blocked) Text("签名密钥已吊销，无法启用。", color = MaterialTheme.colorScheme.error)
            plugin.missingComponent?.let { Text("本机不支持组件 $it，无法打开插件界面。") }
            if (plugin.controls.open) {
                SynraButton({ model.open(plugin) }, modifier = Modifier.fillMaxWidth(), enabled = ready) {
                    Text("打开插件")
                }
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                SynraOutline({ permissions = true }, enabled = ready) { Text("权限") }
                if (plugin.controls.disable) {
                    SynraOutline({ model.change(plugin, ExtensionAction.Disable) }, enabled = ready) { Text("停用") }
                } else if (plugin.controls.enable) {
                    SynraButton({ model.change(plugin, ExtensionAction.Enable) }, enabled = ready) { Text("启用") }
                }
            }
            if (plugin.controls.sync) {
                SynraOutline({ picking = true }, enabled = ready) { Text("同步到其他设备") }
            }
            SynraOutline({ model.audit.open(plugin.key) }, enabled = ready) { Text("额度与审计") }
            Row {
                if (plugin.approved) {
                    TextButton({ confirm = ExtensionAction.Revoke }, enabled = ready) { Text("撤销授权") }
                }
                if (plugin.controls.remove) {
                    TextButton({ confirm = ExtensionAction.Remove }, enabled = ready) { Text("卸载") }
                }
            }
        }
    }
    if (picking) {
        ChoosePeer(devices, { picking = false }) {
            picking = false
            model.prepare(plugin.key, it)
        }
    }
    if (permissions) {
        PermissionDialog(plugin, blocked, { permissions = false }) {
            permissions = false
            model.change(plugin, ExtensionAction.Consent(it))
        }
    }
    confirm?.let { action ->
        val verb = if (action == ExtensionAction.Revoke) "停用并撤销授权" else "卸载"
        AlertDialog(
            onDismissRequest = { confirm = null },
            title = { Text("确认$verb？") },
            text = {
                Text(if (action == ExtensionAction.Remove) {
                    "${plugin.key.id}\n插件文件、权限和本地数据将删除。宿主审计记录按保留期清理。"
                } else plugin.key.id)
            },
            confirmButton = {
                TextButton({
                    confirm = null
                    model.change(plugin, action)
                }, enabled = ready) { Text(verb) }
            },
            dismissButton = { TextButton({ confirm = null }) { Text("取消") } },
        )
    }
}
