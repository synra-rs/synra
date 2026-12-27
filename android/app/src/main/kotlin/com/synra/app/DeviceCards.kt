package com.synra.app

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.synra.app.bindings.Control
import com.synra.app.bindings.ControlKind
import com.synra.app.bindings.ControlStyle

internal data class DeviceSummary(val glyph: String, val role: String, val name: Control)

internal data class DevicePair(
    val choices: List<Control>,
    val left: DeviceSummary,
    val connector: Control,
    val right: DeviceSummary,
)

// Accept only the complete shape so unsupported nested controls remain visible in the default renderer.
internal fun devicePair(children: List<Control>, controls: Map<UInt, Control>): DevicePair? {
    fun Control.childrenOf(style: ControlStyle): List<Control>? {
        if (this.style != style) return null
        val group = kind as? ControlKind.Column ?: return null
        return group.children.map(controls::getValue)
    }
    fun endpoint(node: Control): DeviceSummary? {
        val body = node.childrenOf(ControlStyle.Device) ?: return null
        if (body.size != 3 || body.any { it.style != null }) return null
        val icon = body[0].kind as? ControlKind.Text ?: return null
        val role = body[1].kind as? ControlKind.Status ?: return null
        if (body[2].kind !is ControlKind.Text && body[2].kind !is ControlKind.Button) return null
        return DeviceSummary(icon.value, role.value, body[2])
    }
    val choices = when (children.size) {
        3 -> emptyList()
        4 -> {
            val menu = children.first().childrenOf(ControlStyle.Menu) ?: return null
            if (menu.size != 2 || menu.any { it.style != null } ||
                menu.count { it.kind is ControlKind.Status } != 1 ||
                menu.count { it.kind is ControlKind.Button } != 1) return null
            menu
        }
        else -> return null
    }
    val (left, link, right) = children.takeLast(3)
    if (link.style != null || (link.kind !is ControlKind.Text && link.kind !is ControlKind.Button)) return null
    return DevicePair(choices, endpoint(left) ?: return null, link, endpoint(right) ?: return null)
}

private fun Control.caption() = when (val item = kind) {
    is ControlKind.Button -> item.label
    is ControlKind.Text -> item.value
    is ControlKind.Status -> item.value
    else -> error("Expected a label")
}

private fun Modifier.activate(node: Control, enabled: Boolean, press: (UInt) -> Unit): Modifier {
    val button = node.kind as? ControlKind.Button ?: return this
    val active = enabled && button.enabled
    return alpha(if (active) 1f else .6f).clickable(enabled = active, role = Role.Button) { press(node.id) }
}

@Composable
private fun DeviceEndpoint(card: DeviceSummary, modifier: Modifier, enabled: Boolean, press: (UInt) -> Unit) {
    val colors = MaterialTheme.colorScheme
    Column(
        modifier.clip(MaterialTheme.shapes.medium).activate(card.name, enabled, press).padding(vertical = 6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        val icon = when (card.glyph) {
            "📱" -> R.drawable.ic_mobile
            "💻" -> R.drawable.ic_laptop
            else -> null
        }
        Box(
            Modifier.size(54.dp).background(colors.primaryContainer, MaterialTheme.shapes.large),
            contentAlignment = Alignment.Center,
        ) {
            if (icon != null) Icon(painterResource(icon), null, Modifier.size(29.dp), tint = colors.primary)
            else Text(card.glyph, maxLines = 1, color = colors.primary, style = MaterialTheme.typography.headlineMedium)
        }
        Spacer(Modifier.height(9.dp))
        Text(card.role, color = colors.onSurfaceVariant, style = MaterialTheme.typography.bodySmall,
            maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(card.name.caption(), style = MaterialTheme.typography.titleMedium,
            maxLines = 2, textAlign = TextAlign.Center, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
internal fun DeviceCards(pair: DevicePair, enabled: Boolean, press: (UInt) -> Unit) {
    val colors = MaterialTheme.colorScheme
    val shape = MaterialTheme.shapes.large
    Column(Modifier.fillMaxWidth().padding(bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        if (pair.choices.isNotEmpty()) {
            Row(Modifier.fillMaxWidth().background(colors.primaryContainer, shape).padding(4.dp)) {
                pair.choices.forEach { item ->
                    val current = item.kind is ControlKind.Status
                    Box(
                        Modifier.weight(1f).heightIn(min = 44.dp).clip(MaterialTheme.shapes.medium)
                            .then(if (current) Modifier.background(colors.surfaceContainer) else Modifier)
                            .semantics { selected = current }.activate(item, enabled, press),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(item.caption(), color = if (current) colors.primary else colors.onPrimaryContainer,
                            style = MaterialTheme.typography.titleSmall, textAlign = TextAlign.Center)
                    }
                }
            }
        }
        Row(
            Modifier.fillMaxWidth().background(colors.surfaceContainer, shape)
                .border(1.dp, colors.outlineVariant, shape).padding(horizontal = 6.dp, vertical = 14.dp),
        ) {
            DeviceEndpoint(pair.left, Modifier.weight(1f), enabled, press)
            Box(
                Modifier.padding(top = 6.dp).size(54.dp).clip(MaterialTheme.shapes.medium)
                    .activate(pair.connector, enabled, press),
                contentAlignment = Alignment.Center,
            ) {
                Text(pair.connector.caption(), color = colors.primary, fontSize = 32.sp, lineHeight = 40.sp,
                    maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            DeviceEndpoint(pair.right, Modifier.weight(1f), enabled, press)
        }
    }
}
