package com.synra.app

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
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
    model: HomeViewModel,
    requestPermission: () -> Unit,
) {
    var library by rememberSaveable { mutableStateOf(false) }
    var files by rememberSaveable { mutableStateOf(false) }
    val pluginState by plugins.screen.collectAsStateWithLifecycle()
    val external by plugins.external.screen.collectAsStateWithLifecycle()
    val opened = pluginState.opened
    val share = plugins.shared.batch
    LaunchedEffect(share) {
        if (share.entries.isNotEmpty() || share.problem != null) {
            files = false
            library = true
        }
    }
    fun back() {
        if (files) {
            files = false
            library = opened != null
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
                                external.entries.isNotEmpty() -> "插件 · 待导入"
                                external.problem != null -> "插件 · 导入提示"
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
                    library && state.catalog != null && home != null ->
                        PluginScreen(home, state.catalog, pluginState, external, plugins) {
                            library = false
                            files = true
                        }
                    files && home != null -> FileInbox(home, inbox)
                    home != null -> {
                        val basic = state.catalog?.exchangePanels()?.singleOrNull()
                        Devices(home, state, model, basic?.let { plugin ->
                            {
                                library = true
                                plugins.open(plugin)
                            }
                        }) { files = true }
                    }
                    state.error != null -> ActionMessage("无法连接", state.error, "重试", model::connect)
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
