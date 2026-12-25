package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.*

@Composable
internal fun ShortcutIconView(icon: ShortcutIcon) {
    val drawable = when (icon) {
        ShortcutIcon.APPLICATION -> R.drawable.ic_application
        ShortcutIcon.ARROW_LEFT_RIGHT -> R.drawable.ic_transfer
        ShortcutIcon.FOLDER -> R.drawable.ic_folder
        ShortcutIcon.KEYBOARD -> R.drawable.ic_keyboard
    }
    Icon(painterResource(drawable), null, Modifier.size(20.dp))
    Spacer(Modifier.width(8.dp))
}

internal fun List<Extension>.homeEntries(editing: Boolean) =
    filter { it.hasView && (it.homePosition != null || editing && it.active) }
        .sortedBy { it.homePosition ?: UInt.MAX_VALUE }

@Composable
internal fun HomeActions(
    catalog: PluginCatalog?,
    state: PluginState,
    change: (Extension, ExtensionAction) -> Unit,
    open: (Extension) -> Unit,
) {
    if (catalog == null || !catalog.ready || catalog.failed) return
    var editing by rememberSaveable { mutableStateOf(false) }
    val entries = remember(catalog.installed, editing) { catalog.installed.homeEntries(editing) }
    val visible = entries.count { it.homePosition != null }
    if (entries.isEmpty() && catalog.installed.none { it.active && it.hasView }) return
    val ready = state.canManage && catalog.review == null
    SynraPanel {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            SectionTitle(R.drawable.ic_application, "快捷操作") {
                SynraOutline({ editing = !editing }) {
                    Text(if (editing) "完成" else if (visible == 0) "添加" else "编辑")
                }
            }
            if (editing) state.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            for ((index, plugin) in entries.withIndex()) {
                key(plugin.key.id) {
                    val entry = plugin.homeAction
                    val title = entry?.title ?: plugin.title
                    val sameSourceName = entries.count { it.title == plugin.title } > 1
                    val source = if (entry == null || sameSourceName) plugin.key.id else plugin.title
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        SynraButton(
                            { open(plugin) }, Modifier.weight(1f),
                            enabled = !editing && ready && plugin.active && plugin.approved && plugin.enabled,
                        ) {
                            ShortcutIconView(entry?.icon ?: ShortcutIcon.APPLICATION)
                            Text(title, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        }
                        Text(
                            source,
                            Modifier.padding(start = 12.dp).widthIn(max = 100.dp),
                            maxLines = 2, overflow = TextOverflow.Ellipsis,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                    if (editing) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                            val pinned = plugin.homePosition != null
                            if (pinned && visible > 1) {
                                TextButton(
                                    { change(plugin, ExtensionAction.MoveFavorite(true)) },
                                    enabled = ready && index > 0,
                                ) { Text("上移") }
                                TextButton(
                                    { change(plugin, ExtensionAction.MoveFavorite(false)) },
                                    enabled = ready && index + 1 < visible,
                                ) { Text("下移") }
                            }
                            TextButton(
                                { change(plugin, ExtensionAction.Favorite(!pinned)) },
                                enabled = ready,
                            ) { Text(if (pinned) "隐藏" else "添加") }
                        }
                    }
                }
            }
        }
    }
}
