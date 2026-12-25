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
import com.synra.app.bindings.*

internal fun PanelTree.navigation(back: Boolean): Control? = nodes.firstOrNull {
    val action = it.kind as? ControlKind.Navigation
    action?.back == back
}

@Composable
internal fun PluginHeader(
    plugin: Extension,
    tree: PanelTree?,
    ready: Boolean,
    fromHome: Boolean,
    back: () -> Unit,
    submit: (String, UInt, String?) -> Unit,
) {
    val control = tree?.navigation(false)
    val action = control?.kind as? ControlKind.Navigation
    val nested = tree?.navigation(true)?.kind as? ControlKind.Navigation
    val title = nested?.label ?: plugin.homeAction?.title ?: plugin.title
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        IconButton(back, enabled = nested == null || (ready && nested.enabled)) {
            Icon(painterResource(R.drawable.ic_back), if (nested != null) "返回" else if (fromHome) "返回首页" else "返回插件")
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
        if (tree != null && control != null && action != null && plugin.toolbarAction != null) {
            TextButton(
                { submit(tree.token, control.id, null) },
                modifier = Modifier.widthIn(max = 136.dp),
                enabled = ready && action.enabled,
            ) {
                plugin.toolbarAction?.let { ShortcutIconView(it.icon) }
                Text(action.label, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}
