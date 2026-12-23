package com.synra.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.PluginCatalog
import com.synra.app.bindings.PublisherKey
import com.synra.app.bindings.PublisherTrust
import com.synra.app.bindings.PublisherTrust.*

private val PublisherTrust.verb get() = when (this) {
    TRUSTED -> "信任密钥"
    REVOKED -> "吊销密钥"
    SEEN -> "重置信任"
}

private val PublisherTrust.status get() = when (this) {
    TRUSTED -> "已信任"
    REVOKED -> "已吊销"
    SEEN -> "尚未决定"
}

@Composable
internal fun PublisherScreen(
    catalog: PluginCatalog,
    view: PublisherView,
    revoked: Set<String>,
    busy: Boolean,
    controller: PublisherController,
) {
    val affected = remember(catalog.publisherRequest) {
        catalog.installed.groupBy({ it.fingerprint }, { it.key.id })
    }
    val available = catalog.ready && !catalog.failed && catalog.review == null
    Text("发布者密钥", style = MaterialTheme.typography.headlineSmall)
    when {
        catalog.failed -> Text("无法读取密钥记录。")
        !catalog.ready -> LinearProgressIndicator(Modifier.fillMaxWidth())
        catalog.review != null -> Text("请返回插件列表，先完成安装审核。")
        catalog.publishers.isEmpty() -> Text("暂无密钥记录。安装签名插件后，可在这里核对指纹。")
        else -> LazyColumn(
            verticalArrangement = Arrangement.spacedBy(12.dp),
            contentPadding = PaddingValues(vertical = 12.dp),
        ) {
            item { Text("请通过可靠渠道核对指纹。信任密钥不会授权或启用插件。") }
            items(catalog.publishers, key = { it.publisher }) { signer ->
                val ids = affected[signer.fingerprint].orEmpty()
                val blocked = signer.fingerprint in revoked
                SynraPanel(Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        KeyIdentity(signer, ids)
                        if (blocked && signer.trust != REVOKED) {
                            Text("其他记录已吊销此指纹，相关插件无法运行。", color = MaterialTheme.colorScheme.error)
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            fun ask(next: PublisherTrust) {
                                controller.ask(PublisherPrompt(catalog.publisherRequest, signer, next, ids))
                            }
                            if (signer.trust != SEEN) {
                                SynraOutline({ ask(SEEN) }, enabled = !busy) { Text(SEEN.verb) }
                            } else if (!blocked) {
                                SynraButton({ ask(TRUSTED) }, enabled = !busy) { Text(TRUSTED.verb) }
                            }
                            if (signer.trust != REVOKED) {
                                TextButton({ ask(REVOKED) }, enabled = !busy) {
                                    Text(REVOKED.verb, color = MaterialTheme.colorScheme.error)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    view.prompt?.let { prompt ->
        val current = available && catalog.publisherRequest == prompt.request &&
            prompt.signer in catalog.publishers
        ConfirmKey(prompt, current, controller)
    }
}

@Composable
private fun KeyIdentity(signer: PublisherKey, ids: List<String>) {
    Text(signer.publisher, style = MaterialTheme.typography.titleMedium)
    val colors = MaterialTheme.colorScheme
    Text(signer.trust.status, color = if (signer.trust == REVOKED) colors.error else colors.primary)
    Text("签名指纹  ${signer.fingerprint}")
    Text(
        if (ids.isEmpty()) "没有使用此指纹的已安装插件" else "同一指纹的插件\n" + ids.joinToString("\n"),
        style = MaterialTheme.typography.bodyMedium,
    )
}

@Composable
private fun ConfirmKey(prompt: PublisherPrompt, current: Boolean, controller: PublisherController) {
    AlertDialog(
        onDismissRequest = controller::cancel,
        title = { Text(prompt.next.verb + "？") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                if (!current) {
                    Text("记录已变化，请取消后重新核对。", color = MaterialTheme.colorScheme.error)
                } else {
                    KeyIdentity(prompt.signer, prompt.affected)
                    Text(when (prompt.next) {
                        TRUSTED -> "只信任此发布者的签名密钥。插件仍需单独授权和启用。"
                        REVOKED -> "将停用所有使用此指纹的插件，阻止后续安装和启用。其他发布者使用相同指纹也会受影响。"
                        SEEN -> "清除此发布者的决定，保留指纹。其他记录的吊销仍然有效，插件不会自动启用。"
                    })
                }
            }
        },
        dismissButton = { TextButton(controller::cancel) { Text("取消") } },
        confirmButton = {
            if (current) {
                TextButton({ controller.confirm(prompt) }) { Text("确认" + prompt.next.verb) }
            }
        },
    )
}
