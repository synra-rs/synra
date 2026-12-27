package com.synra.app

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.Control
import com.synra.app.bindings.ControlKind
import com.synra.app.bindings.ControlStyle

// Only the host can supply the picker label. The original node keeps the
// native picker path, target checks, and one-use file approval.
private fun Control.label() = when (val item = kind) {
    is ControlKind.Button -> item.label
    is ControlKind.Text -> item.value
    is ControlKind.Status -> item.value
    ControlKind.File -> "选择并发送文件"
    else -> error("Unexpected row child")
}

internal fun ControlStyle.isTransferRow() = when (this) {
    ControlStyle.Copy, ControlStyle.Paste, ControlStyle.Upload, ControlStyle.Download -> true
    else -> false
}

@Composable
internal fun PluginSection(children: List<Control>, content: @Composable (Control) -> Unit) {
    Column(Modifier.fillMaxWidth().padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            children.first().label(), Modifier.padding(horizontal = 4.dp).semantics { heading() },
            style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        SynraPanel(Modifier.fillMaxWidth()) {
            children.drop(1).forEachIndexed { index, control ->
                if (index > 0) HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                content(control)
            }
        }
    }
}

private fun ControlStyle.icon() = when (this) {
    ControlStyle.Device -> R.drawable.ic_laptop
    ControlStyle.Copy -> R.drawable.ic_clipboard_in
    ControlStyle.Paste -> R.drawable.ic_clipboard_out
    ControlStyle.Download -> R.drawable.ic_file_down
    ControlStyle.Upload -> R.drawable.ic_file_up
    else -> R.drawable.ic_application
}

// A role is a layout preference. Fall back to regular controls for other shapes.
internal fun List<Control>.canRenderRow(): Boolean {
    if (size < 2) return false
    val main = first().kind
    val detail = get(1).kind
    return (main is ControlKind.Button || main is ControlKind.Text || main == ControlKind.File) &&
        (detail is ControlKind.Text || detail is ControlKind.Status) &&
        drop(2).all { it.kind is ControlKind.Button || it.kind is ControlKind.Status }
}

@Composable
internal fun PluginActionRow(
    style: ControlStyle,
    children: List<Control>,
    enabled: Boolean,
    inList: Boolean = false,
    press: (UInt) -> Unit,
) {
    val main = children.first()
    val detail = children[1]
    val extras = children.drop(2)
    val actions = extras.filter { it.kind is ControlKind.Button }
    val primary = main.kind as? ControlKind.Button
    val interactive = primary != null || main.kind == ControlKind.File
    val target = style == ControlStyle.Device && !interactive
    val palette = MaterialTheme.colorScheme
    val active = enabled && primary?.enabled != false
    val modifier = if (target) Modifier.background(palette.primaryContainer, MaterialTheme.shapes.medium)
        else Modifier
    val click = if (interactive) Modifier.clickable(enabled = active, role = Role.Button) { press(main.id) }
        else Modifier
    val side = actions.singleOrNull()?.takeIf { !interactive && it.label().length <= 8 }
    Column(modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().then(click).heightIn(min = 76.dp)
                .padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            val disabled = if (interactive) !active else !target && actions.isEmpty()
            val opacity = if (disabled && detail.style == null) .55f else 1f
            Box(
                Modifier.alpha(opacity).size(38.dp).background(
                    if (target) palette.primaryContainer else palette.primaryContainer.copy(alpha = .66f),
                    MaterialTheme.shapes.medium,
                ),
                contentAlignment = Alignment.Center,
            ) {
                Icon(painterResource(style.icon()), null, Modifier.size(if (target) 28.dp else 22.dp),
                    tint = palette.onPrimaryContainer)
            }
            Column(Modifier.weight(1f).alpha(opacity), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                val title = if (inList && main.kind == ControlKind.File) "发送文件" else main.label()
                Text(title, style = MaterialTheme.typography.titleMedium)
                if (extras.none { it.style is ControlStyle.Progress }) {
                    PluginDetail(detail)
                } else {
                    Text(detail.label(), style = MaterialTheme.typography.bodySmall, color = palette.primary)
                }
                extras.filter { it.kind is ControlKind.Status }.forEach { PluginDetail(it) }
            }
            if (side != null) RowButton(side, enabled, press)
            else if (interactive) {
                val arrow = if (inList) R.drawable.ic_next else when (style) {
                    ControlStyle.Copy, ControlStyle.Download -> R.drawable.ic_down
                    ControlStyle.Paste -> R.drawable.ic_up
                    else -> R.drawable.ic_next
                }
                Icon(painterResource(arrow), null, Modifier.size(18.dp).alpha(opacity), tint = palette.onSurfaceVariant)
            }
        }
        if (side == null && actions.isNotEmpty()) {
            FlowRow(Modifier.fillMaxWidth().padding(horizontal = 8.dp), horizontalArrangement = Arrangement.End) {
                actions.forEach { RowButton(it, enabled, press) }
            }
        }
    }
}

@Composable
internal fun PluginDetail(control: Control) {
    val colors = MaterialTheme.colorScheme
    val percent = (control.style as? ControlStyle.Progress)?.percent
    if (percent != null) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            LinearProgressIndicator(progress = { percent.toInt() / 100f }, modifier = Modifier.weight(1f))
            Text(control.label(), style = MaterialTheme.typography.bodySmall, color = colors.primary)
        }
        return
    }
    val feedback = control.style == ControlStyle.Feedback
    val live = if (feedback) Modifier.semantics { liveRegion = LiveRegionMode.Polite } else Modifier
    Text(
        control.label(), live, style = MaterialTheme.typography.bodyMedium,
        color = if (feedback || control.kind is ControlKind.Status) colors.primary else colors.onSurfaceVariant,
    )
}

@Composable
private fun RowButton(control: Control, enabled: Boolean, press: (UInt) -> Unit) {
    TextButton(
        { press(control.id) },
        enabled = enabled && (control.kind as ControlKind.Button).enabled,
        contentPadding = PaddingValues(horizontal = 8.dp),
    ) { Text(control.label()) }
}
