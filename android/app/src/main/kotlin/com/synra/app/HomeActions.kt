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
    val duplicates = remember(entries) { entries.groupingBy { it.title }.eachCount() }
    fun sourceOf(plugin: Extension): String =
        if (plugin.homeAction == null || duplicates.getValue(plugin.title) > 1) plugin.key.id else plugin.title
    val visible = entries.count { it.homePosition != null }
    if (entries.isEmpty() && catalog.installed.none { it.active && it.hasView }) return
    val ready = state.canManage && catalog.review == null
    PanelSection {
        SectionTitle(R.drawable.ic_application, "快捷操作") {
            TextButton({ editing = !editing }) {
                Text(if (editing) "完成" else if (visible == 0) "添加" else "编辑")
            }
        }
        if (!editing) {
            for (pair in entries.chunked(2)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    for (plugin in pair) {
                        val enabled = ready && plugin.active && plugin.approved && plugin.enabled
                        Surface(
                            onClick = { open(plugin) },
                            enabled = enabled,
                            modifier = Modifier.weight(1f),
                            color = MaterialTheme.colorScheme.surfaceContainerHigh,
                            shape = MaterialTheme.shapes.large,
                        ) {
                            Column(
                                Modifier.padding(14.dp),
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Row { ShortcutIconView(plugin.homeAction?.icon ?: ShortcutIcon.APPLICATION) }
                                Text(
                                    plugin.homeAction?.title ?: plugin.title,
                                    style = MaterialTheme.typography.titleMedium,
                                    maxLines = 2, overflow = TextOverflow.Ellipsis,
                                )
                                val source = sourceOf(plugin)
                                Text(
                                    if (plugin.active && plugin.approved && plugin.enabled) source else "暂不可用 · $source",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 2, overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                }
            }
            return@PanelSection
        }
        for ((index, plugin) in entries.withIndex()) {
            key(plugin.key.id) {
                val entry = plugin.homeAction
                val title = entry?.title ?: plugin.title
                val source = sourceOf(plugin)
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    ShortcutIconView(entry?.icon ?: ShortcutIcon.APPLICATION)
                    Text(title, Modifier.weight(1f), maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Text(
                        source,
                        Modifier.padding(start = 12.dp).widthIn(max = 100.dp),
                        maxLines = 2, overflow = TextOverflow.Ellipsis,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    val pinned = plugin.homePosition != null
                    if (pinned && visible > 1) {
                        IconButton(
                            { change(plugin, ExtensionAction.MoveFavorite(true)) },
                            enabled = ready && index > 0,
                        ) { Icon(painterResource(R.drawable.ic_up), "上移 · $title") }
                        IconButton(
                            { change(plugin, ExtensionAction.MoveFavorite(false)) },
                            enabled = ready && index + 1 < visible,
                        ) { Icon(painterResource(R.drawable.ic_down), "下移 · $title") }
                    }
                    FavoriteButton(plugin, ready) { change(plugin, it) }
                }
            }
        }
    }
}
