package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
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
                FlowRow(Modifier.selectableGroup(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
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
internal fun Choice(label: String, selected: Boolean, select: () -> Unit) {
    val palette = MaterialTheme.colorScheme
    FilterChip(
        selected = selected,
        onClick = select,
        label = { Text(label) },
        shape = MaterialTheme.shapes.small,
        colors = FilterChipDefaults.filterChipColors(
            containerColor = palette.surface,
            labelColor = palette.onSurfaceVariant,
            selectedContainerColor = palette.primaryContainer,
            selectedLabelColor = palette.onPrimaryContainer,
        ),
        border = FilterChipDefaults.filterChipBorder(
            enabled = true, selected = selected, borderColor = palette.outlineVariant,
            selectedBorderColor = palette.primary, selectedBorderWidth = 1.dp,
        ),
    )
}
