package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.*

@Composable
internal fun FavoriteButton(plugin: Extension, ready: Boolean, change: (ExtensionAction) -> Unit) {
    val pinned = plugin.homePosition != null
    val label = if (pinned) "取消首页收藏" else "收藏到首页"
    IconToggleButton(
        checked = pinned,
        onCheckedChange = { change(ExtensionAction.Favorite(it)) },
        enabled = ready,
        colors = IconButtonDefaults.iconToggleButtonColors(
            contentColor = MaterialTheme.colorScheme.onSurfaceVariant,
            checkedContentColor = if (MaterialTheme.colorScheme.surface.luminance() < 0.5f) {
                Color(0xFFFFC13D)
            } else Color(0xFF996600),
        ),
    ) {
        Icon(
            painterResource(if (pinned) R.drawable.ic_star else R.drawable.ic_star_outline),
            "$label · ${plugin.title}",
        )
    }
}

@Composable
internal fun LibrarySettings(days: UInt?, ready: Boolean, keys: () -> Unit, retention: () -> Unit) {
    var expanded by remember(ready) { mutableStateOf(false) }
    Box {
        IconButton({ expanded = true }, enabled = ready) {
            Icon(painterResource(R.drawable.ic_settings), "插件库设置")
        }
        DropdownMenu(expanded, { expanded = false }) {
            DropdownMenuItem({ Text("发布者密钥") }, { expanded = false; keys() })
            DropdownMenuItem(
                { Text(days?.let { "审计保留期 · $it 天" } ?: "审计保留期 · 需要修复") },
                { expanded = false; retention() },
            )
        }
    }
}

@Composable
internal fun PluginActions(
    plugin: Extension,
    ready: Boolean,
    model: PluginViewModel,
    permissions: () -> Unit,
    sync: () -> Unit,
    confirm: (ExtensionAction) -> Unit,
) {
    val controls = plugin.controls
    val review = !plugin.approved && !plugin.enabled && !controls.revoked
    var expanded by remember(plugin.key, ready) { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (plugin.hasView) {
            FavoriteButton(plugin, ready) { model.change(plugin, it) }
        }
        Spacer(Modifier.weight(1f))
        when {
            controls.open -> SynraButton({ model.open(plugin) }, enabled = ready) { Text("打开") }
            controls.enable -> SynraButton({ model.change(plugin, ExtensionAction.Enable) }, enabled = ready) {
                Text("启用")
            }
            review -> SynraButton(permissions, enabled = ready) { Text("审核权限") }
        }
        Box {
            IconButton({ expanded = true }, enabled = ready) {
                Icon(painterResource(R.drawable.ic_more), "更多操作 · ${plugin.title}")
            }
            DropdownMenu(expanded, { expanded = false }, modifier = Modifier.widthIn(min = 188.dp)) {
                fun select(action: () -> Unit) {
                    expanded = false
                    if (ready) action()
                }
                if (controls.sync) {
                    DropdownMenuItem({ Text("同步到设备") }, { select(sync) })
                }
                if (!review) {
                    DropdownMenuItem({ Text(if (plugin.enabled) "查看权限" else "权限") }, { select(permissions) })
                }
                DropdownMenuItem({ Text("额度与审计") }, { select { model.audit.open(plugin.key) } })
                if (controls.disable || plugin.approved || controls.remove) HorizontalDivider()
                if (controls.disable) {
                    DropdownMenuItem({ Text("停用") }, { select { confirm(ExtensionAction.Disable) } })
                }
                if (plugin.approved) {
                    DropdownMenuItem(
                        { Text("撤销权限", color = MaterialTheme.colorScheme.error) },
                        { select { confirm(ExtensionAction.Revoke) } },
                    )
                }
                if (controls.remove) {
                    DropdownMenuItem(
                        { Text("卸载", color = MaterialTheme.colorScheme.error) },
                        { select { confirm(ExtensionAction.Remove) } },
                    )
                }
            }
        }
    }
}

@Composable
internal fun PluginIdentity(plugin: Extension, status: String) {
    val colors = MaterialTheme.colorScheme
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(
            plugin.title, Modifier.weight(1f).padding(end = 8.dp),
            style = MaterialTheme.typography.titleLarge, maxLines = 2, overflow = TextOverflow.Ellipsis,
        )
        val failed = plugin.status == ExtensionStatus.FAILED
        val running = plugin.status == ExtensionStatus.RUNNING
        val dark = colors.surface.luminance() < 0.5f
        Surface(
            color = when {
                failed -> colors.errorContainer
                running -> if (dark) Color(0xFF1D392E) else Color(0xFFE1F3E9)
                else -> colors.secondaryContainer
            },
            contentColor = when {
                failed -> colors.onErrorContainer
                running -> if (dark) Color(0xFF82CBA6) else Color(0xFF226548)
                else -> colors.onSecondaryContainer
            },
            shape = MaterialTheme.shapes.extraLarge,
        ) {
            Text(status, Modifier.padding(horizontal = 10.dp, vertical = 4.dp), style = MaterialTheme.typography.labelMedium)
        }
    }
    Text(
        "${plugin.key.id}  ·  v${plugin.version}",
        style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant,
    )
}
