package com.synra.app

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.DeviceAction
import com.synra.app.bindings.Home
import com.synra.app.bindings.TransferStatus

private val palette = darkColorScheme(
    primary = Color(0xFFC8B9FF),
    onPrimary = Color(0xFF25135E),
    surface = Color(0xFF171320),
    background = Color(0xFF0D0A14),
    surfaceVariant = Color(0xFF252035),
    onSurfaceVariant = Color(0xFFC6BFD5),
)

@Composable
fun SynraScreen(
    state: ScreenState,
    allowed: Boolean,
    plugins: PluginViewModel,
    inbox: InboxViewModel,
    send: (DeviceAction, String) -> Unit,
    retry: () -> Unit,
    requestPermission: () -> Unit,
) {
    var library by rememberSaveable { mutableStateOf(false) }
    var files by rememberSaveable { mutableStateOf(false) }
    val pluginState by plugins.screen.collectAsStateWithLifecycle()
    val opened = pluginState.opened
    fun back() {
        if (files) {
            files = false
        } else if (pluginState.keys != null) {
            plugins.publishers.back()
        } else if (pluginState.audit != null) {
            plugins.audit.back()
        } else if (opened != null) {
            plugins.closePanel()
        } else {
            plugins.leaveLibrary()
            library = false
        }
    }
    BackHandler(library || files) { back() }
    MaterialTheme(colorScheme = palette) {
        Surface(Modifier.fillMaxSize(), color = palette.background) {
            Column(
                Modifier.safeDrawingPadding().widthIn(max = 640.dp).padding(horizontal = 22.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth().padding(vertical = 20.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Image(
                        painterResource(R.mipmap.ic_launcher_foreground),
                        contentDescription = null,
                        modifier = Modifier.size(36.dp).background(Color(0xFFF6F5FA), RoundedCornerShape(10.dp)),
                    )
                    Text("Synra", style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
                    Spacer(Modifier.weight(1f))
                    if (state.home != null && allowed) {
                        OutlinedButton({ if (library || files) back() else library = true }) {
                            Text(when {
                                opened != null || pluginState.audit != null || pluginState.keys != null -> "返回插件"
                                library || files -> "返回设备"
                                state.home.packages.any { it.status == TransferStatus.PENDING } ->
                                    "插件 · 待接收"
                                else -> "插件"
                            })
                        }
                    }
                }
                val home = state.home
                when {
                    !allowed -> ActionMessage(
                        "允许访问局域网",
                        "Synra 需要在同一网络中发现设备、发起配对并接收连接。",
                        "继续",
                        requestPermission,
                    )
                    library && state.catalog != null && home != null -> PluginScreen(home, state.catalog, pluginState, plugins)
                    files && home != null -> FileInbox(home, inbox)
                    home != null -> Devices(home, state, send) { files = true }
                    state.error != null -> ActionMessage("无法连接", state.error, "重试", retry)
                    else -> LinearProgressIndicator(Modifier.fillMaxWidth())
                }
            }
        }
    }
}

@Composable
private fun ActionMessage(title: String, detail: String, action: String, onClick: () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Text(title, style = MaterialTheme.typography.headlineSmall)
        Text(detail, color = palette.onSurfaceVariant)
        Button(onClick) { Text(action) }
    }
}

@Composable
private fun Devices(home: Home, state: ScreenState, send: (DeviceAction, String) -> Unit, openFiles: () -> Unit) {
    val devices = home.devices.filter { it.nearby || it.paired || it.blocked }
    LazyColumn(
        contentPadding = PaddingValues(bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item(key = "local") { LocalDevice(home) }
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
            Text(
                "设备",
                Modifier.padding(top = 16.dp),
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.SemiBold,
            )
        }
        val message = state.error ?: home.notice
        if (!message.isNullOrBlank()) {
            item(key = "notice") {
                Text(message, color = if (state.error == null) palette.onSurfaceVariant else palette.error)
            }
        }
        if (devices.isEmpty()) {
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
            DeviceRow(device, !state.sending && home.pairing == null, send)
        }
    }
    home.pairing?.let { PairDialog(it, !state.sending, send) }
}

@Composable
private fun LocalDevice(home: Home) {
    val brush = Brush.linearGradient(listOf(Color(0xFF392573), Color(0xFF211B36)))
    Column(
        Modifier.fillMaxWidth().background(brush, RoundedCornerShape(22.dp)).padding(22.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("本机  ·  Android", color = palette.primary, style = MaterialTheme.typography.labelLarge)
        Text(
            home.localName,
            style = MaterialTheme.typography.headlineSmall,
            fontWeight = FontWeight.SemiBold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        val paired = home.devices.count { it.paired && !it.blocked }
        Text("已配对 $paired 台   ·   已安装 ${home.installedPlugins} 个插件", color = palette.onSurfaceVariant)
    }
}
