package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.Extension

@Composable
internal fun PluginHeader(
    plugin: Extension,
    pending: UInt,
    published: Boolean,
    ready: Boolean,
    fromHome: Boolean,
    back: () -> Unit,
    openInbox: () -> Unit,
) {
    val action = plugin.inboxAction ?: return
    val title = plugin.homeAction?.title ?: plugin.title
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        IconButton(back) {
            Icon(painterResource(R.drawable.ic_back), if (fromHome) "返回首页" else "返回插件")
        }
        Column(Modifier.weight(1f).padding(horizontal = 4.dp)) {
            Text(
                title, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLarge,
                maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
            Text(
                if (title == plugin.title) plugin.key.id else plugin.title,
                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        if (!published) {
            Spacer(Modifier.width(120.dp))
            return@Row
        }
        TextButton(openInbox, modifier = Modifier.widthIn(max = 136.dp), enabled = ready) {
            ShortcutIconView(action.icon)
            Column {
                Text(action.title, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (pending != 0u) Text("$pending 个待接收", style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}
