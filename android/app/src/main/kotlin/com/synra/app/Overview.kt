package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.ExtensionStatus
import com.synra.app.bindings.Home

@Composable
internal fun Overview(
    home: Home,
    state: ScreenState,
    navigate: (Page) -> Unit,
    openFiles: () -> Unit,
    openSynra: (() -> Unit)?,
) {
    val palette = MaterialTheme.colorScheme
    val nearby = home.devices.count { it.nearby }
    Column(
        Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        PageHeader(Page.Home) { SynraOutline(openFiles) { Text("收件箱") } }
        state.error?.let { Text(it, color = palette.error) }
        when {
            home.devicesUnavailable -> Guidance(
                R.drawable.ic_devices, "暂时无法读取设备", "请在设备页重新读取配对信息。", "查看设备",
            ) { navigate(Page.Devices) }
            home.pairedCount == 0u -> Guidance(
                R.drawable.ic_connect, "连接你的第一台设备",
                "在同一局域网内打开 Synra，核对两台设备上的配对码。", "发现设备",
            ) { navigate(Page.Devices) }
            state.catalog?.ready == true && state.catalog.installed.isEmpty() -> Guidance(
                R.drawable.ic_application, "添加第一款插件",
                "设备已配对。选择本地插件包，核对来源和权限后即可安装。", "添加插件",
            ) { navigate(Page.Plugins) }
            state.catalog?.installed?.any { it.status == ExtensionStatus.PENDING } == true -> Guidance(
                R.drawable.ic_application, "检查插件权限",
                "核对插件来源和所需权限，再决定是否允许运行。", "查看详情",
            ) { navigate(Page.Plugins) }
            home.devices.none { it.nearby && it.group == DeviceGroup.PAIRED } -> Guidance(
                R.drawable.ic_connect, "未发现已配对设备",
                "请在另一台设备上打开 Synra，并检查局域网连接。", "查看设备",
            ) { navigate(Page.Devices) }
        }
        SynraPanel {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                SectionTitle(R.drawable.ic_devices, "设备概况") {
                    SynraOutline({ navigate(Page.Devices) }) { Text("管理设备") }
                }
                Row {
                    Metric(if (home.devicesUnavailable) "—" else nearby.toString(), "附近可见")
                    Metric(if (home.devicesUnavailable) "—" else home.pairedCount.toString(), "已配对")
                    Metric(home.installedPlugins.toString(), "已安装插件")
                }
                if (openSynra != null) {
                    SynraButton(openSynra, Modifier.fillMaxWidth(), enabled = !state.sending) {
                        Text("传文字和文件")
                    }
                }
            }
        }
        val pending = home.inbox.pendingFiles
        val receiving = home.inbox.receivingFiles
        val packages = home.inbox.pendingPackages
        SynraPanel {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                SectionTitle(R.drawable.ic_folder, "接收任务")
                if (pending > 0u || receiving > 0u) {
                    SynraOutline(openFiles) {
                        Text(if (pending > 0u) "$pending 个文件待接收" else "正在接收 $receiving 个文件")
                    }
                }
                if (packages > 0u) {
                    SynraOutline({ navigate(Page.Plugins) }) { Text("$packages 个插件包待接收") }
                }
                if (pending == 0u && receiving == 0u && packages == 0u) {
                    Text(
                        "收到的文件和插件同步请求会显示在这里。",
                        color = palette.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium,
                    )
                }
            }
        }
    }
}

@Composable
private fun Guidance(icon: Int, title: String, hint: String, action: String, onClick: () -> Unit) {
    val palette = MaterialTheme.colorScheme
    SynraPanel(raised = true) {
        Row(Modifier.fillMaxWidth().padding(16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            IconTile(icon)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(title, style = MaterialTheme.typography.titleLarge)
                Text(hint, color = palette.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                SynraButton(onClick) { Text(action) }
            }
        }
    }
}

@Composable
private fun RowScope.Metric(value: String, label: String) {
    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(value, style = MaterialTheme.typography.headlineSmall)
        Text(label, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}
