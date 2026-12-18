package com.synra.app

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.synra.app.bindings.Home
import com.synra.app.bindings.SavedFile
import com.synra.app.bindings.TransferStatus

@Composable
internal fun FileInbox(home: Home, model: InboxViewModel) {
    val state by model.screen.collectAsStateWithLifecycle()
    val epoch = home.epoch
    val latest = home.files.firstOrNull { it.status == TransferStatus.RECEIVED }?.token
    LaunchedEffect(epoch, latest) { model.load(epoch) }

    var remove by remember { mutableStateOf<SavedFile?>(null) }
    var export by rememberSaveable(epoch) { mutableStateOf<String?>(null) }
    var launchError by remember { mutableStateOf(false) }
    val destination = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val id = export
        export = null
        if (id != null && uri != null) model.save(epoch, id, uri)
    }
    val ready = !state.busy && export == null
    val (active, history) = home.files.partition {
        it.status == TransferStatus.PENDING || it.status == TransferStatus.RECEIVING ||
            it.status == TransferStatus.CANCELLING
    }
    var recent by rememberSaveable { mutableStateOf(false) }
    LazyColumn(
        contentPadding = PaddingValues(bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Text("文件收件箱", style = MaterialTheme.typography.titleLarge)
            Text("已接收的文件保存在应用内，卸载前请另存。", style = MaterialTheme.typography.bodyMedium)
            if (state.loading || state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            if (launchError) Text("找不到系统文件选择器。", color = MaterialTheme.colorScheme.error)
            state.message?.let { Text(it) }
        }
        items(active, key = { "active-" + it.token }) { transfer ->
            TransferRow(transfer, ready, packageOffer = false) { model.decide(epoch, transfer, it) }
        }
        if (history.isNotEmpty()) {
            item { TextButton({ recent = !recent }) { Text(if (recent) "收起记录" else "本次接收记录") } }
            if (recent) items(history, key = { "past-" + it.token }) { row ->
                TransferRow(row, false, packageOffer = false) {}
            }
        }
        item {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text("已保存", style = MaterialTheme.typography.titleMedium)
                TextButton({ model.load(epoch) }, enabled = ready && !state.loading) {
                    Text(if (state.earlier) "返回最新" else "刷新")
                }
            }
            if (!state.loading && state.saved.isEmpty()) Text(if (state.earlier) "没有更早的文件" else "暂无文件")
        }
        items(state.saved, key = { it.id }) { file ->
            Card {
                Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(file.label, style = MaterialTheme.typography.titleMedium)
                    Text("${file.size} 字节 · ${file.id.takeLast(8)}", style = MaterialTheme.typography.bodySmall)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button({
                            export = file.id
                            launchError = false
                            try {
                                destination.launch(file.label)
                            } catch (_: android.content.ActivityNotFoundException) {
                                export = null
                                launchError = true
                            }
                        }, enabled = ready) { Text("另存为…") }
                        TextButton({ remove = file }, enabled = ready) { Text("删除") }
                    }
                }
            }
        }
        if (state.earlier || state.more) item {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                if (state.earlier) {
                    TextButton({ model.previous(epoch) }, enabled = ready && !state.loading) { Text("上一页") }
                }
                if (state.more) {
                    TextButton({ model.next(epoch) }, enabled = ready && !state.loading) { Text("查看更早的文件") }
                }
            }
        }
    }

    remove?.let { file ->
        AlertDialog(
            onDismissRequest = { remove = null },
            title = { Text("删除收到的文件？") },
            text = { Text("${file.label}\n${file.size} 字节 · ${file.id.takeLast(8)}\n只删除 Synra 中的副本，无法撤销。") },
            confirmButton = {
                Button({ remove = null; model.remove(epoch, file) }, enabled = ready) { Text("删除副本") }
            },
            dismissButton = { TextButton({ remove = null }) { Text("取消") } },
        )
    }
}
