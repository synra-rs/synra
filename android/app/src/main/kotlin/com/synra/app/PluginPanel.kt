package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.Control
import com.synra.app.bindings.ControlKind
import com.synra.app.bindings.PanelTree

@Composable
internal fun PluginPanel(tree: PanelTree, enabled: Boolean, send: (String, UInt, String?) -> Unit) {
    val controls = remember(tree) { tree.nodes.associateBy { it.id } }
    Column(
        Modifier.fillMaxWidth().timeFirstDraw(tree.token)
            .verticalScroll(rememberScrollState()).padding(vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        key(tree.token) {
            RenderNode(tree.root, controls, enabled) { id, value -> send(tree.token, id, value) }
        }
    }
}

@Composable
private fun RenderNode(
    id: UInt,
    controls: Map<UInt, Control>,
    enabled: Boolean,
    submit: (UInt, String?) -> Unit,
) {
    val spacing = Arrangement.spacedBy(8.dp)
    when (val node = controls.getValue(id).kind) {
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
        is ControlKind.Text -> Text(node.value)
        is ControlKind.Status -> Text(node.value, color = MaterialTheme.colorScheme.primary)
        is ControlKind.Button -> FilledTonalButton(
            onClick = { submit(id, null) },
            enabled = enabled && node.enabled,
            modifier = Modifier.fillMaxWidth(),
            contentPadding = PaddingValues(horizontal = 6.dp, vertical = 10.dp),
        ) { Text(node.label) }
        is ControlKind.Field -> Editor(node, enabled) { submit(id, it) }
        is ControlKind.GestureSurface -> Text("触摸区域尚未连接")
        ControlKind.File -> OutlinedButton(
            onClick = { submit(id, null) },
            enabled = enabled,
            modifier = Modifier.fillMaxWidth(),
        ) { Text("选择文件…") }
    }
}

@Composable
private fun Editor(node: ControlKind.Field, enabled: Boolean, submit: (String) -> Unit) {
    var draft by remember { mutableStateOf("") }
    Column {
        OutlinedTextField(
            value = draft,
            onValueChange = {
                if (it.none(Char::isISOControl) && it.toByteArray().size.toUInt() <= node.maxBytes) draft = it
            },
            enabled = enabled,
            label = { Text(node.label) },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        Button({ submit(draft) }, enabled = enabled && draft.isNotBlank()) { Text("提交") }
    }
}
