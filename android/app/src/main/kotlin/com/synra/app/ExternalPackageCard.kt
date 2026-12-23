package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

@Composable
internal fun ExternalPackageCard(batch: ExternalBatch, model: PluginViewModel, ready: Boolean) {
    val item = batch.entries.firstOrNull()
    SynraPanel(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            batch.problem?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            if (item != null) {
                Text("外部插件包 · 待导入 ${batch.entries.size} 个", style = MaterialTheme.typography.titleMedium)
                Text(
                    "内容提供方  ${item.uri.authority}",
                    style = MaterialTheme.typography.bodySmall,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Text("仅在你发起打开或分享时继续。每次读取一个包，校验后再核对发布者和权限。")
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (item != null) {
                    SynraButton({ model.readExternal(item) }, enabled = ready) { Text("读取并审核") }
                }
                if (item != null && batch.entries.size > 1) {
                    TextButton({ model.external.remove(item) }, enabled = ready) { Text("跳过此包") }
                }
                TextButton({ model.external.ignore(batch) }, enabled = ready) {
                    Text(when (batch.entries.size) {
                        0 -> "知道了"
                        1 -> "忽略"
                        else -> "全部忽略"
                    })
                }
            }
        }
    }
}
