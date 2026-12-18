package com.synra.app

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.synra.app.bindings.FileOffer
import com.synra.app.bindings.FilePicker

@Composable
internal fun SelectAttachment(picker: FilePicker, result: (FilePicker, android.net.Uri?) -> Unit) {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        result(picker, it)
    }
    var launched by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(picker.token) {
        if (!launched) {
            launched = true
            try {
                launcher.launch(arrayOf("*/*"))
            } catch (_: android.content.ActivityNotFoundException) {
                result(picker, null)
            }
        }
    }
}

@Composable
internal fun ConfirmAttachment(offer: FileOffer, error: String?, decide: (FileOffer, Boolean) -> Unit) {
    AlertDialog(
        onDismissRequest = { decide(offer, false) },
        title = { Text("允许插件发送此文件？") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(offer.pluginId, style = MaterialTheme.typography.bodySmall)
                Text(offer.label, style = MaterialTheme.typography.titleMedium)
                Text("${offer.size} 字节")
                HorizontalDivider()
                Text("目标设备  ${offer.peerName}")
                Text(offer.peerId, style = MaterialTheme.typography.bodySmall)
                error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                Text("仅允许此次发送，对方仍需确认接收。当前传输未加密，请仅在可信网络内发送非敏感文件。")
            }
        },
        confirmButton = {
            Button({ decide(offer, true) }, enabled = error == null) { Text("发送文件") }
        },
        dismissButton = { TextButton({ decide(offer, false) }) { Text("取消") } },
    )
}
