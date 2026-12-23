package com.synra.app

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

internal enum class Page(val label: String, val icon: Int) {
    Home("首页", R.drawable.ic_home),
    Devices("设备", R.drawable.ic_devices),
    Plugins("插件", R.drawable.ic_application),
    Settings("设置", R.drawable.ic_settings),
}

@Composable
internal fun PageHeader(page: Page, action: @Composable () -> Unit = {}) {
    Row(
        Modifier.fillMaxWidth().padding(bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (page == Page.Home) {
            Image(painterResource(R.drawable.synra_logo), "Synra", Modifier.size(28.dp))
        }
        Text(
            page.label, Modifier.weight(1f).semantics { heading() },
            style = MaterialTheme.typography.headlineSmall,
        )
        action()
    }
}

@Composable
internal fun SectionTitle(icon: Int, title: String, action: @Composable () -> Unit = {}) {
    Row(
        Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(painterResource(icon), null, Modifier.size(22.dp), tint = MaterialTheme.colorScheme.onPrimaryContainer)
        Text(title, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
        action()
    }
}

@Composable
internal fun NavigationBar(
    current: Page,
    notice: String?,
    filesPending: Boolean,
    select: (Page) -> Unit,
) {
    val palette = MaterialTheme.colorScheme
    HorizontalDivider(color = palette.outlineVariant)
    Box(Modifier.fillMaxWidth().background(palette.surface).navigationBarsPadding(), Alignment.Center) {
        Row(
            Modifier.widthIn(max = 640.dp).fillMaxWidth().selectableGroup().padding(8.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Page.entries.forEach { page ->
                val selected = page == current
                val color = if (selected) palette.onPrimaryContainer else palette.onSurfaceVariant
                val badge = when (page) {
                    Page.Plugins -> notice
                    Page.Home -> if (filesPending) "有文件待接收" else null
                    else -> null
                }
                Box(
                    Modifier.weight(1f).clip(MaterialTheme.shapes.small)
                        .background(if (selected) palette.primaryContainer else Color.Transparent)
                        .selectable(selected, role = Role.Tab) { select(page) }
                        .semantics { if (badge != null) stateDescription = badge },
                    contentAlignment = Alignment.TopCenter,
                ) {
                    if (selected) Spacer(Modifier.size(12.dp, 3.dp).background(palette.primary, CircleShape))
                    Column(
                        Modifier.padding(vertical = 8.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(3.dp),
                    ) {
                        Box {
                            Icon(painterResource(page.icon), null, Modifier.size(21.dp), tint = color)
                            if (badge != null) {
                                Spacer(Modifier.align(Alignment.TopEnd).offset(x = 6.dp).size(7.dp)
                                    .background(palette.primary, CircleShape))
                            }
                        }
                        Text(
                            page.label, color = color, style = MaterialTheme.typography.bodySmall,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                        )
                    }
                }
            }
        }
    }
}

@Composable
internal fun IconTile(icon: Int) {
    val palette = MaterialTheme.colorScheme
    Box(
        Modifier.size(42.dp).background(palette.primaryContainer, MaterialTheme.shapes.small),
        Alignment.Center,
    ) {
        Icon(painterResource(icon), null, Modifier.size(23.dp), tint = palette.onPrimaryContainer)
    }
}

@Composable
internal fun SearchBox(query: String, prompt: String, update: (String) -> Unit) {
    val palette = MaterialTheme.colorScheme
    OutlinedTextField(
        value = query,
        onValueChange = update,
        singleLine = true,
        placeholder = { Text(prompt, style = MaterialTheme.typography.bodyMedium) },
        modifier = Modifier.fillMaxWidth(),
        leadingIcon = { Icon(painterResource(R.drawable.ic_search), null, Modifier.size(19.dp)) },
        trailingIcon = if (query.isEmpty()) null else {
            { TextButton({ update("") }) { Text("清除") } }
        },
        colors = OutlinedTextFieldDefaults.colors(
            unfocusedBorderColor = palette.outlineVariant,
            focusedContainerColor = palette.surface,
            unfocusedContainerColor = palette.surface,
        ),
    )
}
