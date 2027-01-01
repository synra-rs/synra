package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.Alignment
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.Home

@Composable
internal fun Settings(home: Home, appearance: Appearance, changeTheme: (Appearance) -> Unit, edit: () -> Unit) {
    val palette = MaterialTheme.colorScheme
    Column(
        Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        PageHeader(Page.Settings)
        SynraPanel {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                SectionTitle(R.drawable.ic_mobile, "本机 · Android") {
                    SynraOutline(edit) { Text("本机设置") }
                }
                Text(home.localName, style = MaterialTheme.typography.titleLarge, maxLines = 3, overflow = TextOverflow.Ellipsis)
                Text(home.localId, style = MaterialTheme.typography.bodySmall, color = palette.onSurfaceVariant)
                CopyDeviceLink(home.localId)
            }
        }
        SynraPanel {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                SectionTitle(R.drawable.ic_settings, "外观")
                ChoiceBar {
                    Appearance.entries.forEach { choice ->
                        Choice(choice.label, choice == appearance) { changeTheme(choice) }
                    }
                }
            }
        }
        SynraPanel {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                SectionTitle(R.drawable.ic_folder, "接收提醒")
                NotificationSettings()
            }
        }
    }
}

@Composable
internal fun ChoiceBar(content: @Composable FlowRowScope.() -> Unit) {
    Surface(
        shape = MaterialTheme.shapes.medium,
        color = MaterialTheme.colorScheme.surfaceVariant,
        modifier = Modifier.padding(top = 4.dp),
    ) {
        FlowRow(
            Modifier.fillMaxWidth().selectableGroup().padding(3.dp),
            horizontalArrangement = Arrangement.spacedBy(2.dp),
            content = content,
        )
    }
}

@Composable
internal fun FlowRowScope.Choice(label: String, selected: Boolean, select: () -> Unit) {
    val palette = MaterialTheme.colorScheme
    Surface(
        selected = selected,
        onClick = select,
        modifier = Modifier.weight(1f).heightIn(min = 48.dp),
        shape = MaterialTheme.shapes.small,
        color = if (selected) palette.surface else palette.surfaceVariant,
        contentColor = if (selected) palette.primary else palette.onSurfaceVariant,
    ) {
        Box(contentAlignment = Alignment.Center) {
            Text(label, Modifier.padding(horizontal = 5.dp), style = MaterialTheme.typography.labelLarge)
        }
    }
}
