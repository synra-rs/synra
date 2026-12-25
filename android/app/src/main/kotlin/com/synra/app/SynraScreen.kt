package com.synra.app

import androidx.activity.compose.BackHandler
import com.synra.app.bindings.ControlKind
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle

@Composable
fun SynraScreen(
    state: ScreenState,
    allowed: Boolean,
    plugins: PluginViewModel,
    requests: RequestsViewModel,
    model: HomeViewModel,
    requestPermission: () -> Unit,
) {
    var page by rememberSaveable { mutableStateOf(Page.Home) }
    val pages = rememberSaveableStateHolder()
    val pluginState by plugins.screen.collectAsStateWithLifecycle()
    val external by plugins.external.screen.collectAsStateWithLifecycle()
    val link by model.links.screen.collectAsStateWithLifecycle()
    val home = state.home
    val share = plugins.shared.batch
    val detail = pluginState.keys != null || pluginState.audit != null || pluginState.opened != null
    val notice = when {
        external.entries.isNotEmpty() -> "待导入"
        external.problem != null -> "导入提示"
        else -> null
    }
    fun navigate(next: Page) {
        if (page == Page.Plugins && next != page) plugins.leaveLibrary()
        page = next
    }
    fun back() {
        val tree = pluginState.tree
        val nested = tree?.navigation(true)
        when {
            tree != null && nested != null -> {
                if (!pluginState.busy && (nested.kind as ControlKind.Navigation).enabled) {
                    plugins.submit(tree.token, nested.id, null)
                }
            }
            pluginState.keys != null -> plugins.publishers.back()
            pluginState.audit != null -> plugins.audit.back()
            pluginState.opened != null -> {
                val fromHome = plugins.openedFromHome
                plugins.closePanel()
                if (fromHome) navigate(Page.Home)
            }
            else -> navigate(Page.Home)
        }
    }
    LaunchedEffect(share) {
        if (share.entries.isNotEmpty() || share.problem != null) navigate(Page.Plugins)
    }
    // Keep an incoming link queued while a user is editing or working inside a plugin.
    val blocked = detail || state.nameEdit != null || home?.prompt != null ||
        state.catalog?.review != null || !pluginState.canManage
    LaunchedEffect(link, blocked) {
        if (link != null && !blocked) navigate(Page.Devices)
    }
    BackHandler(page != Page.Home) { back() }
    SynraTheme { appearance, changeTheme ->
        val palette = MaterialTheme.colorScheme
        Surface(Modifier.fillMaxSize(), color = palette.background) {
            Column(
                Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(
                    WindowInsetsSides.Horizontal + WindowInsetsSides.Top,
                )),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                val tabs = allowed && home != null && !detail &&
                    WindowInsets.ime.getBottom(LocalDensity.current) == 0
                Column(
                    Modifier.weight(1f).widthIn(max = 640.dp).fillMaxWidth()
                        .then(if (tabs) Modifier else Modifier.navigationBarsPadding().imePadding())
                        .padding(horizontal = 16.dp).padding(top = 16.dp),
                ) {
                    if (allowed && home != null) {
                        TransferBanner(home, requests, pluginState.opened?.id)
                    }
                    val panel = pluginState.opened?.let { key ->
                        state.catalog?.installed?.find { it.key == key && it.active }
                    }
                    if (panel != null && allowed && home != null) {
                        PluginHeader(
                            panel, pluginState.tree,
                            !pluginState.busy && pluginState.offer == null &&
                                state.catalog?.ready == true && !state.catalog.failed,
                            plugins.openedFromHome, ::back, plugins::submit,
                        )
                    } else if (detail) {
                        TextButton(::back) { Text(if (plugins.openedFromHome) "返回首页" else "返回插件") }
                    } else if (page != Page.Plugins && notice != null && allowed && home != null) {
                        SynraOutline({ navigate(Page.Plugins) }) { Text("插件 · $notice") }
                        Spacer(Modifier.height(8.dp))
                    }
                    when {
                        !allowed -> ActionMessage(
                            "允许访问局域网",
                            "Synra 需要在同一网络中发现设备、发起配对并接收连接。",
                            "继续", requestPermission,
                        )
                        home == null -> {
                            if (state.error != null) ActionMessage("无法连接", state.error, "重试", model::connect)
                            else LinearProgressIndicator(Modifier.fillMaxWidth())
                        }
                        else -> pages.SaveableStateProvider(page.name) {
                            when (page) {
                                Page.Home -> {
                                    Overview(home, state, ::navigate, requests) {
                                        HomeActions(state.catalog, pluginState, plugins::change) { plugin ->
                                            navigate(Page.Plugins)
                                            plugins.open(plugin, fromHome = true)
                                        }
                                    }
                                }
                                Page.Devices -> Devices(home, state, model)
                                Page.Plugins -> {
                                    if (state.catalog == null) LinearProgressIndicator(Modifier.fillMaxWidth())
                                    else PluginScreen(home, state.catalog, pluginState, external, plugins) {
                                        PendingRequests(home, state.deliveredAt, requests, packagesOnly = true)
                                    }
                                }
                                Page.Settings -> Settings(home, appearance, changeTheme) { model.editName(home) }
                            }
                        }
                    }
                }
                if (tabs) {
                    NavigationBar(page, notice, home.incoming.any { it.awaiting }, ::navigate)
                }
            }
            if (allowed && home != null) {
                IncomingDialogs(home, state, pluginState, requests, model)
            }
        }
    }
}

@Composable
private fun ActionMessage(title: String, detail: String, action: String, onClick: () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Text(title, style = MaterialTheme.typography.headlineSmall)
        Text(detail, color = MaterialTheme.colorScheme.onSurfaceVariant)
        SynraButton(onClick) { Text(action) }
    }
}
