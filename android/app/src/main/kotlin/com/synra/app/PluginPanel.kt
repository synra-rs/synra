package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.validPluginText
import com.synra.app.bindings.Control
import com.synra.app.bindings.ControlKind
import com.synra.app.bindings.ControlStyle
import com.synra.app.bindings.PanelTree
import com.synra.app.bindings.TouchOffer

@Composable
internal fun PluginPanel(
    tree: PanelTree,
    enabled: Boolean,
    send: (String, UInt, String?) -> Unit,
    offer: (String, UInt) -> TouchOffer?,
) {
    // Keep the viewport for this panel. Presses, editors and gesture offers
    // must still belong to one exact publication.
    val pages = androidx.compose.runtime.saveable.rememberSaveableStateHolder()
    val back = tree.navigation(true)
    val viewport = back?.id?.toString() ?: "root"
    val recent = remember { ArrayDeque<String>() }
    LaunchedEffect(viewport) {
        recent.remove(viewport)
        recent.addFirst(viewport)
        if (recent.size > 12) pages.removeState(recent.removeLast())
    }
    pages.SaveableStateProvider(viewport) {
        val scroll = rememberScrollState()
        key(tree.token) {
            PanelContent(tree, enabled, send, offer, scroll)
        }
    }
}

@Composable
private fun PanelContent(
    tree: PanelTree,
    enabled: Boolean,
    send: (String, UInt, String?) -> Unit,
    offer: (String, UInt) -> TouchOffer?,
    scroll: ScrollState,
) {
    val surface = remember { tree.nodes.singleOrNull { it.kind is ControlKind.GestureSurface } }
    var finished by remember { mutableStateOf(false) }
    // Keep session status and stop outside guest layout, including nested grids.
    val request = if (surface != null && enabled && !finished) {
        remember { offer(tree.token, surface.id) }
    } else null
    if (request != null) {
        GestureArea(request) { finished = true }
    } else {
        GuestControls(tree, enabled, send, scroll)
    }
}

@Composable
private fun GuestControls(tree: PanelTree, enabled: Boolean, send: (String, UInt, String?) -> Unit, scroll: ScrollState) {
    val controls = remember(tree) { tree.nodes.associateBy { it.id } }
    Column(
        Modifier.fillMaxWidth().timeFirstDraw(tree.token)
            .verticalScroll(scroll).padding(vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        RenderNode(tree.root, controls, enabled, { id, value -> send(tree.token, id, value) })
    }
}

@Composable
private fun RenderNode(
    id: UInt,
    controls: Map<UInt, Control>,
    enabled: Boolean,
    submit: (UInt, String?) -> Unit,
    inList: Boolean = false,
) {
    val spacing = Arrangement.spacedBy(8.dp)
    val control = controls.getValue(id)
    val style = control.style
    val group = control.kind as? ControlKind.Column
    if (group != null && style != null) {
        val children = group.children.map(controls::getValue)
        val pair = if (style == ControlStyle.Device) devicePair(children, controls) else null
        when {
            pair != null -> DeviceCards(pair, enabled) { submit(it, null) }
            style == ControlStyle.ItemList -> SynraPanel(Modifier.fillMaxWidth()) {
                Column {
                    children.forEachIndexed { index, child ->
                        if (index > 0) HorizontalDivider()
                        RenderNode(child.id, controls, enabled, submit, inList = true)
                    }
                }
            }
            style == ControlStyle.Section && children.firstOrNull()?.kind is ControlKind.Text ->
                PluginSection(children) { RenderNode(it.id, controls, enabled, submit) }
            style != ControlStyle.Menu && style != ControlStyle.Section && children.canRenderRow() ->
                PluginActionRow(style, children, enabled, inList && style.isTransferRow()) { submit(it, null) }
            else -> Column(verticalArrangement = spacing) {
                children.forEach { RenderNode(it.id, controls, enabled, submit) }
            }
        }
        return
    }
    when (val node = control.kind) {
        is ControlKind.Column -> Column(verticalArrangement = spacing) {
            node.children.forEach { child -> RenderNode(child, controls, enabled, submit) }
        }
        is ControlKind.Grid -> Column(verticalArrangement = spacing) {
            val count = node.columns.toInt()
            node.children.chunked(count).forEach { row ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = spacing) {
                    repeat(count) { index ->
                        Box(Modifier.weight(1f)) {
                            row.getOrNull(index)?.let { RenderNode(it, controls, enabled, submit) }
                        }
                    }
                }
            }
        }
        is ControlKind.Navigation -> Unit
        is ControlKind.Text -> if (style == ControlStyle.Feedback) PluginDetail(control) else Text(node.value)
        is ControlKind.Status -> if (style is ControlStyle.Progress) PluginDetail(control)
            else Text(node.value, color = MaterialTheme.colorScheme.primary)
        is ControlKind.Button -> FilledTonalButton(
            onClick = { submit(id, null) },
            enabled = enabled && node.enabled,
            modifier = Modifier.fillMaxWidth(),
            shape = MaterialTheme.shapes.small,
            contentPadding = PaddingValues(horizontal = 6.dp, vertical = 10.dp),
        ) { Text(node.label) }
        is ControlKind.Field -> Editor(node, enabled) { submit(id, it) }
        is ControlKind.GestureSurface -> Text("控制已结束，请返回设备列表重新发起请求。")
        ControlKind.File -> SynraOutline(
            onClick = { submit(id, null) },
            enabled = enabled,
            modifier = Modifier.fillMaxWidth(),
        ) { Text("选择并发送文件…") }
    }
}

@Composable
private fun Editor(node: ControlKind.Field, enabled: Boolean, submit: (String) -> Unit) {
    var draft by remember(node.maxBytes) { mutableStateOf("") }
    val valid = remember(draft, node.maxBytes) { validPluginText(draft, node.maxBytes) }
    Column {
        OutlinedTextField(
            value = draft,
            onValueChange = {
                if (it.length.toUInt() <= node.maxBytes) draft = it
            },
            enabled = enabled,
            isError = draft.isNotBlank() && !valid,
            label = { Text(node.label) },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        SynraButton({ submit(draft) }, enabled = enabled && valid) { Text("提交") }
    }
}
